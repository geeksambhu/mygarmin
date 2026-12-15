use chrono::{Duration, NaiveDate};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy)]
pub(crate) enum DailyMetric {
    Steps,
    MovementDistance,
    ActiveKilocalories,
    RestingHeartRate,
    AverageStressLevel,
    ModerateIntensityMinutes,
    VigorousIntensityMinutes,
}

impl DailyMetric {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Steps => "steps",
            Self::MovementDistance => "movement_distance_meters",
            Self::ActiveKilocalories => "active_kilocalories",
            Self::RestingHeartRate => "resting_heart_rate_bpm",
            Self::AverageStressLevel => "average_stress_level",
            Self::ModerateIntensityMinutes => "moderate_intensity_minutes",
            Self::VigorousIntensityMinutes => "vigorous_intensity_minutes",
        }
    }

    fn source_path(self) -> &'static str {
        match self {
            Self::Steps => "movement.steps.value",
            Self::MovementDistance => "movement.steps.distanceInMeters",
            Self::ActiveKilocalories => "calories.burnedActive",
            Self::RestingHeartRate => "heartRate.restingValue",
            Self::AverageStressLevel => "stress.avgLevel",
            Self::ModerateIntensityMinutes => "intensityMinutes.moderate",
            Self::VigorousIntensityMinutes => "intensityMinutes.vigorous",
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Self::Steps => "steps",
            Self::MovementDistance => "meters",
            Self::ActiveKilocalories => "kilocalories",
            Self::RestingHeartRate => "beats_per_minute",
            Self::AverageStressLevel => "Garmin stress level",
            Self::ModerateIntensityMinutes | Self::VigorousIntensityMinutes => "minutes",
        }
    }

    fn value(self, row: &Value) -> Option<f64> {
        let mut current = row;
        for part in self.source_path().split('.') {
            current = current.get(part)?;
        }
        let value = current.as_f64()?;
        value.is_finite().then_some(value)
    }
}

pub(crate) fn summarize(
    response: &Value,
    metric: DailyMetric,
    start: NaiveDate,
    end: NaiveDate,
) -> Value {
    let expected_days = end.signed_duration_since(start).num_days() + 1;
    if expected_days <= 0 {
        return json!({"error":"invalid date range"});
    }

    let mut measurements = BTreeMap::new();
    if let Some(rows) = response.get("data").and_then(Value::as_array) {
        for row in rows {
            let Some(date) = row.get("calendarDate").and_then(Value::as_str) else {
                continue;
            };
            let Ok(date) = NaiveDate::parse_from_str(date, "%Y-%m-%d") else {
                continue;
            };
            if date < start || date > end {
                continue;
            }
            if let Some(value) = metric.value(row) {
                measurements.insert(date, value);
            }
        }
    }

    let expected_count = expected_days as usize;
    let observations: Vec<_> = measurements
        .iter()
        .map(|(date, value)| (*date, *value))
        .collect();
    let values: Vec<f64> = observations.iter().map(|(_, value)| *value).collect();
    let overall_mean = mean(&values);
    let midpoint = start + Duration::days(expected_days / 2);
    let first_half: Vec<f64> = observations
        .iter()
        .filter(|(date, _)| *date < midpoint)
        .map(|(_, value)| *value)
        .collect();
    let second_half: Vec<f64> = observations
        .iter()
        .filter(|(date, _)| *date >= midpoint)
        .map(|(_, value)| *value)
        .collect();
    let first_mean = mean(&first_half);
    let second_mean = mean(&second_half);
    let delta = first_mean
        .zip(second_mean)
        .map(|(first, second)| second - first);
    let percent_change = first_mean
        .filter(|first| *first != 0.0)
        .zip(second_mean)
        .map(|(first, second)| (second - first) / first * 100.0);
    let missing_dates: Vec<String> = (0..expected_days)
        .filter_map(|offset| {
            let date = start + Duration::days(offset);
            (!measurements.contains_key(&date)).then(|| date.to_string())
        })
        .collect();
    let coverage = observations.len() as f64 / expected_count as f64;
    let warnings = if observations.is_empty() {
        vec!["Garmin returned no observations for this metric and period.".to_owned()]
    } else if observations.len() < expected_count {
        vec![
            "The average uses observed days only; missing dates are not treated as zero."
                .to_owned(),
        ]
    } else {
        Vec::new()
    };

    json!({
        "metric": metric.name(),
        "unit": metric.unit(),
        "source_fields": metric.source_path(),
        "measurement_note": if matches!(metric, DailyMetric::RestingHeartRate) { "Garmin documents restingValue as resting heart rate, or the absolute minimum if a resting value is unavailable." } else { "Observed Garmin daily field; availability and completeness depend on device and sync state." },
        "formula": "arithmetic mean of available daily values; missing dates are excluded, not imputed",
        "period": {"start_date": start.to_string(), "end_date": end.to_string()},
        "expected_days": expected_count,
        "sample_count": observations.len(),
        "coverage_fraction": coverage,
        "missing_dates": missing_dates,
        "mean": overall_mean,
        "minimum": values.iter().copied().reduce(f64::min),
        "maximum": values.iter().copied().reduce(f64::max),
        "first_half_mean": first_mean,
        "second_half_mean": second_mean,
        "second_half_minus_first_half": delta,
        "second_half_percent_change": percent_change,
        "daily_observations": observations.iter().map(|(date, value)| json!({"date":date.to_string(),"value":value})).collect::<Vec<_>>(),
        "warnings": warnings
    })
}

