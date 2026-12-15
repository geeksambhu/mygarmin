use crate::analytics::{DailyMetric, compare_summaries, summarize, weekly_report};
use crate::parse_date;
use crate::{
    AppError, Garmin, capabilities, current_date, demo_daily, load_api_key, load_config,
    redact_location_in_place,
};
use garmin_client::{ActivitySearch, menstrual_endpoint};
use jiff::{Timestamp, ToSpan, civil::Date};
use mygarmin_storage::Cache;
use rmcp::schemars::JsonSchema;
use rmcp::{
    ErrorData as McpError, ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{env, sync::Arc, time::Duration};
use tokio::sync::Mutex;

#[derive(Clone)]
pub(crate) struct MyGarmin {
    tool_router: ToolRouter<Self>,
    client: Arc<Mutex<Option<Arc<Garmin>>>>,
    cache: Arc<Mutex<Option<Arc<Cache>>>>,
}

impl std::fmt::Debug for MyGarmin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("MyGarmin").finish_non_exhaustive()
    }
}

impl MyGarmin {
    pub(crate) fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
            client: Arc::new(Mutex::new(None)),
            cache: Arc::new(Mutex::new(None)),
        }
    }

    async fn client(&self) -> Result<Arc<Garmin>, AppError> {
        let mut client = self.client.lock().await;
        if client.is_none() {
            *client = Some(Arc::new(Garmin::new(load_api_key()?)?));
        }
        Ok(Arc::clone(client.as_ref().expect("client initialized")))
    }

    async fn cache(&self, enabled: bool) -> Result<Option<Arc<Cache>>, AppError> {
        if !enabled {
            return Ok(None);
        }
        let mut cached = self.cache.lock().await;
        if let Some(cache) = cached.as_ref() {
            return Ok(Some(Arc::clone(cache)));
        }
        let cache = Arc::new(
            tokio::task::spawn_blocking(crate::load_cache)
                .await
                .map_err(|_| AppError::Message("local cache worker failed".into()))??,
        );
        *cached = Some(Arc::clone(&cache));
        Ok(Some(cache))
    }
}

#[derive(Debug)]
pub(crate) struct CacheInfo {
    pub(crate) enabled: bool,
    pub(crate) hit: bool,
    pub(crate) retrieved_at: String,
}

#[derive(Clone, Copy)]
struct QueryFilters<'a> {
    activity_search: Option<&'a ActivitySearch>,
    sports: &'a [String],
}

fn canonical_sports(sports: &[String]) -> Vec<String> {
    sports
        .iter()
        .map(|sport| sport.trim().to_ascii_uppercase())
        .collect()
}

async fn query_data(
    server: &MyGarmin,
    name: &str,
    date: &str,
    activity_id: Option<&str>,
    days: u16,
    filters: QueryFilters<'_>,
    cache: Option<Arc<Cache>>,
) -> Result<(Value, CacheInfo), McpError> {
    let sports = canonical_sports(filters.sports);
    let key = format!(
        "v1|{name}|{date}|{}|{days}|{:?}|{:?}",
        activity_id.unwrap_or_default(),
        filters.activity_search,
        sports,
    );
    if let Some(cache) = cache.as_ref() {
        let cache_for_worker = Arc::clone(cache);
        let key_for_worker = key.clone();
        let cached = tokio::task::spawn_blocking(move || cache_for_worker.get(&key_for_worker))
            .await
            .map_err(mcp_error)?
            .map_err(mcp_error)?;
        if let Some(entry) = cached
            && let (Some(data), Some(retrieved_at)) = (
                entry.get("data").cloned(),
                entry
                    .get("retrieved_at_utc")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            )
        {
            return Ok((
                data,
                CacheInfo {
                    enabled: true,
                    hit: true,
                    retrieved_at,
                },
            ));
        }
    }

    let client = server.client().await.map_err(mcp_error)?;
    let mut data = garmin_client::endpoint_with_vo2_sports(
        &client,
        name,
        date,
        activity_id,
        days,
        filters.activity_search,
        &sports,
    )
    .await
    .map_err(mcp_error)?;
    if name == "activity" || name == "activities" || name == "activity_workouts" {
        redact_location_in_place(&mut data);
    }
    let retrieved_at = Timestamp::now().to_string();
    let cache_enabled = cache.is_some();
    if let Some(cache) = cache {
        let cache_entry = json!({"data": data, "retrieved_at_utc": retrieved_at});
        let cache_for_worker = Arc::clone(&cache);
        let key_for_worker = key;
        let ttl = if days == 1 {
            Duration::from_secs(15 * 60)
        } else {
            Duration::from_secs(6 * 60 * 60)
        };
        tokio::task::spawn_blocking(move || {
            cache_for_worker.put(&key_for_worker, &cache_entry, ttl)
        })
        .await
        .map_err(mcp_error)?
        .map_err(mcp_error)?;
    }
    Ok((
        data,
        CacheInfo {
            enabled: cache_enabled,
            hit: false,
            retrieved_at,
        },
    ))
}

pub(crate) async fn query_for_cli(
    name: &str,
    date: &str,
    activity_id: Option<&str>,
    days: u16,
    activity_search: Option<&ActivitySearch>,
    sports: &[String],
    cache_enabled: bool,
) -> Result<(Value, CacheInfo), AppError> {
    let server = MyGarmin::new();
    let cache = server.cache(cache_enabled).await?;
    query_data(
        &server,
        name,
        date,
        activity_id,
        days,
        QueryFilters {
            activity_search,
            sports,
        },
        cache,
    )
    .await
    .map_err(|error| AppError::Message(error.to_string()))
}

