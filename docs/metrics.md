# Metric coverage

Coverage describes this code, not what any account or device records. The Garmin Swagger documents operations, but fields may be missing when the device did not record or sync them.

| Category / operation | Official API evidence | MyGarmin status |
|---|---|---|
| Daily summary | `GET /usersummary-service/v2/dailysummaries` | Implemented for a local calendar date. |
| Sleep and stages | `GET /sleep-service/sleep/dailySleep` | Implemented for a local date. Garmin assigns record dates; this is often the wake date. |
| Activity search | `GET /activitylist-service/activities/search/activities` | Implemented, up to 20 records for a 1–90 day date range. |
| Activity details | `GET /activity-service/activity/{activityId}` | Implemented for numeric activity IDs. Recognized GPS, route, location, and device identifiers are removed. |
| Workout segments | `GET /activity-service/activity/{activityId}/workouts` | Implemented. Returns Garmin's workout segments if recorded; no custom exercise inference. |
| Steps | `GET /usersummary-service/stats/steps/daily/{startDate}/{endDate}` | Implemented, Garmin documents a maximum 28-day range. |
| Stress | `GET /usersummary-service/stats/stress/daily/{startDate}/{endDate}` | Implemented, Garmin documents a maximum 28-day range. |
| Hydration | `GET /usersummary-service/stats/hydration/daily/{startDate}/{endDate}` | Implemented, Garmin documents a maximum 31-day range. |
| HRV daily summaries | `GET /hrv-service/hrv/daily/{fromDate}/{toDate}` | Implemented for up to 90 days per request; fields depend on account/device. |
| Body Battery | `GET /wellness-service/wellness/bodyBattery/reports/daily` | Implemented, Garmin documents a maximum 31-day range. |
| Daily heart rate | `GET /wellness-service/wellness/dailyHeartRate` | Implemented for one calendar date. |
| Heart-rate zones | `GET /biometric-service/heartRateZones/v2` | Implemented with `generateDefaults=false`; only configured zones are returned. |
| Weight | `GET /weight-service/weight/range/{startDate}/{endDate}` | Implemented with `includeAll=false`, returning daily latest entries/range summary when available. |
| Fitness age | `GET /fitnessage-service/fitnessage/v2/{calendarDate}` | Implemented with `fullHistoryScan=false`, limiting the scan to Garmin's recent-history behavior. |
| Profile, wellness activity summaries, activity FIT downloads, personal records, goals, menstrual health | Listed in the official Personal Swagger | Documented, not implemented by this version. |
| Training readiness/status/load, training calendar/plans, race predictions, activity streams, strength exercise sets | Swagger coverage varies by operation; do not infer support from endpoint names | Not implemented or not independently verified. |
| Optional user file imports / locally derived metrics | Not implemented | Not available. |

Implemented output preserves Garmin's response payload under `data`; envelope metadata identifies source, query period, retrieval time, configured display units, and limits. `values_converted` is false: measurements remain in Garmin's original units. It does not claim data freshness at Garmin's origin because the implemented operations do not expose a verified sync timestamp in this client. Demo fixtures for added metrics are generic synthetic markers, not copies of Garmin response schemas. No local Garmin score formulas or health diagnoses exist.

Official source: [Garmin Personal API Swagger](https://developer.garmin.com/gc-developer-program/personal/swagger-docs/), reviewed 2026-12-14.
