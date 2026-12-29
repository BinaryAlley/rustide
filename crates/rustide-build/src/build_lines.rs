//! The lines that Rustide adds to the output of a build (BUILD-045, OUTPUT-044).

use std::path::Path;

use rustide_host_protocol::{BuildProject, BuildStartedNotification, BuildTask, ProjectBuildOutcome, SkipReason};

use crate::{
    build_job::BuildJob,
    build_state::BuildState,
    build_task_words::{task_name, task_progress},
    ended_build::EndedBuild,
    project_record::project_name,
};

/// Returns the line that says that `job` started, a build of the solution `solution_name` or of projects in it.
pub(crate) fn build_started(job: &BuildJob, solution_name: &str, started: &BuildStartedNotification) -> String {
    // The time of day without the fractions and the offset from UTC that can follow it.
    let time = started.started_at.split_once('T').and_then(|(_, time)| time.get(..8)).unwrap_or(&started.started_at);
    let what = match job.project_paths() {
        None => format!("solution {solution_name}"),
        Some([project]) => format!("project {}", project_name(&project.to_string_lossy())),
        Some(projects) => format!("{} projects", projects.len()),
    };
    format!("{} {what}{} at {time}", task_progress(job.task()), parenthesized(&[Some(&started.configuration), Some(&started.platform)]))
}

/// Returns the line that says that `project` started, which `job` covers. The output puts the project's number before it.
pub(crate) fn project_started(job: &BuildJob, project: &BuildProject) -> String {
    let settings = parenthesized(&[project.configuration.as_deref(), project.platform.as_deref()]);
    let doing = task_progress(job.task_for(Path::new(&project.path))).to_lowercase();
    format!(" --- {}: {doing}{settings}", project_name(&project.path))
}

/// Returns the line that says that `project` ended with `outcome`, or `None` when the tools have said it. The output puts the project's number before it.
pub(crate) fn project_finished(project: &BuildProject, outcome: &ProjectBuildOutcome) -> Option<String> {
    let result = match outcome {
        ProjectBuildOutcome::Succeeded | ProjectBuildOutcome::Failed => return None,
        ProjectBuildOutcome::UpToDate => "up to date".to_owned(),
        ProjectBuildOutcome::Skipped { reason: SkipReason::DependencyFailed { project_path } } => {
            format!("skipped, because {} failed", project_name(project_path))
        }
        ProjectBuildOutcome::Skipped { reason: SkipReason::NotInConfiguration } => "skipped, because the solution's configuration leaves it out".to_owned(),
    };
    Some(format!(" --- {}: {result}", project_name(&project.path)))
}

/// Returns the line that stands for `count` lines that were left out.
pub(crate) fn lines_left_out(count: u64) -> String {
    let lines = if count == 1 { "line was" } else { "lines were" };
    format!("--- {count} {lines} left out here, because the build wrote faster than Rustide could read ---")
}

/// Returns the line that says how a build that did `task` ended.
pub(crate) fn build_ended(task: BuildTask, ended: &EndedBuild) -> String {
    let what = if ended.state == BuildState::Cancelled { "cancelled after" } else { "finished in" };
    let projects = ended.projects;
    format!(
        "=== {} {what} {:.1} seconds: {} succeeded, {} failed, {} up to date, {} skipped ===",
        task_name(task),
        ended.duration.as_secs_f64(),
        projects.succeeded,
        projects.failed,
        projects.up_to_date,
        projects.skipped
    )
}

/// Returns those of `parts` that are there, in parentheses after a space, or nothing when none is.
fn parenthesized(parts: &[Option<&str>]) -> String {
    let known: Vec<&str> = parts.iter().copied().flatten().collect();
    if known.is_empty() { String::new() } else { format!(" ({})", known.join(", ")) }
}

#[cfg(test)]
#[path = "../tests/unit/build_lines.rs"]
mod tests;
