//! Integration tests for [`FakeHostProgram`], which other crates' tests of loaded projects rely on.

use std::{fs, num::NonZeroU32};

use rustide_host_protocol::{BuildOutcome, BuildSolutionRequest, BuildTask, MessageFromHost, MessageToHost, RequestId, RestoreChoice, StartTarget};
use rustide_workspace::{
    ProjectState, SolutionFile, SolutionLoad, SolutionLoadEvent, SolutionSession,
    fixtures::{FakeHostProgram, persons_clearance},
    read_host_message, read_host_ready, write_host_message,
};

#[test]
fn reporting_when_a_solution_is_loaded_should_give_each_project_its_files() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution><Project Path=\"A/A.csproj\" /><Project Path=\"B/B.csproj\" /></Solution>").expect("the solution file can be written");
    let solution = SolutionFile::read(&path).expect("the solution file is valid");
    let project_paths = solution.project_paths();
    let file = folder.path().join("A").join("Notes.txt");
    let projects = [(project_paths[0].as_path(), vec![file.as_path()]), (project_paths[1].as_path(), Vec::new())];
    let mut session = SolutionSession::new(solution);

    // Act
    let program = FakeHostProgram::reporting(&projects).expect("the program can be written");

    // Assert
    let load = SolutionLoad::start(path, program.launch_options(), persons_clearance());
    let mut last = None;
    while let Ok(event) = load.events().recv_blocking() {
        match event {
            SolutionLoadEvent::ProjectEvaluated { project_path, outcome } => {
                session.apply_project_outcome(&project_path, outcome);
            }
            SolutionLoadEvent::ProjectsUnloaded(_) | SolutionLoadEvent::SolutionRead(_) | SolutionLoadEvent::SaveRecovered { .. } => {}
            SolutionLoadEvent::Finished | SolutionLoadEvent::Failed(_) => {
                last = Some(event);
                break;
            }
        }
    }
    assert!(matches!(last, Some(SolutionLoadEvent::Finished)), "the load ended with: {last:?}");
    let item_counts: Vec<Option<usize>> = project_paths
        .iter()
        .map(|project_path| match session.project_state(project_path) {
            Some(ProjectState::Loaded(project)) => Some(project.items.len()),
            Some(ProjectState::Loading | ProjectState::Failed { .. } | ProjectState::Outdated { .. } | ProjectState::Unloaded) | None => None,
        })
        .collect();
    assert_eq!(item_counts, [Some(1), Some(0)]);
}

#[test]
fn received_request_when_a_solution_is_loaded_should_return_what_the_program_was_asked() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (path, project) = (folder.path().join("Sample.slnx"), folder.path().join("A").join("A.csproj"));
    fs::write(&path, "<Solution><Project Path=\"A/A.csproj\" /></Solution>").expect("the solution file can be written");
    let program = FakeHostProgram::reporting(&[(&project, Vec::new())]).expect("the program can be written");
    let before = program.received_request();

    // Act
    let load = SolutionLoad::start(path, program.launch_options(), persons_clearance());

    // Assert
    while load.events().recv_blocking().is_ok_and(|event| !matches!(event, SolutionLoadEvent::Finished | SolutionLoadEvent::Failed(_))) {}
    assert!(before.is_err(), "the program was not asked yet");
    let request = program.received_request().expect("the program was asked");
    assert_eq!(request.project_paths, [project.to_string_lossy()]);
}

