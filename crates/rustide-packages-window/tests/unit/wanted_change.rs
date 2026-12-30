//! Unit tests for [`WantedChange`].

use std::env;

use rustide_host_protocol::{EvaluatedProject, PackageIdentity, PackageReference, ProjectEvaluationOutcome};
use rustide_platform::normalize_lexically;
use rustide_workspace::SolutionFile;

use super::*;
use crate::{installed_packages::InstalledPackages, solution_packages::ProjectPackages};

/// A project with the packages and versions that it names. A package without a version has the one of the central file.
type NamedProject = (&'static str, &'static [(&'static str, Option<&'static str>)]);

/// Returns the folder of the solution.
fn folder() -> PathBuf {
    normalize_lexically(&env::temp_dir().join("water"))
}

/// Returns the file of the project `name`.
fn file_of(name: &str) -> PathBuf {
    folder().join(name).join(format!("{name}.csproj"))
}

/// Returns the central file that every project follows.
fn central_file() -> PathBuf {
    folder().join("Directory.Packages.props")
}

/// Returns `version` of the package `name`.
fn identity(name: &str, version: &str) -> PackageIdentity {
    PackageIdentity { name: name.to_owned(), version: version.to_owned() }
}

/// Returns a restored project that references `package_references`, follows the central file and has nothing else.
fn referencing(package_references: Vec<PackageReference>) -> EvaluatedProject {
    let central_versions_file = Some(central_file().to_string_lossy().into_owned());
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
        package_references,
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: Some(RestoreFiles { folder: "notes".to_owned(), inputs: Vec::new(), central_versions_file }),
        input_files: None,
        assembly_name: None,
    }
}

/// Returns a solution with `projects`, all of them evaluated.
fn session_of(projects: &[NamedProject]) -> SolutionSession {
    let elements: String = projects.iter().map(|(name, _)| format!("<Project Path=\"{name}/{name}.csproj\" />")).collect::<Vec<_>>().concat();
    let solution = SolutionFile::parse(&folder().join("Water.slnx"), &format!("<Solution>{elements}</Solution>")).expect("the solution text is valid");
    let mut session = SolutionSession::new(solution);
    for (name, named) in projects {
        let reference = |(package, version): &(&str, Option<&str>)| PackageReference { name: (*package).to_owned(), version: version.map(str::to_owned) };
        let evaluated = referencing(named.iter().map(reference).collect());
        assert!(session.apply_project_outcome(&file_of(name), ProjectEvaluationOutcome::Evaluated { project: Box::new(evaluated) }));
    }
    session
}

/// Returns the packages that the projects of `session` have in use: each package that they name, a central one in version 1.0.0.
fn packages_of(session: &SolutionSession) -> Arc<SolutionPackages> {
    let listed = session.solution().project_paths().into_iter().filter_map(|path| {
        let evaluated = session.project_state(&path).and_then(ProjectState::last_evaluated).cloned()?;
        let in_use = |reference: &PackageReference| PackageReference {
            name: reference.name.clone(),
            version: Some(reference.version.clone().unwrap_or_else(|| "1.0.0".to_owned())),
        };
        let references: Vec<PackageReference> = evaluated.package_references.iter().map(in_use).collect();
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        Some(ProjectPackages { path, name, evaluated, packages: Arc::new(InstalledPackages::named(&references)) })
    });
    Arc::new(SolutionPackages::of(listed.collect()))
}

/// Returns the names of the changing projects in `plan`, each with the packages that change there.
fn planned_packages(plan: &PlannedChanges) -> Vec<(&str, Vec<&PackageChange>)> {
    plan.parts().iter().map(|part| (part.project_name.as_str(), part.changes.iter().collect())).collect()
}

/// Covers NUGET-094 and NUGET-102: each checked update is made in the projects that lag behind, and only in those.
#[test]
fn planned_when_updates_are_checked_should_update_each_project_that_lags_behind() {
    // Arrange
    let session = session_of(&[
        ("Lake", &[("Alpha", Some("1.0.0")), ("Beta", Some("2.0.0"))]),
        ("River", &[("Alpha", Some("1.2.0"))]),
        ("Sea", &[("alpha", Some("0.9.0")), ("Beta", Some("1.0.0"))]),
    ]);
    let (alpha, beta) = (identity("Alpha", "1.2.0"), identity("Beta", "2.0.0"));
    let changes = SolutionChanges::Updates(vec![alpha.clone(), beta.clone()]);
    let wanted = WantedChange::Solution { packages: packages_of(&session), changes };

    // Act
    let plan = wanted.planned(session, CommandOrigin::User, &|_| true).expect("every project can be restored");

    // Assert
    let (alpha, beta) = (PackageChange::Update { package: alpha }, PackageChange::Update { package: beta });
    assert_eq!(planned_packages(&plan), [("Lake", vec![&alpha]), ("Sea", vec![&alpha, &beta])]);
}

