use crate::{AppError, load_api_key, load_config, mcp::MyGarmin};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header::WWW_AUTHENTICATE},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::{env, net::SocketAddr, sync::Arc, time::Duration};
use tokio::{net::TcpListener, sync::Mutex, time::Instant};
use tokio_util::sync::CancellationToken;

const MAX_MCP_BODY_BYTES: usize = 256 * 1024;
const MAX_JWKS_BYTES: usize = 64 * 1024;
const JWKS_TTL: Duration = Duration::from_secs(60 * 60);

#[derive(Clone)]
struct AccessConfig {
    public_url: Url,
    team_domain: Url,
    audience: String,
    owner_subject: String,
}

#[derive(Clone)]
struct AuthState {
    config: AccessConfig,
    http: reqwest::Client,
    jwks: Arc<Mutex<Option<CachedJwks>>>,
}

struct CachedJwks {
    keys: JwkSet,
    expires_at: Instant,
    refresh_after: Instant,
}

#[derive(Debug, Deserialize)]
struct AccessClaims {
    sub: String,
    #[serde(rename = "type")]
    token_type: String,
}

#[derive(Debug, Clone, Serialize)]
struct ProtectedResourceMetadata {
    resource: String,
    authorization_servers: Vec<String>,
    bearer_methods_supported: Vec<String>,
}

pub(crate) async fn serve(bind: SocketAddr) -> Result<(), AppError> {
    let auth = AuthState::from_environment()?;
    let allow_non_loopback = env::var("MYGARMIN_ALLOW_NON_LOOPBACK_BIND").as_deref() == Ok("1");
    if !bind.ip().is_loopback() && !allow_non_loopback {
        return Err(AppError::Message(
            "HTTP must bind to loopback. Set MYGARMIN_ALLOW_NON_LOOPBACK_BIND=1 only when a trusted Cloudflare Access protected tunnel reaches the origin.".into(),
        ));
    }

    let shutdown = CancellationToken::new();
    let app = router(auth, shutdown.child_token());
    let listener = TcpListener::bind(bind).await?;
    println!(
        "MyGarmin Streamable HTTP listening on {}",
        listener.local_addr()?
    );
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            shutdown.cancel();
        })
        .await
        .map_err(|_| AppError::Message("MyGarmin HTTP server stopped unexpectedly.".into()))
}

impl AuthState {
    fn from_environment() -> Result<Self, AppError> {
        let public_url = parse_https_origin("MYGARMIN_PUBLIC_URL")?;
        let team_domain = parse_access_team_domain()?;
        let audience = required_env("MYGARMIN_ACCESS_AUD")?;
        let owner_subject = required_env("MYGARMIN_ACCESS_OWNER_SUBJECT")?;
        if audience.len() > 256 || owner_subject.len() > 256 {
            return Err(AppError::Message(
                "Cloudflare Access audience and owner subject must be at most 256 bytes.".into(),
            ));
        }
        let http = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| {
                AppError::Message("Cannot initialize the Cloudflare Access verifier.".into())
            })?;
        Ok(Self {
            config: AccessConfig {
                public_url,
                team_domain,
                audience,
                owner_subject,
            },
            http,
            jwks: Arc::default(),
        })
    }

    async fn keys(&self, requested_kid: &str) -> Result<JwkSet, ()> {
        let mut cache = self.jwks.lock().await;
        if let Some(cached) = cache.as_ref()
            && cached.expires_at > Instant::now()
            && (cached.keys.find(requested_kid).is_some() || cached.refresh_after > Instant::now())
        {
            return Ok(cached.keys.clone());
        }

        let mut certs_url = self.config.team_domain.clone();
        certs_url.set_path("/cdn-cgi/access/certs");
        let response = self.http.get(certs_url).send().await.map_err(|_| ())?;
        if !response.status().is_success()
            || response
                .content_length()
                .is_some_and(|length| length > MAX_JWKS_BYTES as u64)
        {
            return Err(());
        }
        let mut body = Vec::new();
        let mut response = response;
        while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
            if body.len().saturating_add(chunk.len()) > MAX_JWKS_BYTES {
                return Err(());
            }
            body.extend_from_slice(&chunk);
        }
        let keys: JwkSet = serde_json::from_slice(&body).map_err(|_| ())?;
        if keys.keys.is_empty() || keys.keys.len() > 32 {
            return Err(());
        }
        let refreshed_at = Instant::now();
        *cache = Some(CachedJwks {
            keys: keys.clone(),
            expires_at: refreshed_at + JWKS_TTL,
            refresh_after: refreshed_at + Duration::from_secs(60),
        });
        Ok(keys)
    }

    async fn verify_request(&self, headers: &HeaderMap) -> Result<(), AuthFailure> {
        let mut assertions = headers.get_all("cf-access-jwt-assertion").iter();
        let token = assertions
            .next()
            .and_then(|value| value.to_str().ok())
            .filter(|value| value.len() <= 16 * 1024 && assertions.next().is_none())
            .ok_or(AuthFailure::Unauthenticated)?;
        let header = decode_header(token).map_err(|_| AuthFailure::Unauthenticated)?;
        if header.alg != Algorithm::RS256 {
            return Err(AuthFailure::Unauthenticated);
        }
        let kid = header.kid.as_deref().ok_or(AuthFailure::Unauthenticated)?;
        let keys = self.keys(kid).await.map_err(|_| AuthFailure::Unavailable)?;
        validate_access_token(token, &keys, &self.config)
    }
}

