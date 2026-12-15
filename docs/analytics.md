# Analytics

# Local analytics

`get_trends` computes a small set of deterministic summaries locally from Garmin's documented V2 daily summary fields. `compare_periods` compares two adjacent, equal-length windows using those same observed fields. `get_weekly_report` fetches fourteen calendar days once and compares the latest week with the preceding week for all seven supported daily fields. Calculations run at request time and never call another AI service. When caching is enabled, the raw Garmin response can be retained in the encrypted local cache according to the query TTL. Garmin-provided scores remain raw Garmin values; no Garmin score is recreated.

Supported observed fields and units:

| Trend metric | Garmin V2 field | Unit |
|---|---|---|
| `steps` | `movement.steps.value` | steps |
| `movement_distance` | `movement.steps.distanceInMeters` | meters |
| `active_kilocalories` | `calories.burnedActive` | kilocalories |
| `resting_heart_rate` | `heartRate.restingValue` | beats per minute |
| `average_stress_level` | `stress.avgLevel` | Garmin stress level |
| `moderate_intensity_minutes` | `intensityMinutes.moderate` | minutes |
| `vigorous_intensity_minutes` | `intensityMinutes.vigorous` | minutes |

For a requested inclusive range, the tool reports the arithmetic mean, minimum, maximum, and daily observations. Missing dates or missing metric fields are excluded from calculations, reported explicitly, and never treated as zero. Coverage is `observed values / requested calendar days`. The comparison splits the requested calendar window into two halves and reports each half's observed mean, the second-half-minus-first-half difference, and percent change when the first-half mean is nonzero. It reports sample size and does not remove outliers or claim statistical significance.

Garmin's Swagger says `heartRate.restingValue` is resting heart rate, or the absolute minimum when a resting value is unavailable. Results carry that interpretation note. Periods are local calendar dates resolved with the configured IANA timezone; the API rows keep Garmin's `calendarDate`. The requested date range is capped at 90 days locally. A current day may be incomplete.

`compare_periods` accepts one of the seven fields above, an optional local `end_date`, and a window of 7, 14, 28, or 90 days (28 by default). It compares that window with the immediately preceding window of the same length. It reports each window's observed mean, sample count, expected days, coverage fraction, absolute difference, and percent change. Missing days are excluded, never imputed. Percent change is omitted when the earlier mean is zero; empty periods yield an unavailable change and warning. Comparisons are descriptive and do not establish statistical significance or health effects.

`get_weekly_report` accepts an optional local `date` for the final day of the current week; by default it ends today. It compares that seven-day period with the seven days immediately before it. Each supported metric includes means, sample counts, coverage, absolute change, and missing-data warnings. Garmin's recorded daily values are treated as observations; missing values are never zero-filled. The report is descriptive and does not make medical or training prescriptions.

These are descriptive summaries, not medical advice, diagnoses, injury predictions, or training recommendations. They do not claim causal relationships or clinical validity. The Swagger schema and the [official Garmin Personal API client's date-range wrapper](https://github.com/garmin/connect-personal-api-python) were checked when choosing source paths. See [metric coverage](metrics.md) for unsupported data and account/device availability limits.
