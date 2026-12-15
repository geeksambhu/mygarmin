use crate::garmin::parse_date;
use crate::{
    AppError, Garmin, capabilities, current_date, demo_daily, endpoint, load_api_key, load_config,
    redact_location_in_place,
};
use chrono::Utc;
use rmcp::schemars::JsonSchema;
use rmcp::{
    ErrorData as McpError, ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{env, sync::Arc};
use tokio::sync::Mutex;

#[derive(Debug, Clone)]
struct MyGarmin {
    tool_router: ToolRouter<Self>,
    client: Arc<Mutex<Option<Arc<Garmin>>>>,
}

impl MyGarmin {
    fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
            client: Arc::new(Mutex::new(None)),
        }
    }

    async fn client(&self) -> Result<Arc<Garmin>, AppError> {
        let mut client = self.client.lock().await;
        if client.is_none() {
            let _ = load_config()?;
            *client = Some(Arc::new(Garmin::new(load_api_key()?)?));
        }
        Ok(Arc::clone(client.as_ref().expect("client initialized")))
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
struct ActivityListArgs {
    /// Number of previous calendar days to include, from 1 through 90.
    days: Option<u16>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct ActivityArgs {
    /// Numeric Garmin activity identifier.
    activity_id: String,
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
        tool_result(self, "daily_summary", Some(&date), None, 1).await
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
        tool_result(self, "sleep", Some(&date), None, 1).await
    }

    #[tool(
        name = "get_activities",
        description = "List up to 20 Garmin activities from the previous 1 to 90 calendar days. Location fields are omitted.",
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
        tool_result(self, "activities", None, None, days).await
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
        tool_result(self, "activity", None, Some(&args.activity_id), 1).await
    }
}

fn mcp_error(error: AppError) -> McpError {
    McpError::internal_error(error.to_string(), None)
}

async fn tool_result(
    server: &MyGarmin,
    name: &str,
    date: Option<&str>,
    activity_id: Option<&str>,
    days: u16,
) -> Result<CallToolResult, McpError> {
    let demo = env::var("MYGARMIN_DEMO").as_deref() == Ok("1");
    let data = if demo {
        demo_response(name)
            .ok_or_else(|| McpError::invalid_params("This tool has no demo fixture", None))?
    } else {
        let client = server.client().await.map_err(mcp_error)?;
        let mut value = endpoint(&client, name, date, activity_id, days)
            .await
            .map_err(mcp_error)?;
        if name == "activity" || name == "activities" {
            redact_location_in_place(&mut value);
        }
        value
    };
    Ok(CallToolResult::structured(response_envelope(
        requested_period(name, date, activity_id, days),
        data,
        demo,
    )))
}

pub(crate) fn requested_period(
    name: &str,
    date: Option<&str>,
    activity_id: Option<&str>,
    days: u16,
) -> String {
    match name {
        "daily_summary" | "sleep" => date.map(str::to_owned).unwrap_or_else(current_date),
        "activities" => format!("last_{days}_calendar_days"),
        "activity" => format!("activity:{}", activity_id.unwrap_or("unknown")),
        _ => "not_applicable".into(),
    }
}

pub(crate) fn response_envelope(period: String, data: Value, demo: bool) -> Value {
    json!({
        "requested_period": period,
        "source": if demo { "synthetic demonstration data" } else { "Garmin Connect Personal API" },
        "retrieved_at_utc": Utc::now().to_rfc3339(),
        "freshness": if demo { "synthetic" } else { "retrieved now; Garmin source synchronization age is not reported by this endpoint" },
        "classification": "Garmin-reported values; unnormalized API response",
        "coverage": null,
        "warnings": ["Available fields depend on the Garmin account, device, and synchronization state."],
        "demo": demo,
        "data": data
    })
}

fn demo_response(name: &str) -> Option<Value> {
    Some(match name {
        "daily_summary" => demo_daily(),
        "sleep" => {
            json!({"demo":true,"date":"2026-06-17","sleepDurationSeconds":27900,"sleepScore":82,"stages":{"deepSeconds":5400,"lightSeconds":14400,"remSeconds":6000,"awakeSeconds":1200},"source":"synthetic demo data"})
        }
        "activities" => {
            json!({"demo":true,"activities":[{"activityId":"9001001","activityType":"running","distanceMeters":5000,"durationSeconds":1530,"averageHeartRateBpm":148}],"source":"synthetic demo data"})
        }
        "activity" => {
            json!({"demo":true,"activityId":"9001001","activityType":"running","distanceMeters":5000,"durationSeconds":1530,"averageHeartRateBpm":148,"source":"synthetic demo data"})
        }
        _ => return None,
    })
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
