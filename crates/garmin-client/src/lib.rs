use jiff::{Timestamp, ToSpan, civil::Date, fmt::rfc2822};
use reqwest::{Client, StatusCode, header};
use secrecy::{ExposeSecret, SecretString};
use serde_json::Value;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Semaphore};

#[derive(Debug, thiserror::Error)]
pub enum GarminError {
    #[error("{0}")]
    Message(String),
    #[error("Garmin request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("invalid JSON response from Garmin")]
    Json(#[from] serde_json::Error),
}

type AppError = GarminError;

const API: &str = "https://personal.connectapi.garmin.com";
const TOKEN_URL: &str = "https://personal.connectapi.garmin.com/personalapitoken-service/personal-api/personal-api-key/token";
const MAX_CONCURRENT_REQUESTS: usize = 4;
const MAX_ACTIVITY_FILE_BYTES: usize = 64 * 1024 * 1024;

struct AuthState {
    token: Option<SecretString>,
    expires_at: Option<Instant>,
}

pub struct Garmin {
    client: Client,
    key: SecretString,
    api_base: String,
    token_url: String,
    auth: Mutex<AuthState>,
    request_permits: Semaphore,
}

#[derive(Debug, Clone)]
pub struct ActivitySearch {
    offset: u16,
    limit: u8,
    activity_type: Option<String>,
    activity_sub_type: Option<String>,
}

impl ActivitySearch {
    pub fn new(
        offset: u16,
        limit: u8,
        activity_type: Option<String>,
        activity_sub_type: Option<String>,
    ) -> Result<Self, GarminError> {
        if limit == 0 || limit > 100 {
            return Err(GarminError::Message(
                "Activity page size must be between 1 and 100.".into(),
            ));
        }
        if offset > 10_000 {
            return Err(GarminError::Message(
                "Activity offset must not exceed 10000.".into(),
            ));
        }
        for filter in [&activity_type, &activity_sub_type].into_iter().flatten() {
            if filter.is_empty()
                || filter.len() > 64
                || !filter
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            {
                return Err(GarminError::Message(
                    "Activity type filters must contain only letters, numbers, hyphens, or underscores (1–64 characters).".into(),
                ));
            }
        }
        Ok(Self {
            offset,
            limit,
            activity_type,
            activity_sub_type,
        })
    }

    pub fn pagination(&self, data: &Value) -> Value {
        let returned_count = data
            .as_array()
            .or_else(|| data.get("activities").and_then(Value::as_array))
            .map(|records| records.len());
        let next_offset = returned_count
            .filter(|count| *count == usize::from(self.limit))
            .map(|count| u32::from(self.offset) + count as u32)
            .filter(|offset| *offset <= 10_000);
        serde_json::json!({
            "offset": self.offset,
            "page_size": self.limit,
            "returned_count": returned_count,
            "next_offset_if_page_full": next_offset
        })
    }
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
    pub fn new(key: SecretString) -> Result<Self, GarminError> {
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
            request_permits: Semaphore::new(MAX_CONCURRENT_REQUESTS),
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

    pub async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, GarminError> {
        match self.request_bytes(path, query, 2 * 1024 * 1024).await? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(Value::Null),
        }
    }

    pub async fn download_activity_file(&self, activity_id: &str) -> Result<Vec<u8>, GarminError> {
        validate_activity_id(activity_id)?;
        let path = format!("/download-service/files/activity/{activity_id}");
        let bytes = self
            .request_bytes(&path, &[], MAX_ACTIVITY_FILE_BYTES)
            .await?
            .ok_or_else(|| {
                GarminError::Message("Garmin returned an empty activity file.".into())
            })?;
        if !is_zip_archive(&bytes) {
            return Err(GarminError::Message(
                "Garmin activity download was not a valid ZIP archive.".into(),
            ));
        }
        Ok(bytes)
    }

