use crate::{AppError, load_api_key, load_config, mcp::MyGarmin, read_protected_secret_file};
use axum::{
    Router,
    extract::State,
    http::{StatusCode, header::AUTHORIZATION},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use rmcp::transport::{
    StreamableHttpServerConfig, StreamableHttpService,
    streamable_http_server::session::local::LocalSessionManager,
};
use secrecy::{ExposeSecret, SecretString};
use std::{env, net::SocketAddr, path::PathBuf, sync::Arc};
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

const MAX_MCP_BODY_BYTES: usize = 256 * 1024;

pub(crate) async fn serve(bind: SocketAddr) -> Result<(), AppError> {
    let allow_non_loopback = env::var("MYGARMIN_ALLOW_NON_LOOPBACK_BIND").as_deref() == Ok("1");
    let configured_hosts = comma_separated_env("MYGARMIN_ALLOWED_HOSTS")?;
    validate_bind(bind, allow_non_loopback, configured_hosts.is_some())?;

    let token_path = env::var_os("MYGARMIN_HTTP_BEARER_TOKEN_FILE").map(PathBuf::from).ok_or_else(|| {
        AppError::Message("Set MYGARMIN_HTTP_BEARER_TOKEN_FILE to a mode-0600 origin credential file before using HTTP.".into())
    })?;
    let token = read_protected_secret_file(&token_path, "HTTP origin bearer")?;
    let hosts = configured_hosts
        .unwrap_or_else(|| vec!["localhost".into(), "127.0.0.1".into(), "::1".into()]);
    let origins = comma_separated_env("MYGARMIN_ALLOWED_ORIGINS")?.unwrap_or_default();

    let shutdown = CancellationToken::new();
    let app = router(token, hosts, origins, shutdown.child_token());
    let listener = TcpListener::bind(bind).await?;
    println!(
        "MyGarmin Streamable HTTP listening on {} (loopback only)",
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

fn validate_bind(
    bind: SocketAddr,
    allow_non_loopback: bool,
    explicit_host_allowlist: bool,
) -> Result<(), AppError> {
    if bind.ip().is_loopback() || (allow_non_loopback && explicit_host_allowlist) {
        return Ok(());
    }
    Err(AppError::Message(
        "HTTP non-loopback binds require MYGARMIN_ALLOW_NON_LOOPBACK_BIND=1 and an exact MYGARMIN_ALLOWED_HOSTS list. Keep the origin behind a bearer-authenticated gateway.".into(),
    ))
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

fn comma_separated_env(name: &str) -> Result<Option<Vec<String>>, AppError> {
    let Some(value) = env::var_os(name) else {
        return Ok(None);
    };
    let entries = value
        .to_string_lossy()
        .split(',')
        .map(str::trim)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if entries.is_empty()
        || entries
            .iter()
            .any(|entry| entry.is_empty() || entry.contains('*'))
    {
        return Err(AppError::Message(format!(
            "{name} must contain exact comma-separated hosts or origins without wildcards."
        )));
    }
    Ok(Some(entries))
}

fn router(
    token: SecretString,
    hosts: Vec<String>,
    origins: Vec<String>,
    cancellation: CancellationToken,
) -> Router {
    let config = StreamableHttpServerConfig::default()
        .with_allowed_hosts(hosts)
        .with_allowed_origins(origins)
        .enforce_origin_validation()
        .with_json_response(true)
        .with_max_request_body_bytes(MAX_MCP_BODY_BYTES)
        .with_cancellation_token(cancellation);
    let service: StreamableHttpService<MyGarmin, LocalSessionManager> = StreamableHttpService::new(
        || Ok(MyGarmin::new()),
        Arc::new(LocalSessionManager::default()),
        config,
    );
    let mcp_router =
        Router::new()
            .route_service("/mcp", service)
            .layer(middleware::from_fn_with_state(
                Arc::new(token),
                require_origin_bearer,
            ));

    Router::new()
        .route("/healthz", get(|| async { StatusCode::NO_CONTENT }))
        .route("/readyz", get(ready))
        .merge(mcp_router)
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

async fn require_origin_bearer(
    State(expected): State<Arc<SecretString>>,
    mut request: axum::extract::Request,
    next: Next,
) -> Response {
    if !bearer_is_authorized(request.headers(), expected.expose_secret()) {
        return (
            StatusCode::UNAUTHORIZED,
            [(axum::http::header::WWW_AUTHENTICATE, "Bearer")],
            "authorization required",
        )
            .into_response();
    }

    request.headers_mut().remove(AUTHORIZATION);
    next.run(request).await
}

fn bearer_is_authorized(headers: &axum::http::HeaderMap, expected: &str) -> bool {
    let credentials = headers.get_all(AUTHORIZATION);
    let mut values = credentials.iter();
    let Some(value) = values.next() else {
        return false;
    };
    if values.next().is_some() {
        return false;
    }
    let provided = value.to_str().ok().and_then(|value| {
        let (scheme, credential) = value.split_once(' ')?;
        (scheme.eq_ignore_ascii_case("Bearer") && !credential.is_empty())
            .then_some(credential.as_bytes())
    });
    provided
        .map(|provided| bool::from(expected.as_bytes().ct_eq(provided)))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_loopback_bind_requires_explicit_host_allowlist_and_opt_in() {
        let public = "0.0.0.0:18787".parse().unwrap();
        let loopback = "127.0.0.1:18787".parse().unwrap();
        assert!(validate_bind(loopback, false, false).is_ok());
        assert!(validate_bind(public, false, false).is_err());
        assert!(validate_bind(public, true, false).is_err());
        assert!(validate_bind(public, true, true).is_ok());
    }
    use axum::http::{HeaderMap, HeaderValue, header::AUTHORIZATION};

    #[test]
    fn bearer_auth_requires_an_exact_bearer_credential() {
        let mut headers = HeaderMap::new();
        assert!(!bearer_is_authorized(&headers, "synthetic-secret"));

        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_static("Basic synthetic-secret"),
        );
        assert!(!bearer_is_authorized(&headers, "synthetic-secret"));

        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_static("Bearer synthetic-secret-extra"),
        );
        assert!(!bearer_is_authorized(&headers, "synthetic-secret"));

        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_static("bearer synthetic-secret"),
        );
        assert!(bearer_is_authorized(&headers, "synthetic-secret"));
        headers.append(
            AUTHORIZATION,
            HeaderValue::from_static("Bearer synthetic-secret"),
        );
        assert!(!bearer_is_authorized(&headers, "synthetic-secret"));
    }

    #[tokio::test]
    async fn streamable_http_rejects_missing_auth_and_accepts_origin_bearer() {
        use serde_json::json;

        let shutdown = CancellationToken::new();
        let app = router(
            SecretString::from("synthetic-origin-secret"),
            vec!["127.0.0.1".into()],
            Vec::new(),
            shutdown.child_token(),
        );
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
        let body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": {"name": "synthetic-test", "version": "0.0.1"}
            }
        });

        let denied = client
            .post(&url)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(serde_json::to_vec(&body).unwrap())
            .send()
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(denied.headers()["www-authenticate"], "Bearer");
        let denied_body = denied.text().await.unwrap();
        assert!(!denied_body.contains("synthetic-origin-secret"));

        let allowed = client
            .post(&url)
            .bearer_auth("synthetic-origin-secret")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(serde_json::to_vec(&body).unwrap())
            .send()
            .await
            .unwrap();
        assert_eq!(allowed.status(), StatusCode::OK);
        let session_id = allowed
            .headers()
            .get("mcp-session-id")
            .expect("successful initialize should create an MCP session")
            .clone();
        let listed = client
            .post(&url)
            .bearer_auth("synthetic-origin-secret")
            .header("mcp-session-id", session_id)
            .header("mcp-protocol-version", "2025-03-26")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(
                serde_json::to_vec(&json!({
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "tools/list",
                    "params": {}
                }))
                .unwrap(),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(listed.status(), StatusCode::OK);
        let listed_body = listed.text().await.unwrap();
        assert!(!listed_body.trim().is_empty(), "empty tools/list response");
        let json = listed_body
            .lines()
            .find_map(|line| {
                line.strip_prefix("data: ")
                    .filter(|data| !data.trim().is_empty())
            })
            .unwrap_or(&listed_body);
        let list: serde_json::Value = serde_json::from_str(json).unwrap();
        let tools = list["result"]["tools"]
            .as_array()
            .expect("tools/list should return a tool array");
        for expected in [
            "get_health_metrics",
            "get_activity_types",
            "get_menstrual_health",
            "get_capabilities",
            "get_daily_summaries",
            "get_weekly_report",
            "get_trends",
            "compare_periods",
            "get_athlete_profile",
        ] {
            assert!(
                tools.iter().any(|tool| tool["name"] == expected),
                "tools/list did not advertise {expected}"
            );
        }

        let bad_origin = client
            .post(&url)
            .bearer_auth("synthetic-origin-secret")
            .header("origin", "https://untrusted.example")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(serde_json::to_vec(&body).unwrap())
            .send()
            .await
            .unwrap();
        assert_eq!(bad_origin.status(), StatusCode::FORBIDDEN);

        let bad_host = client
            .post(&url)
            .bearer_auth("synthetic-origin-secret")
            .header("host", "untrusted.example")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(serde_json::to_vec(&body).unwrap())
            .send()
            .await
            .unwrap();
        assert_eq!(bad_host.status(), StatusCode::FORBIDDEN);

        shutdown.cancel();
        server.await.unwrap().unwrap();
    }
}