pub(crate) fn compare_summaries(current: &Value, previous: &Value) -> Value {
    let current_mean = current.get("mean").and_then(Value::as_f64);
    let previous_mean = previous.get("mean").and_then(Value::as_f64);
    let delta = current_mean
        .zip(previous_mean)
        .map(|(now, before)| now - before);
    let percent_change = previous_mean
        .filter(|value| *value != 0.0)
        .zip(current_mean)
        .map(|(before, now)| (now - before) / before * 100.0);

    let current_samples = current.get("sample_count").and_then(Value::as_u64);
    let previous_samples = previous.get("sample_count").and_then(Value::as_u64);
    let current_expected = current.get("expected_days").and_then(Value::as_u64);
    let previous_expected = previous.get("expected_days").and_then(Value::as_u64);
    let mut warnings = Vec::new();
    if current_mean.is_none() || previous_mean.is_none() {
        warnings.push("A period has no observations; change is unavailable.");
    }
    if current_samples
        .zip(current_expected)
        .is_some_and(|(n, d)| n < d)
        || previous_samples
            .zip(previous_expected)
            .is_some_and(|(n, d)| n < d)
    {
        warnings
            .push("At least one period has missing observations; means use observed days only.");
    }
    if previous_mean == Some(0.0) && current_mean.is_some() {
        warnings.push("Percent change is unavailable because the previous mean is zero.");
    }

    json!({
        "metric": current.get("metric"),
        "unit": current.get("unit"),
        "classification": "Locally derived comparison of Garmin-reported daily fields",
        "formula": "current-period observed-day mean minus previous-period observed-day mean; missing days are excluded, not imputed",
        "current": {
            "period": current.get("period"),
            "mean": current_mean,
            "sample_count": current_samples,
            "expected_days": current_expected,
            "coverage_fraction": current.get("coverage_fraction")
        },
        "previous": {
            "period": previous.get("period"),
            "mean": previous_mean,
            "sample_count": previous_samples,
            "expected_days": previous_expected,
            "coverage_fraction": previous.get("coverage_fraction")
        },
        "change": {
            "current_minus_previous": delta,
            "percent_change": percent_change
        },
        "warnings": warnings
    })
}

pub(crate) fn weekly_report(response: &Value, current_end: NaiveDate) -> Option<Value> {
    let current_start = current_end.checked_sub_signed(Duration::days(6))?;
    let previous_end = current_start.pred_opt()?;
    let previous_start = previous_end.checked_sub_signed(Duration::days(6))?;
    let metrics = [
        DailyMetric::Steps,
        DailyMetric::MovementDistance,
        DailyMetric::ActiveKilocalories,
        DailyMetric::RestingHeartRate,
        DailyMetric::AverageStressLevel,
        DailyMetric::ModerateIntensityMinutes,
        DailyMetric::VigorousIntensityMinutes,
    ];
    let comparisons = metrics
        .into_iter()
        .map(|metric| {
            let current = summarize(response, metric, current_start, current_end);
            let previous = summarize(response, metric, previous_start, previous_end);
            (
                metric.name().to_owned(),
                compare_summaries(&current, &previous),
            )
        })
        .collect::<serde_json::Map<_, _>>();

    Some(json!({
        "current_period": {"start_date": current_start.to_string(), "end_date": current_end.to_string()},
        "previous_period": {"start_date": previous_start.to_string(), "end_date": previous_end.to_string()},
        "metrics": comparisons,
        "classification": "Locally derived comparisons of Garmin-reported daily fields",
        "formula": "mean of observed values per local calendar day; missing dates are excluded, not imputed",
    }))
}

fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| {
        values.iter().enumerate().fold(0.0, |mean, (index, value)| {
            mean + (value - mean) / (index + 1) as f64
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trend_uses_official_fields_and_excludes_missing_days() {
        let response = json!({"data":[
            {"calendarDate":"2026-01-01","movement":{"steps":{"value":1000}}},
            {"calendarDate":"2026-01-02","movement":{"steps":{"value":null}}},
            {"calendarDate":"2026-01-03","movement":{"steps":{"value":3000}}},
            {"calendarDate":"2026-01-04","movement":{"steps":{"value":5000}}}
        ]});
        let result = summarize(
            &response,
            DailyMetric::Steps,
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 1, 4).unwrap(),
        );
        assert_eq!(result["sample_count"], 3);
        assert_eq!(result["expected_days"], 4);
        assert_eq!(result["missing_dates"][0], "2026-01-02");
        assert_eq!(result["mean"], 3000.0);
        assert_eq!(result["second_half_minus_first_half"], 3000.0);
        assert!(result["formula"].as_str().unwrap().contains("not imputed"));
    }

    #[test]
    fn trend_reports_empty_period_without_fabricating_zeroes() {
        let result = summarize(
            &json!({"data":[]}),
            DailyMetric::RestingHeartRate,
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 1, 2).unwrap(),
        );
        assert_eq!(result["sample_count"], 0);
        assert!(result["mean"].is_null());
        assert_eq!(result["missing_dates"].as_array().unwrap().len(), 2);
        assert!(!result["warnings"].as_array().unwrap().is_empty());
    }

    #[test]
    fn period_comparison_keeps_missingness_and_zero_baselines_explicit() {
        let current = summarize(
            &json!({"data":[
                {"calendarDate":"2026-01-03","movement":{"steps":{"value":3000}}}
            ]}),
            DailyMetric::Steps,
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 1, 3).unwrap(),
        );
        let previous = summarize(
            &json!({"data":[
                {"calendarDate":"2025-12-30","movement":{"steps":{"value":0}}},
                {"calendarDate":"2025-12-31","movement":{"steps":{"value":0}}}
            ]}),
            DailyMetric::Steps,
            NaiveDate::from_ymd_opt(2025, 12, 30).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 31).unwrap(),
        );

        let result = compare_summaries(&current, &previous);
        assert_eq!(result["change"]["current_minus_previous"], 3000.0);
        assert!(result["change"]["percent_change"].is_null());
        assert_eq!(result["current"]["sample_count"], 1);
        assert!(result["warnings"].as_array().unwrap().len() >= 2);
    }

    #[test]
    fn weekly_report_compares_adjacent_weeks_and_keeps_missing_data_visible() {
        let response = json!({"data": [
            {"calendarDate":"2026-01-05","movement":{"steps":{"value":1000}}},
            {"calendarDate":"2026-01-12","movement":{"steps":{"value":2000}}}
        ]});
        let result =
            weekly_report(&response, NaiveDate::from_ymd_opt(2026, 1, 18).unwrap()).unwrap();
        assert_eq!(result["current_period"]["start_date"], "2026-01-12");
        assert_eq!(result["previous_period"]["end_date"], "2026-01-11");
        assert_eq!(result["metrics"]["steps"]["current"]["sample_count"], 1);
        assert_eq!(result["metrics"]["steps"]["previous"]["sample_count"], 1);
        assert_eq!(
            result["metrics"]["steps"]["change"]["current_minus_previous"],
            1000.0
        );
        assert!(
            result["metrics"]["steps"]["warnings"]
                .as_array()
                .is_some_and(|w| !w.is_empty())
        );
        assert!(
            result["metrics"]["resting_heart_rate_bpm"]["change"]["current_minus_previous"]
                .is_null()
        );
        assert!(weekly_report(&response, NaiveDate::MIN).is_none());
    }
}
