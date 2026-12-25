//! Integration tests for the [`SampleSolutionFolder`] fixture.

use std::{fs, iter};

use rustide_host_protocol::ProjectEvaluationOutcome;
use rustide_workspace::{SolutionFile, SolutionLoadEvent, fixtures::SampleSolutionFolder};

/// Returns the names of the items `solution` evaluates `project` to now.
fn item_names(solution: &SampleSolutionFolder, project: &str) -> Vec<String> {
    match solution.evaluation(project) {
        ProjectEvaluationOutcome::Evaluated { project } => {
            project.items.iter().filter_map(|item| item.path.rsplit(['/', '\\']).next()).map(str::to_owned).collect()
        }
        ProjectEvaluationOutcome::Failed { message } => vec![message],
    }
}

#[test]
fn new_when_called_should_write_a_solution_that_can_be_read() {
    // Act
    let solution = SampleSolutionFolder::new(2).expect("the files can be written");

    // Assert
    let read = SolutionFile::read(&solution.path("SampleSolution.slnx")).expect("the solution file is valid");
    let projects = ["Sample.Library", "Sample.Listing", "Sample.Standard", "Further0000", "Further0001"].map(|name| solution.project_path(name));
    assert_eq!(read.project_paths(), projects);
}

#[test]
fn evaluation_when_the_disk_changes_should_follow_it_for_projects_with_patterns_only() {
    // Arrange
    let solution = SampleSolutionFolder::new(0).expect("the files can be written");
    let before = ["Sample.Library", "Sample.Listing"].map(|project| item_names(&solution, project));

    // Act
    for project in ["Sample.Library", "Sample.Listing"] {
        fs::write(solution.path(project).join("Order.cs"), "").expect("the file can be written");
    }

    // Assert
    assert_eq!(before, [vec!["Customer.cs", "Nothing", "OrderService.cs"], vec!["Program.cs"]]);
    assert_eq!(item_names(&solution, "Sample.Library"), ["Customer.cs", "Nothing", "Order.cs", "OrderService.cs"]);
    assert_eq!(item_names(&solution, "Sample.Listing"), ["Program.cs"]);
}

#[test]
fn finish_everything_when_called_should_report_the_solution_then_each_project_then_the_end() {
    // Arrange
    let solution = SampleSolutionFolder::new(1).expect("the files can be written");
    let load = solution.load();

    // Act
    solution.finish_everything();

    // Assert
    let events: Vec<SolutionLoadEvent> = iter::from_fn(|| load.events().try_recv().ok()).collect();
    assert!(matches!(events.first(), Some(SolutionLoadEvent::SolutionRead(_))), "{events:?}");
    assert_eq!(events.iter().filter(|event| matches!(event, SolutionLoadEvent::ProjectEvaluated { .. })).count(), 4);
    assert!(matches!(events.last(), Some(SolutionLoadEvent::Finished)), "{events:?}");
}

#[test]
fn evaluation_when_a_project_file_names_projects_of_the_solution_should_report_their_paths() {
    // Arrange
    let solution = SampleSolutionFolder::new(1).expect("the files can be written");
    let text = r#"<Project><ItemGroup>
  <ProjectReference Include="..\Further0000\Further0000.csproj" />
  <ProjectReference Include="..\Elsewhere\Elsewhere.csproj" />
</ItemGroup></Project>"#;
    fs::write(solution.project_path("Sample.Library"), text).expect("the file can be written");

    // Act
    let [library, listing] = ["Sample.Library", "Sample.Listing"].map(|project| match solution.evaluation(project) {
        ProjectEvaluationOutcome::Evaluated { project } => project.project_references,
        ProjectEvaluationOutcome::Failed { message } => vec![message],
    });

    // Assert
    assert_eq!(library, [solution.project_path("Further0000").to_string_lossy()]);
    assert!(listing.is_empty(), "{listing:?}");
}
