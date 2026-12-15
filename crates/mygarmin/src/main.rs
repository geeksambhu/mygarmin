use clap::{Parser, Subcommand, ValueEnum};
use garmin_client::{ActivitySearch, GarminError};
use jiff::{Timestamp, ToSpan, civil::Date, tz::TimeZone};
use mygarmin_storage::{Cache, CacheError};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    env, fs, io,
    io::IsTerminal,
    path::{Path, PathBuf},
};

mod analytics;
mod http;
mod mcp;
use analytics::{DailyMetric, summarize};
pub(crate) use garmin_client::Garmin;

#[derive(Debug, thiserror::Error)]
pub(crate) enum AppError {
    #[error("{0}")]
    Message(String),
    #[error("file operation failed: {0}")]
    Io(#[from] io::Error),
    #[error("invalid JSON response from Garmin")]
    Json(#[from] serde_json::Error),
    #[error("Garmin client failed: {0}")]
    Garmin(#[from] GarminError),
    #[error("local cache failed: {0}")]
    Cache(#[from] CacheError),
}

#[derive(Debug, Serialize, Deserialize)]
struct Config {
    #[serde(default = "default_timezone")]
    timezone: String,
    #[serde(default = "default_units")]
    units: String,
    #[serde(default)]
    cache_enabled: bool,
    #[serde(default)]
    athlete_profile: Option<AthleteProfile>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TrainingFocus {
    Endurance,
    Strength,
    Hybrid,
    RunningPerformance,
    Recovery,
}

impl TrainingFocus {
    fn parse(value: &str) -> Result<Option<Self>, AppError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" => Ok(None),
            "endurance" => Ok(Some(Self::Endurance)),
            "strength" => Ok(Some(Self::Strength)),
            "hybrid" => Ok(Some(Self::Hybrid)),
            "running_performance" => Ok(Some(Self::RunningPerformance)),
            "recovery" => Ok(Some(Self::Recovery)),
            _ => Err(AppError::Message(
                "Training focus must be endurance, strength, hybrid, running_performance, or recovery.".into(),
            )),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Endurance => "endurance",
            Self::Strength => "strength",
            Self::Hybrid => "hybrid",
            Self::RunningPerformance => "running_performance",
            Self::Recovery => "recovery",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AthleteProfile {
    #[serde(default)]
    training_focus: Option<TrainingFocus>,
    #[serde(default)]
    weekly_running_goal_km: Option<u16>,
    #[serde(default)]
    weekly_training_sessions_goal: Option<u8>,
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

fn cache_key_path() -> PathBuf {
    if let Some(path) = env::var_os("MYGARMIN_CACHE_KEY_FILE") {
        return PathBuf::from(path);
    }
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".config/mygarmin/secrets/cache-encryption.key")
}

fn cache_database_path() -> PathBuf {
    if let Some(path) = env::var_os("MYGARMIN_CACHE_FILE") {
        return PathBuf::from(path);
    }
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".local/share/mygarmin/cache.sqlite")
}

fn read_cache_key() -> Result<zeroize::Zeroizing<[u8; 32]>, AppError> {
    let path = cache_key_path();
    let metadata = fs::symlink_metadata(&path).map_err(|_| {
        AppError::Message("Encrypted cache key is missing. Run `mygarmin cache enable`.".into())
    })?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::Message(
            "Cache key path must be a regular file, not a symlink.".into(),
        ));
    }
    if metadata.len() != 32 {
        return Err(AppError::Message(
            "Cache key file must contain exactly 32 random bytes.".into(),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(AppError::Message(
                "Cache key file permissions must be 600 or stricter.".into(),
            ));
        }
    }
    let bytes = zeroize::Zeroizing::new(fs::read(path)?);
    let key = <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| {
        AppError::Message("Cache key file must contain exactly 32 random bytes.".into())
    })?;
    Ok(zeroize::Zeroizing::new(key))
}

fn ensure_cache_key() -> Result<(), AppError> {
    if fs::symlink_metadata(cache_key_path()).is_ok() {
        let _ = read_cache_key()?;
        return Ok(());
    }
    let path = cache_key_path();
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        if !parent.exists() {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true).mode(0o700);
            builder.create(parent)?;
        }
    }
    #[cfg(not(unix))]
    fs::create_dir_all(parent)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let metadata = fs::symlink_metadata(parent)?;
        if metadata.file_type().is_symlink()
            || !metadata.is_dir()
            || metadata.permissions().mode() & 0o077 != 0
        {
            return Err(AppError::Message(
                "Cache key directory must be a private, non-symlink directory (mode 700).".into(),
            ));
        }
    }
    let key = Cache::generate_master_key()?;
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    use std::io::Write as _;
    if let Err(error) = file.write_all(&key[..]).and_then(|()| file.sync_all()) {
        let _ = fs::remove_file(&temporary);
        return Err(AppError::Io(error));
    }
    drop(file);
    if let Err(error) = fs::hard_link(&temporary, &path) {
        let _ = fs::remove_file(&temporary);
        if fs::symlink_metadata(&path).is_ok() {
            let _ = read_cache_key()?;
            return Ok(());
        }
        return Err(AppError::Io(error));
    }
    fs::remove_file(&temporary)?;
    if let Ok(directory) = fs::File::open(parent) {
        let _ = directory.sync_all();
    }
    Ok(())
}