pub(crate) fn annotate_cache(envelope: &mut Value, info: CacheInfo) {
    envelope["cache"] = json!({"enabled": info.enabled, "hit": info.hit});
    if info.hit {
        envelope["retrieved_at_utc"] = json!(info.retrieved_at);
        envelope["freshness"] = json!(format!(
            "encrypted local cache retrieved {}; Garmin source synchronization age is unknown",
            info.retrieved_at
        ));
        envelope["warnings"] = json!([
            "Response came from the encrypted local cache; Garmin source synchronization time is unavailable."
        ]);
    }
}

fn annotate_weekly_freshness(envelope: &mut Value, demo: bool) {
    envelope["freshness"] = json!(if demo {
        "Synthetic demonstration values generated for this request."
    } else {
        "Retrieved from Garmin for this request; Garmin source synchronization time is unavailable."
    });
    if !demo {
        envelope["warnings"] = json!([
            "The Garmin Personal API response does not provide a verified source synchronization timestamp."
        ]);
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for MyGarmin {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(rmcp::model::Implementation::new("mygarmin", env!("CARGO_PKG_VERSION")))
            .with_instructions("Read-only Garmin Connect data. GPS coordinates and route data are removed by default.")
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
struct DateArgs {
    /// Local Garmin calendar date in YYYY-MM-DD format. Omit for today.
    date: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct DailySummaryRangeArgs {
    /// Inclusive start date in YYYY-MM-DD, using the configured local calendar.
    start_date: Option<String>,
    /// Inclusive end date in YYYY-MM-DD. Omit for today in the configured timezone.
    end_date: Option<String>,
    /// Number of inclusive calendar days ending on end_date. Defaults to 7; cannot be combined with start_date.
    days: Option<u16>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct TrendArgs {
    /// Allowlisted daily measurement to summarize.
    metric: TrendMetric,
    /// End date in YYYY-MM-DD using the configured local calendar. Omit for today.
    end_date: Option<String>,
    /// Inclusive history window; choose 7, 14, 28, or 90 days. Defaults to 28.
    days: Option<u16>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct ComparePeriodsArgs {
    /// Allowlisted daily measurement to compare.
    metric: TrendMetric,
    /// End date of the current local-calendar period. Omit for today.
    end_date: Option<String>,
    /// Length of each adjacent period; choose 7, 14, 28, or 90 days. Defaults to 28.
    days: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DateRange {
    start: Date,
    end: Date,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ComparisonRanges {
    current: DateRange,
    previous: DateRange,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum TrendMetric {
    Steps,
    MovementDistance,
    ActiveKilocalories,
    RestingHeartRate,
    AverageStressLevel,
    ModerateIntensityMinutes,
    VigorousIntensityMinutes,
}

impl TrendMetric {
    fn metric(self) -> DailyMetric {
        match self {
            Self::Steps => DailyMetric::Steps,
            Self::MovementDistance => DailyMetric::MovementDistance,
            Self::ActiveKilocalories => DailyMetric::ActiveKilocalories,
            Self::RestingHeartRate => DailyMetric::RestingHeartRate,
            Self::AverageStressLevel => DailyMetric::AverageStressLevel,
            Self::ModerateIntensityMinutes => DailyMetric::ModerateIntensityMinutes,
            Self::VigorousIntensityMinutes => DailyMetric::VigorousIntensityMinutes,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
struct ActivityListArgs {
    /// Number of previous calendar days to include, from 1 through 90.
    days: Option<u16>,
    /// Zero-based activity offset, capped at 10000.
    offset: Option<u16>,
    /// Page size from 1 through 100. Defaults to 20.
    limit: Option<u8>,
    /// Garmin activity type key, such as `running`.
    activity_type: Option<String>,
    /// Garmin activity subtype key, such as `trail_running`.
    activity_sub_type: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct ActivityArgs {
    /// Numeric Garmin activity identifier.
    activity_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct NoArgs {}

#[derive(Debug, Deserialize, JsonSchema)]
struct MenstrualArgs {
    /// Choose `summary` or the detailed `day_view`.
    view: MenstrualView,
    /// Calendar date in YYYY-MM-DD; defaults to today in the configured timezone.
    date: Option<String>,
    /// Current local date for a day-view request; defaults to today.
    today_date: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum MenstrualView {
    Summary,
    DayView,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct HealthMetricArgs {
    /// Allowlisted metric to query.
    metric: HealthMetric,
    /// End date in YYYY-MM-DD using the configured local calendar; defaults to today.
    date: Option<String>,
    /// Calendar days for range metrics. Omit for a seven-day default; the maximum varies by metric.
    days: Option<u16>,
    /// Optional Garmin sport identifiers for VO₂ max, for example RUNNING or CYCLING.
    sports: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum HealthMetric {
    UserSummary,
    Steps,
    Stress,
    Hydration,
    Hrv,
    BodyBattery,
    Weight,
    WeightEntries,
    HeartRate,
    HeartRateZones,
    FitnessAge,
    Vo2Max,
    Spo2,
    SleepSummaries,
    WellnessActivitySummaries,
    EffectiveWeightGoals,
    FoodLogs,
}

impl HealthMetric {
    fn as_str(self) -> &'static str {
        match self {
            Self::UserSummary => "user_summary",
            Self::Steps => "steps",
            Self::Stress => "stress",
            Self::Hydration => "hydration",
            Self::Hrv => "hrv",
            Self::BodyBattery => "body_battery",
            Self::Weight => "weight",
            Self::WeightEntries => "weight_entries",
            Self::HeartRate => "heart_rate",
            Self::HeartRateZones => "heart_rate_zones",
            Self::FitnessAge => "fitness_age",
            Self::Vo2Max => "vo2_max",
            Self::Spo2 => "spo2",
            Self::SleepSummaries => "sleep_summaries",
            Self::WellnessActivitySummaries => "wellness_activity_summaries",
            Self::EffectiveWeightGoals => "effective_weight_goals",
            Self::FoodLogs => "food_logs",
        }
    }
}

#[tool_router]
impl MyGarmin {
    #[tool(
        name = "get_connection_status",
        description = "Check whether Garmin Personal API authentication works. Never returns credentials.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn get_connection_status(&self) -> Result<CallToolResult, McpError> {
        if env::var("MYGARMIN_DEMO").as_deref() == Ok("1") {
            return Ok(CallToolResult::structured(json!({
                "demo": true,
                "authenticated": false,
                "provider": "synthetic demonstration data"
            })));
        }
        load_config().map_err(mcp_error)?;
        let client = self.client().await.map_err(mcp_error)?;
        client
            .get("/userprofile-service/userprofile/settings", &[])
            .await
            .map_err(mcp_error)?;
        Ok(CallToolResult::structured(json!({
            "authenticated": true,
            "provider": "Garmin Connect Personal API",
            "read_only": true
        })))
    }

    #[tool(
        name = "get_capabilities",
        description = "List Garmin Personal API metrics verified by this implementation and clearly identify unsupported metrics.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn get_capabilities(&self) -> CallToolResult {
        let mut result = capabilities();
        if env::var("MYGARMIN_DEMO").as_deref() == Ok("1") {
            result["demo"] = json!(true);
        }
        CallToolResult::structured(result)
    }

    #[tool(
        name = "get_athlete_profile",
        description = "Read only the user's optional local training preferences and goals. These are user-configured preferences, not Garmin measurements or medical guidance.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn get_athlete_profile(
        &self,
        Parameters(_args): Parameters<NoArgs>,
    ) -> Result<CallToolResult, McpError> {
        let demo = env::var("MYGARMIN_DEMO").as_deref() == Ok("1");
        let profile = if demo {
            Some(json!({
                "training_focus": "endurance",
                "weekly_running_goal_km": 25,
                "weekly_training_sessions_goal": 4
            }))
        } else {
            load_config()
                .map_err(mcp_error)?
                .athlete_profile
                .map(|profile| {
                    json!({
                        "training_focus": profile.training_focus.map(|focus| focus.as_str()),
                        "weekly_running_goal_km": profile.weekly_running_goal_km,
                        "weekly_training_sessions_goal": profile.weekly_training_sessions_goal
                    })
                })
        };
        Ok(CallToolResult::structured(json!({
            "configured": profile.is_some(),
            "source": if demo { "synthetic demonstration profile" } else { "local user configuration" },
            "demo": demo,
            "classification": "User-configured goals; not Garmin measurements",
            "profile": profile
        })))
    }

    #[tool(
        name = "get_daily_summary",
        description = "Get the documented Garmin daily summary for a local calendar date. Omit date for today.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn get_daily_summary(
        &self,
        Parameters(args): Parameters<DateArgs>,
    ) -> Result<CallToolResult, McpError> {
        let date = parse_date(args.date).map_err(mcp_error)?;
        tool_result(self, "daily_summary", Some(&date), None, 1, None, &[]).await
    }

    #[tool(
        name = "get_daily_summaries",
        description = "Get Garmin's documented V2 daily summaries for an inclusive date range of up to 90 calendar days. Responses preserve Garmin's documented data array and fields; availability depends on account and device sync.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn get_daily_summaries(
        &self,
        Parameters(args): Parameters<DailySummaryRangeArgs>,
    ) -> Result<CallToolResult, McpError> {
        let (end_date, days) = daily_summary_range(args)?;
        tool_result(
            self,
            "daily_summaries",
            Some(&end_date),
            None,
            days,
            None,
            &[],
        )
        .await
    }

    #[tool(
        name = "get_weekly_report",
        description = "Compare the latest seven local-calendar days with the preceding seven days across documented daily steps, distance, calories, resting heart rate, stress, and intensity minutes. Reports observed sample counts and missing-data warnings; no Garmin score is recreated.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn get_weekly_report(
        &self,
        Parameters(args): Parameters<DateArgs>,
    ) -> Result<CallToolResult, McpError> {
        let end_date = parse_date(args.date).map_err(mcp_error)?;
        let end = Date::strptime("%Y-%m-%d", &end_date)
            .map_err(|_| McpError::invalid_params("date must use YYYY-MM-DD", None))?;
        end.checked_sub(13.days())
            .map_err(|_| McpError::invalid_params("date is outside the supported range", None))?;
        let demo = env::var("MYGARMIN_DEMO").as_deref() == Ok("1");
        let (records, cache_info) = if demo {
            (
                synthetic_daily_summaries(end, 14),
                CacheInfo {
                    enabled: false,
                    hit: false,
                    retrieved_at: Timestamp::now().to_string(),
                },
            )
        } else {
            let config = load_config().map_err(mcp_error)?;
            let cache = self.cache(config.cache_enabled).await.map_err(mcp_error)?;
            query_data(
                self,
                "daily_summaries",
                &end_date,
                None,
                14,
                QueryFilters {
                    activity_search: None,
                    sports: &[],
                },
                cache,
            )
            .await?
        };
        let mut response = weekly_report(&records, end)
            .ok_or_else(|| McpError::invalid_params("date is outside the supported range", None))?;
        response["source"] = json!(if demo {
            "synthetic demonstration data"
        } else {
            "Garmin Connect Personal API"
        });
        response["demo"] = json!(demo);
        response["retrieved_at_utc"] = json!(cache_info.retrieved_at);
        annotate_weekly_freshness(&mut response, demo);
        annotate_cache(&mut response, cache_info);
        Ok(CallToolResult::structured(response))
    }

    #[tool(
        name = "get_trends",
        description = "Calculate deterministic summaries for allowlisted Garmin daily measurements. Returns the observed sample count, coverage, missing dates, mean, range, and first-half versus second-half change; it never imputes missing values or recreates Garmin scores.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn get_trends(
        &self,
        Parameters(args): Parameters<TrendArgs>,
    ) -> Result<CallToolResult, McpError> {
        let days = args.days.unwrap_or(28);
        if !matches!(days, 7 | 14 | 28 | 90) {
            return Err(McpError::invalid_params(
                "days must be one of 7, 14, 28, or 90",
                None,
            ));
        }
        let end_date = parse_date(args.end_date).map_err(mcp_error)?;
        let end = Date::strptime("%Y-%m-%d", &end_date)
            .map_err(|_| McpError::invalid_params("end_date must use YYYY-MM-DD", None))?;
        let start = end
            .checked_sub(i64::from(days - 1).days())
            .map_err(|_| McpError::invalid_params("date range is out of bounds", None))?;
        let demo = env::var("MYGARMIN_DEMO").as_deref() == Ok("1");
        let (records, cache_info) = if demo {
            (
                synthetic_daily_summaries(end, days),
                CacheInfo {
                    enabled: false,
                    hit: false,
                    retrieved_at: Timestamp::now().to_string(),
                },
            )
        } else {
            let config = load_config().map_err(mcp_error)?;
            let cache = self.cache(config.cache_enabled).await.map_err(mcp_error)?;
            query_data(
                self,
                "daily_summaries",
                &end_date,
                None,
                days,
                QueryFilters {
                    activity_search: None,
                    sports: &[],
                },
                cache,
            )
            .await?
        };
        let analytics = summarize(&records, args.metric.metric(), start, end);
        let mut response = json!({
            "requested_period": format!("{start}..{end}"),
            "source": if demo { "synthetic demonstration data" } else { "Garmin Connect Personal API" },
            "retrieved_at_utc": cache_info.retrieved_at.clone(),
            "classification": if demo { "Synthetic derived example; not a Garmin API response" } else { "Locally derived from Garmin-reported daily fields" },
            "demo": demo,
            "analytics": analytics
        });
        annotate_cache(&mut response, cache_info);
        Ok(CallToolResult::structured(response))
    }

    #[tool(
        name = "compare_periods",
        description = "Compare the observed daily mean for an allowlisted Garmin measurement across two adjacent equal-length periods. Reports sample counts, coverage, missing-data warnings, absolute change, and percent change only when the previous mean is nonzero.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn compare_periods(
        &self,
        Parameters(args): Parameters<ComparePeriodsArgs>,
    ) -> Result<CallToolResult, McpError> {
        let days = args.days.unwrap_or(28);
        let end_date = parse_date(args.end_date).map_err(mcp_error)?;
        let end = Date::strptime("%Y-%m-%d", &end_date)
            .map_err(|_| McpError::invalid_params("end_date must use YYYY-MM-DD", None))?;
        let ComparisonRanges { current, previous } = comparison_ranges(end, days)?;

        let demo = env::var("MYGARMIN_DEMO").as_deref() == Ok("1");
        let (current_data, current_cache, previous_data, previous_cache) = if demo {
            let now = Timestamp::now().to_string();
            let current_data = synthetic_daily_summaries(end, days);
            let previous_data = synthetic_daily_summaries(previous.end, days);
            let cache = || CacheInfo {
                enabled: false,
                hit: false,
                retrieved_at: now.clone(),
            };
            (current_data, cache(), previous_data, cache())
        } else {
            let config = load_config().map_err(mcp_error)?;
            let cache = self.cache(config.cache_enabled).await.map_err(mcp_error)?;
            let (current_data, current_cache) = query_data(
                self,
                "daily_summaries",
                &end_date,
                None,
                days,
                QueryFilters {
                    activity_search: None,
                    sports: &[],
                },
                cache.clone(),
            )
            .await?;
            let previous_data = query_data(
                self,
                "daily_summaries",
                &previous.end.to_string(),
                None,
                days,
                QueryFilters {
                    activity_search: None,
                    sports: &[],
                },
                cache,
            )
            .await?;
            (
                current_data,
                current_cache,
                previous_data.0,
                previous_data.1,
            )
        };

        let metric = args.metric.metric();
        let current_summary = summarize(&current_data, metric, current.start, current.end);
        let previous_summary = summarize(&previous_data, metric, previous.start, previous.end);
        let comparison = compare_summaries(&current_summary, &previous_summary);
        let mut response = json!({
            "source": if demo { "synthetic demonstration data" } else { "Garmin Connect Personal API" },
            "demo": demo,
            "retrieved_at_utc": {
                "current": current_cache.retrieved_at,
                "previous": previous_cache.retrieved_at
            },
            "cache": {
                "enabled": current_cache.enabled || previous_cache.enabled,
                "current_hit": current_cache.hit,
                "previous_hit": previous_cache.hit
            },
            "comparison": comparison
        });
        if current_cache.hit || previous_cache.hit {
            response["freshness"] = json!(
                "One or both periods came from the encrypted local cache; Garmin source synchronization age is unknown."
            );
            response["warnings"] = json!([
                "One or both periods came from the encrypted local cache; Garmin source synchronization time is unavailable."
            ]);
        }
        Ok(CallToolResult::structured(response))
    }

    #[tool(
        name = "get_sleep",
        description = "Get Garmin sleep data for the date Garmin assigns to the record (typically the wake date). Omit date for today.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn get_sleep(
        &self,
        Parameters(args): Parameters<DateArgs>,
    ) -> Result<CallToolResult, McpError> {
        let date = parse_date(args.date).map_err(mcp_error)?;
        tool_result(self, "sleep", Some(&date), None, 1, None, &[]).await
    }

    #[tool(
        name = "get_activities",
        description = "Search Garmin activities over the previous 1 to 90 calendar days, with bounded offset/page size and optional activity type filters. Location fields are omitted.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn get_activities(
        &self,
        Parameters(args): Parameters<ActivityListArgs>,
    ) -> Result<CallToolResult, McpError> {
        let days = args.days.unwrap_or(7);
        if !(1..=90).contains(&days) {
            return Err(McpError::invalid_params(
                "days must be between 1 and 90",
                None,
            ));
        }
        let search = ActivitySearch::new(
            args.offset.unwrap_or(0),
            args.limit.unwrap_or(20),
            args.activity_type,
            args.activity_sub_type,
        )
        .map_err(mcp_error)?;
        tool_result(self, "activities", None, None, days, Some(search), &[]).await
    }

    #[tool(
        name = "get_activity",
        description = "Get one Garmin activity by numeric activity identifier. GPS, route, and location data are omitted.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn get_activity(
        &self,
        Parameters(args): Parameters<ActivityArgs>,
    ) -> Result<CallToolResult, McpError> {
        tool_result(
            self,
            "activity",
            None,
            Some(&args.activity_id),
            1,
            None,
            &[],
        )
        .await
    }

    #[tool(
        name = "get_health_metrics",
        description = "Read an allowlisted Garmin Personal API metric. Multi-day requests are capped locally at 90 calendar days; the account or endpoint may return less data. Garmin's response schema is preserved.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn get_health_metrics(
        &self,
        Parameters(args): Parameters<HealthMetricArgs>,
    ) -> Result<CallToolResult, McpError> {
        let date = parse_date(args.date).map_err(mcp_error)?;
        let metric = args.metric.as_str();
        let max_days = match metric {
            "steps" | "stress" => 28,
            "hydration" | "body_battery" => 31,
            "hrv"
            | "weight"
            | "weight_entries"
            | "vo2_max"
            | "sleep_summaries"
            | "wellness_activity_summaries"
            | "effective_weight_goals" => 90,
            _ => 1,
        };
        let days = match args.days {
            Some(_) if max_days == 1 => {
                return Err(McpError::invalid_params(
                    "days is only valid for range metrics",
                    None,
                ));
            }
            Some(days) => days,
            None if max_days == 1 => 1,
            None => 7,
        };
        if days == 0 || days > max_days {
            return Err(McpError::invalid_params(
                format!("days must be between 1 and {max_days} for {metric}"),
                None,
            ));
        }
        let sports = args.sports.unwrap_or_default();
        if env::var("MYGARMIN_DEMO").as_deref() == Ok("1") && !sports.is_empty() {
            return Err(McpError::invalid_params(
                "sport filtering is not simulated in demo mode",
                None,
            ));
        }
        if !sports.is_empty() && metric != "vo2_max" {
            return Err(McpError::invalid_params(
                "sports is only valid for the vo2_max metric",
                None,
            ));
        }
        tool_result(self, metric, Some(&date), None, days, None, &sports).await
    }

    #[tool(
        name = "get_activity_workouts",
        description = "Get Garmin workout segments recorded within one activity. The activity identifier must be numeric.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn get_activity_workouts(
        &self,
        Parameters(args): Parameters<ActivityArgs>,
    ) -> Result<CallToolResult, McpError> {
        tool_result(
            self,
            "activity_workouts",
            None,
            Some(&args.activity_id),
            1,
            None,
            &[],
        )
        .await
    }

    #[tool(
        name = "get_activity_types",
        description = "List Garmin's documented activity type reference data. This does not return activity history.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn get_activity_types(
        &self,
        Parameters(_args): Parameters<NoArgs>,
    ) -> Result<CallToolResult, McpError> {
        tool_result(self, "activity_types", None, None, 1, None, &[]).await
    }

    #[tool(
        name = "get_menstrual_health",
        description = "Read highly sensitive menstrual-cycle data. Call only when the user explicitly asks for menstrual or cycle information; never include it in a general health or recovery summary.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn get_menstrual_health(
        &self,
        Parameters(args): Parameters<MenstrualArgs>,
    ) -> Result<CallToolResult, McpError> {
        let date = parse_date(args.date).map_err(mcp_error)?;
        let today_date = parse_date(args.today_date).map_err(mcp_error)?;
        let view = match args.view {
            MenstrualView::Summary => "summary",
            MenstrualView::DayView => "day_view",
        };
        let demo = env::var("MYGARMIN_DEMO").as_deref() == Ok("1");
        let units = if demo {
            None
        } else {
            Some(load_config().map_err(mcp_error)?.units)
        };
        let data = if demo {
            demo_response("menstrual_health")
                .ok_or_else(|| McpError::internal_error("missing demo marker", None))?
        } else {
            let client = self.client().await.map_err(mcp_error)?;
            menstrual_endpoint(&client, view, &date, Some(&today_date))
                .await
                .map_err(mcp_error)?
        };
        let operation = if view == "summary" {
            "menstrual_summary"
        } else {
            "menstrual_day_view"
        };
        Ok(CallToolResult::structured(response_envelope(
            requested_period(operation, Some(&date), None, 1),
            data,
            demo,
            units.as_deref(),
        )))
    }
}

fn mcp_error(error: impl std::fmt::Display) -> McpError {
    McpError::internal_error(error.to_string(), None)
}

fn daily_summary_range(args: DailySummaryRangeArgs) -> Result<(String, u16), McpError> {
    let end_date = parse_date(args.end_date).map_err(mcp_error)?;
    let end = Date::strptime("%Y-%m-%d", &end_date)
        .map_err(|_| McpError::invalid_params("end_date must use YYYY-MM-DD", None))?;
    let days = if let Some(start_date) = args.start_date {
        if args.days.is_some() {
            return Err(McpError::invalid_params(
                "Use start_date with end_date, or days with end_date, but not both.",
                None,
            ));
        }
        let start_date = parse_date(Some(start_date)).map_err(mcp_error)?;
        let start = Date::strptime("%Y-%m-%d", &start_date)
            .map_err(|_| McpError::invalid_params("start_date must use YYYY-MM-DD", None))?;
        let inclusive_days = start
            .until(end)
            .map_err(|_| {
                McpError::invalid_params(
                    "start_date and end_date are outside the supported range",
                    None,
                )
            })?
            .get_days()
            + 1;
        u16::try_from(inclusive_days)
            .ok()
            .filter(|days| (1..=90).contains(days))
            .ok_or_else(|| {
                McpError::invalid_params(
                    "The inclusive date range must be 1 through 90 calendar days and start_date must not follow end_date.",
                    None,
                )
            })?
    } else {
        let days = args.days.unwrap_or(7);
        if !(1..=90).contains(&days) {
            return Err(McpError::invalid_params(
                "days must be between 1 and 90",
                None,
            ));
        }
        days
    };
    Ok((end_date, days))
}

fn comparison_ranges(end: Date, days: u16) -> Result<ComparisonRanges, McpError> {
    if !matches!(days, 7 | 14 | 28 | 90) {
        return Err(McpError::invalid_params(
            "days must be one of 7, 14, 28, or 90",
            None,
        ));
    }
    let current_start = end
        .checked_sub(i64::from(days - 1).days())
        .map_err(|_| McpError::invalid_params("date range is out of bounds", None))?;
    let previous_end = current_start
        .checked_sub(1.days())
        .map_err(|_| McpError::invalid_params("date range is out of bounds", None))?;
    let previous_start = previous_end
        .checked_sub(i64::from(days - 1).days())
        .map_err(|_| McpError::invalid_params("date range is out of bounds", None))?;
    Ok(ComparisonRanges {
        current: DateRange {
            start: current_start,
            end,
        },
        previous: DateRange {
            start: previous_start,
            end: previous_end,
        },
    })
}

pub(crate) fn synthetic_daily_summaries(end: Date, days: u16) -> Value {
    let rows: Vec<Value> = (0..days)
        .rev()
        .map(|offset| {
            let date = end.checked_sub(i64::from(offset).days()).unwrap_or(end);
            json!({
                "calendarDate": date.to_string(),
                "movement": {"steps": {"value": 6000 + i64::from(offset) * 200, "distanceInMeters": 4500 + i64::from(offset) * 150}},
                "calories": {"burnedActive": 420 + i64::from(offset) * 8},
                "heartRate": {"restingValue": 56 + i64::from(offset % 4)},
                "stress": {"avgLevel": 28 + i64::from(offset % 9)},
                "intensityMinutes": {"moderate": 22 + i64::from(offset % 15), "vigorous": 8 + i64::from(offset % 7)}
            })
        })
        .collect();
    json!({"data": rows})
}

async fn tool_result(
    server: &MyGarmin,
    name: &str,
    date: Option<&str>,
    activity_id: Option<&str>,
    days: u16,
    activity_search: Option<ActivitySearch>,
    sports: &[String],
) -> Result<CallToolResult, McpError> {
    let demo = env::var("MYGARMIN_DEMO").as_deref() == Ok("1");
    let query_date = date.map(str::to_owned).unwrap_or_else(current_date);
    let config = if demo {
        None
    } else {
        Some(load_config().map_err(mcp_error)?)
    };
    let configured_units = config.as_ref().map(|config| config.units.as_str());
    let (data, cache_info) = if demo {
        if name == "daily_summaries" {
            let end = Date::strptime("%Y-%m-%d", &query_date)
                .map_err(|_| McpError::invalid_params("date must use YYYY-MM-DD", None))?;
            (
                synthetic_daily_summaries(end, days),
                CacheInfo {
                    enabled: false,
                    hit: false,
                    retrieved_at: Timestamp::now().to_string(),
                },
            )
        } else {
            (
                demo_response_for_date(name, &query_date).ok_or_else(|| {
                    McpError::invalid_params("This tool has no demo fixture", None)
                })?,
                CacheInfo {
                    enabled: false,
                    hit: false,
                    retrieved_at: Timestamp::now().to_string(),
                },
            )
        }
    } else {
        let cache = server
            .cache(config.as_ref().is_some_and(|config| config.cache_enabled))
            .await
            .map_err(mcp_error)?;
        query_data(
            server,
            name,
            &query_date,
            activity_id,
            days,
            QueryFilters {
                activity_search: activity_search.as_ref(),
                sports,
            },
            cache,
        )
        .await?
    };
    let pagination = activity_search
        .as_ref()
        .map(|search| search.pagination(&data));
    let mut envelope = response_envelope(
        requested_period(name, date, activity_id, days),
        data,
        demo,
        configured_units,
    );
    annotate_cache(&mut envelope, cache_info);
    if let Some(pagination) = pagination {
        envelope["pagination"] = pagination;
    }
    Ok(CallToolResult::structured(envelope))
}

pub(crate) fn requested_period(
    name: &str,
    date: Option<&str>,
    activity_id: Option<&str>,
    days: u16,
) -> String {
    match name {
        "daily_summary" | "user_summary" | "sleep" | "heart_rate" | "heart_rate_zones"
        | "fitness_age" | "menstrual_summary" | "menstrual_day_view" => {
            date.map(str::to_owned).unwrap_or_else(current_date)
        }
        "daily_summaries" => {
            let Some(end) = date.and_then(|date| Date::strptime("%Y-%m-%d", date).ok()) else {
                return format!("last_{days}_calendar_days");
            };
            let start = end
                .checked_sub(i64::from(days.saturating_sub(1)).days())
                .unwrap_or(end);
            format!("{start}..{end}")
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
        | "effective_weight_goals"
        | "activities" => {
            format!("last_{days}_calendar_days")
        }
        "activity" | "activity_workouts" => {
            format!("activity:{}", activity_id.unwrap_or("unknown"))
        }
        _ => "not_applicable".into(),
    }
}

pub(crate) fn response_envelope(
    period: String,
    data: Value,
    demo: bool,
    configured_units: Option<&str>,
) -> Value {
    json!({
        "requested_period": period,
        "source": if demo { "synthetic demonstration data" } else { "Garmin Connect Personal API" },
        "retrieved_at_utc": Timestamp::now().to_string(),
        "freshness": if demo { "synthetic" } else { "retrieved now; Garmin source synchronization age is not reported by this endpoint" },
        "classification": if demo { "Synthetic demonstration data; not a Garmin API response" } else { "Garmin-reported values; unnormalized API response" },
        "configured_units": configured_units,
        "values_converted": false,
        "coverage": null,
        "warnings": ["Available fields depend on the Garmin account, device, and synchronization state."],
        "demo": demo,
        "data": data
    })
}

pub(crate) fn demo_response(name: &str) -> Option<Value> {
    Some(match name {
        "daily_summary" => demo_daily(),
        "user_summary" => {
            json!({"demo":true,"metric":"user_summary","sample":"synthetic daily summary; not a Garmin response","source":"synthetic demo data"})
        }
        "sleep" => {
            json!({"demo":true,"date":"2026-06-17","sleepDurationSeconds":27900,"sleepScore":82,"stages":{"deepSeconds":5400,"lightSeconds":14400,"remSeconds":6000,"awakeSeconds":1200},"source":"synthetic demo data"})
        }
        "daily_summaries" => {
            json!({"demo":true,"data":[{"calendarDate":"2026-06-16","sample":"synthetic daily summary; not a Garmin response"},{"calendarDate":"2026-06-17","sample":"synthetic daily summary; not a Garmin response"}],"source":"synthetic demo data"})
        }
        "activities" => {
            json!({"demo":true,"activities":[{"activityId":"9001001","activityType":"running","distanceMeters":5000,"durationSeconds":1530,"averageHeartRateBpm":148}],"source":"synthetic demo data"})
        }
        "activity" => {
            json!({"demo":true,"activityId":"9001001","activityType":"running","distanceMeters":5000,"durationSeconds":1530,"averageHeartRateBpm":148,"source":"synthetic demo data"})
        }
        "steps"
        | "stress"
        | "hydration"
        | "hrv"
        | "body_battery"
        | "weight"
        | "weight_entries"
        | "heart_rate"
        | "heart_rate_zones"
        | "fitness_age"
        | "activity_workouts"
        | "vo2_max"
        | "spo2"
        | "sleep_summaries"
        | "wellness_activity_summaries"
        | "effective_weight_goals"
        | "food_logs"
        | "activity_types"
        | "menstrual_health" => {
            json!({"demo":true,"metric":name,"sample":"synthetic demonstration value only; not a Garmin API response","source":"synthetic demo data"})
        }
        _ => return None,
    })
}

pub(crate) fn demo_response_for_date(name: &str, date: &str) -> Option<Value> {
    let mut response = demo_response(name)?;
    if matches!(name, "daily_summary" | "sleep") {
        response["date"] = Value::String(date.to_owned());
    }
    Some(response)
}

pub(crate) async fn serve_stdio() -> Result<(), AppError> {
    let service = MyGarmin::new()
        .serve(rmcp::transport::stdio())
        .await
        .map_err(|error| AppError::Message(format!("MCP stdio server failed: {error}")))?;
    service
        .waiting()
        .await
        .map_err(|error| AppError::Message(format!("MCP stdio server stopped: {error}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_sports_normalize_case_and_surrounding_whitespace() {
        let input = vec![" running ".to_owned(), "CYCLING".to_owned()];
        assert_eq!(canonical_sports(&input), ["RUNNING", "CYCLING"]);
    }

    #[test]
    fn cached_response_reports_original_retrieval_time_and_unknown_sync_freshness() {
        let retrieved_at = "2026-12-15T12:00:00+00:00".to_owned();
        let mut envelope = response_envelope("today".into(), json!({"steps": 100}), false, None);
        annotate_cache(
            &mut envelope,
            CacheInfo {
                enabled: true,
                hit: true,
                retrieved_at: retrieved_at.clone(),
            },
        );
        assert_eq!(envelope["cache"]["hit"], true);
        assert_eq!(envelope["retrieved_at_utc"], retrieved_at);
        assert!(envelope["freshness"].as_str().unwrap().contains("unknown"));
        assert!(envelope["warnings"][0].as_str().unwrap().contains("cache"));
    }

    #[test]
    fn weekly_report_freshness_distinguishes_demo_and_garmin_data() {
        let mut demo = json!({});
        annotate_weekly_freshness(&mut demo, true);
        assert!(demo["freshness"].as_str().unwrap().contains("Synthetic"));
        assert!(demo.get("warnings").is_none());

        let mut live = json!({});
        annotate_weekly_freshness(&mut live, false);
        assert!(live["freshness"].as_str().unwrap().contains("unavailable"));
        assert!(live["warnings"][0].as_str().unwrap().contains("timestamp"));
    }

    #[test]
    fn daily_summary_range_accepts_inclusive_dates_and_bounded_days() {
        let (end, days) = daily_summary_range(DailySummaryRangeArgs {
            start_date: Some("2026-12-01".into()),
            end_date: Some("2026-12-07".into()),
            days: None,
        })
        .unwrap();
        assert_eq!(end, "2026-12-07");
        assert_eq!(days, 7);

        let (end, days) = daily_summary_range(DailySummaryRangeArgs {
            start_date: None,
            end_date: Some("2026-12-07".into()),
            days: Some(90),
        })
        .unwrap();
        assert_eq!(end, "2026-12-07");
        assert_eq!(days, 90);
    }

    #[test]
    fn daily_summary_range_rejects_reversed_oversized_and_conflicting_inputs() {
        for args in [
            DailySummaryRangeArgs {
                start_date: Some("2026-12-08".into()),
                end_date: Some("2026-12-07".into()),
                days: None,
            },
            DailySummaryRangeArgs {
                start_date: Some("2026-01-01".into()),
                end_date: Some("2026-12-07".into()),
                days: None,
            },
            DailySummaryRangeArgs {
                start_date: Some("2026-12-01".into()),
                end_date: Some("2026-12-07".into()),
                days: Some(7),
            },
            DailySummaryRangeArgs {
                start_date: None,
                end_date: Some("2026-12-07".into()),
                days: Some(91),
            },
        ] {
            assert!(daily_summary_range(args).is_err());
        }
    }

    #[test]
    fn comparison_ranges_are_adjacent_and_equal_length() {
        let end = Date::new(2026, 6, 17).unwrap();
        let ComparisonRanges { current, previous } = comparison_ranges(end, 7).unwrap();
        assert_eq!(current.start.to_string(), "2026-06-11");
        assert_eq!(current.end, end);
        assert_eq!(previous.end.to_string(), "2026-06-10");
        assert_eq!(previous.start.to_string(), "2026-06-04");
        assert_eq!(current.start.until(current.end).unwrap().get_days(), 6);
        assert_eq!(previous.start.until(previous.end).unwrap().get_days(), 6);
        assert!(comparison_ranges(end, 8).is_err());
    }

    #[test]
    fn daily_summary_period_reports_the_inclusive_range() {
        assert_eq!(
            requested_period("daily_summaries", Some("2026-12-07"), None, 7),
            "2026-12-01..2026-12-07"
        );
    }

    #[test]
    fn single_day_demo_fixture_uses_the_requested_local_date() {
        for name in ["daily_summary", "sleep"] {
            let response = demo_response_for_date(name, "2026-12-15").unwrap();
            assert_eq!(response["date"], "2026-12-15");
            assert_eq!(response["demo"], true);
        }
    }

    #[test]
    fn weekly_report_demo_matches_published_synthetic_example() {
        let end = Date::new(2026, 6, 17).unwrap();
        let records = synthetic_daily_summaries(end, 14);
        let report = weekly_report(&records, end).unwrap();
        assert_eq!(report["current_period"]["start_date"], "2026-06-11");
        assert_eq!(report["previous_period"]["end_date"], "2026-06-10");
        assert_eq!(report["metrics"]["steps"]["current"]["mean"], 6600.0);
        assert_eq!(report["metrics"]["steps"]["current"]["sample_count"], 7);
        assert_eq!(report["metrics"]["steps"]["previous"]["mean"], 8000.0);
        assert_eq!(
            report["metrics"]["steps"]["change"]["current_minus_previous"],
            -1400.0
        );
    }
}
