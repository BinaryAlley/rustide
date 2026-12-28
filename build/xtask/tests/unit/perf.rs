//! Unit tests for the `perf` task: which harness modes run, how results are merged, and what the task reports.

use std::{cell::RefCell, ffi::OsStr, fs};

use tempfile::TempDir;

use crate::{
    budget::{Budget, Platform, parse_budgets},
    budget_result::{MeasurementResults, format_report},
    perf::{finish_report, needed_modes, print_report, repository_root, run_perf_in, run_perf_with},
    reference_files::{ReferenceSizes, References},
};

/// Returns small reference sizes, so that a test that generates them stays fast.
fn small_sizes() -> ReferenceSizes {
    ReferenceSizes { large_line_count: 20, typical_file_count: 1, typical_file_lines: 10, git_file_count: 4, solution_project_count: 1, seed: 5 }
}

/// Writes `budgets` to `root/perf/budgets.toml`.
fn write_budgets(root: &TempDir, budgets: &str) {
    let folder = root.path().join("perf");
    fs::create_dir_all(&folder).expect("the budgets folder can be created");
    fs::write(folder.join("budgets.toml"), budgets).expect("the budgets file can be written");
}

/// Returns a measured budget on every platform whose measurement is `measurement`.
fn measured_budget(measurement: &str) -> String {
    format!(
        r#"
[[budget]]
id = "typing"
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

#[test]
fn needed_modes_when_budgets_are_measured_should_run_only_the_modes_that_measure_them() {
    // Arrange
    let root = TempDir::new().expect("the temporary folder exists");
    write_budgets(&root, &measured_budget("git.first_state_ms"));
    let sizes = small_sizes();
    let calls = RefCell::new(Vec::<String>::new());

    let run_mode = |mode: &str, _references: &References| {
        calls.borrow_mut().push(mode.to_owned());
        let mut results = MeasurementResults::new();
        if mode == "git-real" {
            results.insert_value("git.first_state_ms", 12.0).expect("the measurement is new");
        }
        Ok(results)
    };

    // Act
    let report = run_perf_with(root.path(), &sizes, Platform::Windows, &run_mode).expect("the check runs");
    let modes = calls.borrow().clone();

    // Assert
    assert_eq!(modes, ["git-real"]);
    assert!(report.text.contains("PASS") && report.text.contains("typing"), "{}", report.text);
    assert_eq!((report.failure_count, report.measured_count), (0, 1));
}

/// Covers TASKLIST-024: the budget for typing while the Task List follows the document is measured by a mode of its own.
#[test]
fn needed_modes_when_the_task_list_budget_is_measured_should_run_the_task_list_mode() {
    // Arrange
    let root = TempDir::new().expect("the temporary folder exists");
    write_budgets(&root, &measured_budget("task_list.typing_p99_ms"));
    let sizes = small_sizes();
    let calls = RefCell::new(Vec::<String>::new());
    let run_mode = |mode: &str, _references: &References| {
        calls.borrow_mut().push(mode.to_owned());
        let mut results = MeasurementResults::new();
        results.insert_value("task_list.typing_p99_ms", 3.0).expect("the measurement is new");
        Ok(results)
    };

    // Act
    let report = run_perf_with(root.path(), &sizes, Platform::Windows, &run_mode).expect("the check runs");
    let modes = calls.borrow().clone();

    // Assert
    assert_eq!(modes, ["task-list"]);
    assert_eq!((report.failure_count, report.measured_count), (0, 1));
}

/// Covers BREAKPOINT-070: the budgets for typing above many breakpoints are measured by one mode of their own.
#[test]
fn needed_modes_when_the_breakpoint_budgets_are_measured_should_run_the_breakpoints_mode_once() {
    // Arrange
    let root = TempDir::new().expect("the temporary folder exists");
    let measurements = ["breakpoints.typing_p99_ms", "breakpoints.typing_in_session_p99_ms"];
    write_budgets(&root, &measurements.map(|measurement| measured_budget(measurement).replace("\"typing\"", &format!("\"{measurement}\""))).concat());
    let sizes = small_sizes();
    let calls = RefCell::new(Vec::<String>::new());
    let run_mode = |mode: &str, _references: &References| {
        calls.borrow_mut().push(mode.to_owned());
        let mut results = MeasurementResults::new();
        for measurement in measurements {
            results.insert_value(measurement, 3.0).expect("the measurement is new");
        }
        Ok(results)
    };

    // Act
    let report = run_perf_with(root.path(), &sizes, Platform::Windows, &run_mode).expect("the check runs");
    let modes = calls.borrow().clone();

    // Assert
    assert_eq!(modes, ["breakpoints"]);
    assert_eq!((report.failure_count, report.measured_count), (0, 2));
}

/// Covers IMMEDIATE-005: the budgets for huge answers in the Immediate window are measured by one mode of their own.
#[test]
fn needed_modes_when_the_immediate_window_budgets_are_measured_should_run_the_immediate_window_mode_once() {
    // Arrange
    let root = TempDir::new().expect("the temporary folder exists");
    let measurements = ["immediate_window.huge_answer_ui_work_ms", "immediate_window.long_line_keys_p99_ms"];
    write_budgets(&root, &measurements.map(|measurement| measured_budget(measurement).replace("\"typing\"", &format!("\"{measurement}\""))).concat());
    let calls = RefCell::new(Vec::<String>::new());
    let run_mode = |mode: &str, _references: &References| {
        calls.borrow_mut().push(mode.to_owned());
        let mut results = MeasurementResults::new();
        for measurement in measurements {
            results.insert_value(measurement, 3.0).expect("the measurement is new");
        }
        Ok(results)
    };

    // Act
    let report = run_perf_with(root.path(), &small_sizes(), Platform::Windows, &run_mode).expect("the check runs");

    // Assert
    assert_eq!(calls.borrow().as_slice(), ["immediate-window"]);
    assert_eq!((report.failure_count, report.measured_count), (0, 2));
}

/// Covers MEMPROF-131: the budgets of the Memory Profiler are measured by one mode of their own.
#[test]
fn needed_modes_when_a_memory_profiler_budget_is_measured_should_run_the_memory_profiler_mode() {
    let measurements = [
        "memory_profiler.types_1m_ms",
        "memory_profiler.retained_sizes_1m_ms",
        "memory_profiler.most_memory_1m_mb",
        "memory_profiler.what_holds_1m_ms",
        "memory_profiler.sorted_objects_1m_ms",
        "memory_profiler.scattered_retained_sizes_1m_ms",
    ];
    for measurement in measurements {
        // Arrange
        let root = TempDir::new().expect("the temporary folder exists");
        write_budgets(&root, &measured_budget(measurement));
        let calls = RefCell::new(Vec::<String>::new());
        let run_mode = |mode: &str, _references: &References| {
            calls.borrow_mut().push(mode.to_owned());
            let mut results = MeasurementResults::new();
            results.insert_value(measurement, 3.0).expect("the measurement is new");
            Ok(results)
        };

        // Act
        let report = run_perf_with(root.path(), &small_sizes(), Platform::Windows, &run_mode).expect("the check runs");

        // Assert
        assert_eq!(calls.borrow().as_slice(), ["memory-profiler"], "{measurement}");
        assert_eq!((report.failure_count, report.measured_count), (0, 1), "{measurement}");
    }
}

/// Covers COMPARE-110: the budgets for finding differences are in the repository's file and are measured by one mode of their own.
#[test]
fn needed_modes_when_the_comparison_budgets_are_measured_should_run_the_comparison_mode_once() {
    // Arrange
    let budgets = parse_budgets(include_str!("../../../../perf/budgets.toml")).expect("perf/budgets.toml is valid");
    let of_comparison: Vec<Budget> = budgets.into_iter().filter(|budget| budget.measurement().starts_with("comparison.")).collect();

    // Act
    let modes = needed_modes(&of_comparison, Platform::Windows);

    // Assert
    assert_eq!(modes, ["comparison"]);
    let targets: Vec<(&str, Option<f64>)> = of_comparison.iter().map(|budget| (budget.measurement(), budget.target())).collect();
    assert_eq!(targets, [("comparison.all_differences_100k_ms", Some(300.0)), ("comparison.nothing_equal_100k_ms", Some(1_000.0))]);
}

#[test]
fn run_perf_with_when_budgets_need_no_harness_should_report_not_measured_without_generating_references() {
    // Arrange
    let root = TempDir::new().expect("the temporary folder exists");
    write_budgets(
        &root,
        r#"
[[budget]]
id = "future"
description = "A future measurement."
source = "plan/TODO.md section 7"
measurement = "future_ms"
unit = "ms"
platforms = ["windows", "linux", "macos"]
status = "not_measured"
reason = "No harness yet."
"#,
    );
    let sizes = small_sizes();
    let run_mode = |_mode: &str, _references: &References| -> anyhow::Result<MeasurementResults> { panic!("no harness mode may run") };

    // Act
    let report = run_perf_with(root.path(), &sizes, Platform::Linux, &run_mode).expect("the check runs");

    // Assert
    assert!(report.text.contains("NOT MEASURED") && report.text.contains("No harness yet."), "{}", report.text);
    assert_eq!((report.failure_count, report.measured_count, report.not_measured_count), (0, 0, 1));
    assert!(!root.path().join("temp").exists(), "no reference file is generated when nothing is measured");
}

#[test]
fn run_perf_with_when_a_measured_budget_has_no_value_should_fail_as_missing() {
    // Arrange
    let root = TempDir::new().expect("the temporary folder exists");
    write_budgets(&root, &measured_budget("editor.typing.p99_ms"));
    let sizes = small_sizes();
    let run_mode = |_mode: &str, _references: &References| Ok(MeasurementResults::new());

    // Act
    let report = run_perf_with(root.path(), &sizes, Platform::Windows, &run_mode).expect("the check runs");
    let result = finish_report(&report);

    // Assert
    assert!(report.text.contains("MISSING") && report.text.contains("editor.typing.p99_ms"), "{}", report.text);
    assert_eq!(report.failure_count, 1);
    let error = result.expect_err("a measured budget without a value is a failure");
    assert!(error.to_string().contains("1 performance budget"), "unexpected error: {error}");
}

#[test]
fn run_perf_with_when_a_budget_is_exceeded_should_fail_and_keep_other_results() {
    // Arrange
    let root = TempDir::new().expect("the temporary folder exists");
    write_budgets(&root, &(measured_budget("git.first_state_ms") + &measured_budget("git.save_to_row_ms").replace("id = \"typing\"", "id = \"saving\"")));
    let sizes = small_sizes();
    let run_mode = |_mode: &str, _references: &References| {
        let mut results = MeasurementResults::new();
        results.insert_value("git.first_state_ms", 12.0).expect("the measurement is new");
        results.insert_value("git.save_to_row_ms", 20.0).expect("the measurement is new");
        Ok(results)
    };

    // Act
    let report = run_perf_with(root.path(), &sizes, Platform::Windows, &run_mode).expect("the check runs");

    // Assert
    assert!(report.text.contains("PASS") && report.text.contains("typing"), "{}", report.text);
    assert!(report.text.contains("FAIL") && report.text.contains("saving"), "{}", report.text);
    assert_eq!((report.failure_count, report.measured_count), (1, 2));
    let error = finish_report(&report).expect_err("an exceeded budget fails the task");
    assert!(error.to_string().contains("1 performance budget"), "unexpected error: {error}");
}

#[test]
fn run_perf_with_when_the_harness_reports_a_reason_should_report_not_measured() {
    // Arrange
    let root = TempDir::new().expect("the temporary folder exists");
    write_budgets(&root, &measured_budget("git.memory_100k_changed_files_mb"));
    let sizes = small_sizes();
    let run_mode = |_mode: &str, _references: &References| {
        let mut results = MeasurementResults::new();
        results.insert_not_measured("git.memory_100k_changed_files_mb", "no resident memory reading on this platform").expect("the reason is new");
        Ok(results)
    };

    // Act
    let report = run_perf_with(root.path(), &sizes, Platform::Linux, &run_mode).expect("the check runs");

    // Assert
    assert!(report.text.contains("NOT MEASURED") && report.text.contains("resident memory"), "{}", report.text);
    assert_eq!(report.failure_count, 0);
    assert!(finish_report(&report).is_ok_and(|message| message.contains("not measured")));
}

#[test]
fn run_perf_with_when_the_harness_fails_should_fail_the_task() {
    // Arrange
    let root = TempDir::new().expect("the temporary folder exists");
    write_budgets(&root, &measured_budget("editor.typing.p99_ms"));
    let sizes = small_sizes();
    let run_mode = |_mode: &str, _references: &References| -> anyhow::Result<MeasurementResults> { anyhow::bail!("the harness stopped") };

    // Act
    let result = run_perf_with(root.path(), &sizes, Platform::Windows, &run_mode);

    // Assert
    let error = result.expect_err("a failed harness mode fails the task");
    let message = format!("{error:#}");
    assert!(message.contains("editor") && message.contains("the harness stopped"), "unexpected error: {message}");
}

#[test]
fn run_perf_with_when_measurements_repeat_between_modes_should_fail() {
    // Arrange
    let root = TempDir::new().expect("the temporary folder exists");
    write_budgets(&root, &(measured_budget("editor.typing.p99_ms") + &measured_budget("git.first_state_ms").replace("id = \"typing\"", "id = \"git\"")));
    let sizes = small_sizes();
    let run_mode = |_mode: &str, _references: &References| {
        let mut results = MeasurementResults::new();
        results.insert_value("editor.typing.p99_ms", 1.0).expect("the measurement is new");
        Ok(results)
    };

    // Act
    let result = run_perf_with(root.path(), &sizes, Platform::Windows, &run_mode);

    // Assert
    let error = result.expect_err("two modes reporting the same measurement is a harness mistake");
    assert!(format!("{error:#}").contains("more than once"), "unexpected error: {error:#}");
}

#[test]
fn run_perf_with_when_a_budget_file_is_missing_or_invalid_should_fail() {
    // Arrange
    let root = TempDir::new().expect("the temporary folder exists");
    let sizes = small_sizes();
    let run_mode = |_mode: &str, _references: &References| -> anyhow::Result<MeasurementResults> { panic!("no harness mode may run") };

    // Act
    let missing = run_perf_with(root.path(), &sizes, Platform::Windows, &run_mode);
    write_budgets(&root, "not budgets");
    let invalid = run_perf_with(root.path(), &sizes, Platform::Windows, &run_mode);

    // Assert
    assert!(missing.is_err_and(|error| error.to_string().contains("budgets.toml")), "a missing file is reported");
    assert!(invalid.is_err_and(|error| error.to_string().contains("budgets.toml")), "an invalid file is reported");
}

#[test]
fn run_perf_in_when_cargo_cannot_start_should_fail_after_generating_small_references() {
    // Arrange
    let root = TempDir::new().expect("the temporary folder exists");
    write_budgets(&root, &measured_budget("editor.typing.p99_ms"));
    let sizes = small_sizes();

    // Act
    let result = run_perf_in(OsStr::new("this-cargo-does-not-exist-anywhere"), root.path(), &sizes);

    // Assert
    let error = result.expect_err("a missing cargo fails the task");
    let message = format!("{error:#}");
    assert!(message.contains("editor") && message.contains("cargo"), "unexpected error: {message}");
    assert!(root.path().join("temp/perf/references/files/large.cs").is_file(), "the reference set was generated before the harness ran");
}

#[test]
fn finish_report_when_everything_passes_or_does_not_apply_should_say_so() {
    // Arrange
    let root = TempDir::new().expect("the temporary folder exists");
    write_budgets(&root, &measured_budget("editor.typing.p99_ms"));
    let sizes = small_sizes();
    let run_mode = |_mode: &str, _references: &References| {
        let mut results = MeasurementResults::new();
        results.insert_value("editor.typing.p99_ms", 1.0).expect("the measurement is new");
        Ok(results)
    };
    let passing = run_perf_with(root.path(), &sizes, Platform::Windows, &run_mode).expect("the check runs");
    let text = passing.text.clone();
    let report = format_report(&[], Platform::Windows);

    // Act
    let message = finish_report(&passing).expect("everything passes");
    let empty_message = finish_report(&report).expect("nothing failed");

    // Assert
    assert!(text.contains("PASS"), "{text}");
    assert!(message.contains("pass"), "the passing message says so: {message}");
    assert!(empty_message.contains("pass"), "an empty report passes: {empty_message}");
}

#[test]
fn print_report_when_called_should_write_the_table() {
    // Arrange
    let report = format_report(&[], Platform::Windows);

    // Act
    let result = print_report(&report);

    // Assert
    assert!(result.is_ok(), "writing a report to standard output does not fail");
}

#[test]
fn repository_root_when_called_should_be_the_folder_with_the_workspace_manifest() {
    // Arrange
    let root = repository_root().expect("the repository root is found");

    // Act
    let has_manifest = root.join("Cargo.toml").is_file();

    // Assert
    assert!(has_manifest, "the root holds the workspace manifest: {}", root.display());
    assert!(root.join("perf").join("budgets.toml").is_file());
}

/// Covers COMPARE-110: the budgets for a comparison on the screen are in the repository's file and are measured by one mode of their own.
#[test]
fn needed_modes_when_the_comparison_view_budgets_are_measured_should_run_the_comparison_view_mode_once() {
    // Arrange
    let budgets = parse_budgets(include_str!("../../../../perf/budgets.toml")).expect("perf/budgets.toml is valid");
    let of_view: Vec<Budget> = budgets.into_iter().filter(|budget| budget.measurement().starts_with("comparison_view.")).collect();

    // Act
    let modes = needed_modes(&of_view, Platform::Windows);

    // Assert
    assert_eq!(modes, ["comparison-view"]);
    let targets: Vec<Option<f64>> = of_view.iter().map(Budget::target).collect();
    assert_eq!(targets, [Some(100.0), Some(350.0), Some(16.0), Some(0.0), Some(50.0), Some(50.0), Some(50.0)]);
}

/// Covers GITLINK-044: the budgets for a long text with notes are in the repository's file and are measured by one mode of their own.
#[test]
fn needed_modes_when_the_annotations_budgets_are_measured_should_run_the_annotations_mode_once() {
    // Arrange
    let budgets = parse_budgets(include_str!("../../../../perf/budgets.toml")).expect("perf/budgets.toml is valid");
    let of_notes: Vec<Budget> = budgets.into_iter().filter(|budget| budget.measurement().starts_with("annotations.")).collect();

    // Act
    let modes = needed_modes(&of_notes, Platform::Windows);

    // Assert
    assert_eq!(modes, ["annotations"]);
    let targets: Vec<Option<f64>> = of_notes.iter().map(Budget::target).collect();
    assert_eq!(targets, [Some(16.0), Some(0.0)]);
}

/// Covers RENAME-011 and RENAME-012: the budgets for an open rename are in the repository's file and are measured by one mode of their own.
#[test]
fn needed_modes_when_the_rename_budgets_are_measured_should_run_the_rename_mode_once() {
    // Arrange
    let budgets = parse_budgets(include_str!("../../../../perf/budgets.toml")).expect("perf/budgets.toml is valid");
    let of_rename: Vec<Budget> = budgets.into_iter().filter(|budget| budget.measurement().starts_with("rename.")).collect();

    // Act
    let modes = needed_modes(&of_rename, Platform::Windows);

    // Assert
    assert_eq!(modes, ["rename"]);
    let targets: Vec<Option<f64>> = of_rename.iter().map(Budget::target).collect();
    assert_eq!(targets, [Some(500.0), Some(16.0)]);
}