pub(crate) fn load_cache() -> Result<Cache, AppError> {
    let key = read_cache_key()?;
    Ok(Cache::open(&cache_database_path(), &key[..])?)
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
    let now = Timestamp::now();
    timezone
        .and_then(|timezone| now.in_tz(&timezone).ok())
        .map(|date| date.date().to_string())
        .unwrap_or_else(|| {
            now.in_tz("UTC")
                .expect("UTC timezone is built in")
                .date()
                .to_string()
        })
}

pub(crate) fn parse_date(value: Option<String>) -> Result<String, AppError> {
    let date = value.unwrap_or_else(current_date);
    Date::strptime("%Y-%m-%d", &date)
        .map_err(|_| AppError::Message("Date must use YYYY-MM-DD.".into()))?;
    Ok(date)
}

pub(crate) fn load_config() -> Result<Config, AppError> {
    let path = config_path();
    let bytes = read_config_file(&path)?;
    parse_config(&bytes)
}

fn read_config_file(path: &Path) -> Result<Vec<u8>, AppError> {
    let metadata = fs::symlink_metadata(path).map_err(|_| {
        AppError::Message(
            "Cannot read the MyGarmin configuration. Run `mygarmin init` and check file permissions.".into(),
        )
    })?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::Message(
            "The MyGarmin configuration must be a regular file, not a symlink.".into(),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(AppError::Message(
                "The MyGarmin configuration must be private (chmod 600).".into(),
            ));
        }
    }
    fs::read(path).map_err(|_| {
        AppError::Message(
            "Cannot read the MyGarmin configuration. Run `mygarmin init` and check file permissions.".into(),
        )
    })
}

