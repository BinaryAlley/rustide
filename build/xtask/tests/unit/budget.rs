//! Unit tests for [`Budget`], [`BudgetUnit`], [`Platform`] and [`parse_budgets`].

use crate::budget::{Budget, BudgetStatus, BudgetUnit, Platform, parse_budgets};

/// A valid measured budget on every platform, as text for `perf/budgets.toml`.
fn measured_budget(id: &str, measurement: &str) -> String {
    format!(
        r#"
[[budget]]
id = "{id}"
description = "Typing on the reference files."
source = "AGENTS.md rule 46"
measurement = "{measurement}"
target = 16
unit = "ms"
platforms = ["windows", "linux", "macos"]
status = "measured"
"#
    )
}

/// A valid budget that is not measured yet, with the extra lines `extra` appended.
fn unmeasured_budget(id: &str, measurement: &str, extra: &str) -> String {
    format!(
        r#"
[[budget]]
id = "{id}"
description = "Scrolling the tree."
source = "plan/TODO.md section 7"
measurement = "{measurement}"
unit = "frames"
platforms = ["windows", "linux"]
status = "not_measured"
{extra}
"#
    )
}

#[test]
fn parse_budgets_when_entries_are_valid_should_read_every_field() {
    // Arrange
    let text =
        format!("{}{}", measured_budget("typing", "editor.typing.p99_ms"), unmeasured_budget("tree", "explorer.tree_frames", r#"reason = "No harness yet.""#));
    let text = format!("{text}\n");

    // Act
    let budgets = parse_budgets(&text).expect("the budgets file is valid");

    // Assert
    assert_eq!(budgets.len(), 2);
    let measured = &budgets[0];
    assert_eq!(
        (
            measured.id(),
            measured.description.as_str(),
            measured.source.as_str(),
            measured.measurement(),
            measured.target(),
            measured.unit(),
            measured.platforms.as_slice(),
            measured.status(),
            measured.reason()
        ),
        (
            "typing",
            "Typing on the reference files.",
            "AGENTS.md rule 46",
            "editor.typing.p99_ms",
            Some(16.0),
            BudgetUnit::Milliseconds,
            &[Platform::Windows, Platform::Linux, Platform::MacOs][..],
            BudgetStatus::Measured,
            None,
        )
    );
    let unmeasured = &budgets[1];
    assert_eq!(
        (unmeasured.target(), unmeasured.unit(), unmeasured.status(), unmeasured.reason()),
        (None, BudgetUnit::Frames, BudgetStatus::NotMeasured, Some("No harness yet."))
    );
}

#[test]
fn parse_budgets_when_units_and_platforms_are_known_should_keep_them() {
    // Arrange
    let cases = [
        ("ms", BudgetUnit::Milliseconds, "milliseconds"),
        ("seconds", BudgetUnit::Seconds, "seconds"),
        ("frames", BudgetUnit::Frames, "frames"),
        ("MB", BudgetUnit::Megabytes, "megabytes"),
    ];

    for (unit_name, expected, case) in cases {
        let text = measured_budget("budget", "measurement").replace(r#"unit = "ms""#, &format!(r#"unit = "{unit_name}""#));

        // Act
        let budgets = parse_budgets(&text).expect("the unit is valid");

        // Assert
        assert_eq!(budgets.first().map(Budget::unit), Some(expected), "case: {case}");
    }
}

#[test]
fn display_when_units_and_platforms_are_given_should_write_their_names() {
    // Arrange
    let cases = [
        (BudgetUnit::Milliseconds.to_string(), "ms"),
        (BudgetUnit::Seconds.to_string(), "seconds"),
        (BudgetUnit::Frames.to_string(), "frames"),
        (BudgetUnit::Megabytes.to_string(), "MB"),
        (Platform::Windows.to_string(), "windows"),
        (Platform::Linux.to_string(), "linux"),
        (Platform::MacOs.to_string(), "macos"),
    ];

    // Assert
    assert!(cases.iter().all(|(actual, expected)| actual == expected), "{cases:?}");
    assert!(matches!(Platform::current(), Platform::Windows | Platform::Linux | Platform::MacOs));
}

#[test]
fn applies_to_when_platform_is_listed_should_return_true_only_for_it() {
    // Arrange
    let text = measured_budget("budget", "measurement").replace(r#"["windows", "linux", "macos"]"#, r#"["windows", "macos"]"#);
    let budget = parse_budgets(&text).and_then(|budgets| budgets.into_iter().next().ok_or_else(|| anyhow::anyhow!("no budget")));

    // Act
    let budget = budget.expect("the budget is valid");

    // Assert
    assert!(budget.applies_to(Platform::Windows) && budget.applies_to(Platform::MacOs) && !budget.applies_to(Platform::Linux));
}

#[test]
fn parse_budgets_when_status_is_measured_without_target_should_fail() {
    // Arrange
    let text = measured_budget("typing", "editor.typing.p99_ms").replace("target = 16\n", "");

    // Act
    let result = parse_budgets(&text);

    // Assert
    let error = result.expect_err("a measured budget needs a target");
    assert!(error.to_string().contains("typing") && error.to_string().contains("target"), "unexpected error: {error}");
}

#[test]
fn parse_budgets_when_target_is_negative_or_not_finite_should_fail() {
    // Arrange
    let cases = [("-1", "negative"), ("nan", "nan"), ("inf", "infinite")];

    for (target, case) in cases {
        let text = measured_budget("typing", "editor.typing.p99_ms").replace("target = 16", &format!("target = {target}"));

        // Act
        let result = parse_budgets(&text);

        // Assert
        let error = result.expect_err("the target must be non-negative and finite");
        assert!(error.to_string().contains("typing"), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn parse_budgets_when_status_is_not_measured_without_reason_should_fail() {
    // Arrange
    let text = unmeasured_budget("tree", "explorer.tree_frames", "");

    // Act
    let result = parse_budgets(&text);

    // Assert
    let error = result.expect_err("an unmeasured budget needs a reason");
    assert!(error.to_string().contains("tree") && error.to_string().contains("reason"), "unexpected error: {error}");
}

#[test]
fn parse_budgets_when_reason_is_blank_should_fail() {
    // Arrange
    let text = unmeasured_budget("tree", "explorer.tree_frames", r#"reason = "   ""#);

    // Act
    let result = parse_budgets(&text);

    // Assert
    let error = result.expect_err("a blank reason does not say why");
    assert!(error.to_string().contains("reason"), "unexpected error: {error}");
}

#[test]
fn parse_budgets_when_measured_budget_gives_reason_should_fail() {
    // Arrange
    let text = format!("{}reason = \"not needed\"\n", measured_budget("typing", "editor.typing.p99_ms"));

    // Act
    let result = parse_budgets(&text);

    // Assert
    let error = result.expect_err("a measured budget has no reason");
    assert!(error.to_string().contains("typing") && error.to_string().contains("reason"), "unexpected error: {error}");
}

#[test]
fn parse_budgets_when_identifiers_or_measurements_repeat_should_fail() {
    // Arrange
    let cases = [
        ("the same id", format!("{}{}", measured_budget("typing", "one"), measured_budget("typing", "two")), "typing"),
        ("the same measurement", format!("{}{}", measured_budget("one", "measurement"), measured_budget("two", "measurement")), "measurement"),
    ];

    for (case, text, expected) in cases {
        // Act
        let result = parse_budgets(&text);

        // Assert
        let error = result.expect_err("duplicates must be rejected");
        assert!(error.to_string().contains(expected), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn parse_budgets_when_text_is_not_a_list_of_budgets_should_fail() {
    // Arrange
    let cases = [
        ("empty", ""),
        ("not toml", "[[budget]\nid = 1"),
        ("no budgets", "# only a comment\n"),
        ("unknown field", &format!("{}extra = 1\n", measured_budget("typing", "editor.typing.p99_ms"))),
        ("wrong type", &measured_budget("typing", "editor.typing.p99_ms").replace("target = 16", r#"target = "16""#)),
    ];

    for (case, text) in cases {
        // Act
        let result = parse_budgets(text);

        // Assert
        assert!(result.is_err(), "case: {case} must be rejected");
    }
}

#[test]
fn parse_budgets_when_a_value_is_unknown_or_blank_should_fail() {
    // Arrange
    let valid = measured_budget("typing", "editor.typing.p99_ms");
    let cases = [
        ("unknown unit", valid.replace(r#"unit = "ms""#, r#"unit = "hours""#), "hours"),
        ("unknown platform", valid.replace(r#"["windows", "linux", "macos"]"#, r#"["windows", "beos"]"#), "beos"),
        ("unknown status", valid.replace(r#"status = "measured""#, r#"status = "maybe""#), "maybe"),
        ("no platforms", valid.replace(r#"["windows", "linux", "macos"]"#, "[]"), "platforms"),
        ("repeated platform", valid.replace(r#"["windows", "linux", "macos"]"#, r#"["windows", "windows"]"#), "windows"),
        ("blank id", valid.replace(r#"id = "typing""#, r#"id = " ""#), "id"),
        ("blank description", valid.replace("Typing on the reference files.", " "), "description"),
        ("blank source", valid.replace("AGENTS.md rule 46", " "), "source"),
        ("blank measurement", valid.replace("editor.typing.p99_ms", " "), "measurement"),
    ];

    for (case, text, expected) in cases {
        // Act
        let result = parse_budgets(&text);

        // Assert
        let error = result.expect_err("the invalid value must be rejected");
        assert!(error.to_string().contains(expected), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn parse_budgets_when_given_the_repository_file_should_read_every_budget() {
    // Act
    let budgets = parse_budgets(include_str!("../../../../perf/budgets.toml")).expect("perf/budgets.toml is valid");

    // Assert
    assert!(budgets.len() >= 7, "the file holds the measured budgets and the planned ones: {}", budgets.len());
    let measured: Vec<&str> = budgets.iter().filter(|budget| budget.status() == BudgetStatus::Measured).map(Budget::measurement).collect();
    for required in [
        "editor.typing.p99_ms",
        "editor.typing.unresponsive_host_p99_ms",
        "editor.opening.colors_asked_ms",
        "editor.scrolling.dropped_frames",
        "git.ui_thread_state_work_ms",
        "git.save_to_row_ms",
        "git.first_state_ms",
        "git.memory_100k_changed_files_mb",
    ] {
        assert!(measured.contains(&required), "{required} is a measured budget");
    }
    let unmeasured: Vec<&str> = budgets.iter().filter(|budget| budget.status() == BudgetStatus::NotMeasured).map(Budget::id).collect();
    for required in ["shell.window_open", "explorer.tree_scroll_dropped_frames", "files.burst_1000_changes"] {
        assert!(unmeasured.contains(&required), "{required} is recorded as not measured yet");
    }
    assert!(budgets.iter().all(|budget| budget.target().is_none_or(|target| target >= 0.0)), "every recorded target is a non-negative number");
}

#[test]
fn parse_budgets_when_id_has_whitespace_should_fail() {
    // Arrange
    let text = measured_budget("typing one", "editor.typing.p99_ms");

    // Act
    let result = parse_budgets(&text);

    // Assert
    let error = result.expect_err("an id is a single token");
    assert!(error.to_string().contains("id"), "unexpected error: {error}");
}
