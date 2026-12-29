//! The `perf` task: checks the performance budgets in `perf/budgets.toml` with `cargo xtask perf`.
//!
//! The task reads the budgets, generates the reference files and repositories into the gitignored `temp/` folder when they are missing, runs the release-mode
//! measurement harness for each group of measurements the budgets ask for, compares every measured value with its target, and prints a table. A budget that is
//! marked as not measured, or that the harness could not measure on this platform, is printed as such and never as passed (AGENTS.md rule 53).

use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, bail};

use crate::{
    budget::{Budget, BudgetStatus, Platform, parse_budgets},
    budget_result::{BudgetReport, MeasurementResults, evaluate_budgets, format_report, parse_harness_output},
    reference_files::{ReferenceSizes, References, generate_references},
};

/// The budgets file, relative to the repository root.
const BUDGETS_PATH: &str = "perf/budgets.toml";

/// The folder under the repository root that holds the generated reference set.
const REFERENCES_FOLDER: &str = "temp/perf/references";

/// The package of the measurement harness example.
const HARNESS_PACKAGE: &str = "rustide";

/// The measurement harness example in [`HARNESS_PACKAGE`].
const HARNESS_EXAMPLE: &str = "perf";

/// The harness modes, each named by the measurements it reports.
const HARNESS_MODES: [(&str, &[&str]); 12] = [
    ("editor", &["editor.typing.p99_ms", "editor.scrolling.dropped_frames", "editor.long_line.frame_p99_ms"]),
    ("editor-host", &["editor.typing.unresponsive_host_p99_ms", "editor.opening.colors_asked_ms"]),
    ("task-list", &["task_list.typing_p99_ms"]),
    ("breakpoints", &["breakpoints.typing_p99_ms", "breakpoints.typing_in_session_p99_ms"]),
    ("immediate-window", &["immediate_window.huge_answer_ui_work_ms", "immediate_window.long_line_keys_p99_ms"]),
    ("git-real", &["git.first_state_ms", "git.save_to_row_ms"]),
    ("git-state", &["git.ui_thread_state_work_ms", "git.memory_100k_changed_files_mb"]),
    (
        "memory-profiler",
        &[
            "memory_profiler.types_1m_ms",
            "memory_profiler.retained_sizes_1m_ms",
            "memory_profiler.scattered_retained_sizes_1m_ms",
            "memory_profiler.most_memory_1m_mb",
            "memory_profiler.what_holds_1m_ms",
            "memory_profiler.sorted_objects_1m_ms",
        ],
    ),
    ("comparison", &["comparison.all_differences_100k_ms", "comparison.nothing_equal_100k_ms"]),
    (
        "comparison-view",
        &[
            "comparison_view.open_100k_ms",
            "comparison_view.new_differences_100k_ms",
            "comparison_view.typing_p99_ms",
            "comparison_view.dropped_frames",
            "comparison_view.next_difference_100k_ms",
            "comparison_view.mode_change_100k_ms",
            "comparison_view.undo_last_100k_ms",
        ],
    ),
    ("annotations", &["annotations.drawing_p99_ms", "annotations.dropped_frames"]),
    ("rename", &["rename.first_marks_100k_ms", "rename.typing_100k_p99_ms"]),
];

/// Runs the measurement for one harness mode.
type ModeRunner<'runner> = &'runner dyn Fn(&str, &References) -> anyhow::Result<MeasurementResults>;

/// Runs the `perf` task from the repository at `root`, with the cargo at `cargo`.
///
/// # Errors
///
/// Returns an error when the budgets cannot be read or checked, a reference file cannot be generated, the harness fails, or a measured budget is exceeded or
/// lacks a value.
pub(crate) fn run_perf(cargo: &OsStr, root: &Path) -> anyhow::Result<String> {
    let report = run_perf_in(cargo, root, &ReferenceSizes::default())?;
    print_report(&report)?;
    finish_report(&report)
}

/// Returns the root of the repository this program was built from.
///
/// # Errors
///
/// Returns an error when the manifest folder has no repository root above it.
pub(crate) fn repository_root() -> anyhow::Result<PathBuf> {
    let manifest_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_folder.parent().and_then(Path::parent).map(Path::to_path_buf).context("finding the repository root above build/xtask")
}

/// Runs the measurement with the production harness, using `sizes` for the reference set. The tests call it with small sizes.
///
/// # Errors
///
/// Returns an error under the conditions of [`run_perf`].
pub(crate) fn run_perf_in(cargo: &OsStr, root: &Path, sizes: &ReferenceSizes) -> anyhow::Result<BudgetReport> {
    let runner = |mode: &str, references: &References| run_harness_mode(cargo, root, mode, references);
    run_perf_with(root, sizes, Platform::current(), &runner)
}