fn validate_access_token(
    token: &str,
    keys: &JwkSet,
    config: &AccessConfig,
) -> Result<(), AuthFailure> {
    let header = decode_header(token).map_err(|_| AuthFailure::Unauthenticated)?;
    if header.alg != Algorithm::RS256 {
        return Err(AuthFailure::Unauthenticated);
    }
    let kid = header.kid.as_deref().ok_or(AuthFailure::Unauthenticated)?;
    let key = keys.find(kid).ok_or(AuthFailure::Unauthenticated)?;
    if key.common.key_algorithm != Some(jsonwebtoken::jwk::KeyAlgorithm::RS256)
        || key.common.public_key_use != Some(jsonwebtoken::jwk::PublicKeyUse::Signature)
    {
        return Err(AuthFailure::Unauthenticated);
    }
    let key = DecodingKey::from_jwk(key).map_err(|_| AuthFailure::Unauthenticated)?;
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&[config.team_domain.as_str().trim_end_matches('/')]);
    validation.set_audience(&[config.audience.as_str()]);
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    validation.validate_nbf = true;
    validation.leeway = 30;
    let claims = decode::<AccessClaims>(token, &key, &validation)
        .map_err(|_| AuthFailure::Unauthenticated)?
        .claims;
    if claims.token_type != "app" || claims.sub != config.owner_subject {
        return Err(AuthFailure::Forbidden);
    }
    Ok(())
}

fn required_env(name: &str) -> Result<String, AppError> {
    let value = env::var(name).map_err(|_| {
        AppError::Message(format!(
            "Set {name} in the private HTTP service configuration."
        ))
    })?;
    if value.trim().is_empty() || value.contains(['\n', '\r']) {
        return Err(AppError::Message(format!("{name} is empty or invalid.")));
    }
    Ok(value)
}

fn parse_https_origin(name: &str) -> Result<Url, AppError> {
    let value = required_env(name)?;
    let url = Url::parse(&value)
        .map_err(|_| AppError::Message(format!("{name} must be a valid HTTPS origin.")))?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || url.username() != ""
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(AppError::Message(format!(
            "{name} must be an HTTPS origin without a path, credentials, query, or fragment."
        )));
    }
    Ok(url)
}

fn parse_access_team_domain() -> Result<Url, AppError> {
    let url = parse_https_origin("MYGARMIN_ACCESS_TEAM_DOMAIN")?;
    let host = url.host_str().unwrap_or_default();
    if !host.ends_with(".cloudflareaccess.com") || url.port().is_some() {
        return Err(AppError::Message(
            "MYGARMIN_ACCESS_TEAM_DOMAIN must be the HTTPS Cloudflare Access team domain.".into(),
        ));
    }
    Ok(url)
}

