//! Unit tests for [`BuildReporter`].

use std::{env, path::PathBuf, sync::Arc};

use gpui::TestAppContext;
use rustide_host_protocol::{
    BuildDiagnostic, BuildOutput, BuildOutputNotification, BuildProject, BuildSeverity, BuildTask, ProjectBuildFinishedNotification, ProjectBuildOutcome,
    ProjectNumber, RequestId,
};
use rustide_user_interface::{ErrorListService, OutputService, SolutionService, StateRegistry, register_shell_states};
use rustide_workspace::{HostLaunchOptions, OutputText};
use serde_json::{Value, json};

use crate::{build_ending::BuildEnding, build_job::BuildJob, build_record::BuildRecord, build_reporter::BuildReporter, build_state::BuildState};

/// Returns a reporter that writes to the output and the Error List of `context`, and the output.
fn reporter_in(context: &TestAppContext) -> Result<(BuildReporter, OutputText), &'static str> {
    context.update(|app| {
        let options = HostLaunchOptions::new(PathBuf::from("dotnet"), PathBuf::from("Rustide.Host.dll"));
        let solution = gpui::AppContext::new(app, |_| SolutionService::new(options));
        register_shell_states(app, &solution)?;
        let output = OutputService::register(app, "Build")?;
        let (reporter, _unpublished) = BuildReporter::new(output.clone(), ErrorListService::source(app, "Build")?);
        Ok((reporter, output))
    })
}

/// Returns the record of the build `number`.
fn record(number: u64) -> Arc<BuildRecord> {
    let (changes, _changed) = async_channel::bounded(1);
    Arc::new(BuildRecord::new(number, PathBuf::from("/shop/Shop.slnx"), changes))
}

/// Returns the project that the tests build.
fn project() -> BuildProject {
    BuildProject { number: ProjectNumber::new(1), path: "/shop/Shop.Core.csproj".to_owned(), configuration: None, platform: None }
}

/// Returns a batch with one error of each of the projects `numbers`, at the line `line` of a file.
fn batch(numbers: &[Option<u32>], line: u32) -> BuildOutputNotification {
    let diagnostic = BuildDiagnostic {
        severity: BuildSeverity::Error,
        code: None,
        text: "broken".to_owned(),
        tool: None,
        file: Some("/shop/a.cs".to_owned()),
        line: Some(line),
        column: Some(0),
        end_line: None,
        end_column: None,
        target_framework: None,
        help_address: None,
    };
    let outputs = numbers
        .iter()
        .map(|number| BuildOutput { project_number: number.map(ProjectNumber::new), text: "error".to_owned(), diagnostic: Some(diagnostic.clone()) })
        .collect();
    BuildOutputNotification { request_id: RequestId::new(1), omitted_output_count: 0, outputs }
}

