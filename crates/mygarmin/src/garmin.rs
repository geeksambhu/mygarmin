use crate::{AppError, current_date};
use chrono::NaiveDate;
use reqwest::{Client, StatusCode, header};
use secrecy::{ExposeSecret, SecretString};
use serde_json::Value;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const API: &str = "https://personal.connectapi.garmin.com";
const TOKEN_URL: &str = "https://personal.connectapi.garmin.com/personalapitoken-service/personal-api/personal-api-key/token";

struct AuthState {
    token: Option<SecretString>,
    expires_at: Option<Instant>,
}

pub(crate) struct Garmin {
    client: Client,
    key: SecretString,
    api_base: String,
    token_url: String,
    auth: Mutex<AuthState>,
}

impl std::fmt::Debug for Garmin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Garmin")
            .field("credentials", &"[REDACTED]")
            .finish_non_exhaustive()
    }
}

impl Garmin {
    pub(crate) fn new(key: SecretString) -> Result<Self, AppError> {
        Self::with_urls(key, API.to_owned(), TOKEN_URL.to_owned())
    }

    fn with_urls(key: SecretString, api_base: String, token_url: String) -> Result<Self, AppError> {
        let client = Client::builder()
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("mygarmin/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            client,
            key,
            api_base,
            token_url,
            auth: Mutex::new(AuthState {
                token: None,
                expires_at: None,
            }),
        })
    }

    async fn token(&self) -> Result<SecretString, AppError> {
        let mut auth = self.auth.lock().await;
        if let (Some(token), Some(expires)) = (&auth.token, auth.expires_at)
            && Instant::now() < expires
        {
            return Ok(token.clone());
        }
        let response = self
            .client
            .post(&self.token_url)
            .header(
                header::AUTHORIZATION,
                format!("ApiKey {}", self.key.expose_secret()),
            )
            .send()
            .await?;
        if !response.status().is_success() {
            let status = response.status();
            return Err(AppError::Message(auth_message(status)));
        }
        let body: Value = serde_json::from_slice(&read_bounded(response, 64 * 1024).await?)?;
        let token = body.get("access_token").and_then(Value::as_str)
            .ok_or_else(|| AppError::Message("Garmin token response did not contain an access token. Check Garmin's current API response format.".into()))?.to_owned();
        let token = SecretString::from(token);
        auth.token = Some(token.clone());
        let expires_in = body
            .get("expires_in")
            .and_then(Value::as_u64)
            .unwrap_or(23 * 60 * 60);
        // Garmin access tokens are documented as short-lived. Bound an unexpected
        // server value so malformed responses cannot produce an overflowing
        // `Instant` or keep a token cached indefinitely.
        let refresh_after = expires_in.clamp(300, 24 * 60 * 60).saturating_sub(300);
        auth.expires_at = Some(Instant::now() + Duration::from_secs(refresh_after));
        Ok(token)
    }

    pub(crate) async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, AppError> {
        let token = self.token().await?;
        let response = self
            .client
            .get(format!("{}{path}", self.api_base))
            .bearer_auth(token.expose_secret())
            .query(query)
            .send()
            .await?;
        let status = response.status();
        if status == StatusCode::UNAUTHORIZED {
            let mut auth = self.auth.lock().await;
            if auth
                .token
                .as_ref()
                .is_some_and(|cached| cached.expose_secret() == token.expose_secret())
            {
                auth.token = None;
                auth.expires_at = None;
            }
            drop(auth);
            let token = self.token().await?;
            let retry = self
                .client
                .get(format!("{}{path}", self.api_base))
                .bearer_auth(token.expose_secret())
                .query(query)
                .send()
                .await?;
            if !retry.status().is_success() {
                return Err(AppError::Message(api_message(retry.status())));
            }
            if retry.status() == StatusCode::NO_CONTENT {
                return Ok(Value::Null);
            }
            let bytes = read_bounded(retry, 2 * 1024 * 1024).await?;
            return Ok(serde_json::from_slice(&bytes)?);
        }
        if !status.is_success() {
            return Err(AppError::Message(api_message(status)));
        }
        if status == StatusCode::NO_CONTENT {
            return Ok(Value::Null);
        }
        let bytes = read_bounded(response, 2 * 1024 * 1024).await?;
        Ok(serde_json::from_slice(&bytes)?)
    }
}