#[cfg(unix)]
async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let Ok(mut terminate) = signal(SignalKind::terminate()) else {
        let _ = tokio::signal::ctrl_c().await;
        return;
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {},
        _ = terminate.recv() => {},
    }
}

#[cfg(not(unix))]
async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}

fn router(auth: AuthState, cancellation: CancellationToken) -> Router {
    let public_url = auth
        .config
        .public_url
        .as_str()
        .trim_end_matches('/')
        .to_owned();
    let metadata = ProtectedResourceMetadata {
        resource: public_url.clone(),
        authorization_servers: vec![public_url],
        bearer_methods_supported: vec!["header".into()],
    };
    let hosts = vec![
        auth.config
            .public_url
            .host_str()
            .unwrap_or_default()
            .to_owned(),
        "localhost".into(),
        "127.0.0.1".into(),
    ];
    let config = rmcp::transport::StreamableHttpServerConfig::default()
        .with_allowed_hosts(hosts)
        .enforce_origin_validation()
        .with_json_response(true)
        .with_max_request_body_bytes(MAX_MCP_BODY_BYTES)
        .with_cancellation_token(cancellation);
    let service: rmcp::transport::StreamableHttpService<
        MyGarmin,
        rmcp::transport::streamable_http_server::session::local::LocalSessionManager,
    > = rmcp::transport::StreamableHttpService::new(
        || Ok(MyGarmin::new()),
        Arc::new(
            rmcp::transport::streamable_http_server::session::local::LocalSessionManager::default(),
        ),
        config,
    );
    let protected = Router::new()
        .route_service("/mcp", service)
        .layer(middleware::from_fn_with_state(auth, require_owner));

    Router::new()
        .route("/healthz", get(|| async { StatusCode::NO_CONTENT }))
        .route("/readyz", get(ready))
        .route(
            "/.well-known/oauth-protected-resource",
            get(move || async move { Json(metadata.clone()) }),
        )
        .merge(protected)
        .layer(middleware::from_fn(no_store))
}

