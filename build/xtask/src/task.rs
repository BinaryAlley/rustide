//! The development tasks, started through [`run_task`].

use std::{ffi::OsStr, process::Command};

use anyhow::{Context, bail};

use crate::{WorkspaceMetadata, find_layer_violations, perf};

/// The names of the tasks, as errors list them.
const TASKS: &str = "layers, perf";

/// Runs the task that `arguments`, those behind the name of this program, begin with, as [`run_task`] does. No task takes arguments of its own.
///
/// # Errors
///
/// Returns an error when something stands behind the name of the task, before anything of it runs, and when [`run_task`] does.
pub fn run_command_line(arguments: &[String], cargo: &OsStr) -> anyhow::Result<String> {
    if let [task_name @ ("layers" | "perf"), unknown, ..] = arguments.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        bail!("unknown argument `{unknown}`; the task {task_name} takes no arguments, and the tasks are: {TASKS}");
    }
    run_task(arguments.first().map(String::as_str), cargo)
}

/// Runs the task named `task_name`, calling the cargo at `cargo` where the task needs it, and returns the line to report when the task passes.
///
/// # Errors
///
/// Returns an error when no task or an unknown task is named, when cargo cannot be run, or when the task finds a problem.
pub fn run_task(task_name: Option<&str>, cargo: &OsStr) -> anyhow::Result<String> {
    match task_name {
        Some("layers") => check_layers(cargo),
        Some("perf") => perf::run_perf(cargo, &perf::repository_root()?),
        Some(unknown_task) => bail!("unknown task `{unknown_task}`; the tasks are: {TASKS}"),
        None => bail!("no task given; the tasks are: {TASKS}"),
    }
}

/// Checks the workspace's crate graph against the layer table of AGENTS.md rule 21.
fn check_layers(cargo: &OsStr) -> anyhow::Result<String> {
    let output = Command::new(cargo).args(["metadata", "--format-version", "1", "--no-deps"]).output().context("running cargo metadata")?;
    if !output.status.success() {
        bail!("cargo metadata failed: {}", String::from_utf8_lossy(&output.stderr));
    }
    let metadata = WorkspaceMetadata::from_json(&output.stdout)?;
    let violations = find_layer_violations(&metadata);
    if !violations.is_empty() {
        let report: Vec<String> = violations.iter().map(ToString::to_string).collect();
        bail!("the crate graph breaks the layer table:\n{}", report.join("\n"));
    }
    Ok("the crate graph follows the layer table".to_owned())
}
