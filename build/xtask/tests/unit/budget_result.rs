//! Unit tests for [`MeasurementResults`], [`evaluate_budgets`] and [`format_report`].

use crate::{
    budget::{Budget, BudgetStatus, BudgetUnit, Platform, parse_budgets},
    budget_result::{BudgetOutcome, MeasurementResults, evaluate_budgets, format_report, parse_harness_output},
};

/// Returns a valid measured budget whose measurement is `measurement`, with `target` under `unit` on every platform.
fn budget(id: &str, measurement: &str, target: f64, unit: &str) -> String {
    format!(
        r#"
[[budget]]
id = "{id}"
description = "A measurement."
source = "AGENTS.md rule 46"
measurement = "{measurement}"
target = {target}
unit = "{unit}"
platforms = ["windows", "linux", "macos"]
status = "measured"
"#
    )
}

/// Parses `text` into budgets, failing the test when it is invalid.
fn budgets(text: &str) -> Vec<Budget> {
    parse_budgets(text).expect("the budgets file is valid")
}

#[test]
fn evaluate_budgets_when_measured_value_is_below_or_at_target_should_pass() {
    // Arrange
    let budgets = budgets(&(budget("one", "one_ms", 16.0, "ms") + &budget("two", "two_ms", 0.0, "frames")));
    let mut results = MeasurementResults::default();
    results.insert_value("one_ms", 15.9).expect("the measurement is new");
    results.insert_value("two_ms", 0.0).expect("the measurement is new");

    // Act
    let outcomes = evaluate_budgets(&budgets, &results, Platform::Windows);

    // Assert
    assert!(matches!(outcomes.as_slice(), [BudgetOutcome::Passed { measured: 15.9, .. }, BudgetOutcome::Passed { measured: 0.0, .. }]), "{outcomes:?}");
}

#[test]
fn evaluate_budgets_when_measured_value_is_above_target_should_exceed() {
    // Arrange
    let budgets = budgets(&budget("typing", "typing_ms", 16.0, "ms"));
    let mut results = MeasurementResults::default();
    results.insert_value("typing_ms", 16.1).expect("the measurement is new");

    // Act
    let outcomes = evaluate_budgets(&budgets, &results, Platform::Windows);

    // Assert
    assert!(matches!(outcomes.as_slice(), [BudgetOutcome::Exceeded { measured: 16.1, .. }]), "{outcomes:?}");
}

