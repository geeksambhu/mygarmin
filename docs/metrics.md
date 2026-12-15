# Metric coverage

Coverage describes this code, not what any account or device records. The Garmin Swagger documents operations, but fields may be missing when the device did not record or sync them.

For a sport-filtered VO2 max history query, run `mygarmin metric vo2-max --sport RUNNING --days 28 --json`. Repeat `--sport` for additional Garmin sport identifiers. The MCP `get_health_metrics` tool accepts the equivalent `sports` array only when `metric` is `vo2_max`. Demo mode does not simulate this server-side filter.

| Category / operation | Official API evidence | MyGarmin status |
|---|---|---|
| Single-date user summary | `GET /usersummary-service/usersummary/daily` | Implemented as the allowlisted `user_summary` metric. Its DTO is preserved separately from the V2 summary response. |
| Daily summary | `GET /usersummary-service/v2/dailysummaries` | Implemented for one local calendar date and inclusive ranges up to 90 days. The V2 response is preserved as Garmin documents it, including its `data` array. |
| Sleep and stages | `GET /sleep-service/sleep/dailySleep` | Implemented for a local date. Garmin assigns record dates; this is often the wake date. |
| Activity search | `GET /activitylist-service/activities/search/activities` | Implemented with 1–100 records per page, zero-based offset up to 10000, and optional Garmin activity type/subtype filters for a 1–90 day date range. Responses report returned count and a next offset only when the page is full and the offset remains within the local bound. |
| Activity details | `GET /activity-service/activity/{activityId}` | Implemented for numeric activity IDs. Recognized GPS, route, location, and device identifiers are removed. |
| Workout segments | `GET /activity-service/activity/{activityId}/workouts` | Implemented. Returns Garmin's workout segments if recorded; no custom exercise inference. |
| Original activity archive | `GET /download-service/files/activity/{activityId}` | Implemented as `mygarmin export-activity ID --include-location --output PATH`. The CLI saves Garmin's ZIP unchanged, requires an explicit location opt-in, creates a new mode-0600 file, refuses overwrite, and never returns the archive through MCP. Downloads are capped at 64 MiB. |
| Steps | `GET /usersummary-service/stats/steps/daily/{startDate}/{endDate}` | Implemented, Garmin documents a maximum 28-day range. |
| Stress | `GET /usersummary-service/stats/stress/daily/{startDate}/{endDate}` | Implemented, Garmin documents a maximum 28-day range. |
| Hydration | `GET /usersummary-service/stats/hydration/daily/{startDate}/{endDate}` | Implemented, Garmin documents a maximum 31-day range. |
| HRV chart/readings and daily summaries | `GET /hrv-service/hrv/{calendarDate}` and `GET /hrv-service/hrv/daily/{fromDate}/{toDate}` | Implemented; a one-day query uses the chart/readings operation, while multi-day requests use daily summaries and are locally capped at 90 days. Fields depend on account/device. |
| Body Battery | `GET /wellness-service/wellness/bodyBattery/reports/daily` | Implemented, Garmin documents a maximum 31-day range. |
| Daily heart rate | `GET /wellness-service/wellness/dailyHeartRate` | Implemented for one calendar date. |
| Heart-rate zones | `GET /biometric-service/heartRateZones/v2` | Implemented with `generateDefaults=false`; only configured zones are returned. |
| Weight measurements | `GET /weight-service/weight/range/{startDate}/{endDate}` | Implemented with `includeAll=true` to request all recorded entries in the bounded date range; returned fields depend on account/device. |
| Individual weight entries | `GET /weight-service/weight/all/{startDate}/{endDate}` | Implemented as `weight_entries` for up to 90 local calendar days; Garmin documents up to 364 days. This returns the documented entry list without the range summary envelope. |
| Fitness age | `GET /fitnessage-service/fitnessage/v2/{calendarDate}` | Implemented with `fullHistoryScan=false`, limiting the scan to Garmin's recent-history behavior. |
| VO2 max history | `GET /metrics-service/metrics/maxmet/daily/{startDate}/{endDate}` | Implemented for up to 90 calendar days per request (local safety cap). Optional repeated `sport` query parameters are supported; identifiers are bounded/validated, but Garmin's published schema does not define a closed enum. |
| SpO2 acclimation summary | `GET /wellness-service/wellness/daily/spo2acclimation/{calendarDate}` | Implemented for one date; availability depends on device/account. |
| Sleep summaries | `GET /sleep-service/sleep/dailySleepSummariesByDate` | Implemented for a date range, locally capped at 90 days. |
| Wellness activity summaries | `GET /wellnessactivity-service/activity/summary/range/{startDate}/{endDate}` | Implemented for a date range, locally capped at 90 days. |
| Effective weight goals | `GET /goal-service/goal/user/effective/weightgoal/{startDate}/{endDate}` | Implemented for a date range, locally capped at 90 days. |
| Food logs | `GET /nutrition-service/food/logs/{calendarDate}` | Implemented for one date; may contain sensitive nutrition data. |
| Activity types | `GET /activity-service/activity/activityTypes/simple` | Implemented as reference data; does not return a user's activity history. |
| Menstrual cycle summary and day view | `GET /periodichealth-service/menstrualcycle/summary/{calendarDate}` and `/dayview/{calendarDate}?todayDate={todayDate}` | Implemented behind a dedicated sensitive MCP tool. It should be called only when the user explicitly asks for cycle information, never as part of a general health summary. |
| Profile settings | `GET /userprofile-service/userprofile/settings` | Queried internally for authentication health; account settings are not returned through MCP or CLI. |
| Personal records | No operation in the reviewed Personal API Swagger | Unsupported; no endpoint is inferred. |
| Training readiness/status/load, training calendar/plans, race predictions, independent activity streams, strength exercise sets | Not listed as operations in the reviewed Personal API Swagger | Unsupported by this Personal API integration; do not infer them from device availability or other Garmin programs. |
| Local descriptive trends and weekly report | Derived only from the listed daily summary fields in [analytics docs](analytics.md) | Implemented for seven allowlisted fields; `get_weekly_report` compares adjacent seven-day windows, while `get_trends` supports 7/14/28/90-day windows. Other local metrics and file imports are not implemented. |

Raw query output preserves Garmin's response payload under `data`; envelope metadata identifies source, query period, retrieval time, configured display units, and limits. `values_converted` is false: measurements remain in Garmin's original units. It does not claim data freshness at Garmin's origin because the implemented operations do not expose a verified sync timestamp in this client. Demo values are synthetic and marked; daily range demo rows follow the documented field structure but are not Garmin records. No local Garmin score formulas or health diagnoses exist.

Use MCP `get_daily_summaries` with either inclusive `start_date` and `end_date`, or `end_date` and `days` (1–90). The CLI equivalent is `mygarmin metric daily-summaries --date YYYY-MM-DD --days 7`. This operation preserves Garmin's V2 `data` array and grouped measurements; it does not infer a measurement when Garmin omits a field.

The 90-day cap for added history operations is a local request bound, not a claim about Garmin's own maximum. The separate Garmin `weight/all` operation documents a 364-day maximum, while MyGarmin keeps its local bound at 90 days. Ordinary activity tools continue to remove recognized location and device identifiers. There is no MCP precise-location tool; the local CLI ZIP export is the only route-bearing feature and requires `--include-location`.

Official sources: [Garmin Personal API Swagger](https://developer.garmin.com/gc-developer-program/personal/swagger-docs/) and Garmin's [Personal API client reference](https://github.com/garmin/connect-personal-api-python), reviewed 2026-12-15. The API client reference identifies the activity download response as ZIP bytes; its code was not copied.
