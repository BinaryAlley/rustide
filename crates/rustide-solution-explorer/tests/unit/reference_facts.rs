//! Unit tests for [`ReferenceFacts`].

use std::fs;

use rustide_text::EncodingDetection;
use rustide_workspace::{SolutionFile, SolutionSession, fixtures::SampleSolutionFolder};

use super::ReferenceFacts;

/// Covers REFS-003: what the solution alone says is there at once, by name in any letter case, without the project itself and with those in solution folders.
#[test]
fn of_session_when_projects_are_in_folders_should_list_the_others_by_name() {
    // Arrange
    let folder = SampleSolutionFolder::new(0).expect("the solution can be written");
    let solution = r#"<Solution><Folder Name="/inner/"><Project Path="b/beta.csproj" /></Folder><Project Path="g/Gamma.csproj" />
        <Project Path="a/Alpha.csproj" /><Project Path="t/Target.csproj" /></Solution>"#;
    let session = SolutionSession::new(SolutionFile::parse(&folder.path("SampleSolution.slnx"), solution).expect("the solution is valid"));

    // Act
    let facts = ReferenceFacts::of_session(&session, &folder.path("t/Target.csproj"));

    // Assert
    let names: Vec<&str> = facts.projects.iter().map(|project| project.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "beta", "Gamma"]);
    assert!(facts.known.iter().all(|fact| !fact.is_referenced && fact.blocked.is_none() && fact.can_be_listed()));
    assert_eq!((facts.version, facts.problem), (session.version(), None));
}

/// Covers REFS-012 and REFS-013: a project file that is none is told, and the rows are there all the same.
#[test]
fn look_up_when_the_project_file_cannot_be_read_should_say_why_and_list_the_projects() {
    // Arrange
    let folder = SampleSolutionFolder::new(0).expect("the solution can be written");
    let session = SolutionSession::new(SolutionFile::read(&folder.path("SampleSolution.slnx")).expect("the solution is valid"));
    let target = folder.project_path("Sample.Library");
    fs::write(&target, "no project").expect("the file can be written");
    fs::remove_file(folder.project_path("Sample.Listing")).expect("the file can be removed");

    // Act
    let facts = ReferenceFacts::look_up(&session, &target, EncodingDetection::default());

    // Assert
    let problem = facts.problem.as_deref().unwrap_or_default();
    assert!(problem.starts_with("Sample.Library.csproj cannot be read as a project file"), "{problem}");
    let listed: Vec<(&str, bool)> =
        facts.projects.iter().zip(facts.known.iter()).map(|(project, fact)| (project.name.as_str(), fact.can_be_listed())).collect();
    assert_eq!(listed, [("Sample.Listing", false), ("Sample.Standard", true)]);
}

/// Covers SETREE-047: a container project is not offered as one that others can reference.
#[test]
fn of_session_when_the_solution_has_a_container_project_should_leave_it_out() {
    // Arrange
    let folder = SampleSolutionFolder::new(0).expect("the solution can be written");
    let solution = r#"<Solution><Project Path="c/Compose.dcproj" /><Project Path="a/Alpha.csproj" /><Project Path="t/Target.csproj" /></Solution>"#;
    let session = SolutionSession::new(SolutionFile::parse(&folder.path("SampleSolution.slnx"), solution).expect("the solution is valid"));

    // Act
    let facts = ReferenceFacts::of_session(&session, &folder.path("t/Target.csproj"));

    // Assert
    let names: Vec<&str> = facts.projects.iter().map(|project| project.name.as_str()).collect();
    assert_eq!(names, ["Alpha"]);
    assert_eq!(facts.known.len(), 1);
}
