//! The development tasks, started through [`run_task`].

use std::{ffi::OsStr, process::Command};

use anyhow::{Context, bail};

use crate::{WorkspaceMetadata, find_layer_violations, perf};

/// Runs the task named `task_name`, calling the cargo at `cargo` where the task needs it, and returns the line to report when the task passes.
///
/// # Errors
///
/// Returns an error when no task or an unknown task is named, when cargo cannot be run, or when the task finds a problem.
pub fn run_task(task_name: Option<&str>, cargo: &OsStr) -> anyhow::Result<String> {
    match task_name {
        Some("layers") => check_layers(cargo),
        Some("perf") => perf::run_perf(cargo, &perf::repository_root()?),
        Some(unknown_task) => bail!("unknown task `{unknown_task}`; the tasks are: layers, perf"),
        None => bail!("no task given; the tasks are: layers, perf"),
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