    async fn request_bytes(
        &self,
        path: &str,
        query: &[(&str, &str)],
        response_limit: usize,
    ) -> Result<Option<Vec<u8>>, GarminError> {
        let _permit = self
            .request_permits
            .acquire()
            .await
            .map_err(|_| AppError::Message("Garmin request limiter is unavailable.".into()))?;
        let mut token = self.token().await?;
        let mut auth_retried = false;
        let mut transient_retries = 0;
        loop {
            let response = self
                .client
                .get(format!("{}{path}", self.api_base))
                .bearer_auth(token.expose_secret())
                .query(query)
                .send()
                .await?;
            let status = response.status();
            if status == StatusCode::UNAUTHORIZED && !auth_retried {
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
                token = self.token().await?;
                auth_retried = true;
                continue;
            }
            if (status == StatusCode::TOO_MANY_REQUESTS
                || matches!(
                    status,
                    StatusCode::BAD_GATEWAY
                        | StatusCode::SERVICE_UNAVAILABLE
                        | StatusCode::GATEWAY_TIMEOUT
                ))
                && transient_retries < 2
                && let Some(delay) = retry_delay(&response, transient_retries)
            {
                transient_retries += 1;
                tokio::time::sleep(delay).await;
                continue;
            }
            if !status.is_success() {
                return Err(AppError::Message(api_message(status)));
            }
            if status == StatusCode::NO_CONTENT {
                return Ok(None);
            }
            return read_bounded(response, response_limit).await.map(Some);
        }
    }
}

fn is_zip_archive(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
        || bytes.starts_with(b"PK\x05\x06")
        || bytes.starts_with(b"PK\x07\x08")
}

fn retry_delay(response: &reqwest::Response, attempt: u8) -> Option<Duration> {
    if let Some(header) = response.headers().get(header::RETRY_AFTER)
        && let Ok(value) = header.to_str()
    {
        let seconds = retry_after_seconds(value);
        if let Some(seconds) = seconds {
            return (seconds <= 60).then(|| Duration::from_secs(seconds));
        }
    }
    let base_ms = 250_u64.saturating_mul(1 << attempt.min(3));
    let jitter_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_millis() as u64
        % 251;
    Some(Duration::from_millis(base_ms + jitter_ms))
}

fn retry_after_seconds(value: &str) -> Option<u64> {
    value.parse::<u64>().ok().or_else(|| {
        rfc2822::parse(value)
            .ok()
            .map(|at| (at.timestamp().as_second() - Timestamp::now().as_second()).max(0) as u64)
    })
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

pub async fn endpoint(
    client: &Garmin,
    name: &str,
    date: &str,
    activity_id: Option<&str>,
    days: u16,
    activity_search: Option<&ActivitySearch>,
) -> Result<Value, GarminError> {
    endpoint_with_vo2_sports(client, name, date, activity_id, days, activity_search, &[]).await
}

/// Query a documented Garmin endpoint, optionally filtering VO₂ max by sport.
/// Garmin's Swagger describes `sport` as an array but does not publish a
/// closed enum, so accept a small set of conservative uppercase identifiers.
pub async fn endpoint_with_vo2_sports(
    client: &Garmin,
    name: &str,
    date: &str,
    activity_id: Option<&str>,
    days: u16,
    activity_search: Option<&ActivitySearch>,
    sports: &[String],
) -> Result<Value, GarminError> {
    let sports = validate_vo2_sports(name, sports)?;
    let today = date.to_owned();
    match name {
        "daily_summary" => {
            client
                .get(
                    "/usersummary-service/v2/dailysummaries",
                    &[("startDate", &today), ("endDate", &today)],
                )
                .await
        }
        "user_summary" => {
            client
                .get(
                    "/usersummary-service/usersummary/daily",
                    &[("calendarDate", &today)],
                )
                .await
        }
        "daily_summaries" => {
            if days == 0 || days > 90 {
                return Err(AppError::Message(
                    "Daily summary range must be between 1 and 90 days.".into(),
                ));
            }
            let end = Date::strptime("%Y-%m-%d", &today)
                .map_err(|_| AppError::Message("Date must use YYYY-MM-DD.".into()))?;
            let start = end.checked_sub(i64::from(days - 1).days()).map_err(|_| {
                AppError::Message("Date range is outside supported calendar range.".into())
            })?;
            let (start, end) = (start.to_string(), end.to_string());
            client
                .get(
                    "/usersummary-service/v2/dailysummaries",
                    &[("startDate", &start), ("endDate", &end)],
                )
                .await
        }
        "sleep" => {
            client
                .get("/sleep-service/sleep/dailySleep", &[("date", &today)])
                .await
        }
        "steps"
        | "stress"
        | "hydration"
        | "hrv"
        | "body_battery"
        | "weight"
        | "weight_entries"
        | "vo2_max"
        | "sleep_summaries"
        | "wellness_activity_summaries"
        | "effective_weight_goals" => {
            let maximum = match name {
                "steps" | "stress" => 28,
                "hydration" | "body_battery" => 31,
                _ => 90,
            };
            if days == 0 || days > maximum {
                return Err(AppError::Message(format!(
                    "The {name} range must be between 1 and {maximum} days."
                )));
            }
            let end = Date::strptime("%Y-%m-%d", &today)
                .map_err(|_| AppError::Message("Date must use YYYY-MM-DD.".into()))?;
            let start = end
                .checked_sub(i64::from(days.saturating_sub(1)).days())
                .map_err(|_| {
                    AppError::Message("Date range is outside supported calendar range.".into())
                })?;
            let (start, end) = (start.to_string(), end.to_string());
            match name {
                "steps" => {
                    client
                        .get(
                            &format!("/usersummary-service/stats/steps/daily/{start}/{end}"),
                            &[],
                        )
                        .await
                }
                "stress" => {
                    client
                        .get(
                            &format!("/usersummary-service/stats/stress/daily/{start}/{end}"),
                            &[],
                        )
                        .await
                }
                "hydration" => {
                    client
                        .get(
                            &format!("/usersummary-service/stats/hydration/daily/{start}/{end}"),
                            &[],
                        )
                        .await
                }
                "hrv" => {
                    if days == 1 {
                        client.get(&format!("/hrv-service/hrv/{end}"), &[]).await
                    } else {
                        client
                            .get(&format!("/hrv-service/hrv/daily/{start}/{end}"), &[])
                            .await
                    }
                }
                "body_battery" => {
                    client
                        .get(
                            "/wellness-service/wellness/bodyBattery/reports/daily",
                            &[("startDate", &start), ("endDate", &end)],
                        )
                        .await
                }
                "weight" => {
                    client
                        .get(
                            &format!("/weight-service/weight/range/{start}/{end}"),
                            &[("includeAll", "true")],
                        )
                        .await
                }
                "weight_entries" => {
                    client
                        .get(&format!("/weight-service/weight/all/{start}/{end}"), &[])
                        .await
                }
                "vo2_max" => {
                    let mut query = Vec::with_capacity(sports.len());
                    for sport in &sports {
                        query.push(("sport", sport.as_str()));
                    }
                    client
                        .get(
                            &format!("/metrics-service/metrics/maxmet/daily/{start}/{end}"),
                            &query,
                        )
                        .await
                }
                "sleep_summaries" => {
                    client
                        .get(
                            "/sleep-service/sleep/dailySleepSummariesByDate",
                            &[("startDate", &start), ("endDate", &end)],
                        )
                        .await
                }
                "wellness_activity_summaries" => {
                    client
                        .get(
                            &format!(
                                "/wellnessactivity-service/activity/summary/range/{start}/{end}"
                            ),
                            &[],
                        )
                        .await
                }
                "effective_weight_goals" => {
                    client
                        .get(
                            &format!("/goal-service/goal/user/effective/weightgoal/{start}/{end}"),
                            &[],
                        )
                        .await
                }
                _ => unreachable!("metric name was matched above"),
            }
        }
        "spo2" => {
            client
                .get(
                    &format!("/wellness-service/wellness/daily/spo2acclimation/{today}"),
                    &[],
                )
                .await
        }
        "food_logs" => {
            client
                .get(&format!("/nutrition-service/food/logs/{today}"), &[])
                .await
        }
        "activity_types" => {
            client
                .get("/activity-service/activity/activityTypes/simple", &[])
                .await
        }
        "heart_rate" => {
            client
                .get(
                    "/wellness-service/wellness/dailyHeartRate",
                    &[("date", &today)],
                )
                .await
        }
        "heart_rate_zones" => {
            client
                .get(
                    "/biometric-service/heartRateZones/v2",
                    &[("generateDefaults", "false")],
                )
                .await
        }
        "fitness_age" => {
            client
                .get(
                    &format!("/fitnessage-service/fitnessage/v2/{today}"),
                    &[("fullHistoryScan", "false")],
                )
                .await
        }
        "activity_workouts" => {
            let id =
                activity_id.ok_or_else(|| AppError::Message("activity_id is required.".into()))?;
            validate_activity_id(id)?;
            client
                .get(&format!("/activity-service/activity/{id}/workouts"), &[])
                .await
        }
        "activities" => {
            let since = Date::strptime("%Y-%m-%d", &today)
                .map_err(|_| AppError::Message("Date must use YYYY-MM-DD.".into()))?
                .checked_sub(i64::from(days.saturating_sub(1)).days())
                .map_err(|_| {
                    AppError::Message("Date range is outside supported calendar range.".into())
                })?
                .to_string();
            let start = since.as_str();
            let default_search = ActivitySearch {
                offset: 0,
                limit: 20,
                activity_type: None,
                activity_sub_type: None,
            };
            let search = activity_search.unwrap_or(&default_search);
            let offset = search.offset.to_string();
            let limit = search.limit.to_string();
            let mut query = vec![
                ("start", offset.as_str()),
                ("limit", limit.as_str()),
                ("startDate", start),
                ("endDate", &today),
            ];
            if let Some(activity_type) = &search.activity_type {
                query.push(("activityType", activity_type));
            }
            if let Some(activity_sub_type) = &search.activity_sub_type {
                query.push(("activitySubType", activity_sub_type));
            }
            client
                .get("/activitylist-service/activities/search/activities", &query)
                .await
        }
        "activity" => {
            let id =
                activity_id.ok_or_else(|| AppError::Message("activity_id is required.".into()))?;
            validate_activity_id(id)?;
            client
                .get(&format!("/activity-service/activity/{id}"), &[])
                .await
        }
        _ => Err(AppError::Message("Unknown Garmin tool.".into())),
    }
}

fn validate_vo2_sports(name: &str, sports: &[String]) -> Result<Vec<String>, GarminError> {
    if sports.is_empty() {
        return Ok(Vec::new());
    }
    if name != "vo2_max" {
        return Err(AppError::Message(
            "Sport filters are only supported for the VO₂ max metric.".into(),
        ));
    }
    if sports.len() > 8 {
        return Err(AppError::Message(
            "At most eight VO₂ max sport filters may be provided.".into(),
        ));
    }
    let mut validated = Vec::with_capacity(sports.len());
    for sport in sports {
        let normalized = sport.trim().to_ascii_uppercase();
        if normalized.is_empty()
            || normalized.len() > 32
            || !normalized
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
        {
            return Err(AppError::Message(
                "VO₂ max sport filters must be 1–32 letters, digits, or underscores.".into(),
            ));
        }
        if validated.contains(&normalized) {
            return Err(AppError::Message(
                "VO₂ max sport filters must be unique.".into(),
            ));
        }
        validated.push(normalized);
    }
    Ok(validated)
}

pub async fn menstrual_endpoint(
    client: &Garmin,
    view: &str,
    calendar_date: &str,
    today_date: Option<&str>,
) -> Result<Value, GarminError> {
    Date::strptime("%Y-%m-%d", calendar_date)
        .map_err(|_| AppError::Message("Date must use YYYY-MM-DD.".into()))?;
    match view {
        "summary" => {
            client
                .get(
                    &format!("/periodichealth-service/menstrualcycle/summary/{calendar_date}"),
                    &[],
                )
                .await
        }
        "day_view" => {
            let today = today_date.unwrap_or(calendar_date);
            Date::strptime("%Y-%m-%d", today)
                .map_err(|_| AppError::Message("today_date must use YYYY-MM-DD.".into()))?;
            client
                .get(
                    &format!("/periodichealth-service/menstrualcycle/dayview/{calendar_date}"),
                    &[("todayDate", today)],
                )
                .await
        }
        _ => Err(AppError::Message(
            "Menstrual view must be `summary` or `day_view`.".into(),
        )),
    }
}

fn validate_activity_id(id: &str) -> Result<(), AppError> {
    let valid = id.len() <= 19
        && id.bytes().all(|byte| byte.is_ascii_digit())
        && id.parse::<i64>().is_ok_and(|value| value > 0);
    if !valid {
        return Err(AppError::Message(
            "activity_id must be a positive Garmin 64-bit numeric identifier.".into(),
        ));
    }
    Ok(())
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

    #[tokio::test]
    async fn retries_rate_limited_get_using_retry_after() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            for request_number in 0..3 {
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
                let (status, headers, body) = match request_number {
                    0 => (
                        "200 OK",
                        "Content-Type: application/json\r\n",
                        r#"{"access_token":"synthetic-access-token","expires_in":86400}"#,
                    ),
                    1 => {
                        assert!(request.starts_with("GET /daily "));
                        ("429 Too Many Requests", "Retry-After: 0\r\n", "")
                    }
                    _ => {
                        assert!(request.starts_with("GET /daily "));
                        (
                            "200 OK",
                            "Content-Type: application/json\r\n",
                            r#"{"steps":21}"#,
                        )
                    }
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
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
        assert_eq!(
            client.get("/daily", &[]).await.unwrap(),
            serde_json::json!({"steps": 21})
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn limits_in_flight_garmin_requests() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let base = format!("http://{address}");
        let client = std::sync::Arc::new(
            Garmin::with_urls(
                SecretString::from("synthetic-test-key"),
                base.clone(),
                format!("{base}/token"),
            )
            .unwrap(),
        );
        let all_permits = client
            .request_permits
            .acquire_many(MAX_CONCURRENT_REQUESTS as u32)
            .await
            .unwrap();
        let request_client = std::sync::Arc::clone(&client);
        let request = tokio::spawn(async move { request_client.get("/daily", &[]).await });
        tokio::task::yield_now().await;
        assert!(!request.is_finished(), "request passed a saturated limiter");
        drop(all_permits);
        assert!(request.await.unwrap().is_err());
    }

    #[test]
    fn retry_after_accepts_seconds_or_http_dates() {
        assert_eq!(retry_after_seconds("0"), Some(0));
        assert_eq!(retry_after_seconds("invalid"), None);
        let future = Timestamp::now()
            .checked_add(20.seconds())
            .unwrap()
            .in_tz("UTC")
            .unwrap();
        let future = rfc2822::to_string(&future).unwrap();
        assert!(retry_after_seconds(&future).is_some_and(|seconds| seconds <= 20));
    }

    #[tokio::test]
    async fn unauthorized_read_renews_token_and_retries_once() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            for request_number in 0..4 {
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
                let (status, body) = match request_number {
                    0 => {
                        assert!(request.starts_with("POST /token "));
                        (
                            "200 OK",
                            r#"{"access_token":"token-one","expires_in":86400}"#,
                        )
                    }
                    1 => {
                        assert!(request.starts_with("GET /daily "));
                        assert!(request.contains("Bearer token-one"));
                        ("401 Unauthorized", "")
                    }
                    2 => {
                        assert!(request.starts_with("POST /token "));
                        (
                            "200 OK",
                            r#"{"access_token":"token-two","expires_in":86400}"#,
                        )
                    }
                    _ => {
                        assert!(request.starts_with("GET /daily "));
                        assert!(request.contains("Bearer token-two"));
                        ("200 OK", r#"{"steps":84}"#)
                    }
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
        assert_eq!(
            client.get("/daily", &[]).await.unwrap(),
            serde_json::json!({"steps": 84})
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn activity_download_uses_fixed_path_and_returns_zip_bytes() {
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
                let (status, headers, body) = if request_number == 0 {
                    assert!(request.starts_with(b"POST /token "));
                    (
                        "200 OK",
                        "Content-Type: application/json\r\n",
                        r#"{"access_token":"synthetic-access-token","expires_in":86400}"#
                            .as_bytes(),
                    )
                } else {
                    let request = String::from_utf8(request).unwrap();
                    assert!(request.starts_with("GET /download-service/files/activity/9001001 "));
                    assert!(request.contains("Bearer synthetic-access-token"));
                    (
                        "200 OK",
                        "Content-Type: application/zip\r\n",
                        b"PK\x03\x04synthetic archive".as_slice(),
                    )
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(response.as_bytes()).await.unwrap();
                stream.write_all(body).await.unwrap();
            }
        });

        let base = format!("http://{address}");
        let client = Garmin::with_urls(
            SecretString::from("synthetic-test-key"),
            base.clone(),
            format!("{base}/token"),
        )
        .unwrap();
        assert_eq!(
            client.download_activity_file("9001001").await.unwrap(),
            b"PK\x03\x04synthetic archive"
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn activity_download_rejects_declared_oversized_responses() {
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
                let (content_type, body, content_length) = if request_number == 0 {
                    let body = br#"{"access_token":"synthetic-access-token","expires_in":86400}"#;
                    ("application/json", body.as_slice(), body.len())
                } else {
                    assert!(request.starts_with(b"GET /download-service/files/activity/9001001 "));
                    ("application/zip", &[][..], MAX_ACTIVITY_FILE_BYTES + 1)
                };
                let headers = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {content_length}\r\nConnection: close\r\n\r\n"
                );
                stream.write_all(headers.as_bytes()).await.unwrap();
                stream.write_all(body).await.unwrap();
            }
        });

        let base = format!("http://{address}");
        let client = Garmin::with_urls(
            SecretString::from("synthetic-test-key"),
            base.clone(),
            format!("{base}/token"),
        )
        .unwrap();
        let error = client
            .download_activity_file("9001001")
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("size limit"));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn activity_download_rejects_invalid_ids_before_network_access() {
        let client = Garmin::with_urls(
            SecretString::from("synthetic-test-key"),
            "http://127.0.0.1:1".into(),
            "http://127.0.0.1:1/token".into(),
        )
        .unwrap();
        assert!(client.download_activity_file("../9001001").await.is_err());
        assert!(client.download_activity_file("0").await.is_err());
    }

    #[test]
    fn zip_signature_check_accepts_zip_headers_only() {
        assert!(is_zip_archive(b"PK\x03\x04data"));
        assert!(is_zip_archive(b"PK\x05\x06data"));
        assert!(is_zip_archive(b"PK\x07\x08data"));
        assert!(!is_zip_archive(b"{\"access_token\":\"not-a-zip\"}"));
        assert!(!is_zip_archive(b""));
    }

    #[test]
    fn activity_id_must_fit_garmin_integer_range() {
        assert!(validate_activity_id("9001001").is_ok());
        assert!(validate_activity_id("0").is_err());
        assert!(validate_activity_id("-1").is_err());
        assert!(validate_activity_id("9223372036854775808").is_err());
        assert!(validate_activity_id("9".repeat(20).as_str()).is_err());
    }

    #[test]
    fn activity_pagination_reports_only_valid_next_offsets() {
        let search = ActivitySearch::new(10, 2, None, None).unwrap();
        assert_eq!(
            search.pagination(&serde_json::json!([{}, {}])),
            serde_json::json!({
                "offset": 10,
                "page_size": 2,
                "returned_count": 2,
                "next_offset_if_page_full": 12
            })
        );

        let final_page = ActivitySearch::new(10_000, 1, None, None).unwrap();
        assert_eq!(
            final_page.pagination(&serde_json::json!([{}]))["next_offset_if_page_full"],
            serde_json::Value::Null
        );
    }

    #[tokio::test]
    async fn documented_metric_operations_use_fixed_paths_and_bounded_ranges() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let expected = [
            "/usersummary-service/v2/dailysummaries?startDate=2026-12-09&endDate=2026-12-15",
            "/usersummary-service/usersummary/daily?calendarDate=2026-12-15",
            "/usersummary-service/stats/steps/daily/2026-12-09/2026-12-15",
            "/usersummary-service/stats/stress/daily/2026-12-14/2026-12-15",
            "/usersummary-service/stats/hydration/daily/2026-11-15/2026-12-15",
            "/hrv-service/hrv/daily/2026-12-14/2026-12-15",
            "/hrv-service/hrv/2026-12-15",
            "/wellness-service/wellness/bodyBattery/reports/daily?startDate=2026-12-14&endDate=2026-12-15",
            "/weight-service/weight/range/2026-12-14/2026-12-15?includeAll=true",
            "/weight-service/weight/all/2026-12-14/2026-12-15",
            "/wellness-service/wellness/dailyHeartRate?date=2026-12-15",
            "/biometric-service/heartRateZones/v2?generateDefaults=false",
            "/fitnessage-service/fitnessage/v2/2026-12-15?fullHistoryScan=false",
            "/metrics-service/metrics/maxmet/daily/2026-12-14/2026-12-15",
            "/sleep-service/sleep/dailySleepSummariesByDate?startDate=2026-12-14&endDate=2026-12-15",
            "/wellnessactivity-service/activity/summary/range/2026-12-14/2026-12-15",
            "/goal-service/goal/user/effective/weightgoal/2026-12-14/2026-12-15",
            "/wellness-service/wellness/daily/spo2acclimation/2026-12-15",
            "/nutrition-service/food/logs/2026-12-15",
            "/activity-service/activity/activityTypes/simple",
            "/activitylist-service/activities/search/activities?start=25&limit=3&startDate=2026-12-14&endDate=2026-12-15&activityType=running&activitySubType=trail_running",
            "/periodichealth-service/menstrualcycle/summary/2026-12-15",
            "/periodichealth-service/menstrualcycle/dayview/2026-12-15?todayDate=2026-12-15",
            "/activity-service/activity/9001001/workouts",
            "/metrics-service/metrics/maxmet/daily/2026-12-14/2026-12-15?sport=RUNNING&sport=CYCLING",
        ];
        let server_expected = expected;
        let server = tokio::spawn(async move {
            for request_number in 0..=server_expected.len() {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut buffer = [0; 2048];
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
                    (
                        "200 OK",
                        r#"{"access_token":"synthetic-access-token","expires_in":86400}"#,
                    )
                } else {
                    let expected_path = server_expected[request_number - 1];
                    assert!(request.starts_with(&format!("GET {expected_path} ")));
                    assert!(
                        request.contains("Authorization: Bearer synthetic-access-token")
                            || request.contains("authorization: Bearer synthetic-access-token")
                    );
                    ("200 OK", "[]")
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
        let date = "2026-12-15";
        for (metric, days, activity_id) in [
            ("daily_summaries", 7, None),
            ("user_summary", 1, None),
            ("steps", 7, None),
            ("stress", 2, None),
            ("hydration", 31, None),
            ("hrv", 2, None),
            ("hrv", 1, None),
            ("body_battery", 2, None),
            ("weight", 2, None),
            ("weight_entries", 2, None),
            ("heart_rate", 1, None),
            ("heart_rate_zones", 1, None),
            ("fitness_age", 1, None),
            ("vo2_max", 2, None),
            ("sleep_summaries", 2, None),
            ("wellness_activity_summaries", 2, None),
            ("effective_weight_goals", 2, None),
            ("spo2", 1, None),
            ("food_logs", 1, None),
            ("activity_types", 1, None),
        ] {
            endpoint(&client, metric, date, activity_id, days, None)
                .await
                .unwrap();
        }
        let search =
            ActivitySearch::new(25, 3, Some("running".into()), Some("trail_running".into()))
                .unwrap();
        endpoint(&client, "activities", date, None, 2, Some(&search))
            .await
            .unwrap();
        menstrual_endpoint(&client, "summary", date, None)
            .await
            .unwrap();
        menstrual_endpoint(&client, "day_view", date, Some(date))
            .await
            .unwrap();
        endpoint(&client, "activity_workouts", date, Some("9001001"), 1, None)
            .await
            .unwrap();
        endpoint_with_vo2_sports(
            &client,
            "vo2_max",
            date,
            None,
            2,
            None,
            &["running".into(), "cycling".into()],
        )
        .await
        .unwrap();
        assert!(
            endpoint(&client, "steps", date, None, 29, None)
                .await
                .is_err()
        );
        assert!(ActivitySearch::new(0, 101, None, None).is_err());
        assert!(ActivitySearch::new(0, 1, Some("run/../profile".into()), None).is_err());
        assert!(ActivitySearch::new(10_001, 1, None, None).is_err());
        assert!(validate_vo2_sports("steps", &["RUNNING".into()]).is_err());
        assert!(validate_vo2_sports("vo2_max", &["RUNNING&x=y".into()]).is_err());
        assert!(validate_vo2_sports("vo2_max", &["RUNNING".into(), "RUNNING".into()]).is_err());
        server.await.unwrap();
    }
}