#[test]
fn evaluate_budgets_when_platform_is_not_listed_should_not_apply_even_without_a_value() {
    // Arrange
    let text = budget("typing", "typing_ms", 16.0, "ms").replace(r#"["windows", "linux", "macos"]"#, r#"["macos"]"#);
    let budgets = budgets(&text);
    let results = MeasurementResults::default();

    // Act
    let outcomes = evaluate_budgets(&budgets, &results, Platform::Windows);

    // Assert
    assert!(matches!(outcomes.as_slice(), [BudgetOutcome::NotApplicable { platform: Platform::Windows, .. }]), "{outcomes:?}");
}

#[test]
fn evaluate_budgets_when_budget_is_not_measured_should_keep_its_reason_and_ignore_reported_values() {
    // Arrange
    let text = r#"
[[budget]]
id = "future"
description = "A future measurement."
source = "plan/TODO.md section 7"
measurement = "future_ms"
unit = "ms"
platforms = ["windows", "linux", "macos"]
status = "not_measured"
reason = "No harness yet."
"#;
    let budgets = budgets(text);
    let mut results = MeasurementResults::default();
    results.insert_value("future_ms", 1000.0).expect("the measurement is new");

    // Act
    let outcomes = evaluate_budgets(&budgets, &results, Platform::Linux);

    // Assert
    assert!(
        matches!(outcomes.as_slice(), [BudgetOutcome::NotMeasured { reason, .. }] if reason == "No harness yet."),
        "a budget marked not measured must never pass, even when a harness sends a value: {outcomes:?}"
    );
}

#[test]
fn evaluate_budgets_when_harness_reports_a_measured_budget_as_not_measured_should_keep_the_harness_reason() {
    // Arrange
    let budgets = budgets(&budget("memory", "memory_mb", 100.0, "MB"));
    let mut results = MeasurementResults::default();
    results.insert_not_measured("memory_mb", "resident memory is not read on this platform").expect("the reason is new");

    // Act
    let outcomes = evaluate_budgets(&budgets, &results, Platform::Linux);

    // Assert
    assert!(matches!(outcomes.as_slice(), [BudgetOutcome::NotMeasured { reason, .. }] if reason.contains("resident memory")), "{outcomes:?}");
}

#[test]
fn evaluate_budgets_when_measured_budget_has_no_or_bad_value_should_be_missing() {
    // Arrange
    let cases: [(&str, Option<f64>, &str); 3] =
        [("nothing", None, "did not report"), ("nan", Some(f64::NAN), "non-finite"), ("infinite", Some(f64::INFINITY), "non-finite")];

    for (case, value, expected) in cases {
        let budgets = budgets(&budget("typing", "typing_ms", 16.0, "ms"));
        let mut results = MeasurementResults::default();
        if let Some(value) = value {
            results.insert_value("typing_ms", value).expect("the measurement is new");
        }

        // Act
        let outcomes = evaluate_budgets(&budgets, &results, Platform::Windows);

        // Assert
        assert!(matches!(outcomes.as_slice(), [BudgetOutcome::Missing { reason, .. }] if reason.contains(expected)), "case: {case}: {outcomes:?}");
    }
}

#[test]
fn measurement_results_when_a_key_repeats_or_a_reason_is_blank_should_fail() {
    // Arrange
    let mut results = MeasurementResults::default();
    results.insert_value("one", 1.0).expect("the measurement is new");

    // Act
    let duplicate_value = results.insert_value("one", 2.0);
    let duplicate_reason = results.insert_not_measured("one", "why");
    let mut other = MeasurementResults::default();
    other.insert_value("one", 3.0).expect("the measurement is new");
    let duplicate_merge = results.merge(other);
    let blank_reason = results.insert_not_measured("two", " ");

    // Assert
    assert!(duplicate_value.is_err(), "a measurement must have one value");
    assert!(duplicate_reason.is_err(), "a measurement cannot be both a value and not measured");
    assert!(duplicate_merge.is_err(), "merging the same measurement twice is a harness mistake");
    assert!(blank_reason.is_err(), "a blank reason says nothing");
}

#[test]
fn measurement_results_when_merged_should_hold_every_measurement_from_both() {
    // Arrange
    let mut first = MeasurementResults::default();
    first.insert_value("one", 1.0).expect("the measurement is new");
    first.insert_not_measured("future", "no harness").expect("the reason is new");
    let mut second = MeasurementResults::default();
    second.insert_value("two", 2.0).expect("the measurement is new");

    // Act
    first.merge(second).expect("the measurements are distinct");

    // Assert
    assert_eq!(first.values.get("one"), Some(&1.0));
    assert_eq!(first.values.get("two"), Some(&2.0));
    assert_eq!(first.not_measured.get("future").map(String::as_str), Some("no harness"));
}

#[test]
fn parse_harness_output_when_json_is_a_harness_result_should_hold_values_and_reasons() {
    // Arrange
    let json = br#"{"measurements":{"editor.typing.p99_ms":1.5,"git.first_state_ms":320.0},"not_measured":{"git.memory_100k_changed_files_mb":"no reading on this platform"}}"#;

    // Act
    let results = parse_harness_output(json, "git-state").expect("the output is valid");

    // Assert
    assert_eq!(results.values.get("editor.typing.p99_ms"), Some(&1.5));
    assert_eq!(results.values.get("git.first_state_ms"), Some(&320.0));
    assert_eq!(results.not_measured.get("git.memory_100k_changed_files_mb").map(String::as_str), Some("no reading on this platform"));
}

#[test]
fn parse_harness_output_when_json_is_invalid_should_fail_with_the_mode() {
    // Arrange
    let cases: [&[u8]; 5] = [
        b"",
        b"not json",
        br#"{"measurements":{"":"1"}}"#,
        br#"{"measurements":{"one":1},"extra":true}"#,
        br#"{"measurements":{"one":1},"not_measured":{"one":"again"}}"#,
    ];

    for json in cases {
        // Act
        let result = parse_harness_output(json, "editor");

        // Assert
        let error = result.expect_err("an invalid harness output must be rejected");
        assert!(error.to_string().contains("editor"), "case: {json:?}, unexpected error: {error}");
    }
}

#[test]
fn parse_harness_output_when_not_measured_is_left_out_should_have_no_reasons() {
    // Arrange
    let json = br#"{"measurements":{"one":2.0}}"#;

    // Act
    let results = parse_harness_output(json, "editor").expect("the output is valid");

    // Assert
    assert!(results.not_measured.is_empty());
}

#[test]
fn format_report_when_some_budgets_pass_fail_or_are_unmeasured_should_say_which_and_count_them() {
    // Arrange
    let only_on_macos = budget("old", "old_ms", 10.0, "ms").replace(r#"["windows", "linux", "macos"]"#, r#"["macos"]"#);
    let text = budget("typing", "typing_ms", 16.0, "ms")
        + &budget("memory", "memory_mb", 100.0, "MB")
        + &only_on_macos
        + r#"
[[budget]]
id = "future"
description = "A future measurement."
source = "plan/TODO.md section 7"
measurement = "future_ms"
unit = "ms"
platforms = ["windows", "linux", "macos"]
status = "not_measured"
reason = "No harness yet."
"#;
    let budgets = budgets(&text);
    let mut results = MeasurementResults::default();
    results.insert_value("typing_ms", 1.5).expect("the measurement is new");
    results.insert_value("memory_mb", 120.0).expect("the measurement is new");
    results.insert_value("old_ms", 1.0).expect("the measurement is new");

    // Act
    let outcomes = evaluate_budgets(&budgets, &results, Platform::Windows);
    let report = format_report(&outcomes, Platform::Windows);

    // Assert
    let lines: Vec<&str> = report.text.lines().collect();
    assert!(lines.first().is_some_and(|line| line.contains("windows")), "the report names the platform: {}", report.text);
    assert!(lines.iter().any(|line| line.contains("PASS") && line.contains("typing") && line.contains("1.5")), "{}", report.text);
    assert!(lines.iter().any(|line| line.contains("FAIL") && line.contains("memory") && line.contains("120")), "{}", report.text);
    assert!(lines.iter().any(|line| line.contains("NOT MEASURED") && line.contains("future") && line.contains("No harness yet.")), "{}", report.text);
    assert!(lines.iter().any(|line| line.contains("NOT APPLICABLE") && line.contains("old")), "{}", report.text);
    assert!(
        report.text.contains("passed 1")
            && report.text.contains("exceeded 1")
            && report.text.contains("not measured 1")
            && report.text.contains("not applicable 1"),
        "{}",
        report.text
    );
    assert_eq!((report.failure_count, report.measured_count, report.not_measured_count, report.not_applicable_count), (1, 2, 1, 1));
    assert!(lines.iter().all(|line| !line.contains("PASS") || !line.contains("memory")), "a failed budget is not a pass: {}", report.text);
}

#[test]
fn format_report_when_a_measurement_is_missing_should_count_it_as_a_failure() {
    // Arrange
    let budgets = budgets(&budget("typing", "typing_ms", 16.0, "ms"));
    let report = format_report(&evaluate_budgets(&budgets, &MeasurementResults::default(), Platform::Windows), Platform::Windows);

    // Assert
    assert!(report.text.contains("MISSING") && report.text.contains("typing"), "{}", report.text);
    assert_eq!(report.failure_count, 1, "{}", report.text);
}

#[test]
fn format_report_when_everything_passes_should_report_no_failures() {
    // Arrange
    let budgets = budgets(&budget("typing", "typing_ms", 16.0, "ms"));
    let mut results = MeasurementResults::default();
    results.insert_value("typing_ms", 2.0).expect("the measurement is new");

    // Act
    let report = format_report(&evaluate_budgets(&budgets, &results, Platform::MacOs), Platform::MacOs);

    // Assert
    assert_eq!(report.failure_count, 0);
    assert!(report.text.contains("PASS") && report.text.contains("16.00 ms") && report.text.contains("2.00 ms"), "{}", report.text);
}

#[test]
fn display_when_budget_units_are_formatted_should_include_the_unit() {
    // Arrange
    let budgets = budgets(&(budget("one", "one_ms", 16.0, "ms") + &budget("two", "two_s", 5.0, "seconds") + &budget("three", "three_mb", 100.0, "MB")));
    let mut results = MeasurementResults::default();
    results.insert_value("one_ms", 1.0).expect("the measurement is new");
    results.insert_value("two_s", 4.0).expect("the measurement is new");
    results.insert_value("three_mb", 50.0).expect("the measurement is new");

    // Act
    let report = format_report(&evaluate_budgets(&budgets, &results, Platform::Linux), Platform::Linux);

    // Assert
    assert!(report.text.contains("ms") && report.text.contains("100.00 MB") && report.text.contains("MB"), "{}", report.text);
    assert_eq!(BudgetUnit::Milliseconds.to_string(), "ms");
    assert_eq!(BudgetStatus::Measured.to_string(), "measured");
}
