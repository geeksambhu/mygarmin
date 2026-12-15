# Metric availability

Implemented MCP calls include daily summaries, sleep, activity search/details/workout segments, and an allowlisted health metric query for steps, stress, hydration, HRV, Body Battery, weight, daily heart rate, configured heart-rate zones, and fitness age. Their JSON fields can vary with account, device, and Garmin changes; inspect returned fields and freshness.

Range queries are bounded: Garmin documents maximum ranges of 28 days for steps/stress and 31 days for hydration/Body Battery; this client also caps HRV and weight queries at 90 days. Training readiness, training status, training plans, race predictions, and many activity streams are not implemented or not claimed as Personal API capabilities. See `docs/metrics.md` for exact endpoints and limits.
