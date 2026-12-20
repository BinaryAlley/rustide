//! Integration tests for [`FakeHostProgram`], which other crates' tests of loaded projects rely on.

use std::fs;

use rustide_workspace::{ProjectState, SolutionFile, SolutionLoad, SolutionLoadEvent, SolutionSession, fixtures::FakeHostProgram};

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
    let load = SolutionLoad::start(path, program.launch_options());
    let mut last = None;
    while let Ok(event) = load.events().recv_blocking() {
        match event {
            SolutionLoadEvent::ProjectEvaluated { project_path, outcome } => {
                session.apply_project_outcome(&project_path, outcome);
            }
            SolutionLoadEvent::SolutionRead(_) | SolutionLoadEvent::SaveRecovered { .. } => {}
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
            Some(ProjectState::Loading | ProjectState::Failed { .. }) | None => None,
        })
        .collect();
    assert_eq!(item_counts, [Some(1), Some(0)]);
}