/// Returns the entries of the Error List in `context`.
fn entries(context: &TestAppContext) -> Vec<Value> {
    let state = context.read(|app| StateRegistry::read(app, "error-list.entries")).unwrap_or_default();
    state.get("entries").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Covers BUILD-043: what a build writes between the closing of its solution and the moment it hears of that does not stay.
#[test]
fn withdraw_when_the_build_wrote_after_its_solution_was_closed_should_remove_all_of_it() {
    // Arrange
    let context = TestAppContext::single();
    let (mut reporter, output) = reporter_in(&context).expect("the names are new");
    let closed = record(1);
    reporter.begin(&closed);
    reporter.start_project(&closed, &project());
    reporter.add_outputs(&closed, batch(&[None, Some(1)], 3));
    reporter.publish();
    let before = (output.snapshot().line_count(), entries(&context).len());
    closed.abandon();

    // Act
    reporter.withdraw(&closed);

    // Assert
    assert_eq!(before, (3, 2));
    reporter.add_outputs(&closed, batch(&[None], 3));
    reporter.publish();
    assert_eq!((output.snapshot().line_count(), entries(&context).len()), (0, 0));
}

#[test]
fn withdraw_when_the_next_build_has_begun_should_leave_it_alone() {
    // Arrange
    let context = TestAppContext::single();
    let (mut reporter, output) = reporter_in(&context).expect("the names are new");
    let (closed, next) = (record(1), record(2));
    reporter.begin(&closed);
    reporter.start_project(&closed, &project());
    reporter.add_outputs(&closed, batch(&[Some(1)], 3));
    closed.abandon();
    reporter.begin(&next);
    let at_begin = (output.snapshot().line_count(), entries(&context).len());
    reporter.add_outputs(&next, batch(&[None], 3));

    // Act
    reporter.withdraw(&closed);

    // Assert
    assert_eq!(at_begin, (0, 0), "what the closed build left is gone");
    reporter.finish(&next, BuildEnding::Cancelled);
    assert_eq!((output.snapshot().line_count(), entries(&context).len()), (2, 1));
    assert_eq!((closed.state(), next.state()), (BuildState::Running, BuildState::Cancelled));
}

/// Covers ERRORLIST-031: errors of a project that was not compiled again go, and its warnings stay.
#[test]
fn finish_project_when_its_code_was_not_compiled_should_remove_its_earlier_errors() {
    // Arrange
    let context = TestAppContext::single();
    let (mut reporter, _output) = reporter_in(&context).expect("the names are new");
    let (first, second) = (record(1), record(2));
    let mut warning = batch(&[Some(1)], 4);
    warning.outputs.iter_mut().filter_map(|reported| reported.diagnostic.as_mut()).for_each(|diagnostic| diagnostic.severity = BuildSeverity::Warning);
    reporter.begin(&first);
    reporter.start_project(&first, &project());
    reporter.add_outputs(&first, batch(&[Some(1)], 3));
    reporter.add_outputs(&first, warning);
    reporter.finish(&first, BuildEnding::Cancelled);
    let before = entries(&context).len();
    reporter.begin(&second);
    let finished = ProjectBuildFinishedNotification {
        request_id: RequestId::new(1),
        project: project(),
        outcome: ProjectBuildOutcome::UpToDate,
        duration_milliseconds: 1,
        is_compiled: false,
    };

    // Act
    reporter.finish_project(&second, &finished);

    // Assert
    reporter.publish();
    let severities: Vec<Value> = entries(&context).iter().map(|entry| entry["severity"].clone()).collect();
    assert_eq!((before, severities), (2, vec![json!("warning")]));
}

/// A tool that knows no line or column says 0, which is no place to go to.
#[test]
fn add_outputs_when_the_line_is_0_should_name_the_file_only() {
    // Arrange
    let context = TestAppContext::single();
    let (mut reporter, output) = reporter_in(&context).expect("the names are new");
    let build = record(1);
    reporter.begin(&build);

    // Act
    reporter.add_outputs(&build, batch(&[None], 0));

    // Assert
    reporter.publish();
    let shown = entries(&context);
    assert_eq!((&shown[0]["file"], &shown[0]["line"], &shown[0]["column"]), (&json!("/shop/a.cs"), &Value::Null, &Value::Null));
    let place = output.snapshot().line(0).and_then(|line| line.message.map(|message| message.place.clone()));
    assert_eq!(place, Some(None), "the output only goes to lines");
}

/// Covers ERRORLIST-005: a build that ends without having finished a project, such as one cancelled at once, counts as one that ended.
#[test]
fn finish_when_no_project_was_finished_should_say_that_the_solution_was_built() {
    // Arrange
    let context = TestAppContext::single();
    let (mut reporter, _output) = reporter_in(&context).expect("the names are new");
    let build = record(1);
    let has_reports = || context.update(|app| ErrorListService::global(app).read(app).rows(app).snapshot().has_reports());
    reporter.begin(&build);
    reporter.publish();
    let while_running = has_reports();

    // Act
    reporter.finish(&build, BuildEnding::Cancelled);

    // Assert
    assert_eq!((while_running, has_reports()), (false, true));
}

/// The place follows the edits of the document at the same path, and documents are open by plain paths.
#[test]
fn add_outputs_when_the_file_is_written_with_parent_folders_should_name_its_plain_path() {
    // Arrange
    let context = TestAppContext::single();
    let (mut reporter, output) = reporter_in(&context).expect("the names are new");
    let build = record(1);
    reporter.begin(&build);
    let folder = env::temp_dir().join("rustide-missing");
    let mut named = batch(&[None], 3);
    for diagnostic in named.outputs.iter_mut().filter_map(|reported| reported.diagnostic.as_mut()) {
        diagnostic.file = Some(folder.join("..").join("a.cs").display().to_string());
    }

    // Act
    reporter.add_outputs(&build, named);

    // Assert
    reporter.publish();
    let expected = env::temp_dir().join("a.cs");
    assert_eq!(entries(&context)[0]["file"], json!(expected.display().to_string()));
    let place = output.snapshot().line(0).and_then(|line| line.message.and_then(|message| message.place.clone()));
    assert_eq!(place.map(|known| known.path), Some(expected));
}

/// Covers BUILD-014: a project that was cleaned has nothing left that its entries could be about, so its warnings go too.
#[test]
fn finish_project_when_it_was_cleaned_should_remove_its_warnings_too() {
    // Arrange
    let context = TestAppContext::single();
    let (mut reporter, _output) = reporter_in(&context).expect("the names are new");
    let (changes, _changed) = async_channel::bounded(1);
    let clean = BuildRecord::new(2, PathBuf::from("/shop/Shop.slnx"), changes).doing(BuildJob::of_solution(BuildTask::Clean));
    let (first, second) = (record(1), Arc::new(clean));
    let mut warning = batch(&[Some(1)], 4);
    warning.outputs.iter_mut().filter_map(|reported| reported.diagnostic.as_mut()).for_each(|diagnostic| diagnostic.severity = BuildSeverity::Warning);
    reporter.begin(&first);
    reporter.start_project(&first, &project());
    reporter.add_outputs(&first, warning);
    reporter.finish(&first, BuildEnding::Cancelled);
    let before = entries(&context).len();
    reporter.begin(&second);
    let finished = ProjectBuildFinishedNotification {
        request_id: RequestId::new(1),
        project: project(),
        outcome: ProjectBuildOutcome::Succeeded,
        duration_milliseconds: 1,
        is_compiled: false,
    };

    // Act
    reporter.finish_project(&second, &finished);

    // Assert
    reporter.publish();
    assert_eq!((before, entries(&context).len()), (1, 0));
}

/// Covers BUILD-015: a build of some projects takes away what the last restore said of these, and leaves what it said of the others. A
/// restore names the file of the project.
#[test]
fn forget_restore_of_when_some_projects_are_named_should_keep_the_entries_of_the_others() {
    // Arrange
    let context = TestAppContext::single();
    let (mut reporter, _output) = reporter_in(&context).expect("the names are new");
    let (changes, _changed) = async_channel::bounded(1);
    let restore = Arc::new(BuildRecord::new(1, PathBuf::from("/shop/Shop.slnx"), changes).restoring());
    let other = BuildProject { number: ProjectNumber::new(2), path: "/shop/Shop.Web.csproj".to_owned(), ..project() };
    reporter.begin(&restore);
    for restored in [project(), other] {
        reporter.start_project(&restore, &restored);
    }
    let mut found = batch(&[Some(1), Some(2)], 3);
    for (reported, file) in found.outputs.iter_mut().zip(["/shop/Shop.Core.csproj", "/shop/Shop.Web.csproj"]) {
        reported.diagnostic.iter_mut().for_each(|diagnostic| diagnostic.file = Some(file.to_owned()));
    }
    reporter.add_outputs(&restore, found);
    reporter.finish(&restore, BuildEnding::Cancelled);
    let before = entries(&context).len();

    // Act
    reporter.forget_restore_of(&[PathBuf::from("/shop/Shop.Core.csproj")]);

    // Assert
    let files: Vec<Value> = entries(&context).iter().map(|entry| entry["file"].clone()).collect();
    assert_eq!((before, files), (2, vec![json!("/shop/Shop.Web.csproj")]));
}