fn parse_config(bytes: &[u8]) -> Result<Config, AppError> {
    let config: Config = serde_json::from_slice(bytes).map_err(|_| {
        AppError::Message(
            "The MyGarmin configuration is invalid JSON. Run `mygarmin init` to rebuild it.".into(),
        )
    })?;
    if TimeZone::get(&config.timezone).is_err() {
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
    if config
        .athlete_profile
        .as_ref()
        .and_then(|profile| profile.weekly_running_goal_km)
        .is_some_and(|goal| goal > 500)
    {
        return Err(AppError::Message(
            "Weekly running goal must be between 0 and 500 km.".into(),
        ));
    }
    if config
        .athlete_profile
        .as_ref()
        .and_then(|profile| profile.weekly_training_sessions_goal)
        .is_some_and(|goal| !(1..=14).contains(&goal))
    {
        return Err(AppError::Message(
            "Weekly training-session goal must be between 1 and 14.".into(),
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

#[cfg(not(target_os = "linux"))]
fn credential_entry() -> Result<keyring::Entry, AppError> {
    keyring::Entry::new("mygarmin", "garmin-personal-api-key")
        .map_err(|_| AppError::Message("The operating system credential store is unavailable. Configure a protected secret file for headless deployments.".into()))
}

pub(crate) fn load_api_key() -> Result<SecretString, AppError> {
    if let Some(path) = env::var_os("MYGARMIN_API_KEY_FILE") {
        let path = PathBuf::from(path);
        return read_protected_secret_file(&path, "Garmin API key");
    }
    #[cfg(target_os = "linux")]
    {
        Err(AppError::Message(
            "Linux uses a protected API-key file. Set MYGARMIN_API_KEY_FILE to a regular mode-0600 file.".into(),
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        credential_entry()?
            .get_password()
            .map(SecretString::from)
            .map_err(|_| AppError::Message("Garmin credentials are not available in the operating system keychain. Run `mygarmin auth login`.".into()))
    }
}

pub(crate) fn read_protected_secret_file(
    path: &Path,
    description: &str,
) -> Result<SecretString, AppError> {
    let metadata = fs::symlink_metadata(path).map_err(|_| {
        AppError::Message(format!(
            "Cannot access the configured {description} secret file."
        ))
    })?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::Message(format!(
            "The {description} secret path must be a regular file, not a symlink."
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(AppError::Message(format!(
                "The {description} secret file must not be accessible by group or other users (chmod 600)."
            )));
        }
    }
    let value = fs::read_to_string(path).map_err(|_| {
        AppError::Message(format!(
            "Cannot read the configured {description} secret file."
        ))
    })?;
    let value = value.trim().to_owned();
    if value.is_empty() {
        return Err(AppError::Message(format!(
            "The configured {description} secret file is empty."
        )));
    }
    Ok(SecretString::from(value))
}

fn store_api_key(key: &str) -> Result<(), AppError> {
    if let Some(path) = env::var_os("MYGARMIN_API_KEY_FILE") {
        return write_secret_file(Path::new(&path), key);
    }
    #[cfg(target_os = "linux")]
    {
        let _ = key;
        Err(AppError::Message(
            "Linux uses a protected API-key file. Set MYGARMIN_API_KEY_FILE before running `mygarmin auth login`.".into(),
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        credential_entry()?.set_password(key).map_err(|_| {
            AppError::Message(
                "Could not save the API key in the operating system credential store.".into(),
            )
        })
    }
}

fn write_secret_file(path: &Path, key: &str) -> Result<(), AppError> {
    if let Ok(metadata) = fs::symlink_metadata(path)
        && (!metadata.is_file() || metadata.file_type().is_symlink())
    {
        return Err(AppError::Message(
            "The configured API key path must be a regular file, not a symlink.".into(),
        ));
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            AppError::Message("API key file path must have a valid file name.".into())
        })?;
    let temporary_path = parent.join(format!(".{file_name}.{}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary_path)?;
    use std::io::Write as _;
    if let Err(error) = file
        .write_all(key.as_bytes())
        .and_then(|()| file.sync_all())
    {
        let _ = fs::remove_file(&temporary_path);
        return Err(AppError::Io(error));
    }
    drop(file);
    if let Err(error) = fs::rename(&temporary_path, path) {
        let _ = fs::remove_file(&temporary_path);
        return Err(AppError::Io(error));
    }
    #[cfg(unix)]
    if let Ok(directory) = fs::File::open(parent) {
        let _ = directory.sync_all();
    }
    Ok(())
}

pub(crate) fn capabilities() -> Value {
    json!({
        "provider": "Garmin Connect Personal API",
        "read_only": true,
        "official_swagger": "https://developer.garmin.com/gc-developer-program/personal/swagger-docs/",
        "implemented": [
            "daily summaries",
            "single-date user summary",
            "daily summary range (up to 90 days)",
            "locally derived daily trends (steps, movement distance, active calories, resting heart rate, stress, intensity minutes)",
            "adjacent equal-length period comparisons for those same seven daily fields",
            "seven-day report comparing adjacent weeks across those seven daily fields",
            "sleep",
            "sleep date-range summaries",
            "activity search",
            "activity details",
            "activity workout segments",
            "explicit local activity ZIP download (CLI only; requires --include-location and is never returned to assistants)",
            "activity type reference",
            "steps range",
            "stress range",
            "hydration range",
            "daily HRV summaries",
            "single-day HRV chart and readings",
            "Body Battery daily reports",
            "optional local athlete profile with training focus and weekly goals",
            "daily heart rate",
            "heart-rate zones",
            "weight measurements for bounded date ranges",
            "all individual weight entries for bounded date ranges",
            "effective weight goals",
            "fitness age",
            "VO2 max history",
            "SpO2 acclimation summary",
            "wellness activity summaries",
            "food logs",
            "menstrual-cycle summary and day view (explicitly requested tool only)"
        ],
        "not_exposed_for_privacy": [
            "profile settings; requested only for connection health and never returned to clients"
        ],
        "documented_but_not_implemented": [],
        "not_listed_in_reviewed_personal_api_swagger": [
            "personal records",
            "training status/load/readiness",
            "training calendar and plans",
            "race predictions",
            "independent activity time-series streams",
            "strength exercise sets"
        ],
        "local_analytics": {
            "supported": ["steps", "movement_distance_meters", "active_kilocalories", "resting_heart_rate_bpm", "average_stress_level", "moderate_intensity_minutes", "vigorous_intensity_minutes"],
            "periods_days": [7, 14, 28, 90],
            "period_comparison": "adjacent equal-length calendar windows; observed-day means only",
            "weekly_report": "latest seven calendar days versus preceding seven days; observed-day means only",
            "missing_values": "excluded from calculations and reported; never imputed as zero",
            "garmin_scores_recreated": false
        },
        "not_asserted_as_available": [
            "fields not recorded or not synchronized by a user's device",
            "Garmin source synchronization time for these read operations"
        ]
    })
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
        /// Zero-based page offset, capped at 10000.
        #[arg(long, default_value_t = 0)]
        offset: u16,
        /// Page size from 1 through 100.
        #[arg(long, default_value_t = 20)]
        limit: u8,
        #[arg(long)]
        activity_type: Option<String>,
        #[arg(long)]
        activity_sub_type: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Save Garmin's original activity ZIP, which may include precise route data.
    ExportActivity {
        /// Positive numeric Garmin activity identifier.
        activity_id: String,
        /// Required opt-in because the archive may contain precise location and device data.
        #[arg(long, required = true, action = clap::ArgAction::SetTrue)]
        include_location: bool,
        /// New output path; existing files are never overwritten.
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Query one allowlisted Garmin metric without opening an MCP client.
    Metric {
        #[arg(value_enum)]
        metric: MetricName,
        #[arg(long)]
        date: Option<String>,
        /// Number of calendar days for range metrics; locally capped at 90.
        #[arg(long)]
        days: Option<u16>,
        /// Garmin sport identifier; repeat for multiple values. Only valid with vo2-max.
        #[arg(long = "sport")]
        sports: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// Summarize an allowlisted Garmin daily measurement using local arithmetic.
    Trends {
        #[arg(value_enum)]
        metric: TrendMetricName,
        #[arg(long)]
        date: Option<String>,
        /// Inclusive window: 7, 14, 28, or 90 calendar days.
        #[arg(long, default_value_t = 28)]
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
        #[arg(long, default_value = "127.0.0.1:8787")]
        bind: std::net::SocketAddr,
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
    Enable,
    Disable,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
#[value(rename_all = "kebab-case")]
enum MetricName {
    DailySummaries,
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

#[derive(Debug, Clone, Copy, ValueEnum)]
#[value(rename_all = "kebab-case")]
enum TrendMetricName {
    Steps,
    MovementDistance,
    ActiveKilocalories,
    RestingHeartRate,
    AverageStressLevel,
    ModerateIntensityMinutes,
    VigorousIntensityMinutes,
}

impl TrendMetricName {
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

impl MetricName {
    fn as_str(self) -> &'static str {
        match self {
            Self::DailySummaries => "daily_summaries",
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

    fn max_days(self) -> u16 {
        match self {
            Self::DailySummaries => 90,
            Self::Steps | Self::Stress => 28,
            Self::Hydration | Self::BodyBattery => 31,
            Self::Hrv
            | Self::Weight
            | Self::WeightEntries
            | Self::Vo2Max
            | Self::SleepSummaries
            | Self::WellnessActivitySummaries
            | Self::EffectiveWeightGoals => 90,
            _ => 1,
        }
    }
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
                "Garmin Connect Personal API key setup\n\nSign in at https://connect.garmin.com/ and open Profile & Account → Settings → Personal API Key. Garmin shows the key once. Keep it private; MyGarmin stores it in the operating system credential store."
            );
            let config = prompt_preferences()?;
            return auth_login_with_config(config).await;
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
            let storage = if cfg.cache_enabled {
                let stats = load_cache()?.stats()?;
                format!(
                    "encrypted cache: OK ({} entries, {} encrypted bytes)",
                    stats.entries, stats.encrypted_bytes
                )
            } else {
                "no-persistence mode enabled".into()
            };
            println!(
                "Configuration: OK\nGarmin authentication and profile request: OK\nTimezone: {}\nUnits: {}\nStorage: {storage}",
                cfg.timezone, cfg.units
            );
        }
        CommandKind::Capabilities => {
            println!("{}", serde_json::to_string_pretty(&capabilities())?);
        }
        CommandKind::Today { json: as_json } => {
            print_query("daily_summary", None, None, 1, as_json, None, &[]).await?
        }
        CommandKind::Sleep {
            date,
            json: as_json,
        } => {
            print_query(
                "sleep",
                Some(parse_date(date)?),
                None,
                1,
                as_json,
                None,
                &[],
            )
            .await?
        }
        CommandKind::Activities {
            days,
            offset,
            limit,
            activity_type,
            activity_sub_type,
            json: as_json,
        } => {
            if days == 0 || days > 90 {
                return Err(AppError::Message("--days must be between 1 and 90.".into()));
            }
            let search = ActivitySearch::new(offset, limit, activity_type, activity_sub_type)?;
            print_query("activities", None, None, days, as_json, Some(search), &[]).await?
        }
        CommandKind::ExportActivity {
            activity_id,
            include_location,
            output,
        } => {
            if !include_location {
                return Err(AppError::Message(
                    "Activity archives may contain precise location. Re-run with `--include-location` to confirm the local export.".into(),
                ));
            }
            let output =
                output.unwrap_or_else(|| PathBuf::from(format!("activity-{activity_id}.zip")));
            if output == Path::new("-") {
                return Err(AppError::Message(
                    "Activity archives cannot be written to standard output.".into(),
                ));
            }
            let archive = Garmin::new(load_api_key()?)?
                .download_activity_file(&activity_id)
                .await?;
            save_activity_archive(&output, &archive)?;
            println!(
                "Saved {bytes} bytes to {}. The Garmin ZIP may contain precise GPS and device data.",
                output.display(),
                bytes = archive.len()
            );
        }
        CommandKind::Metric {
            metric,
            date,
            days,
            sports,
            json: as_json,
        } => {
            if env::var("MYGARMIN_DEMO").as_deref() == Ok("1") && !sports.is_empty() {
                return Err(AppError::Message(
                    "--sport filtering is not simulated in demo mode; unset MYGARMIN_DEMO for Garmin data.".into(),
                ));
            }
            if !sports.is_empty() && !matches!(metric, MetricName::Vo2Max) {
                return Err(AppError::Message(
                    "--sport is only valid with --metric vo2-max.".into(),
                ));
            }
            let maximum = metric.max_days();
            let days = match days {
                Some(_) if maximum == 1 => {
                    return Err(AppError::Message(
                        "--days is only valid for a range metric.".into(),
                    ));
                }
                Some(days) => days,
                None if maximum == 1 => 1,
                None => 7,
            };
            if days == 0 || days > maximum {
                return Err(AppError::Message(format!(
                    "--days must be between 1 and {maximum} for {}.",
                    metric.as_str()
                )));
            }
            print_query(
                metric.as_str(),
                Some(parse_date(date)?),
                None,
                days,
                as_json,
                None,
                &sports,
            )
            .await?
        }
        CommandKind::Trends {
            metric,
            date,
            days,
            json: as_json,
        } => {
            if !matches!(days, 7 | 14 | 28 | 90) {
                return Err(AppError::Message(
                    "--days must be one of 7, 14, 28, or 90.".into(),
                ));
            }
            let end_date = parse_date(date)?;
            let end = Date::strptime("%Y-%m-%d", &end_date)
                .map_err(|_| AppError::Message("Date must use YYYY-MM-DD.".into()))?;
            let start = end
                .checked_sub(i64::from(days - 1).days())
                .map_err(|_| AppError::Message("Date range is outside supported range.".into()))?;
            let demo = env::var("MYGARMIN_DEMO").as_deref() == Ok("1");
            let (records, cache_info) = if demo {
                (
                    mcp::synthetic_daily_summaries(end, days),
                    mcp::CacheInfo {
                        enabled: false,
                        hit: false,
                        retrieved_at: Timestamp::now().to_string(),
                    },
                )
            } else {
                let config = load_config()?;
                mcp::query_for_cli(
                    "daily_summaries",
                    &end_date,
                    None,
                    days,
                    None,
                    &[],
                    config.cache_enabled,
                )
                .await?
            };
            let analytics = summarize(&records, metric.metric(), start, end);
            let mut output = json!({
                "requested_period": {"start_date": start.to_string(), "end_date": end.to_string()},
                "source": if demo { "synthetic demonstration data" } else { "Garmin Connect Personal API" },
                "retrieved_at_utc": cache_info.retrieved_at.clone(),
                "classification": if demo { "Synthetic derived example; not a Garmin API response" } else { "Locally derived from Garmin-reported daily fields" },
                "demo": demo,
                "analytics": analytics
            });
            mcp::annotate_cache(&mut output, cache_info);
            if as_json {
                println!("{}", serde_json::to_string_pretty(&output)?);
            } else {
                if demo {
                    println!("DEMO DATA — synthetic values, not Garmin records.");
                }
                print_trend(&output["analytics"]);
            }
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
                if env::var_os("MYGARMIN_API_KEY_FILE").is_some() {
                    let path = config_path();
                    if path.exists() {
                        fs::remove_file(&path)?;
                    }
                    println!(
                        "Local preferences removed. The API key file was left in place; remove the configured secret file yourself."
                    );
                } else {
                    #[cfg(target_os = "linux")]
                    {
                        return Err(AppError::Message(
                            "Linux API keys use MYGARMIN_API_KEY_FILE; remove the protected file yourself.".into(),
                        ));
                    }
                    #[cfg(not(target_os = "linux"))]
                    {
                        let entry = credential_entry()?;
                        match entry.delete_credential() {
                            Ok(()) | Err(keyring::Error::NoEntry) => {}
                            Err(_) => {
                                return Err(AppError::Message(
                                "Could not remove the Garmin credential from the operating system credential store.".into(),
                            ));
                            }
                        }
                        let path = config_path();
                        if path.exists() {
                            fs::remove_file(&path)?;
                        }
                        println!(
                            "Local Garmin credential and preferences removed. This does not revoke the key in Garmin Connect."
                        );
                    }
                }
            }
        },
        CommandKind::Serve { http, bind, .. } => {
            if http {
                return crate::http::serve(bind).await;
            }
            return mcp::serve_stdio().await;
        }
        CommandKind::Cache { command } => match command {
            CacheCommand::Status => {
                let config = load_config()?;
                if config.cache_enabled {
                    let stats = load_cache()?.stats()?;
                    println!(
                        "Encrypted cache enabled: {} entries, {} encrypted bytes.",
                        stats.entries, stats.encrypted_bytes
                    );
                } else {
                    println!("Encrypted cache is disabled; no health data is persisted.");
                }
            }
            CacheCommand::Purge => {
                let config = load_config()?;
                if config.cache_enabled {
                    let removed = load_cache()?.purge_all()?;
                    println!("Purged {removed} encrypted cache entries.");
                } else {
                    println!("Encrypted cache is disabled; no health data is persisted.");
                }
            }
            CacheCommand::Enable => {
                let mut config = load_config()?;
                ensure_cache_key()?;
                config.cache_enabled = true;
                save_config(&config_path(), &config)?;
                let _ = load_cache()?;
                println!("Encrypted local cache enabled.");
            }
            CacheCommand::Disable => {
                let mut config = load_config()?;
                if config.cache_enabled {
                    let removed = load_cache()?.purge_all()?;
                    config.cache_enabled = false;
                    save_config(&config_path(), &config)?;
                    println!("Encrypted local cache disabled; purged {removed} entries.");
                } else {
                    println!("Encrypted cache is already disabled.");
                }
            }
        },
    }
    Ok(())
}

fn print_trend(analytics: &Value) {
    let metric = analytics["metric"].as_str().unwrap_or("metric");
    let unit = analytics["unit"].as_str().unwrap_or("unknown unit");
    let sample_count = analytics["sample_count"].as_u64().unwrap_or(0);
    let expected_days = analytics["expected_days"].as_u64().unwrap_or(0);
    let mean = analytics["mean"]
        .as_f64()
        .map(|value| format!("{value:.1} {unit}"))
        .unwrap_or_else(|| "unavailable (no observations)".into());
    println!("{metric}: {mean}");
    println!("Observed {sample_count} of {expected_days} requested days.");
    if let Some(delta) = analytics["second_half_minus_first_half"].as_f64() {
        println!("Second half minus first half: {delta:.1} {unit}");
    }
    if let Some(percent) = analytics["second_half_percent_change"].as_f64() {
        println!("Second-half change: {percent:+.1}%");
    }
    if let Some(warnings) = analytics["warnings"].as_array() {
        for warning in warnings.iter().filter_map(Value::as_str) {
            println!("Warning: {warning}");
        }
    }
}

async fn auth_login() -> Result<(), AppError> {
    let config = if config_path().exists() {
        load_config()?
    } else {
        Config {
            timezone: default_timezone(),
            units: default_units(),
            cache_enabled: false,
            athlete_profile: None,
        }
    };
    auth_login_with_config(config).await
}

fn prompt_preferences() -> Result<Config, AppError> {
    if !io::stdin().is_terminal() {
        return Err(AppError::Message(
            "Run `mygarmin init` in a private interactive terminal. Use `mygarmin auth login` for credential rotation.".into(),
        ));
    }
    let timezone = prompt_setting("IANA timezone", &default_timezone())?;
    if TimeZone::get(&timezone).is_err() {
        return Err(AppError::Message(
            "Timezone must be a valid IANA timezone such as America/Chicago or UTC.".into(),
        ));
    }
    let units = prompt_setting("Units (metric or imperial)", &default_units())?;
    if !matches!(units.as_str(), "metric" | "imperial") {
        return Err(AppError::Message(
            "Units must be `metric` or `imperial`.".into(),
        ));
    }
    let training_focus = TrainingFocus::parse(&prompt_setting(
        "Optional training focus (endurance, strength, hybrid, running_performance, recovery)",
        "",
    )?)?;
    let weekly_running_goal_km = parse_optional_goal(
        &prompt_setting("Optional weekly running goal in kilometers (0-500)", "")?,
        "Weekly running goal must be a whole number from 0 to 500 km.",
    )?;
    let weekly_training_sessions_goal = parse_optional_goal(
        &prompt_setting("Optional weekly training-session goal (1-14)", "")?,
        "Weekly training-session goal must be a whole number from 1 to 14.",
    )?;
    if weekly_running_goal_km.is_some_and(|goal| goal > 500) {
        return Err(AppError::Message(
            "Weekly running goal must be between 0 and 500 km.".into(),
        ));
    }
    if weekly_training_sessions_goal.is_some_and(|goal| !(1..=14).contains(&goal)) {
        return Err(AppError::Message(
            "Weekly training-session goal must be between 1 and 14.".into(),
        ));
    }
    let cache_enabled = prompt_setting("Enable encrypted local cache (yes/no)", "yes")?;
    let cache_enabled = match cache_enabled.to_ascii_lowercase().as_str() {
        "yes" | "y" => true,
        "no" | "n" => false,
        _ => {
            return Err(AppError::Message(
                "Choose `yes` or `no` for encrypted local caching.".into(),
            ));
        }
    };
    Ok(Config {
        timezone,
        units,
        cache_enabled,
        athlete_profile: (training_focus.is_some()
            || weekly_running_goal_km.is_some()
            || weekly_training_sessions_goal.is_some())
        .then_some(AthleteProfile {
            training_focus,
            weekly_running_goal_km,
            weekly_training_sessions_goal,
        }),
    })
}

fn parse_optional_goal<T>(value: &str, error_message: &str) -> Result<Option<T>, AppError>
where
    T: std::str::FromStr,
{
    if value.trim().is_empty() {
        Ok(None)
    } else {
        value
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| AppError::Message(error_message.into()))
    }
}

fn prompt_setting(label: &str, default: &str) -> Result<String, AppError> {
    use std::io::Write as _;
    if default.is_empty() {
        print!("{label}: ");
    } else {
        print!("{label} [{default}]: ");
    }
    io::stdout().flush()?;
    let mut value = String::new();
    io::stdin().read_line(&mut value)?;
    let value = value.trim();
    Ok(if value.is_empty() {
        default.to_owned()
    } else {
        value.to_owned()
    })
}

async fn auth_login_with_config(config: Config) -> Result<(), AppError> {
    #[cfg(target_os = "linux")]
    if env::var_os("MYGARMIN_API_KEY_FILE").is_none() {
        return Err(AppError::Message(
            "Set MYGARMIN_API_KEY_FILE to a private mode-0600 file before running `mygarmin init` or `mygarmin auth login` on Linux.".into(),
        ));
    }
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
    if config.cache_enabled {
        ensure_cache_key()?;
    }
    let path = config_path();
    save_config(&path, &config)?;
    store_api_key(key.expose_secret())?;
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
    activity_search: Option<ActivitySearch>,
    sports: &[String],
) -> Result<(), AppError> {
    let demo = env::var("MYGARMIN_DEMO").as_deref() == Ok("1");
    let query_date = date.clone().unwrap_or_else(current_date);
    let (data, cache_info, units) = if demo {
        let data = if name == "daily_summaries" {
            let end = Date::strptime("%Y-%m-%d", &query_date)
                .map_err(|_| AppError::Message("Date must use YYYY-MM-DD.".into()))?;
            mcp::synthetic_daily_summaries(end, days)
        } else {
            mcp::demo_response_for_date(name, &query_date).ok_or_else(|| {
                AppError::Message("This query has no synthetic demo fixture.".into())
            })?
        };
        (data, None, None)
    } else {
        let config = load_config()?;
        let (data, cache_info) = mcp::query_for_cli(
            name,
            &query_date,
            id.as_deref(),
            days,
            activity_search.as_ref(),
            sports,
            config.cache_enabled,
        )
        .await?;
        (data, Some(cache_info), Some(config.units))
    };
    let pagination = activity_search
        .as_ref()
        .map(|search| search.pagination(&data));
    let mut output = mcp::response_envelope(
        mcp::requested_period(name, date.as_deref(), id.as_deref(), days),
        data,
        demo,
        units.as_deref(),
    );
    if let Some(cache_info) = cache_info {
        mcp::annotate_cache(&mut output, cache_info);
    }
    if let Some(pagination) = pagination {
        output["pagination"] = pagination;
    }
    if as_json {
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        let label = if demo {
            "DEMO DATA — synthetic values, not Garmin records."
        } else {
            "Garmin Connect Personal API"
        };
        println!("{label}\n{}", serde_json::to_string_pretty(&output)?);
    }
    Ok(())
}

fn demo_daily() -> Value {
    json!({"demo":true,"date":"2026-06-17","steps":8421,"distanceMeters":6230,"activeCalories":487,"restingCalories":1680,"restingHeartRateBpm":54,"stressAverage":27,"bodyBattery":{"charged":61,"drained":38},"source":"synthetic demo data"})
}

fn save_activity_archive(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    use std::io::Write as _;
    if let Err(error) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(AppError::Io(error));
    }
    Ok(())
}

pub(crate) fn redact_location_in_place(value: &mut Value) {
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
    fn timezone_conversion_preserves_local_date_across_dst_transition() {
        let before = "2026-11-01T04:30:00Z"
            .parse::<Timestamp>()
            .unwrap()
            .in_tz("America/Chicago")
            .unwrap();
        let after = "2026-11-01T07:30:00Z"
            .parse::<Timestamp>()
            .unwrap()
            .in_tz("America/Chicago")
            .unwrap();

        assert_eq!(before.date().to_string(), "2026-10-31");
        assert_eq!(after.date().to_string(), "2026-11-01");
        assert_ne!(before.offset(), after.offset());
    }

    #[test]
    fn athlete_profile_accepts_only_known_focuses_and_bounded_goals() {
        assert!(matches!(
            TrainingFocus::parse("running_performance").unwrap(),
            Some(TrainingFocus::RunningPerformance)
        ));
        assert!(TrainingFocus::parse("").unwrap().is_none());
        assert!(TrainingFocus::parse("medical_advice").is_err());
        assert_eq!(
            parse_optional_goal::<u16>("25", "invalid").unwrap(),
            Some(25)
        );
        assert!(parse_optional_goal::<u16>("25.5", "invalid").is_err());
        assert!(parse_optional_goal::<u16>("", "invalid").unwrap().is_none());
        let profile = AthleteProfile {
            training_focus: Some(TrainingFocus::Endurance),
            weekly_running_goal_km: Some(25),
            weekly_training_sessions_goal: Some(4),
        };
        let serialized = serde_json::to_value(profile).unwrap();
        assert_eq!(serialized["training_focus"], "endurance");
        assert_eq!(serialized["weekly_running_goal_km"], 25);
        assert_eq!(serialized["weekly_training_sessions_goal"], 4);
    }

    #[test]
    fn config_load_is_backward_compatible_and_reports_profile_validation_errors() {
        let legacy =
            parse_config(br#"{"timezone":"UTC","units":"metric","cache_enabled":false}"#).unwrap();
        assert!(legacy.athlete_profile.is_none());

        let invalid = parse_config(
            br#"{"timezone":"UTC","units":"metric","cache_enabled":false,"athlete_profile":{"training_focus":"strength","weekly_running_goal_km":900}}"#,
        )
        .unwrap_err()
        .to_string();
        assert!(invalid.contains("0 and 500 km"));
        assert!(
            parse_config(b"{ broken json")
                .unwrap_err()
                .to_string()
                .contains("configuration is invalid JSON")
        );
    }

    #[test]
    fn config_file_reader_rejects_insecure_permissions_and_symlinks() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "mygarmin-config-test-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.json");
        fs::write(&path, br#"{"timezone":"UTC","units":"metric"}"#).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            assert!(read_config_file(&path).is_ok());
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
            assert!(read_config_file(&path).is_err());
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            let link = directory.join("config-link.json");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert!(read_config_file(&link).is_err());
        }
        #[cfg(not(unix))]
        assert!(read_config_file(&path).is_ok());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn cli_metric_command_accepts_a_bounded_range_query() {
        let parsed =
            Cli::try_parse_from(["mygarmin", "metric", "vo2-max", "--days", "90", "--json"])
                .unwrap();
        assert!(matches!(
            parsed.command,
            CommandKind::Metric {
                metric: MetricName::Vo2Max,
                days: Some(90),
                json: true,
                ..
            }
        ));
        assert_eq!(MetricName::Steps.max_days(), 28);
        assert_eq!(MetricName::Vo2Max.max_days(), 90);

        let parsed = Cli::try_parse_from([
            "mygarmin", "metric", "vo2-max", "--sport", "running", "--sport", "CYCLING",
        ])
        .unwrap();
        assert!(matches!(
            parsed.command,
            CommandKind::Metric { sports, .. } if sports == ["running", "CYCLING"]
        ));
    }

    #[test]
    fn activity_export_requires_explicit_location_opt_in() {
        assert!(Cli::try_parse_from(["mygarmin", "export-activity", "9001001"]).is_err());
        let parsed = Cli::try_parse_from([
            "mygarmin",
            "export-activity",
            "9001001",
            "--include-location",
        ])
        .unwrap();
        assert!(matches!(
            parsed.command,
            CommandKind::ExportActivity {
                activity_id,
                include_location: true,
                output: None,
            } if activity_id == "9001001"
        ));
    }

    #[test]
    fn activity_export_creates_private_files_without_overwriting() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "mygarmin-activity-export-test-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("activity.zip");
        save_activity_archive(&path, b"PK\x03\x04synthetic").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"PK\x03\x04synthetic");
        assert!(save_activity_archive(&path, b"replacement").is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn cli_trends_requires_an_allowlisted_metric_and_supported_window() {
        let parsed = Cli::try_parse_from([
            "mygarmin",
            "trends",
            "resting-heart-rate",
            "--days",
            "28",
            "--json",
        ])
        .unwrap();
        assert!(matches!(
            parsed.command,
            CommandKind::Trends {
                metric: TrendMetricName::RestingHeartRate,
                days: 28,
                json: true,
                ..
            }
        ));
        assert!(Cli::try_parse_from(["mygarmin", "trends", "unknown-metric",]).is_err());
    }

    #[test]
    fn demo_fixture_is_identified_as_synthetic() {
        assert_eq!(demo_daily()["demo"], true);
        assert_eq!(demo_daily()["source"], "synthetic demo data");
        let weight_entries = mcp::demo_response("weight_entries").unwrap();
        assert_eq!(weight_entries["demo"], true);
        assert_eq!(weight_entries["source"], "synthetic demo data");
        let user_summary = mcp::demo_response("user_summary").unwrap();
        assert_eq!(user_summary["demo"], true);
        assert_eq!(user_summary["source"], "synthetic demo data");
        assert!(
            mcp::response_envelope("today".into(), demo_daily(), true, None)["classification"]
                .as_str()
                .unwrap()
                .contains("not a Garmin API response")
        );
    }

    #[test]
    fn secret_file_rotation_uses_private_permissions_and_rejects_symlinks() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "mygarmin-secret-test-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let secret_path = directory.join("api-key");
        write_secret_file(&secret_path, "synthetic-first-key").unwrap();
        assert_eq!(
            fs::read_to_string(&secret_path).unwrap(),
            "synthetic-first-key"
        );
        write_secret_file(&secret_path, "synthetic-rotated-key").unwrap();
        assert_eq!(
            fs::read_to_string(&secret_path).unwrap(),
            "synthetic-rotated-key"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&secret_path).unwrap().permissions().mode() & 0o777,
                0o600
            );
            let link_path = directory.join("api-key-link");
            std::os::unix::fs::symlink(&secret_path, &link_path).unwrap();
            assert!(write_secret_file(&link_path, "synthetic-key").is_err());
        }
        fs::remove_dir_all(directory).unwrap();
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
            capabilities()["implemented"]
                .as_array()
                .unwrap()
                .contains(&json!("single-date user summary"))
        );
        assert!(
            capabilities()["implemented"]
                .as_array()
                .unwrap()
                .contains(&json!(
                    "seven-day report comparing adjacent weeks across those seven daily fields"
                ))
        );
        assert_eq!(
            capabilities()["local_analytics"]["weekly_report"],
            "latest seven calendar days versus preceding seven days; observed-day means only"
        );
        assert!(
            capabilities()["implemented"]
                .as_array()
                .unwrap()
                .contains(&json!(
                    "adjacent equal-length period comparisons for those same seven daily fields"
                ))
        );
        assert!(
            capabilities()["not_listed_in_reviewed_personal_api_swagger"]
                .as_array()
                .unwrap()
                .contains(&json!("training status/load/readiness"))
        );
        assert!(
            capabilities()["not_listed_in_reviewed_personal_api_swagger"]
                .as_array()
                .unwrap()
                .contains(&json!("personal records"))
        );
        assert!(
            !capabilities()["documented_but_not_implemented"]
                .as_array()
                .unwrap()
                .contains(&json!("personal records"))
        );
    }
}
