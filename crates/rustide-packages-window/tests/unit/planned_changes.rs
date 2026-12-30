//! Unit tests for [`PlannedChanges`].

use std::env;

use rustide_host_protocol::{EvaluatedProject, PackageIdentity, ProjectEvaluationOutcome};
use rustide_workspace::SolutionFile;

use super::*;
use crate::central_versions::{CentralFollower, CentralVersions};

/// Returns the folder of the solution.
fn folder() -> PathBuf {
    normalize_lexically(&env::temp_dir().join("water"))
}

/// Returns the file of the project `name`.
fn project(name: &str) -> PathBuf {
    folder().join(name).join(format!("{name}.csproj"))
}

/// Returns the package Alpha 1.2.0.
fn alpha() -> PackageIdentity {
    PackageIdentity { name: "Alpha".to_owned(), version: "1.2.0".to_owned() }
}

/// Returns the plan of `change` in the project `name`.
fn part(name: &str, change: PackageChange) -> PlannedChange {
    PlannedChange {
        project: project(name),
        project_name: name.to_owned(),
        restore_folder: "notes".to_owned(),
        central: None,
        changes: vec![change],
        origin: CommandOrigin::User,
    }
}

/// Returns a project that references `project_references` and has nothing else.
fn referencing(project_references: Vec<String>) -> EvaluatedProject {
    EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: Vec::new(),
        root_namespace: None,
        language_version: None,
        items: Vec::new(),
        item_patterns: Vec::new(),
        package_references: Vec::new(),
        project_references,
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    }
}

/// Returns a solution whose projects reference others as `references` says.
fn session(references: &[(&str, &[&str])]) -> SolutionSession {
    let elements: String = references.iter().map(|(name, _)| format!("<Project Path=\"{name}/{name}.csproj\" />")).collect::<Vec<_>>().concat();
    let solution = SolutionFile::parse(&folder().join("Water.slnx"), &format!("<Solution>{elements}</Solution>")).expect("the solution text is valid");
    let mut session = SolutionSession::new(solution);
    for (name, referenced) in references {
        let project_references = referenced.iter().map(|other| project(other).to_string_lossy().into_owned()).collect();
        let evaluated = referencing(project_references);
        assert!(session.apply_project_outcome(&project(name), ProjectEvaluationOutcome::Evaluated { project: Box::new(evaluated) }));
    }
    session
}

/// Returns the files of the projects in `others`, for each part.
fn told_projects(others: &[Vec<OtherProjectChange>]) -> Vec<Vec<PathBuf>> {
    others.iter().map(|of_part| of_part.iter().map(|other| PathBuf::from(&other.project_path)).collect()).collect()
}

/// Covers NUGET-069 and NUGET-098: a project is told of the changes of those that it builds on, also through one that does not change, and of no others.
#[test]
fn others_by_part_when_projects_build_on_others_should_tell_each_of_what_it_builds_on() {
    // Arrange
    let session = session(&[("App", &["Middle"]), ("Middle", &["Base"]), ("Base", &[]), ("Alone", &[])]);
    let parts = ["App", "Base", "Alone"].map(|name| part(name, PackageChange::Update { package: alpha() }));
    let plan = PlannedChanges::of_solution(parts.into(), session, CommandOrigin::User);

    // Act
    let others = plan.others_by_part();

    // Assert
    assert_eq!(told_projects(&others), [vec![project("Base")], vec![], vec![]]);
}

/// Covers NUGET-098: projects that reference one another do not keep it busy forever.
#[test]
fn others_by_part_when_references_close_a_circle_should_end() {
    // Arrange
    let session = session(&[("App", &["Base"]), ("Base", &["App"])]);
    let parts = ["App", "Base"].map(|name| part(name, PackageChange::Update { package: alpha() }));
    let plan = PlannedChanges::of_solution(parts.into(), session, CommandOrigin::User);

    // Act
    let others = plan.others_by_part();

    // Assert
    assert_eq!(told_projects(&others), [vec![project("Base")], vec![project("App")]]);
}

/// Covers NUGET-069: an installation is told of the project that gives the package another version in the central file of both.
#[test]
fn others_by_part_when_a_central_version_changes_should_tell_the_installation() {
    // Arrange
    let follower = |name: &str| CentralFollower { project: project(name), packages: BTreeSet::from(["alpha".to_owned()]) };
    let central =
        CentralVersions { file: folder().join("Directory.Packages.props"), is_concerned: true, followers: Arc::new([follower("App"), follower("Base")]) };
    let installing = PlannedChange { central: Some(central.clone()), ..part("App", PackageChange::Install { package: alpha() }) };
    let updating = PlannedChange { central: Some(central), ..part("Base", PackageChange::Update { package: alpha() }) };
    let plan = PlannedChanges::of_solution(vec![installing, updating], session(&[("App", &[]), ("Base", &[])]), CommandOrigin::User);

    // Act
    let (others, files) = (plan.others_by_part(), plan.files());

    // Assert
    assert_eq!(told_projects(&others), [vec![project("Base")], vec![]]);
    assert_eq!(files.len(), 3, "{files:?}");
}

/// Covers NUGET-098: what is said about several projects names the package and how many projects there are, and tells success from failure.
#[test]
fn texts_when_several_projects_change_should_name_the_package_and_their_number() {
    let changes = [
        PackageChange::Install { package: alpha() },
        PackageChange::Update { package: alpha() },
        PackageChange::Uninstall { package_name: "Alpha".to_owned() },
    ];
    for change in changes {
        // Arrange
        let parts = ["App", "Base", "Alone"].map(|name| part(name, change.clone()));
        let plan = PlannedChanges::of_solution(parts.into(), session(&[]), CommandOrigin::User);

        // Act
        let texts = [plan.beginning(), plan.success(&[]), plan.failure()];

        // Assert
        assert!(texts.iter().all(|text| text.contains("Alpha") && text.contains("3 projects")), "{texts:?}");
        assert!(texts[2].contains("not") && !texts[1].contains("not"), "{texts:?}");
    }
}

/// Covers NUGET-098: when several packages change, their number is said, each counted once.
#[test]
fn texts_when_several_packages_change_in_several_projects_should_give_their_number() {
    // Arrange
    let beta = PackageIdentity { name: "Beta".to_owned(), version: "2.0.0".to_owned() };
    let mut parts = ["App", "Base"].map(|name| part(name, PackageChange::Update { package: alpha() }));
    parts[0].changes.push(PackageChange::Update { package: beta });
    let plan = PlannedChanges::of_solution(parts.into(), session(&[]), CommandOrigin::User);

    // Act
    let text = plan.beginning();

    // Assert
    assert!(text.contains("2 packages") && text.contains("2 projects"), "{text}");
}

/// Covers NUGET-031: a change of one project is told as before, with its name.
#[test]
fn texts_when_one_project_changes_should_name_it() {
    // Arrange
    let plan = PlannedChanges::of_project(part("App", PackageChange::Update { package: alpha() }));

    // Act
    let texts = [plan.beginning(), plan.success(&[Vec::new()]), plan.failure()];

    // Assert
    assert!(texts.iter().all(|text| text.contains("App") && text.contains("Alpha")), "{texts:?}");
    assert!(plan.others_by_part().iter().all(Vec::is_empty));
}
