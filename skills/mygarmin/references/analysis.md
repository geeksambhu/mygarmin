# Analysis patterns

Prefer `get_trends` for allowlisted daily steps, movement distance, active calories, resting heart rate, stress level, or intensity minutes. It reports the arithmetic mean of observed days, sample count, coverage, missing dates, range, and a first-half versus second-half comparison. Missing values are excluded, not treated as zero. The resting heart-rate field can contain Garmin's absolute minimum when a resting value is unavailable; preserve the tool's interpretation note.

Use `get_weekly_report` for a concise comparison of the most recent seven local calendar days against the preceding seven. It covers the seven allowlisted daily fields and returns sample counts, coverage, differences, and missing-data warnings. Describe trends without inferring causation or prescribing medical action.

For other fields, compare matching local calendar periods and units, report the actual observation count, and label any assistant-side calculation as derived. Note that today's data can be partial and the API result may not include Garmin's latest device sync time. Do not infer an official Garmin score from raw fields.

Do not calculate medical conclusions, injury risk, or official Garmin scores from unrelated fields.
