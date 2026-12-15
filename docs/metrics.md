# Metric coverage

Coverage describes this code, not what any account or device records. The Garmin Swagger documents operations, but fields may be missing when the device did not record or sync them.

| Category / operation | Official API evidence | MyGarmin status |
|---|---|---|
| Daily summary | `GET /usersummary-service/v2/dailysummaries` | Implemented. Returns Garmin response fields for the requested day; account/device fields vary. |
| Sleep and stages | `GET /sleep-service/sleep/dailySleep` | Implemented. Garmin assigns the record date; this is often the wake date. |
| Activity search | `GET /activitylist-service/activities/search/activities` | Implemented, up to 20 records for a 1–90 day date range. |
| Activity details | `GET /activity-service/activity/{activityId}` | Implemented for numeric activity IDs. Recognized GPS, route, location, and device identifiers are removed. |
| Steps range, stress range, HRV, Body Battery, daily heart rate, HR zones, weight, hydration, fitness age, profile, goals, wellness activity | Listed in the official Personal Swagger | Documented, not implemented by this version. |
| Activity workouts, FIT downloads, personal records, training readiness/status/load, calendar/plans, race predictions, splits, streams, strength sets | Swagger coverage varies; do not infer support from endpoint names | Not implemented or not independently verified. |
| Optional user file imports / locally derived metrics | Not implemented | Not available. |

Implemented output preserves Garmin's response payload under `data`; envelope metadata identifies source, query period, retrieval time, and limits. It does not claim data freshness at Garmin's origin because the implemented operations do not expose a verified sync timestamp in this client. No local Garmin score formulas or health diagnoses exist.

Official source: [Garmin Personal API Swagger](https://developer.garmin.com/gc-developer-program/personal/swagger-docs/), reviewed 2026-12-14.
