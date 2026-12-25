//! Unit tests for [`DependentProjects`].

use std::path::{Path, PathBuf};

use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome};

use crate::{DependentProjects, SolutionFile, SolutionSession, fixtures::project_of, solution_file::resolve_path};

/// Returns the path of the project file of the project `name`.
fn project(name: &str) -> PathBuf {
    resolve_path(Path::new("/water"), &format!("{name}/{name}.csproj"))
}

/// Returns a session whose projects reference one another as `references` says: a name, and the paths of what it references. A project that is `None` could
/// not be loaded.
fn session(references: &[(&str, Option<Vec<String>>)]) -> SolutionSession {
    let elements: Vec<String> = references.iter().map(|(name, _)| format!("<Project Path=\"{name}/{name}.csproj\" />")).collect();
    let solution = SolutionFile::parse(Path::new("/water/Water.slnx"), &format!("<Solution>{}</Solution>", elements.concat()));
    let mut session = SolutionSession::new(solution.expect("the solution text is valid"));
    for (name, referenced) in references {
        let outcome = match referenced {
            Some(paths) => ProjectEvaluationOutcome::Evaluated { project: Box::new(EvaluatedProject { project_references: paths.clone(), ..project_of(&[]) }) },
            None => ProjectEvaluationOutcome::Failed { message: "broken".to_owned() },
        };
        session.apply_project_outcome(&project(name), outcome);
    }
    session
}

/// Returns the paths of the projects `names`, as the language host reports them.
fn reported(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| project(name).to_string_lossy().into_owned()).collect()
}

/// Covers REFS-009: directly, through others, and by the shortest way.
#[test]
fn way_from_when_a_project_depends_on_the_target_should_name_each_project_on_the_way() {
    // Arrange
    let session = session(&[
        ("Gate", Some(reported(&["Maps", "Tools"]))),
        ("Maps", Some(reported(&["Core"]))),
        ("Core", Some(reported(&[]))),
        ("Tools", Some(reported(&["Gate", "Core"]))),
    ]);

    // Act
    let dependents = DependentProjects::find(&session, &project("Core"));

    // Assert
    assert_eq!(dependents.way_from(&project("Maps")), Some(vec![project("Maps"), project("Core")]));
    let way = dependents.way_from(&project("Gate")).expect("the project depends on the target through another one");
    assert_eq!((way.first(), way.len(), way.last()), (Some(&project("Gate")), 3, Some(&project("Core"))));
    assert_eq!(dependents.way_from(&project("Core")), Some(vec![project("Core")]));
}

/// Covers REFS-009: what the target itself references does not depend on it.
#[test]
fn way_from_when_a_project_does_not_depend_on_the_target_should_return_nothing() {
    // Arrange
    let session = session(&[("Gate", Some(reported(&["Core"]))), ("Core", Some(reported(&[]))), ("Broken", None)]);

    // Act
    let dependents = DependentProjects::find(&session, &project("Gate"));

    // Assert
    assert_eq!(dependents.way_from(&project("Core")), None);
    assert_eq!(dependents.way_from(&project("Broken")), None);
}

/// Covers REFS-009: a circle that is there already does not keep the search going.
#[test]
fn find_when_projects_reference_one_another_in_a_circle_should_end() {
    // Arrange
    let session = session(&[("A", Some(reported(&["B"]))), ("B", Some(reported(&["C", "B"]))), ("C", Some(reported(&["A"])))]);

    // Act
    let dependents = DependentProjects::find(&session, &project("A"));

    // Assert
    assert_eq!(dependents.way_from(&project("B")), Some(vec![project("B"), project("C"), project("A")]));
}

/// Covers REFS-009: a reference counts however its path is written, also to a project that is not in the solution.
#[test]
fn way_from_when_a_path_is_written_in_another_way_should_find_it() {
    // Arrange
    let roundabout = project("Core").join("..").join("Core.csproj").to_string_lossy().into_owned();
    let session = session(&[("Gate", Some(vec![roundabout]))]);

    // Act
    let dependents = DependentProjects::find(&session, &project("Core"));

    // Assert
    assert_eq!(dependents.way_from(&project("Gate")), Some(vec![project("Gate"), project("Core")]));
}

/// Covers REFS-009 with many projects: each is visited once, so a chain and many ways between the same projects end soon.
#[test]
fn find_when_there_are_many_projects_should_find_the_way_through_all_of_them() {
    // Arrange
    let names: Vec<String> = (0..1_000).map(|number| format!("P{number}")).collect();
    let references = |number: usize| {
        let next: Vec<&str> = names.iter().skip(number + 1).take(1).map(String::as_str).collect();
        Some(reported(&next))
    };
    let projects: Vec<(&str, Option<Vec<String>>)> = names.iter().enumerate().map(|(number, name)| (name.as_str(), references(number))).collect();
    let session = session(&projects);

    // Act
    let dependents = DependentProjects::find(&session, &project("P999"));

    // Assert
    assert_eq!(dependents.way_from(&project("P0")).map(|way| way.len()), Some(1_000));
}