/// Covers NUGET-057 and NUGET-098: a change of a central version knows its file and every project that follows it, while a version of the project's own leaves
/// the file alone.
#[test]
fn planned_when_versions_are_central_should_name_the_followers() {
    // Arrange
    let session = session_of(&[("Lake", &[("Alpha", None)]), ("River", &[("Alpha", None)]), ("Sea", &[("Alpha", Some("1.0.0"))])]);
    let update = || vec![PackageChange::Update { package: identity("Alpha", "1.2.0") }];
    let changes = SolutionChanges::Selected(vec![(0, update()), (2, update())]);
    let wanted = WantedChange::Solution { packages: packages_of(&session), changes };

    // Act
    let plan = wanted.planned(session, CommandOrigin::User, &|_| true).expect("every project can be restored");

    // Assert
    let files: Vec<Option<&Path>> = plan.parts().iter().map(PlannedChange::central_file).collect();
    assert_eq!(files, [Some(central_file().as_path()), None]);
    let central = plan.parts().first().and_then(|part| part.central.as_ref()).expect("the project follows the file");
    assert_eq!(central.reached_by("alpha").collect::<Vec<_>>(), [file_of("Lake"), file_of("River")]);
}

/// Covers NUGET-057 and NUGET-102: the change of one project is worked out in the same way, and names the others that follow its central file.
#[test]
fn planned_when_one_project_changes_should_name_the_other_followers() {
    // Arrange
    let session = session_of(&[("Lake", &[("Alpha", None)]), ("River", &[("Alpha", None)])]);
    let changes = vec![PackageChange::Update { package: identity("Alpha", "1.2.0") }];
    let wanted = WantedChange::Project { project: file_of("Lake"), name: "Lake".to_owned(), changes };

    // Act
    let plan = wanted.planned(session, CommandOrigin::User, &|_| true).expect("the project can be restored");

    // Assert
    assert!(!plan.has_several_projects());
    let central = plan.parts().first().and_then(|part| part.central.as_ref()).expect("the project follows the file");
    assert_eq!(central.reached_by("Alpha").collect::<Vec<_>>(), [file_of("River")]);
}

/// Covers NUGET-099: a project that is gone from the solution is named, and there is no plan for the others either.
#[test]
fn planned_when_a_project_is_gone_should_name_it() {
    // Arrange
    let before = session_of(&[("Lake", &[("Alpha", Some("1.0.0"))]), ("River", &[("Alpha", Some("1.0.0"))])]);
    let changes = SolutionChanges::Updates(vec![identity("Alpha", "1.2.0")]);
    let wanted = WantedChange::Solution { packages: packages_of(&before), changes };
    let now = session_of(&[("Lake", &[("Alpha", Some("1.0.0"))])]);

    // Act
    let refusal = wanted.planned(now, CommandOrigin::User, &|_| true).expect_err("a project is gone");

    // Assert
    assert_eq!(refusal.project, file_of("River"));
    assert!(refusal.reason.contains("River"), "{}", refusal.reason);
}

/// Covers NUGET-100: a project that whoever wants the change may not use is not named among those that follow the central file, whether one project changes or
/// several.
#[test]
fn planned_when_a_follower_may_not_be_used_should_leave_it_out() {
    // Arrange
    let session = session_of(&[("Lake", &[("Alpha", None)]), ("River", &[("Alpha", None)]), ("Sea", &[("Alpha", None)])]);
    let update = || vec![PackageChange::Update { package: identity("Alpha", "1.2.0") }];
    let alone = WantedChange::Project { project: file_of("Lake"), name: "Lake".to_owned(), changes: update() };
    let together = WantedChange::Solution { packages: packages_of(&session), changes: SolutionChanges::Selected(vec![(0, update()), (1, update())]) };
    let sea = file_of("Sea");

    // Act
    let plans = [alone, together].map(|wanted| wanted.planned(session.clone(), CommandOrigin::Agent(None), &|project| project != sea));

    // Assert
    let followers = plans.map(|plan| {
        let plan = plan.expect("every project can be restored");
        let central = plan.parts().first().and_then(|part| part.central.clone()).expect("the project follows the file");
        central.reached_by("Alpha").map(Path::to_path_buf).collect::<Vec<_>>()
    });
    assert_eq!(followers, [vec![file_of("River")], vec![file_of("Lake"), file_of("River")]]);
}