async fn read_bounded(response: reqwest::Response, limit: usize) -> Result<Vec<u8>, AppError> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(AppError::Message(
            "Garmin response exceeded the configured size limit.".into(),
        ));
    }
    let mut response = response;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len().saturating_add(chunk.len()) > limit {
            return Err(AppError::Message(
                "Garmin response exceeded the configured size limit.".into(),
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn auth_message(status: StatusCode) -> String {
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => "Garmin rejected the API key. Check its status in Garmin Connect, or rotate it with `mygarmin auth rotate`.".into(),
        StatusCode::TOO_MANY_REQUESTS => "Garmin rate limited authentication. Wait before trying again.".into(),
        _ => format!("Garmin token exchange failed ({status}). Check your network and API key status."),
    }
}

fn api_message(status: StatusCode) -> String {
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => "Garmin denied this request after one token renewal. Check API key status and supported endpoint access.".into(),
        StatusCode::TOO_MANY_REQUESTS => "Garmin rate limited this request. Retry later; Garmin does not publish a Personal API rate limit.".into(),
        StatusCode::NOT_FOUND | StatusCode::NO_CONTENT => "Garmin returned no data for this request. The date, activity, device, or account may have no matching record.".into(),
        _ => format!("Garmin API returned {status}. Try again later or run `mygarmin doctor`."),
    }
}

pub(crate) fn parse_date(value: Option<String>) -> Result<String, AppError> {
    let date = value.unwrap_or_else(current_date);
    NaiveDate::parse_from_str(&date, "%Y-%m-%d")
        .map_err(|_| AppError::Message("Date must use YYYY-MM-DD.".into()))?;
    Ok(date)
}

pub(crate) async fn endpoint(
    client: &Garmin,
    name: &str,
    date: Option<&str>,
    activity_id: Option<&str>,
    days: u16,
) -> Result<Value, AppError> {
    let today = date.map(str::to_owned).unwrap_or_else(current_date);
    match name {
        "daily_summary" => {
            client
                .get(
                    "/usersummary-service/v2/dailysummaries",
                    &[("startDate", &today), ("endDate", &today)],
                )
                .await
        }
        "sleep" => {
            client
                .get("/sleep-service/sleep/dailySleep", &[("date", &today)])
                .await
        }
        "activities" => {
            let since = NaiveDate::parse_from_str(&today, "%Y-%m-%d")
                .map_err(|_| AppError::Message("Date must use YYYY-MM-DD.".into()))?
                .checked_sub_signed(chrono::Duration::days(days.saturating_sub(1) as i64))
                .ok_or_else(|| {
                    AppError::Message("Date range is outside supported calendar range.".into())
                })?
                .to_string();
            let start = since.as_str();
            client
                .get(
                    "/activitylist-service/activities/search/activities",
                    &[
                        ("start", "0"),
                        ("limit", "20"),
                        ("startDate", start),
                        ("endDate", &today),
                    ],
                )
                .await
        }
        "activity" => {
            let id =
                activity_id.ok_or_else(|| AppError::Message("activity_id is required.".into()))?;
            if !id.bytes().all(|b| b.is_ascii_digit()) {
                return Err(AppError::Message(
                    "activity_id must contain digits only.".into(),
                ));
            }
            client
                .get(&format!("/activity-service/activity/{id}"), &[])
                .await
        }
        _ => Err(AppError::Message("Unknown Garmin tool.".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use secrecy::SecretString;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn exchanges_api_key_then_uses_bearer_token() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            for request_number in 0..2 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut buffer = [0; 1024];
                loop {
                    let count = stream.read(&mut buffer).await.unwrap();
                    if count == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..count]);
                    if request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                let request = String::from_utf8(request).unwrap();
                let (status, body) = if request_number == 0 {
                    assert!(request.starts_with("POST /token "));
                    assert!(
                        request.contains("authorization: ApiKey synthetic-test-key")
                            || request.contains("Authorization: ApiKey synthetic-test-key")
                    );
                    (
                        "200 OK",
                        r#"{"access_token":"synthetic-access-token","expires_in":86400}"#,
                    )
                } else {
                    assert!(request.starts_with("GET /daily "));
                    assert!(
                        request.contains("authorization: Bearer synthetic-access-token")
                            || request.contains("Authorization: Bearer synthetic-access-token")
                    );
                    ("200 OK", r#"{"steps":42}"#)
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).await.unwrap();
            }
        });

        let base = format!("http://{address}");
        let client = Garmin::with_urls(
            SecretString::from("synthetic-test-key"),
            base.clone(),
            format!("{base}/token"),
        )
        .unwrap();
        let response = client.get("/daily", &[]).await.unwrap();
        assert_eq!(response, serde_json::json!({"steps": 42}));
        server.await.unwrap();
    }
}