async fn no_store(request: axum::extract::Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

#[derive(Clone, Copy)]
enum AuthFailure {
    Unauthenticated,
    Forbidden,
    Unavailable,
}

async fn require_owner(
    State(auth): State<AuthState>,
    mut request: axum::extract::Request,
    next: Next,
) -> Response {
    match auth.verify_request(request.headers()).await {
        Ok(()) => {
            request.headers_mut().remove("cf-access-jwt-assertion");
            request.headers_mut().remove("authorization");
            next.run(request).await
        }
        Err(AuthFailure::Unauthenticated) => (
            StatusCode::UNAUTHORIZED,
            [(
                WWW_AUTHENTICATE,
                format!(
                    "Bearer resource_metadata=\"{}/.well-known/oauth-protected-resource\"",
                    auth.config.public_url.as_str().trim_end_matches('/')
                ),
            )],
            "authorization required",
        )
            .into_response(),
        Err(AuthFailure::Forbidden) => {
            (StatusCode::FORBIDDEN, "owner authorization required").into_response()
        }
        Err(AuthFailure::Unavailable) => (
            StatusCode::SERVICE_UNAVAILABLE,
            "authorization verification unavailable",
        )
            .into_response(),
    }
}

async fn ready() -> impl IntoResponse {
    let config = load_config();
    if config.is_err() || load_api_key().is_err() {
        return (StatusCode::SERVICE_UNAVAILABLE, "not ready");
    }
    if config.is_ok_and(|config| config.cache_enabled)
        && !matches!(
            tokio::task::spawn_blocking(crate::load_cache).await,
            Ok(Ok(_))
        )
    {
        return (StatusCode::SERVICE_UNAVAILABLE, "not ready");
    }
    (StatusCode::OK, "ready")
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    const TEST_JWKS: &str = r#"{"keys":[{"kty":"RSA","kid":"synthetic-kid","use":"sig","alg":"RS256","n":"m5WzqXklE5qzYO1WA2UAGHoEnlrDzz5gZjoWmQr9tE74r6DRvdAxg_HYCUGqOzw_ETVDwAsvWyeFFur99_6U3jbVQsxDK4HAqdvyX80kPeoHvm_V1DvayrummA8ThS0Yo9slMxkvYIILXy5PxkD-AGH1nhoZobLl1jZkAHIyWVONv61erMIO9YzQU7mso3tbu7aC7iRK3O9Wgb9Uh1Bc53v35G__HnKO0CGPzJtp4t7Npmz0xGf13PiqGRax338fRbtmBhQS0Sy6TWDQsxCFh6DidVCjKuhNXy0Z6sPxL2csvgnqb24jqqtcMoUM0pGZE9zktbHVioWjP2C3GtxUBw","e":"AQAB"}]}"#;
    const VALID_TOKEN: &str = "eyJhbGciOiJSUzI1NiIsImtpZCI6InN5bnRoZXRpYy1raWQiLCJ0eXAiOiJKV1QifQ.eyJpc3MiOiJodHRwczovL3RlYW0uY2xvdWRmbGFyZWFjY2Vzcy5jb20iLCJhdWQiOlsic3ludGhldGljLWF1ZGllbmNlIl0sInN1YiI6InN5bnRoZXRpYy1vd25lciIsInR5cGUiOiJhcHAiLCJuYmYiOjE2MDAwMDAwMDAsImV4cCI6NDEwMjQ0NDgwMH0.IFNSDC3rWz_j3664ORZ5Z3E4yQJRKn5ZgJampveFyfJ-XLrEdZc9pfxQhg5VfdDa762ZUGFgcpzFGlhn-YR3WFNiL23l6PIDHAmCJJ1xADZSt0vHytCVDgqEzVqh8teQC541CkUZmx1IBhYlUlO90FfWygCSCGKmT1k6jgaPI2Vx_Z7pBSOjgkT0qJpiPvx-jXFMRGiNxEvBmJl4e5-MUvblRM0wrmdQrXIoeCgmSkAXOYkya3uRsZ9xwaBGzqk3q31YsiEvxI58I_9XajTTRpTqjc2KH1BbUhHhw8tb6sRLOfUb5qzhbpPUdO_MtfEt8NsQgIZuNAyjRm1jcScOJw";
    const WRONG_OWNER_TOKEN: &str = "eyJhbGciOiJSUzI1NiIsImtpZCI6InN5bnRoZXRpYy1raWQiLCJ0eXAiOiJKV1QifQ.eyJpc3MiOiJodHRwczovL3RlYW0uY2xvdWRmbGFyZWFjY2Vzcy5jb20iLCJhdWQiOlsic3ludGhldGljLWF1ZGllbmNlIl0sInN1YiI6InN5bnRoZXRpYy1vdGhlciIsInR5cGUiOiJhcHAiLCJuYmYiOjE2MDAwMDAwMDAsImV4cCI6NDEwMjQ0NDgwMH0.UqIwG4CnW7HHSNQ_7nPRjeChcInNWtpeKXVi9PSRdxT9sdTes_2ETh5Y8i2ACobwL7KpUNTxJ_dDlcVA1uiCi3Wf1D-BYRCIccIiQ0ZbjDNFheDAZHvCU_mYQrubg6c3dyqndYoIUkfeoX9V2MesGlXNyt9eQEmpTOI3dW9ZkLmAy-VAuqueEl0mtg-kWVAcDZozoxa3eZXveGKl-BibP-gp2C0Z5ytmOPwV_-CX2L2eeaAcy69gefQWwB2eQMUa1tQ2S2JJbgmrisdHSSwvKDnuPAlyOrMI-n7yFAYqQzkqSPdQgHvxs2d5G64aR6ABB5780W3ys_h7lJ-NYWlTLw";
    const WRONG_AUDIENCE_TOKEN: &str = "eyJhbGciOiJSUzI1NiIsImtpZCI6InN5bnRoZXRpYy1raWQiLCJ0eXAiOiJKV1QifQ.eyJpc3MiOiJodHRwczovL3RlYW0uY2xvdWRmbGFyZWFjY2Vzcy5jb20iLCJhdWQiOlsib3RoZXItYXVkaWVuY2UiXSwic3ViIjoic3ludGhldGljLW93bmVyIiwidHlwZSI6ImFwcCIsIm5iZiI6MTYwMDAwMDAwMCwiZXhwIjo0MTAyNDQ0ODAwfQ.Nyjbl97E4IP-M-1ItFEVMA5SUD7_yYKkvkfnzInf66IGFxWFEqGWlTwKLXMZ6XHNL5tfewJCLT3T5yphU7qHZo1WVnZgnQRpaKGWjyMP24RJ4_NGfXMGNPQUimc5LXRYcIhosjmsJp3XveDAO1v6kmyQ_R7g6l5XHHNhOCzOEeeKpRZskwySV9qXiY0BplFYct2n_NuiY_faYgB7Ty6tJgHxJk_-sm-9gEFq0XGgkKDa_jVTAhyFaaz3Zxct3ti6xkjGmaggU14Ls6B0pE7DAiLn9UWBxkyXOVKfbAppGTX-zH63UYESYzsRCfEKEg6nnjjaZ6ZbVo9nYSRbP2-V8g";
    const EXPIRED_TOKEN: &str = "eyJhbGciOiJSUzI1NiIsImtpZCI6InN5bnRoZXRpYy1raWQiLCJ0eXAiOiJKV1QifQ.eyJpc3MiOiJodHRwczovL3RlYW0uY2xvdWRmbGFyZWFjY2Vzcy5jb20iLCJhdWQiOlsic3ludGhldGljLWF1ZGllbmNlIl0sInN1YiI6InN5bnRoZXRpYy1vd25lciIsInR5cGUiOiJhcHAiLCJuYmYiOjE2MDAwMDAwMDAsImV4cCI6MX0.i6IRMiTNOh8ZZFuR8ZMER0DBXyGuWFJspVUYxLD24dDYngvZZx1mSyCVPgi0CASnbydwyEFDXZt8fPtQHve2w7PwRX8C9pAIk-Rt53Qs6zqmkXfRmtPHGzczWbtcw0VBTV8QbMxIBtrel1-GBq6zYiUoIG7NQFOBt4dc8ZCIWAMng9hCf-Tmn0WPkTP8tCwxl4N0HN0eTRBfV_Kf5458c8S36ZCXa-MAu-i02dzJVM-nptEGKgECK7Qpz7n-T1qGD2T8b-czzpe1anmweMkxvYac-ukUFBuJfcUk0d28KI8I-MrxPJlEsK0Ijyta5PiXDzd0YmdW0MQ_ghf47A-Vcg";
    const UNKNOWN_KID_TOKEN: &str = "eyJhbGciOiJSUzI1NiIsImtpZCI6InVua25vd24ta2lkIiwidHlwIjoiSldUIn0.eyJzdWIiOiJzeW50aGV0aWMtb3duZXIifQ.invalid";

    fn test_access_config() -> AccessConfig {
        AccessConfig {
            public_url: Url::parse("https://mygarmin.example.com").unwrap(),
            team_domain: Url::parse("https://team.cloudflareaccess.com").unwrap(),
            audience: "synthetic-audience".into(),
            owner_subject: "synthetic-owner".into(),
        }
    }

    #[test]
    fn cloudflare_access_validation_checks_signature_audience_expiry_and_owner() {
        let keys: JwkSet = serde_json::from_str(TEST_JWKS).unwrap();
        let config = test_access_config();
        assert!(validate_access_token(VALID_TOKEN, &keys, &config).is_ok());
        assert!(matches!(
            validate_access_token(WRONG_OWNER_TOKEN, &keys, &config),
            Err(AuthFailure::Forbidden)
        ));
        assert!(matches!(
            validate_access_token(WRONG_AUDIENCE_TOKEN, &keys, &config),
            Err(AuthFailure::Unauthenticated)
        ));
        assert!(matches!(
            validate_access_token(EXPIRED_TOKEN, &keys, &config),
            Err(AuthFailure::Unauthenticated)
        ));
    }

    #[test]
    fn cloudflare_team_domain_must_be_https_and_exact_provider_domain() {
        for value in [
            "http://team.cloudflareaccess.com",
            "https://cloudflareaccess.com",
            "https://team.cloudflareaccess.com.evil.example",
            "https://team.cloudflareaccess.com:444",
        ] {
            let url = Url::parse(value).unwrap();
            let host = url.host_str().unwrap_or_default();
            assert!(
                !(url.scheme() == "https"
                    && host.ends_with(".cloudflareaccess.com")
                    && url.port().is_none())
            );
        }
        let valid = Url::parse("https://team.cloudflareaccess.com").unwrap();
        assert!(valid.host_str().unwrap().ends_with(".cloudflareaccess.com"));
        assert_eq!(valid.scheme(), "https");
    }

    #[tokio::test]
    async fn malformed_assertion_is_rejected_before_network_access() {
        let config = test_access_config();
        let auth = AuthState {
            config,
            http: reqwest::Client::new(),
            jwks: Arc::default(),
        };
        let mut headers = HeaderMap::new();
        headers.insert(
            "cf-access-jwt-assertion",
            HeaderValue::from_static("invalid"),
        );
        assert!(matches!(
            auth.verify_request(&headers).await,
            Err(AuthFailure::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn unknown_key_ids_do_not_trigger_repeated_network_fetches() {
        let keys: JwkSet = serde_json::from_str(TEST_JWKS).unwrap();
        let auth = AuthState {
            config: test_access_config(),
            http: reqwest::Client::new(),
            jwks: Arc::new(Mutex::new(Some(CachedJwks {
                keys,
                expires_at: Instant::now() + JWKS_TTL,
                refresh_after: Instant::now() + Duration::from_secs(60),
            }))),
        };
        let keys = auth.keys("unknown-kid").await.unwrap();
        assert!(keys.find("unknown-kid").is_none());
        assert!(matches!(
            validate_access_token(UNKNOWN_KID_TOKEN, &keys, &auth.config),
            Err(AuthFailure::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn owner_assertion_can_initialize_and_list_read_only_tools() {
        let keys: JwkSet = serde_json::from_str(TEST_JWKS).unwrap();
        let auth = AuthState {
            config: test_access_config(),
            http: reqwest::Client::new(),
            jwks: Arc::new(Mutex::new(Some(CachedJwks {
                keys,
                expires_at: Instant::now() + JWKS_TTL,
                refresh_after: Instant::now() + Duration::from_secs(60),
            }))),
        };
        let shutdown = CancellationToken::new();
        let app = router(auth, shutdown.child_token());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server_shutdown = shutdown.clone();
        let server = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async move { server_shutdown.cancelled().await })
                .await
        });
        let client = reqwest::Client::new();
        let url = format!("http://{address}/mcp");
        let initialize = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "synthetic-auth-test", "version": "0.1"}
            }
        });
        let initial = client
            .post(&url)
            .header("host", "mygarmin.example.com")
            .header("cf-access-jwt-assertion", VALID_TOKEN)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(serde_json::to_vec(&initialize).unwrap())
            .send()
            .await
            .unwrap();
        assert_eq!(initial.status(), StatusCode::OK);
        assert_eq!(initial.headers()["cache-control"], "no-store");
        let session = initial
            .headers()
            .get("mcp-session-id")
            .expect("successful initialize should create a session")
            .clone();
        let listed = client
            .post(&url)
            .header("host", "mygarmin.example.com")
            .header("cf-access-jwt-assertion", VALID_TOKEN)
            .header("mcp-session-id", session)
            .header("mcp-protocol-version", "2025-11-25")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(
                serde_json::to_vec(&serde_json::json!({
                    "jsonrpc":"2.0","id":2,"method":"tools/list","params":{}
                }))
                .unwrap(),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(listed.status(), StatusCode::OK);
        let body = listed.text().await.unwrap();
        let payload = body
            .lines()
            .find_map(|line| line.strip_prefix("data: ").filter(|data| !data.is_empty()))
            .unwrap_or(&body);
        let response: serde_json::Value = serde_json::from_str(payload).unwrap();
        let tools = response["result"]["tools"].as_array().unwrap();
        assert!(
            tools
                .iter()
                .any(|tool| tool["name"] == "get_health_metrics")
        );

        shutdown.cancel();
        server.await.unwrap().unwrap();
    }
}
