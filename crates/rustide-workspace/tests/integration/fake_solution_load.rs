//! Integration tests for [`FakeSolutionLoad`], which other crates' tests of a load in progress rely on.

use std::{iter, path::PathBuf};

use rustide_workspace::{SolutionFile, SolutionLoadEvent, SolutionSession, fixtures::FakeSolutionLoad};

/// Returns the state that `events` leave a solution in, applied in order.
fn session_after(events: Vec<SolutionLoadEvent>) -> Option<SolutionSession> {
    let mut session: Option<SolutionSession> = None;
    for event in events {
        match (event, session.as_mut()) {
            (SolutionLoadEvent::SolutionRead(solution), _) => session = Some(SolutionSession::new(solution)),
            (SolutionLoadEvent::ProjectEvaluated { project_path, outcome }, Some(open)) => {
                assert!(open.apply_project_outcome(&project_path, outcome), "the solution has the project {}", project_path.display());
            }
            (SolutionLoadEvent::Failed(error), Some(open)) => open.fail_loading_projects(&error.to_string()),
            (
                SolutionLoadEvent::Finished
                | SolutionLoadEvent::ProjectEvaluated { .. }
                | SolutionLoadEvent::ProjectsUnloaded(_)
                | SolutionLoadEvent::SaveRecovered { .. }
                | SolutionLoadEvent::Failed(_),
                _,
            ) => {}
        }
    }
    session
}

#[test]
fn expected_tree_when_events_were_sent_should_be_the_tree_those_events_lead_to() {
    // Arrange
    let fake = FakeSolutionLoad::new("Sample", 4);
    let load = fake.load();
    let before = fake.expected_tree();
    fake.read_solution();
    fake.evaluate_project(1);
    fake.fail_project(0);
    fake.evaluate_project(0);
    fake.fail_project(2);
    fake.stop();

    // Act
    let expected = fake.expected_tree();

    // Assert
    let events: Vec<SolutionLoadEvent> = iter::from_fn(|| load.events().try_recv().ok()).collect();
    let session = session_after(events).expect("the solution was read");
    let tree = session.build_tree();
    assert_eq!(before, None);
    assert_eq!(expected.as_ref(), Some(&tree));
    let files: Vec<PathBuf> = (0..4).map(|index| fake.project_file(index)).collect();
    let known: Vec<bool> = files.iter().map(|file| tree.contains_file(tree.root(), file)).collect();
    assert_eq!(known, [true, true, false, false], "only an evaluated project holds its file");
    assert_eq!(session.solution().project_paths(), (0..4).map(|index| fake.project_path(index)).collect::<Vec<_>>());
    assert_eq!(SolutionFile::name(session.solution()), "Sample");
}
