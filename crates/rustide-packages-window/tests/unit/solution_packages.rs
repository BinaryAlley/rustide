//! Unit tests for [`SolutionPackages`].

use std::env;

use rustide_host_protocol::{EvaluatedProject, PackageReference, ProjectEvaluationOutcome};
use rustide_platform::normalize_lexically;
use rustide_workspace::{ProjectState, SolutionFile, SolutionSession};

use super::*;

/// Returns a project that references `package_references` and has nothing else.
fn referencing(package_references: Vec<PackageReference>) -> EvaluatedProject {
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
        restore: None,
        input_files: None,
        assembly_name: None,
    }
}

/// Returns the packages of a solution whose projects name the packages and versions of `projects`.
fn solution_of(projects: &[(&str, &[(&str, &str)])]) -> SolutionPackages {
    let folder = normalize_lexically(&env::temp_dir().join("water"));
    let elements: String = projects.iter().map(|(name, _)| format!("<Project Path=\"{name}/{name}.csproj\" />")).collect::<Vec<_>>().concat();
    let solution = SolutionFile::parse(&folder.join("Water.slnx"), &format!("<Solution>{elements}</Solution>")).expect("the solution text is valid");
    let mut session = SolutionSession::new(solution);
    let listed = projects.iter().map(|(name, named)| {
        let path = folder.join(name).join(format!("{name}.csproj"));
        let references: Vec<PackageReference> =
            named.iter().map(|(package, version)| PackageReference { name: (*package).to_owned(), version: Some((*version).to_owned()) }).collect();
        let packages = Arc::new(InstalledPackages::named(&references));
        assert!(session.apply_project_outcome(&path, ProjectEvaluationOutcome::Evaluated { project: Box::new(referencing(references)) }));
        let evaluated = session.project_state(&path).and_then(ProjectState::last_evaluated).cloned().expect("the project is evaluated");
        ProjectPackages { path, name: (*name).to_owned(), evaluated, packages }
    });
    SolutionPackages::of(listed.collect())
}

/// Covers NUGET-094 and NUGET-096: each package is there once in the highest version, compared as a number, and the projects have the order of their names.
#[test]
fn of_when_projects_have_different_versions_should_show_the_highest_and_update_from_the_lowest() {
    // Act
    let packages = solution_of(&[("river", &[("Alpha", "1.10.0"), ("Beta", "2.0.0")]), ("Lake", &[("alpha", "1.9.0")])]);

    // Assert
    let names: Vec<&str> = packages.projects().iter().map(|project| project.name.as_str()).collect();
    assert_eq!(names, ["Lake", "river"]);
    let merged: Vec<_> = packages.merged().entries().iter().map(|entry| (entry.key.as_str(), entry.package.version.as_deref())).collect();
    assert_eq!(merged, [("alpha", Some("1.10.0")), ("beta", Some("2.0.0"))]);
    let oldest = packages.merged().find("Alpha").and_then(|entry| entry.oldest_version.as_deref());
    assert_eq!(oldest, Some("1.9.0"));
}

/// Covers NUGET-095: only a package with different versions in use has to be consolidated. The same version written in another way is no other one.
#[test]
fn divided_when_versions_differ_should_have_only_those_packages() {
    let cases: [(&str, &str, usize); 3] = [("1.0.0", "1.0.0", 0), ("1.0", "1.0.0", 0), ("1.0.0", "1.0.1", 1)];
    for (first, second, expected) in cases {
        // Act
        let packages = solution_of(&[("Lake", &[("Alpha", first)]), ("River", &[("Alpha", second)]), ("Sea", &[("Beta", "1.0.0")])]);

        // Assert
        assert_eq!(packages.divided().len(), expected, "{first} and {second}");
        assert_eq!(version_count(packages.uses_of("ALPHA")), expected.saturating_add(1), "{first} and {second}");
    }
}

/// Covers NUGET-096: a project without the package is not among its uses, and the others say what they name.
#[test]
fn uses_of_when_a_project_lacks_the_package_should_leave_it_out() {
    // Act
    let packages = solution_of(&[("Lake", &[("Alpha", "1.0.0")]), ("River", &[]), ("Sea", &[("Alpha", "[1.0,2.0)")])]);

    // Assert
    let uses: Vec<_> = packages.uses_of("alpha").iter().map(|used| (used.project, used.named_version.as_deref(), used.is_range)).collect();
    assert_eq!(uses, [(0, Some("1.0.0"), false), (2, Some("[1.0,2.0)"), true)]);
    assert_eq!(packages.uses_of("Beta").len(), 0);
}

/// Covers NUGET-097: a project that names a range is changed even when the version in use is the chosen one.
#[test]
fn has_version_when_a_range_is_named_should_not_hold() {
    // Arrange
    let plain = PackageUse {
        project: 0,
        named_version: Some("1.0".to_owned()),
        installed_version: Some("1.0.0".to_owned()),
        is_top_level: true,
        is_range: false,
        obstacle: None,
    };
    let range = PackageUse { is_range: true, ..plain.clone() };

    // Act and Assert
    assert!(plain.has_version("1.0.0") && plain.has_version("1.0"));
    assert!(!plain.has_version("1.0.1") && !range.has_version("1.0.0"));
}
