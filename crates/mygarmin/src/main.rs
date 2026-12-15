use chrono::Utc;
use chrono_tz::Tz;
use clap::{Parser, Subcommand};
use rmcp::schemars::JsonSchema;
use rmcp::{
    ErrorData as McpError, ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::sync::Mutex;

mod garmin;
use garmin::{Garmin, endpoint, parse_date};

#[derive(Debug, thiserror::Error)]
pub(crate) enum AppError {
    #[error("{0}")]
    Message(String),
    #[error("file operation failed: {0}")]
    Io(#[from] io::Error),
    #[error("Garmin request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("invalid JSON response from Garmin")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Serialize, Deserialize)]
struct Config {
    #[serde(default = "default_timezone")]
    timezone: String,
    #[serde(default = "default_units")]
    units: String,
}

fn default_timezone() -> String {
    "UTC".into()
}
fn default_units() -> String {
    "metric".into()
}

fn config_path() -> PathBuf {
    if let Ok(path) = env::var("MYGARMIN_CONFIG") {
        return PathBuf::from(path);
    }
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".config/mygarmin/config.json")
}

pub(crate) fn current_date() -> String {
    let timezone = env::var("MYGARMIN_TIMEZONE").ok().or_else(|| {
        fs::read(config_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|config| {
                config
                    .get("timezone")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
    });
    timezone
        .and_then(|timezone| timezone.parse::<Tz>().ok())
        .map(|timezone| Utc::now().with_timezone(&timezone).date_naive())
        .unwrap_or_else(|| Utc::now().date_naive())
        .to_string()
}

fn load_config() -> Result<Config, AppError> {
    let path = config_path();
    let bytes = fs::read(&path).map_err(|e| {
        AppError::Message(format!(
            "Cannot read {}. Run `mygarmin init` first. ({e})",
            path.display()
        ))
    })?;
    let config: Config = serde_json::from_slice(&bytes)?;
    if config.timezone.parse::<Tz>().is_err() {
        return Err(AppError::Message(
            "Configured timezone must be a valid IANA timezone such as Europe/London or UTC."
                .into(),
        ));
    }
    if !matches!(config.units.as_str(), "metric" | "imperial") {
        return Err(AppError::Message(
            "Configured units must be `metric` or `imperial`.".into(),
        ));
    }
    Ok(config)
}

fn save_config(path: &Path, config: &Config) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true).mode(0o700);
            builder.create(parent)?;
        }
        #[cfg(not(unix))]
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(config)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            AppError::Message("Configuration path must have a valid file name.".into())
        })?;
    let temporary_path = path.with_file_name(format!(".{file_name}.{}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary_path)?;
    use std::io::Write as _;
    if let Err(error) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
        let _ = fs::remove_file(&temporary_path);
        return Err(AppError::Io(error));
    }
    drop(file);
    if let Err(error) = fs::rename(&temporary_path, path) {
        let _ = fs::remove_file(&temporary_path);
        return Err(AppError::Io(error));
    }
    if let Some(parent) = path.parent()
        && let Ok(directory) = fs::File::open(parent)
    {
        let _ = directory.sync_all();
    }
    Ok(())
}

fn credential_entry() -> Result<keyring::Entry, AppError> {
    keyring::Entry::new("mygarmin", "garmin-personal-api-key")
        .map_err(|_| AppError::Message("The operating system credential store is unavailable. Configure a protected secret file for headless deployments.".into()))
}

fn load_api_key() -> Result<SecretString, AppError> {
    if let Some(path) = env::var_os("MYGARMIN_API_KEY_FILE") {
        let path = PathBuf::from(path);
        let metadata = fs::symlink_metadata(&path)
            .map_err(|_| AppError::Message("Cannot access the configured secret file.".into()))?;
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(AppError::Message(
                "The API key secret path must be a regular file, not a symlink.".into(),
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o077 != 0 {
                return Err(AppError::Message("The API key secret file must not be accessible by group or other users (chmod 600).".into()));
            }
        }
        let key = fs::read_to_string(path).map_err(|_| {
            AppError::Message("Cannot read the configured API key secret file.".into())
        })?;
        let key = key.trim().to_owned();
        if key.is_empty() {
            return Err(AppError::Message(
                "The configured API key secret file is empty.".into(),
            ));
        }
        return Ok(SecretString::from(key));
    }
    credential_entry()?.get_password()
        .map(SecretString::from)
        .map_err(|_| AppError::Message("Garmin credentials are not available in the operating system keychain. Run `mygarmin auth login`.".into()))
}

fn store_api_key(key: &str) -> Result<(), AppError> {
    credential_entry()?.set_password(key).map_err(|_| {
        AppError::Message(
            "Could not save the API key in the operating system credential store.".into(),
        )
    })
}

fn capabilities() -> Value {
    json!({"provider":"Garmin Connect Personal API","read_only":true,"official_swagger":"https://developer.garmin.com/gc-developer-program/personal/swagger-docs/","implemented":["daily summary","sleep","activity search","activity details"],"documented_but_not_implemented":["steps range","stress range","HRV daily and range","Body Battery","daily heart rate","heart-rate zones","weight","hydration","fitness age","profile settings","wellness activity summaries","activity FIT download","activity workouts","goals","menstrual health"],"not_asserted_as_available":["training readiness","training status","training calendar","training plans","race predictions","strength sets","activity time-series streams"]})
}

#[derive(Parser)]
#[command(
    name = "mygarmin",
    version,
    about = "Your Garmin data. Your infrastructure. Your assistant."
)]
struct Cli {
    #[command(subcommand)]
    command: CommandKind,
}