#[test]
fn reporting_programs_when_a_solution_is_loaded_should_tell_the_programs_from_the_libraries() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution><Project Path=\"A/A.csproj\" /><Project Path=\"B/B.csproj\" /></Solution>").expect("the solution file can be written");
    let solution = SolutionFile::read(&path).expect("the solution file is valid");
    let project_paths = solution.project_paths();
    let target =
        StartTarget { command: "dotnet".to_owned(), arguments: vec!["A.dll".to_owned()], working_directory: "bin".to_owned(), is_console_program: true };
    let projects = [(project_paths[0].as_path(), Some(target.clone())), (project_paths[1].as_path(), None)];
    let mut session = SolutionSession::new(solution);

    // Act
    let program = FakeHostProgram::reporting_programs(&projects).expect("the program can be written");

    // Assert
    let load = SolutionLoad::start(path, program.launch_options(), persons_clearance());
    let mut last = None;
    while let Ok(event) = load.events().recv_blocking() {
        match event {
            SolutionLoadEvent::ProjectEvaluated { project_path, outcome } => {
                session.apply_project_outcome(&project_path, outcome);
            }
            SolutionLoadEvent::ProjectsUnloaded(_) | SolutionLoadEvent::SolutionRead(_) | SolutionLoadEvent::SaveRecovered { .. } => {}
            SolutionLoadEvent::Finished | SolutionLoadEvent::Failed(_) => {
                last = Some(event);
                break;
            }
        }
    }
    assert!(matches!(last, Some(SolutionLoadEvent::Finished)), "the load ended with: {last:?}");
    let start_targets: Vec<Option<(Option<StartTarget>, bool)>> = project_paths
        .iter()
        .map(|project_path| match session.project_state(project_path) {
            Some(ProjectState::Loaded(project)) => Some((project.start_target.clone(), project.can_be_started())),
            Some(ProjectState::Loading | ProjectState::Failed { .. } | ProjectState::Outdated { .. } | ProjectState::Unloaded) | None => None,
        })
        .collect();
    assert_eq!(start_targets, [Some((Some(target), true)), Some((None, false))]);
}

/// A program that was told to succeed at builds answers the request of a build, when it is started for one, with a build that succeeded and built nothing. It
/// still reports its projects when it is started for the solution.
#[test]
fn succeeding_at_builds_when_started_for_a_build_should_say_that_the_build_succeeded() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution><Project Path=\"A/A.csproj\" /></Solution>").expect("the solution file can be written");
    let project_path = folder.path().join("A").join("A.csproj");
    let request = BuildSolutionRequest {
        request_id: RequestId::new(1),
        solution_path: path.to_string_lossy().into_owned(),
        configuration: None,
        platform: None,
        maximum_parallel_project_count: NonZeroU32::MIN,
        maximum_pending_batch_count: NonZeroU32::MIN,
        restore: RestoreChoice::Run,
        task: BuildTask::Build,
        project_paths: None,
        unloaded_project_paths: Vec::new(),
    };

    // Act
    let program = FakeHostProgram::reporting_programs(&[(project_path.as_path(), None)])
        .and_then(FakeHostProgram::succeeding_at_builds)
        .expect("the program can be written");

    // Assert
    let mut connection = program.launch_options().for_builds().spawn().expect("the program starts");
    let ready = read_host_ready(&mut *connection.reader);
    let asked = write_host_message(&mut *connection.writer, &MessageToHost::BuildSolutionRequest(request));
    let answer = read_host_message(&mut *connection.reader);
    assert!(ready.is_ok() && asked.is_ok(), "ready: {ready:?}, asked: {asked:?}");
    let Ok(MessageFromHost::BuildSolutionResponse(response)) = answer else { panic!("unexpected answer: {answer:?}") };
    assert_eq!((response.request_id, response.outcome, response.failed_count, response.error_count), (RequestId::new(1), BuildOutcome::Succeeded, 0, 0));
    let load = SolutionLoad::start(path, program.launch_options(), persons_clearance());
    let mut evaluated_count = 0;
    let mut last = None;
    while let Ok(event) = load.events().recv_blocking() {
        match event {
            SolutionLoadEvent::ProjectEvaluated { .. } => evaluated_count += 1,
            SolutionLoadEvent::ProjectsUnloaded(_) | SolutionLoadEvent::SolutionRead(_) | SolutionLoadEvent::SaveRecovered { .. } => {}
            SolutionLoadEvent::Finished | SolutionLoadEvent::Failed(_) => {
                last = Some(event);
                break;
            }
        }
    }
    assert!(matches!(last, Some(SolutionLoadEvent::Finished)), "the load ended with: {last:?}");
    assert_eq!(evaluated_count, 1);
}