/// Runs the budget check with `run_mode` taking every measurement mode.
///
/// # Errors
///
/// Returns an error under the conditions of [`run_perf`], other than those of running the harness, which `run_mode` reports.
pub(crate) fn run_perf_with(root: &Path, sizes: &ReferenceSizes, platform: Platform, run_mode: ModeRunner<'_>) -> anyhow::Result<BudgetReport> {
    let budgets_path = root.join(BUDGETS_PATH);
    let budgets_text = fs::read_to_string(&budgets_path).with_context(|| format!("reading {}", budgets_path.display()))?;
    let budgets = parse_budgets(&budgets_text)?;
    let modes = needed_modes(&budgets, platform);
    let mut results = MeasurementResults::new();
    if !modes.is_empty() {
        let references = generate_references(&root.join(REFERENCES_FOLDER), sizes)?;
        for mode in modes {
            let mode_results = run_mode(mode, &references).with_context(|| format!("running the performance harness mode `{mode}`"))?;
            results.merge(mode_results).with_context(|| format!("taking the results of the performance harness mode `{mode}`"))?;
        }
    }
    let outcomes = evaluate_budgets(&budgets, &results, platform);
    Ok(format_report(&outcomes, platform))
}

/// Returns the harness modes that the measured budgets of `budgets` need on `platform`, in the order of [`HARNESS_MODES`].
fn needed_modes(budgets: &[Budget], platform: Platform) -> Vec<&'static str> {
    let measurements: Vec<&str> =
        budgets.iter().filter(|budget| budget.status() == BudgetStatus::Measured && budget.applies_to(platform)).map(Budget::measurement).collect();
    HARNESS_MODES
        .iter()
        .filter(|(_, mode_measurements)| mode_measurements.iter().any(|measurement| measurements.contains(measurement)))
        .map(|(mode, _)| *mode)
        .collect()
}

/// Runs the harness example in `mode` in release mode, for the repository at `root`, and reads what it measured.
///
/// # Errors
///
/// Returns an error when cargo cannot be started, the harness fails, or its output is not valid.
fn run_harness_mode(cargo: &OsStr, root: &Path, mode: &str, references: &References) -> anyhow::Result<MeasurementResults> {
    let mut arguments: Vec<OsString> = vec![
        "run".into(),
        "--quiet".into(),
        "--release".into(),
        "--manifest-path".into(),
        root.join("Cargo.toml").into_os_string(),
        "--package".into(),
        HARNESS_PACKAGE.into(),
        "--example".into(),
        HARNESS_EXAMPLE.into(),
        "--".into(),
        mode.into(),
    ];
    arguments.extend([
        "--large-file".into(),
        references.large_file.clone().into_os_string(),
        "--typical-folder".into(),
        references.typical_folder.clone().into_os_string(),
        "--git-repository".into(),
        references.git_repository.clone().into_os_string(),
        "--git-saved-path".into(),
        references.git_saved_path.clone().into(),
        "--solution-file".into(),
        references.git_solution_file.clone().into_os_string(),
    ]);
    let output = Command::new(cargo).args(&arguments).output().with_context(|| format!("starting cargo for the performance harness mode `{mode}`"))?;
    if !output.status.success() {
        bail!("the performance harness mode `{mode}` failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    parse_harness_output(&output.stdout, mode)
}

/// Writes the report table to standard output.
///
/// # Errors
///
/// Returns an error when standard output cannot be written.
fn print_report(report: &BudgetReport) -> anyhow::Result<()> {
    let mut stdout = io::stdout();
    writeln!(stdout, "{}", report.text).context("writing the performance report")?;
    stdout.flush().context("writing the performance report")
}

/// Returns the one-line result of the task, or an error when a measured budget failed.
///
/// # Errors
///
/// Returns an error naming how many measured budgets failed.
fn finish_report(report: &BudgetReport) -> anyhow::Result<String> {
    if report.failure_count > 0 {
        bail!("{} performance budget(s) failed or had no measured value", report.failure_count);
    }
    if report.not_measured_count > 0 {
        Ok(format!("performance budgets checked: {} measured, {} not measured", report.measured_count, report.not_measured_count))
    } else if report.not_applicable_count > 0 {
        Ok(format!("performance budgets checked: {} measured, {} not applicable on this platform", report.measured_count, report.not_applicable_count))
    } else {
        Ok("all measured performance budgets pass".to_owned())
    }
}

#[cfg(test)]
#[path = "../tests/unit/perf.rs"]
mod tests;