#[derive(Subcommand)]
enum CommandKind {
    Init,
    Demo,
    Doctor,
    Capabilities,
    Today {
        #[arg(long)]
        json: bool,
    },
    Sleep {
        #[arg(long)]
        date: Option<String>,
        #[arg(long)]
        json: bool,
    },
    Activities {
        #[arg(long, default_value_t = 7)]
        days: u16,
        #[arg(long)]
        json: bool,
    },
    Auth {
        #[command(subcommand)]
        command: AuthCommand,
    },
    Serve {
        #[arg(long, conflicts_with = "http")]
        stdio: bool,
        #[arg(long)]
        http: bool,
    },
    Cache {
        #[command(subcommand)]
        command: CacheCommand,
    },
}
#[derive(Subcommand)]
enum AuthCommand {
    Login,
    Status,
    Rotate,
    Logout,
}
#[derive(Subcommand)]
enum CacheCommand {
    Status,
    Purge,
}

#[tokio::main]
async fn main() {
    if let Err(err) = run().await {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), AppError> {
    let cli = Cli::parse();
    match cli.command {
        CommandKind::Init => {
            println!(
                "Garmin Connect Personal API key setup\n\nCreate your key at: https://connect.garmin.com/modern/settings/personal-api-key\nGarmin shows the key once. Keep it private; MyGarmin stores it in the operating system credential store."
            );
            return auth_login().await;
        }
        CommandKind::Demo => {
            println!("{}", serde_json::to_string_pretty(&demo_daily())?);
        }
        CommandKind::Doctor => {
            let cfg = load_config()?;
            let client = Garmin::new(load_api_key()?)?;
            client
                .get("/userprofile-service/userprofile/settings", &[])
                .await?;
            println!(
                "Configuration: OK\nGarmin authentication and profile request: OK\nTimezone: {}\nUnits: {}\nStorage: no health-data cache enabled",
                cfg.timezone, cfg.units
            );
        }
        CommandKind::Capabilities => {
            println!("{}", serde_json::to_string_pretty(&capabilities())?);
        }
        CommandKind::Today { json: as_json } => {
            print_query("daily_summary", None, None, 1, as_json).await?
        }
        CommandKind::Sleep {
            date,
            json: as_json,
        } => print_query("sleep", Some(parse_date(date)?), None, 1, as_json).await?,
        CommandKind::Activities {
            days,
            json: as_json,
        } => {
            if days == 0 || days > 90 {
                return Err(AppError::Message("--days must be between 1 and 90.".into()));
            }
            print_query("activities", None, None, days, as_json).await?
        }
        CommandKind::Auth { command } => match command {
            AuthCommand::Login | AuthCommand::Rotate => return auth_login().await,
            AuthCommand::Status => {
                let _cfg = load_config()?;
                let client = Garmin::new(load_api_key()?)?;
                client
                    .get("/userprofile-service/userprofile/settings", &[])
                    .await?;
                println!("Authenticated. API key is active.");
            }
            AuthCommand::Logout => {
                let path = config_path();
                if path.exists() {
                    fs::remove_file(&path)?;
                }
                if env::var_os("MYGARMIN_API_KEY_FILE").is_some() {
                    println!(
                        "Local preferences removed. The API key file was left in place; remove the configured secret file yourself."
                    );
                } else {
                    if let Ok(entry) = credential_entry() {
                        let _ = entry.delete_credential();
                    }
                    println!(
                        "Local Garmin credential and preferences removed. This does not revoke the key in Garmin Connect."
                    );
                }
            }
        },
        CommandKind::Serve { http, .. } => {
            if http {
                return Err(AppError::Message("Only the local stdio transport is available in this build. Remote HTTP needs a configured OAuth 2.1 provider.".into()));
            }
            return serve_stdio().await;
        }
        CommandKind::Cache { command } => match command {
            CacheCommand::Status => println!("No health data is persisted."),
            CacheCommand::Purge => println!("No health-data cache exists."),
        },
    }
    Ok(())
}

async fn auth_login() -> Result<(), AppError> {
    let key =
        rpassword::prompt_password("Garmin Personal API key (hidden): ").map_err(AppError::from)?;
    if key.trim().is_empty() {
        return Err(AppError::Message("API key cannot be empty.".into()));
    }
    let key = SecretString::from(key.trim().to_owned());
    let client = Garmin::new(key.clone())?;
    client
        .get("/userprofile-service/userprofile/settings", &[])
        .await?;
    let path = config_path();
    store_api_key(key.expose_secret())?;
    save_config(
        &path,
        &Config {
            timezone: default_timezone(),
            units: default_units(),
        },
    )?;
    println!(
        "Garmin authentication verified. API key saved to the operating system credential store; preferences saved at {}.",
        path.display()
    );
    Ok(())
}

async fn print_query(
    name: &str,
    date: Option<String>,
    id: Option<String>,
    days: u16,
    as_json: bool,
) -> Result<(), AppError> {
    let _cfg = load_config()?;
    let client = Garmin::new(load_api_key()?)?;
    let mut data = endpoint(&client, name, date.as_deref(), id.as_deref(), days).await?;
    if name == "activity" || name == "activities" {
        redact_location_in_place(&mut data);
    }
    let output = response_envelope(
        requested_period(name, date.as_deref(), id.as_deref(), days),
        data,
        false,
    );
    if as_json {
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!(
            "Garmin Connect Personal API\n{}",
            serde_json::to_string_pretty(&output)?
        );
    }
    Ok(())
}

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

fn requested_period(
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

fn response_envelope(period: String, data: Value, demo: bool) -> Value {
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

async fn serve_stdio() -> Result<(), AppError> {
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

fn demo_daily() -> Value {
    json!({"demo":true,"date":"2026-06-17","steps":8421,"distanceMeters":6230,"activeCalories":487,"restingCalories":1680,"restingHeartRateBpm":54,"stressAverage":27,"bodyBattery":{"charged":61,"drained":38},"source":"synthetic demo data"})
}

fn redact_location_in_place(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|key, _| {
                let key = key.to_ascii_lowercase();
                !(key.contains("latitude")
                    || key.contains("longitude")
                    || key == "lat"
                    || key == "lon"
                    || key.contains("coordinate")
                    || key.contains("gps")
                    || key.contains("route")
                    || key.contains("polyline")
                    || key.contains("position")
                    || key.contains("deviceid")
                    || key.contains("deviceuuid")
                    || key.contains("serialnumber")
                    || key.contains("macaddress"))
            });
            for child in map.values_mut() {
                redact_location_in_place(child);
            }
        }
        Value::Array(items) => {
            for child in items {
                redact_location_in_place(child);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_iso_date_and_rejects_ambiguous_date() {
        assert_eq!(parse_date(Some("2026-12-14".into())).unwrap(), "2026-12-14");
        assert!(parse_date(Some("12/14/2026".into())).is_err());
    }

    #[test]
    fn demo_fixture_is_identified_as_synthetic() {
        assert_eq!(demo_daily()["demo"], true);
        assert_eq!(demo_daily()["source"], "synthetic demo data");
    }

    #[test]
    fn location_redaction_walks_nested_objects_and_arrays() {
        let mut data = json!({"activity":{"latitude":40.0,"longitude":-90.0,"distance":5},"samples":[{"positionLat":10,"heartRate":120}],"routePolyline":"private"});
        redact_location_in_place(&mut data);
        assert!(data.pointer("/activity/latitude").is_none());
        assert!(data.pointer("/activity/longitude").is_none());
        assert!(data.pointer("/samples/0/positionLat").is_none());
        assert!(data.get("routePolyline").is_none());
        assert_eq!(data.pointer("/activity/distance"), Some(&json!(5)));
    }

    #[test]
    fn capability_payload_does_not_claim_unimplemented_support() {
        assert!(
            capabilities()["implemented"]
                .as_array()
                .unwrap()
                .contains(&json!("sleep"))
        );
        assert!(
            capabilities()["not_asserted_as_available"]
                .as_array()
                .unwrap()
                .contains(&json!("training readiness"))
        );
    }
}
