//! Unit tests for the configuration model (BUILDCONFIG-020 to BUILDCONFIG-047).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use rustide_workspace::{ConfigurationRenames, ProjectConfigurations, ProjectSelection, SolutionConfigurations, SolutionFile};

use crate::configuration_model::{ConfigurationModel, CopiedName, NameProblem};

/// Returns a solution file with the projects `projects` and the `<Configurations>` children `configuration_lines`.
fn solution_in(path: &Path, projects: &[(&str, &str)], configuration_lines: &str) -> SolutionFile {
    let mut text = String::from("<Solution>\n");
    if !configuration_lines.is_empty() {
        text.push_str("  <Configurations>\n");
        text.push_str(configuration_lines);
        text.push_str("  </Configurations>\n");
    }
    for (_, relative_path) in projects {
        text.push_str("  <Project Path=\"");
        text.push_str(relative_path);
        text.push_str("\" />\n");
    }
    text.push_str("</Solution>\n");
    SolutionFile::parse(path, &text).expect("the solution text is valid")
}

/// Returns a standard solution with Debug and Release configurations and Any CPU and x64 platforms.
fn standard_solution(folder: &Path) -> (SolutionFile, PathBuf) {
    let path = folder.join("Demo.slnx");
    let solution = solution_in(
        &path,
        &[("App", "App/App.csproj"), ("Lib", "Lib/Lib.csproj")],
        "    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />\n",
    );
    (solution, path)
}

/// Returns the model of `solution`, with both projects having `Debug` and `Release`, and `AnyCPU` and `x64`.
fn standard_model(folder: &Path) -> (ConfigurationModel, PathBuf, PathBuf) {
    let (solution, _) = standard_solution(folder);
    let app = folder.join("App").join("App.csproj");
    let lib = folder.join("Lib").join("Lib.csproj");
    let own_project = ProjectConfigurations::new(vec!["Debug".to_owned(), "Release".to_owned()], vec!["AnyCPU".to_owned(), "x64".to_owned()]);
    let own = HashMap::from([(app.clone(), own_project.clone()), (lib.clone(), own_project)]);
    let names = HashMap::from([(app.clone(), "App".to_owned()), (lib.clone(), "Lib".to_owned())]);
    let usable = HashMap::from([(app.clone(), true), (lib.clone(), true)]);
    (ConfigurationModel::from_solution(&solution, &names, &own, &usable, None), app, lib)
}

/// Covers BUILDCONFIG-050: what the solution file is to say has every name of the model and what each project is built as.
#[test]
fn solution_configurations_when_the_model_changed_should_have_its_names_and_selections() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());
    model.create_configuration("Staging", Some("Release"), false).expect("the name is allowed");
    model.set_project_context(&app, "Debug", "x64", false).expect("the project has those names");

    // Act
    let configurations = model.solution_configurations();

    // Assert
    assert_eq!(configurations.configurations(), ["Debug", "Release", "Staging"]);
    assert_eq!(configurations.platforms(), ["Any CPU", "x64"]);
    for project in &model.projects {
        for configuration in &model.configurations {
            for platform in &model.platforms {
                let selection = configurations.selection_for(&project.path, configuration, platform);
                assert_eq!(selection, model.selection_for_pair(&project.path, configuration, platform), "{} in {configuration}|{platform}", project.name);
            }
        }
    }
}

/// Covers BUILDCONFIG-020: Debug and Any CPU are chosen when present, otherwise the first names.
#[test]
fn from_solution_when_solution_has_several_pairs_should_pick_debug_and_any_cpu_or_first() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let solution = solution_in(
        &folder.path().join("Demo.slnx"),
        &[],
        "    <BuildType Name=\"Release\" />\n    <BuildType Name=\"Debug\" />\n    <Platform Name=\"x86\" />\n    <Platform Name=\"Any CPU\" />\n",
    );
    let names = HashMap::new();

    // Act
    let model = ConfigurationModel::from_solution(&solution, &names, &HashMap::new(), &HashMap::new(), None);

    // Assert
    assert_eq!(model.configurations, ["Release", "Debug"]);
    assert_eq!(model.platforms, ["x86", "Any CPU"]);
    assert_eq!((model.active_configuration.as_str(), model.active_platform.as_str()), ("Debug", "Any CPU"));
}

/// Covers BUILDCONFIG-020: a solution without the usual names uses its first ones.
#[test]
fn from_solution_when_debug_and_any_cpu_are_missing_should_pick_the_first_names() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let solution = solution_in(
        &folder.path().join("Demo.slnx"),
        &[],
        "    <BuildType Name=\"Staging\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"ARM64\" />\n",
    );

    // Act
    let model = ConfigurationModel::from_solution(&solution, &HashMap::new(), &HashMap::new(), &HashMap::new(), None);

    // Assert
    assert_eq!((model.active_configuration.as_str(), model.active_platform.as_str()), ("Staging", "ARM64"));
}

/// Covers BUILDCONFIG-022: a remembered pair whose names still exist becomes active, ignoring case; a stale name falls back to the default.
#[test]
fn from_solution_when_remembered_pair_is_stale_should_fall_back_to_the_default() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (solution, _) = standard_solution(folder.path());

    // Act
    let kept = ConfigurationModel::from_solution(&solution, &HashMap::new(), &HashMap::new(), &HashMap::new(), Some(("release", "X64")));
    let stale = ConfigurationModel::from_solution(&solution, &HashMap::new(), &HashMap::new(), &HashMap::new(), Some(("Shipping", "Any CPU")));

    // Assert
    assert_eq!((kept.active_configuration.as_str(), kept.active_platform.as_str()), ("Release", "x64"));
    assert_eq!((stale.active_configuration.as_str(), stale.active_platform.as_str()), ("Debug", "Any CPU"));
}

/// Covers BUILDCONFIG-031 edge case: two projects with the same name show their folders in parentheses.
#[test]
fn from_solution_when_two_projects_share_a_name_should_show_their_folders() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let text = "<Solution>\n  <Project Path=\"One/Shared.csproj\" />\n  <Project Path=\"Two/Shared.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&path, text).expect("the solution text is valid");
    let one = folder.path().join("One").join("Shared.csproj");
    let two = folder.path().join("Two").join("Shared.csproj");
    let names = HashMap::from([(one, "Shared".to_owned()), (two, "Shared".to_owned())]);

    // Act
    let model = ConfigurationModel::from_solution(&solution, &names, &HashMap::new(), &HashMap::new(), None);
    let shown: Vec<&str> = model.projects.iter().map(|project| project.name.as_str()).collect();

    // Assert
    assert!(shown.contains(&"Shared (One)"), "{shown:?}");
    assert!(shown.contains(&"Shared (Two)"), "{shown:?}");
}

/// Covers BUILDCONFIG-023: a project's configuration, platform and Build check resolve from its own names, ignoring case.
#[test]
fn from_solution_when_project_lacks_names_should_resolve_to_its_first_configuration_and_platform() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let solution = solution_in(&path, &[("App", "App/App.csproj")], "    <BuildType Name=\"Debug\" />\n    <Platform Name=\"x64\" />\n");
    let app = folder.path().join("App").join("App.csproj");
    let own = ProjectConfigurations::new(vec!["Custom".to_owned()], vec!["AnyCPU".to_owned()]);
    let own_map = HashMap::from([(app.clone(), own)]);
    let names = HashMap::from([(app.clone(), "App".to_owned())]);

    // Act
    let mut model = ConfigurationModel::from_solution(&solution, &names, &own_map, &HashMap::new(), None);
    let resolved = model.selection_for(&app);
    model.set_project_context(&app, "custom", "anycpu", false).expect("the project's names match ignoring case");
    let changed = model.selection_for(&app);

    // Assert
    assert_eq!(resolved, ProjectSelection { configuration: "Custom".to_owned(), platform: "AnyCPU".to_owned(), is_built: true });
    assert_eq!(changed, ProjectSelection { configuration: "Custom".to_owned(), platform: "AnyCPU".to_owned(), is_built: false });
}

/// Covers BUILDCONFIG-023: when the mapping names a platform the project lacks, its matching configuration and first platform are used.
#[test]
fn selection_for_pair_when_only_configuration_matches_should_keep_configuration_and_take_first_platform() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <Platform Name=\"ARM64\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\">\n    <Platform Solution=\"Debug|ARM64\" Project=\"ARM64\" />\n  </Project>\n</Solution>\n";
    let solution = SolutionFile::parse(&path, text).expect("the solution text is valid");
    let app = folder.path().join("App").join("App.csproj");
    let own = HashMap::from([(app.clone(), ProjectConfigurations::new(vec!["Debug".to_owned()], vec!["AnyCPU".to_owned()]))]);
    let model = ConfigurationModel::from_solution(&solution, &HashMap::new(), &own, &HashMap::new(), None);

    // Act
    let selection = model.selection_for_pair(&app, "Debug", "ARM64");

    // Assert
    assert_eq!(selection, ProjectSelection { configuration: "Debug".to_owned(), platform: "AnyCPU".to_owned(), is_built: true });
}

/// Covers BUILDCONFIG-023 and BUILDCONFIG-060: an unknown project path answers with the pair of the same names.
#[test]
fn selection_for_when_project_is_unknown_should_answer_with_the_solution_names() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (model, _, _) = standard_model(folder.path());

    // Act
    let selection = model.selection_for(Path::new("/not/in/the/solution/Other.csproj"));

    // Assert
    assert_eq!(selection, ProjectSelection { configuration: "Debug".to_owned(), platform: "Any CPU".to_owned(), is_built: true });
}

/// Covers BUILDCONFIG-047: names cannot be empty, exist already ignoring case, or hold forbidden characters or line breaks.
#[test]
fn check_new_name_when_given_bad_names_should_say_what_is_wrong() {
    // Arrange
    let existing = vec!["Debug".to_owned(), "Release".to_owned()];

    // Act
    let result = |name: &str| ConfigurationModel::check_new_name(name, &existing);

    // Assert
    assert_eq!(result(""), Err(NameProblem::Empty));
    assert_eq!(result("   "), Err(NameProblem::Empty));
    assert_eq!(result("debug"), Err(NameProblem::AlreadyExists));
    for character in ['\\', '/', ':', '*', '?', '"', '<', '>', '|', ';', '\n', '\r'] {
        let name = format!("Bad{character}Name");
        assert_eq!(result(&name), Err(NameProblem::ForbiddenCharacter), "character: {character:?}");
    }
    assert_eq!(result("Staging"), Ok(()));
    assert!(NameProblem::Empty.message().is_none());
    assert!(NameProblem::AlreadyExists.message().is_some());
    assert!(NameProblem::ForbiddenCharacter.message().is_some());
}

/// Covers BUILDCONFIG-060: choosing an unknown active name is refused and lists the known ones.
#[test]
fn set_active_when_name_is_unknown_should_list_the_known_names() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, _, _) = standard_model(folder.path());

    // Act
    let unknown_configuration = model.set_active("Staging", "Any CPU");
    let unknown_platform = model.set_active("Debug", "ARM64");

    // Assert
    let message = unknown_configuration.expect_err("Staging does not exist");
    assert!(message.contains("Staging") && message.contains("Debug") && message.contains("Release"), "{message}");
    let platform_message = unknown_platform.expect_err("ARM64 does not exist");
    assert!(platform_message.contains("ARM64") && platform_message.contains("Any CPU") && platform_message.contains("x64"), "{platform_message}");
}

/// Covers BUILDCONFIG-041: a new configuration copies each project's mapping from the chosen one, makes itself active, and gives projects a configuration
/// of the new name when asked.
#[test]
fn create_configuration_when_copying_from_release_should_copy_mappings_and_add_project_configurations() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());
    model.set_active("Release", "Any CPU").expect("Release exists");
    model.set_project_context(&app, "Release", "AnyCPU", false).expect("the project has those names");

    // Act
    model.create_configuration("Staging", Some("Release"), true).expect("the name is allowed");

    // Assert
    assert_eq!(model.active_configuration, "Staging");
    assert_eq!(model.configurations, ["Debug", "Release", "Staging"]);
    let copied = model.selection_for_pair(&app, "Staging", "Any CPU");
    assert_eq!(copied, ProjectSelection { configuration: "Staging".to_owned(), platform: "AnyCPU".to_owned(), is_built: false });
    let project = model.project(&app).expect("the project exists");
    assert_eq!(project.own.configurations(), ["Debug", "Release", "Staging"]);
    assert!(project.copied_configurations.iter().any(|entry| entry.name == "Staging" && entry.copied_from.as_deref() == Some("Release")));
    assert!(model.has_unsaved_changes());
}

/// Covers BUILDCONFIG-041: copying from <Empty> uses each project's same-named configuration when it has one, otherwise the nearest match.
#[test]
fn create_configuration_when_copying_from_empty_should_use_same_names_and_nearest_matches() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());

    // Act
    model.create_configuration("Staging", None, false).expect("the name is allowed");

    // Assert
    let selection = model.selection_for_pair(&app, "Staging", "Any CPU");
    assert_eq!(selection.configuration, "Debug", "the first configuration of the project");
    assert_eq!(selection.platform, "AnyCPU");
    assert!(model.project(&app).is_some_and(|project| project.own.configurations() == ["Debug", "Release"]));
}

/// Covers BUILDCONFIG-041: a new platform copies mappings, adds a platform to projects when asked, and makes itself active.
#[test]
fn create_platform_when_copying_from_x64_should_copy_mappings_and_add_project_platforms() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());
    model.set_active("Debug", "x64").expect("x64 exists");
    model.set_project_context(&app, "Debug", "x64", false).expect("the project has that platform");

    // Act
    model.create_platform("ARM64", Some("x64"), true).expect("the name is allowed");

    // Assert
    assert_eq!(model.active_platform, "ARM64");
    let selection = model.selection_for_pair(&app, "Debug", "ARM64");
    assert_eq!(selection, ProjectSelection { configuration: "Debug".to_owned(), platform: "ARM64".to_owned(), is_built: false });
    assert!(model.project(&app).is_some_and(|project| project.own.platforms().contains(&"ARM64".to_owned())));
}

/// Covers BUILDCONFIG-043: a project configuration made in the solution gives the solution the name and makes it active, other projects keeping their
/// platform.
#[test]
fn create_project_configuration_with_solution_should_add_it_to_the_solution_and_activate_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, lib) = standard_model(folder.path());

    // Act
    model.create_project_configuration(&app, "Profile", Some("Release"), true).expect("the name is allowed");

    // Assert
    assert!(model.configurations.contains(&"Profile".to_owned()));
    assert_eq!(model.active_configuration, "Profile");
    assert!(model.project(&app).is_some_and(|project| project.own.configurations().contains(&"Profile".to_owned())));
    assert!(!model.project(&lib).is_some_and(|project| project.own.configurations().contains(&"Profile".to_owned())));
    let selection = model.selection_for_pair(&app, "Profile", "Any CPU");
    assert_eq!(selection.configuration, "Profile");
}

/// Covers BUILDCONFIG-043: a project platform made in the solution activates it while other projects map it to a platform they have.
#[test]
fn create_project_platform_with_solution_should_add_it_to_the_solution_and_activate_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, lib) = standard_model(folder.path());

    // Act
    model.create_project_platform(&app, "ARM32", Some("x64"), true).expect("the name is allowed");

    // Assert
    assert!(model.platforms.contains(&"ARM32".to_owned()));
    assert_eq!(model.active_platform, "ARM32");
    assert!(model.project(&app).is_some_and(|project| project.own.platforms().contains(&"ARM32".to_owned())));
    let selection = model.selection_for_pair(&lib, "Debug", "ARM32");
    assert!(model.project(&lib).is_some_and(|project| project.own.platforms().contains(&selection.platform)));
}

/// Covers BUILDCONFIG-045: renaming a solution configuration updates the active name and the mapping keys.
#[test]
fn rename_configuration_when_active_should_update_active_and_mappings() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());

    // Act
    model.rename_configuration(None, "debug", "Dev").expect("the name is allowed");

    // Assert
    assert_eq!(model.active_configuration, "Dev");
    assert!(model.configurations.contains(&"Dev".to_owned()));
    assert!(!model.configurations.iter().any(|name| name == "Debug"));
    let selection = model.selection_for_pair(&app, "Dev", "Any CPU");
    assert_eq!(selection.configuration, "Debug", "the project's own configuration keeps its name");
}

/// Covers BUILDCONFIG-045: renaming a project configuration updates the project's names and what uses it.
#[test]
fn rename_configuration_of_project_should_change_only_that_project() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, lib) = standard_model(folder.path());

    // Act
    model.rename_configuration(Some(&app), "Debug", "Dev").expect("the name is allowed");

    // Assert
    assert!(model.project(&app).is_some_and(|project| project.own.configurations().contains(&"Dev".to_owned())));
    assert!(model.project(&lib).is_some_and(|project| project.own.configurations().contains(&"Debug".to_owned())));
    assert_eq!(model.selection_for_pair(&app, "Debug", "Any CPU").configuration, "Dev");
}

/// Covers BUILDCONFIG-046: the last configuration or platform cannot be removed.
#[test]
fn remove_configuration_when_it_is_the_last_should_be_refused() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let solution = solution_in(&path, &[], "    <BuildType Name=\"Debug\" />\n    <Platform Name=\"Any CPU\" />\n");
    let mut model = ConfigurationModel::from_solution(&solution, &HashMap::new(), &HashMap::new(), &HashMap::new(), None);

    // Act
    let configuration = model.remove_configuration(None, "Debug", false);
    let platform = model.remove_platform(None, "Any CPU", false);

    // Assert
    assert!(configuration.is_err());
    assert!(platform.is_err());
}

/// Covers BUILDCONFIG-046: removing an active name makes the first remaining name active, and removes its pairs.
#[test]
fn remove_configuration_when_active_should_activate_the_first_remaining_and_drop_its_pairs() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());

    // Act
    model.remove_configuration(None, "Release", false).expect("there is another configuration");

    // Assert
    assert_eq!(model.configurations, ["Debug"]);
    assert_eq!(
        model.selection_for_pair(&app, "Release", "Any CPU"),
        ProjectSelection { configuration: "Release".to_owned(), platform: "Any CPU".to_owned(), is_built: true }
    );
    assert!(model.remove_configuration(None, "Debug", false).is_err(), "the last configuration stays");
}

/// Covers BUILDCONFIG-046: removing an unused solution name with the check box takes it out of projects that have another name left.
#[test]
fn remove_configuration_when_remove_from_projects_is_set_should_clean_unused_project_names() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());

    // Act
    model.remove_configuration(None, "Debug", true).expect("Release remains");

    // Assert
    assert!(model.project(&app).is_some_and(|project| project.own.configurations() == ["Release"]));
}

/// Covers BUILDCONFIG-035 and edge cases: an unusable project cannot be changed, and unknown project names are refused with a list.
#[test]
fn set_project_context_when_project_failed_to_load_should_be_refused() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (solution, _) = standard_solution(folder.path());
    let app = folder.path().join("App").join("App.csproj");
    let names = HashMap::from([(app.clone(), "App".to_owned())]);
    let usable = HashMap::from([(app.clone(), false)]);
    let mut model = ConfigurationModel::from_solution(&solution, &names, &HashMap::new(), &usable, None);

    // Act
    let refused = model.set_project_context(&app, "Debug", "AnyCPU", false);
    let unknown = model.set_project_context(Path::new("/missing/Other.csproj"), "Debug", "AnyCPU", true);

    // Assert
    assert!(refused.is_err(), "an unusable project is not changed");
    assert!(unknown.is_err(), "an unknown project is refused");
}

/// Covers BUILDCONFIG-021: the projects' configurations read after opening update the model only before the first change.
#[test]
fn apply_project_configurations_when_model_is_unchanged_should_update_projects_and_mapping() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());
    let read = ProjectConfigurations::new(vec!["Alpha".to_owned()], vec!["Plain".to_owned()]);

    // Act
    model.apply_project_configurations(&HashMap::from([(app.clone(), read)]));
    let after_read = model.selection_for(&app);
    model.create_configuration("Extra", None, false).expect("the name is allowed");
    let revision = model.revision;
    model.apply_project_configurations(&HashMap::from([(app, ProjectConfigurations::default())]));

    // Assert
    assert_eq!(after_read.configuration, "Alpha");
    assert_eq!(after_read.platform, "Plain");
    assert_eq!(model.revision, revision, "a change stops later reads from overwriting it");
}

/// Covers BUILDCONFIG-041: a new platform copied from <Empty> gives projects their first platform as the copy and adds the platform when asked.
#[test]
fn create_platform_when_copying_from_empty_should_use_the_first_project_platforms() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());

    // Act
    model.create_platform("ARM64", None, true).expect("the name is allowed");

    // Assert
    assert_eq!(model.active_platform, "ARM64");
    let project = model.project(&app).expect("the project exists");
    assert_eq!(project.own.platforms(), ["AnyCPU", "x64", "ARM64"]);
    assert!(project.copied_platforms.iter().any(|copied| copied.name == "ARM64" && copied.copied_from.as_deref() == Some("AnyCPU")));
    assert_eq!(model.selection_for_pair(&app, "Debug", "ARM64").platform, "ARM64");
}

/// Covers BUILDCONFIG-041: a new platform that projects do not get maps to the platform it was copied from.
#[test]
fn create_platform_without_project_platforms_should_map_to_the_copied_platform() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());

    // Act
    model.create_platform("ARM64", Some("x64"), false).expect("the name is allowed");

    // Assert
    let project = model.project(&app).expect("the project exists");
    assert_eq!(project.own.platforms(), ["AnyCPU", "x64"], "the project keeps its own platforms");
    assert_eq!(project.copied_platforms, Vec::<CopiedName>::new(), "the project has no copied platforms");
    assert_eq!(model.selection_for_pair(&app, "Debug", "ARM64").platform, "x64");
}

/// Covers BUILDCONFIG-041, BUILDCONFIG-047 and BUILDCONFIG-060: duplicate names and unknown copy sources are refused, and an empty name gives the command
/// message.
#[test]
fn create_and_rename_names_when_given_bad_names_should_be_refused() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, _, _) = standard_model(folder.path());

    // Act and assert
    assert!(model.create_configuration("debug", None, false).is_err(), "duplicate configuration");
    assert!(model.create_configuration("Staging", Some("Nope"), false).is_err(), "unknown copy source");
    assert!(model.create_configuration("  ", None, false).expect_err("empty name").contains("The name is empty."));
    assert!(model.create_platform("x64", None, false).is_err(), "duplicate platform");
    assert!(model.create_platform("ARM64", Some("Nope"), false).is_err(), "unknown copy source");
    assert!(model.rename_configuration(None, "Nope", "Dev").is_err(), "unknown configuration");
    assert!(model.rename_configuration(None, "Debug", "Debug").is_ok(), "the same name changes nothing");
    assert!(model.rename_platform(None, "Nope", "AMD64").is_err(), "unknown platform");
    assert!(model.rename_platform(None, "x64", "x64").is_ok(), "the same name changes nothing");
    assert!(model.remove_configuration(None, "Nope", false).is_err(), "unknown configuration");
    assert!(model.remove_platform(None, "Nope", false).is_err(), "unknown platform");
    assert_eq!(NameProblem::Empty.command_message(), "The name is empty.");
    assert!(NameProblem::AlreadyExists.command_message().contains("already"));
    assert!(NameProblem::ForbiddenCharacter.command_message().contains("cannot contain"));
}

/// Covers BUILDCONFIG-043: a project configuration made only for the project leaves the solution's names alone and copies the first configuration by
/// default.
#[test]
fn create_project_configuration_without_solution_should_change_only_the_project() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, lib) = standard_model(folder.path());

    // Act
    model.create_project_configuration(&app, "Profile", None, false).expect("the name is allowed");

    // Assert
    assert_eq!(model.configurations, ["Debug", "Release"], "the solution keeps its configurations");
    let project = model.project(&app).expect("the project exists");
    assert_eq!(project.own.configurations(), ["Debug", "Release", "Profile"]);
    assert!(project.copied_configurations.iter().any(|copied| copied.name == "Profile" && copied.copied_from.as_deref() == Some("Debug")));
    assert!(model.project(&lib).is_some_and(|lib_project| lib_project.own.configurations() == ["Debug", "Release"]));
    assert!(model.has_unsaved_changes());
}

/// Covers BUILDCONFIG-043: a project platform made only for the project leaves the solution's names alone and copies the first platform by default.
#[test]
fn create_project_platform_without_solution_should_change_only_the_project() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, lib) = standard_model(folder.path());

    // Act
    model.create_project_platform(&app, "ARM32", None, false).expect("the name is allowed");

    // Assert
    assert_eq!(model.platforms, ["Any CPU", "x64"], "the solution keeps its platforms");
    let project = model.project(&app).expect("the project exists");
    assert_eq!(project.own.platforms(), ["AnyCPU", "x64", "ARM32"]);
    assert!(project.copied_platforms.iter().any(|copied| copied.name == "ARM32" && copied.copied_from.as_deref() == Some("AnyCPU")));
    assert!(model.project(&lib).is_some_and(|lib_project| lib_project.own.platforms() == ["AnyCPU", "x64"]));
}

/// Returns a model whose project App has only Debug and `AnyCPU`, while the solution has Staging and x64 too.
fn narrow_project_model(folder: &Path) -> (ConfigurationModel, PathBuf) {
    let path = folder.join("Demo.slnx");
    let solution = solution_in(
        &path,
        &[("App", "App/App.csproj")],
        "    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <BuildType Name=\"Staging\" />\n    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />\n",
    );
    let app = folder.join("App").join("App.csproj");
    let own = HashMap::from([(app.clone(), ProjectConfigurations::new(vec!["Debug".to_owned()], vec!["AnyCPU".to_owned()]))]);
    let names = HashMap::from([(app.clone(), "App".to_owned())]);
    (ConfigurationModel::from_solution(&solution, &names, &own, &HashMap::new(), None), app)
}

/// Covers BUILDCONFIG-033, BUILDCONFIG-043, BUILDCONFIG-047 and edge cases: project names that are duplicates, forbidden, unknown copy sources or already
/// used by the solution are refused, as are unknown and unusable projects.
#[test]
fn create_project_names_when_given_bad_input_should_be_refused() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app) = narrow_project_model(folder.path());
    let unusable_folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (solution, _) = standard_solution(unusable_folder.path());
    let unusable_app = unusable_folder.path().join("App").join("App.csproj");
    let usable = HashMap::from([(unusable_app.clone(), false)]);
    let mut unusable_model = ConfigurationModel::from_solution(&solution, &HashMap::new(), &HashMap::new(), &usable, None);

    // Act and assert
    let missing = Path::new("/missing/Other.csproj");
    assert!(model.create_project_configuration(missing, "Profile", None, false).is_err(), "unknown project");
    assert!(unusable_model.create_project_configuration(&unusable_app, "Profile", None, false).is_err(), "unusable project");
    assert!(model.create_project_configuration(&app, "debug", None, false).is_err(), "duplicate project configuration");
    assert!(model.create_project_configuration(&app, "Profile", Some("Nope"), false).is_err(), "unknown copy source");
    assert!(model.create_project_configuration(&app, "Profile", Some(""), false).is_ok(), "empty copy source uses the first one");
    assert!(model.create_project_configuration(&app, "Staging", None, true).is_err(), "the solution already has that configuration");
    assert!(model.create_project_platform(missing, "ARM32", None, false).is_err(), "unknown project");
    assert!(unusable_model.create_project_platform(&unusable_app, "ARM32", None, false).is_err(), "unusable project");
    assert!(model.create_project_platform(&app, "anycpu", None, false).is_err(), "duplicate project platform");
    assert!(model.create_project_platform(&app, "ARM32", Some("Nope"), false).is_err(), "unknown copy source");
    assert!(model.create_project_platform(&app, "x64", None, true).is_err(), "the solution already has that platform");
    assert!(model.rename_platform(Some(&app), "Nope", "AMD64").is_err(), "unknown project platform");
    assert!(model.rename_platform(Some(missing), "AnyCPU", "AMD64").is_err(), "unknown project");
    assert!(unusable_model.rename_platform(Some(&unusable_app), "AnyCPU", "AMD64").is_err(), "unusable project");
    let (mut last_model, last_app) = narrow_project_model(folder.path());
    assert!(last_model.remove_platform(Some(&last_app), "AnyCPU", false).is_err(), "the project's last platform");
    assert!(last_model.remove_configuration(Some(&last_app), "Debug", true).is_err(), "the project's last configuration");
    assert!(last_model.remove_configuration(Some(missing), "Debug", false).is_err(), "unknown project");
    assert!(last_model.remove_platform(Some(missing), "AnyCPU", false).is_err(), "unknown project");
}

/// Covers BUILDCONFIG-045: renaming a solution platform updates the active name and the mapping keys.
#[test]
fn rename_platform_when_active_should_update_active_and_mappings() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());

    // Act
    model.rename_platform(None, "any cpu", "AnyCPU2").expect("the name is allowed");

    // Assert
    assert_eq!(model.active_platform, "AnyCPU2");
    assert_eq!(model.platforms, ["AnyCPU2", "x64"]);
    assert_eq!(model.selection_for_pair(&app, "Debug", "AnyCPU2").platform, "AnyCPU", "the project's own platform keeps its name");
}

/// Covers BUILDCONFIG-045: renaming a project platform updates its own names and what was copied from it or named after it.
#[test]
fn rename_platform_of_project_should_update_the_project_and_its_copied_entries() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());
    model.create_platform("ARM64", Some("x64"), true).expect("the name is allowed");

    // Act
    model.rename_platform(Some(&app), "x64", "AMD64").expect("the name is allowed");
    model.rename_platform(Some(&app), "arm64", "ARMv8").expect("the name is allowed");
    let same = model.rename_platform(Some(&app), "AMD64", "AMD64");

    // Assert
    assert!(same.is_ok(), "the same name changes nothing");
    let project = model.project(&app).expect("the project exists");
    assert_eq!(project.own.platforms(), ["AnyCPU", "AMD64", "ARMv8"]);
    assert!(project.copied_platforms.iter().any(|copied| copied.name == "ARMv8" && copied.copied_from.as_deref() == Some("AMD64")));
}

/// Covers BUILDCONFIG-046: removing an active solution platform activates the first remaining one, and with the check box takes the unused platform out
/// of the projects.
#[test]
fn remove_platform_when_active_and_removing_from_projects_should_clean_the_projects() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());
    model.create_platform("ARM64", Some("x64"), true).expect("the name is allowed");

    // Act
    model.remove_platform(None, "ARM64", true).expect("another platform remains");

    // Assert
    assert_eq!(model.platforms, ["Any CPU", "x64"]);
    assert_eq!(model.active_platform, "Any CPU");
    assert!(model.project(&app).is_some_and(|project| project.own.platforms() == ["AnyCPU", "x64"]));
}

/// Covers BUILDCONFIG-046: removing a project platform or configuration replaces what used to map to it and drops its copied entry.
#[test]
fn remove_project_names_should_drop_copied_entries_and_remap() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());
    model.create_platform("ARM64", Some("x64"), true).expect("the name is allowed");
    model.create_project_configuration(&app, "Profile", Some("Release"), false).expect("the name is allowed");

    // Act
    model.remove_platform(Some(&app), "ARM64", false).expect("another platform remains");
    model.remove_configuration(Some(&app), "Profile", false).expect("another configuration remains");

    // Assert
    let project = model.project(&app).expect("the project exists");
    assert_eq!(project.own.platforms(), ["AnyCPU", "x64"]);
    assert_eq!(project.own.configurations(), ["Debug", "Release"]);
    assert_eq!(project.copied_platforms, Vec::<CopiedName>::new(), "the project has no copied platforms");
    assert_eq!(project.copied_configurations, Vec::<CopiedName>::new(), "the project has no copied configurations");
    assert_eq!(model.selection_for_pair(&app, "Debug", "ARM64").platform, "AnyCPU", "the removed platform maps to the first remaining one");
}

/// Covers BUILDCONFIG-035: an unknown configuration or platform of a known project is refused with the names the project has.
#[test]
fn set_project_context_when_a_project_name_is_unknown_should_list_the_projects_names() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());

    // Act
    let unknown_configuration = model.set_project_context(&app, "Nope", "AnyCPU", true);
    let unknown_platform = model.set_project_context(&app, "Debug", "Nope", true);

    // Assert
    let message = unknown_configuration.expect_err("Nope is not a configuration");
    assert!(message.contains("App") && message.contains("Nope") && message.contains("Release"), "{message}");
    let platform_message = unknown_platform.expect_err("Nope is not a platform");
    assert!(platform_message.contains("App") && platform_message.contains("Nope") && platform_message.contains("x64"), "{platform_message}");
}

/// Covers BUILDCONFIG-065: the active pair is in no file, and a project's context, a solution configuration without project configurations and a renamed
/// solution configuration are in the solution file only.
#[test]
fn files_changed_since_when_only_the_solution_holds_the_change_should_name_no_project_file() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (earlier, app, _) = standard_model(folder.path());
    let solution = folder.path().join("Demo.slnx");
    let [mut activated, mut mapped, mut created, mut renamed] = [(); 4].map(|()| earlier.clone());
    activated.set_active("Release", "x64").expect("the solution has the pair");
    mapped.set_project_context(&app, "Release", "x64", false).expect("the project has the names");
    created.create_configuration("Staging", Some("Release"), false).expect("the name is allowed");
    renamed.rename_configuration(None, "Release", "Final").expect("the name is allowed");

    // Act
    let changed = [&earlier, &activated, &mapped, &created, &renamed].map(|model| model.files_changed_since(&earlier));

    // Assert
    let only_the_solution = vec![solution.as_path()];
    assert_eq!(changed, [Vec::new(), Vec::new(), only_the_solution.clone(), only_the_solution.clone(), only_the_solution]);
}

/// Covers BUILDCONFIG-065: a change of one project's names is in that project's file and in no other project's.
#[test]
fn files_changed_since_when_one_project_got_or_lost_a_name_should_name_its_file_and_no_other_project() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (earlier, app, lib) = standard_model(folder.path());
    let [mut created, mut with_platform, mut renamed, mut removed] = [(); 4].map(|()| earlier.clone());
    created.create_project_configuration(&app, "Staging", None, false).expect("the name is allowed");
    with_platform.create_project_platform(&app, "ARM64", None, true).expect("the name is allowed");
    renamed.rename_platform(Some(&app), "x64", "AMD64").expect("the name is allowed");
    removed.remove_configuration(Some(&app), "Release", false).expect("another configuration remains");

    for (case, model) in [("created", &created), ("with a platform", &with_platform), ("renamed", &renamed), ("removed", &removed)] {
        // Act
        let changed = model.files_changed_since(&earlier);

        // Assert
        assert!(changed.contains(&app.as_path()), "case: {case}, changed: {changed:?}");
        assert!(!changed.contains(&lib.as_path()), "case: {case}, changed: {changed:?}");
    }
}

/// Covers BUILDCONFIG-065: a change for the whole solution that reaches into the projects is in every project file that it reaches, and in none without
/// the option that does so.
#[test]
fn files_changed_since_when_a_change_of_the_solution_reaches_into_the_projects_should_name_every_project_file() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (earlier, app, lib) = standard_model(folder.path());
    let solution = folder.path().join("Demo.slnx");
    let [mut created, mut with_platform, mut removed, mut removed_from_solution] = [(); 4].map(|()| earlier.clone());
    created.create_configuration("Staging", None, true).expect("the name is allowed");
    with_platform.create_platform("ARM64", None, true).expect("the name is allowed");
    removed.remove_configuration(None, "Release", true).expect("another configuration remains");
    removed_from_solution.remove_configuration(None, "Release", false).expect("another configuration remains");

    // Act
    let changed = [&created, &with_platform, &removed, &removed_from_solution].map(|model| model.files_changed_since(&earlier));

    // Assert
    let all = vec![solution.as_path(), app.as_path(), lib.as_path()];
    assert_eq!(changed, [all.clone(), all.clone(), all, vec![solution.as_path()]]);
}

/// Covers BUILDCONFIG-065: what was changed before does not count again. A project's new name after another change of the solution file is in the project
/// file only, and a project that somebody else changed before is not named for a change of another one.
#[test]
fn files_changed_since_when_the_earlier_model_has_unsaved_changes_should_name_only_what_changed_since() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut earlier, app, lib) = standard_model(folder.path());
    earlier.create_project_configuration(&lib, "Staging", None, false).expect("the name is allowed");
    let mut later = earlier.clone();
    later.create_project_configuration(&app, "Staging", None, false).expect("the name is allowed");

    // Act
    let changed = later.files_changed_since(&earlier);

    // Assert
    assert_eq!(changed, [app.as_path()]);
}

/// Covers NEWPROJ-067: a project that is added to the solution gets its mapping and its place among the others by name, and what was changed before and is not
/// saved stays as it is.
#[test]
fn add_projects_when_the_solution_was_changed_should_keep_the_changes() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, lib) = standard_model(folder.path());
    model.create_configuration("Staging", None, false).expect("the name is allowed");
    model.set_project_context(&app, "Release", "x64", false).expect("the project has those names");
    let before = model.clone();
    let configurations =
        "    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />\n";
    let projects = [("App", "App/App.csproj"), ("Lib", "Lib/Lib.csproj"), ("Core", "Core/Core.csproj")];
    let changed = solution_in(&model.solution_path, &projects, configurations);
    let core = folder.path().join("Core").join("Core.csproj");
    let own = HashMap::from([(core.clone(), ProjectConfigurations::new(vec!["Debug".to_owned()], vec!["x64".to_owned()]))]);
    let names = HashMap::from([(app.clone(), "App".to_owned()), (lib.clone(), "Lib".to_owned()), (core.clone(), "Core".to_owned())]);

    // Act
    model.add_projects(&changed, &names, &own);
    let after_first = model.clone();
    model.add_projects(&changed, &names, &own);

    // Assert
    assert_eq!(model, after_first, "a project that is there already is not added again");
    assert_eq!(model.projects.iter().map(|project| project.name.as_str()).collect::<Vec<_>>(), ["App", "Core", "Lib"]);
    assert_eq!((&model.configurations, &model.active_configuration), (&before.configurations, &before.active_configuration));
    assert!(model.is_solution_dirty && model.revision > before.revision);
    for path in [&app, &lib] {
        assert_eq!(model.mappings.get(path), before.mappings.get(path), "{}", path.display());
    }
    for (configuration, platform) in [("Debug", "x64"), ("Staging", "Any CPU")] {
        let selection = model.selection_for_pair(&core, configuration, platform);
        assert_eq!((selection.configuration.as_str(), selection.platform.as_str()), ("Debug", "x64"), "{configuration}|{platform}");
    }
}

/// Covers NEWPROJ-067: a project that is added before the files of the others were read leaves room for what they say.
#[test]
fn add_projects_when_the_other_projects_are_still_read_should_let_them_arrive() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (solution, _) = standard_solution(folder.path());
    let mut model = ConfigurationModel::from_solution(&solution, &HashMap::new(), &HashMap::new(), &HashMap::new(), None);
    let changed = solution_in(&model.solution_path, &[("App", "App/App.csproj"), ("Lib", "Lib/Lib.csproj"), ("Core", "Core/Core.csproj")], "");
    let app = folder.path().join("App").join("App.csproj");
    let own = ProjectConfigurations::new(vec!["Debug".to_owned(), "Special".to_owned()], vec!["AnyCPU".to_owned()]);

    // Act
    model.add_projects(&changed, &HashMap::new(), &HashMap::from([(folder.path().join("Core").join("Core.csproj"), ProjectConfigurations::default())]));
    model.apply_project_configurations(&HashMap::from([(app.clone(), own.clone())]));

    // Assert
    assert_eq!(model.project(&app).map(|project| project.own.clone()), Some(own));
    assert_eq!(model.projects.len(), 3);
}

/// Covers BUILDCONFIG-055: what nobody changed is to be saved as the solution file says it, also where the project does not have that name or spells it
/// otherwise, and a change is to be saved as chosen.
#[test]
fn configurations_to_save_when_one_pair_changed_should_leave_the_others_as_the_file_has_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let text = "<Solution><Configurations><BuildType Name=\"Debug\" /><BuildType Name=\"Release\" /><Platform Name=\"Any CPU\" /></Configurations><Project Path=\"App.csproj\"><BuildType Solution=\"Release|*\" Project=\"Missing\" /></Project></Solution>";
    let solution = SolutionFile::parse(&folder.path().join("Demo.slnx"), text).expect("the solution text is valid");
    let app = folder.path().join("App.csproj");
    let own = ProjectConfigurations::new(vec!["Debug".to_owned(), "Live".to_owned()], vec!["AnyCPU".to_owned()]);
    let mut model = ConfigurationModel::from_solution(&solution, &HashMap::new(), &HashMap::from([(app.clone(), own)]), &HashMap::new(), None);

    // Act
    let unchanged = model.configurations_to_save();
    model.set_project_context(&app, "Live", "AnyCPU", true).expect("the project has those names");
    let changed = model.configurations_to_save();

    // Assert
    let names = |saved: &SolutionConfigurations| {
        ["Debug", "Release"].map(|configuration| {
            let selection = saved.selection_for(&app, configuration, "Any CPU");
            format!("{}|{}", selection.configuration, selection.platform)
        })
    };
    assert_eq!(names(&unchanged), ["Debug|Any CPU", "Missing|Any CPU"]);
    assert_eq!(names(&changed), ["Live|Any CPU", "Missing|Any CPU"]);
}

/// Covers BUILDCONFIG-055: after a save the file counts as saying what was written, also when the model was changed meanwhile, which is then still unsaved.
#[test]
fn note_saved_when_the_model_changed_meanwhile_should_stay_unsaved() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, app, _) = standard_model(folder.path());
    model.set_project_context(&app, "Release", "AnyCPU", true).expect("the project has those names");
    let saved = model.clone();
    let mut later = model.clone();
    later.set_project_context(&app, "Debug", "AnyCPU", true).expect("the project has those names");

    // Act
    model.note_saved(&saved);
    later.note_saved(&saved);

    // Assert
    assert_eq!((model.is_solution_dirty, later.is_solution_dirty), (false, true));
    for noted in [&model, &later] {
        assert_eq!(noted.parsed.selection_for(&app, "Debug", "Any CPU").configuration, "Release");
    }
    assert_eq!(later.configurations_to_save().selection_for(&app, "Debug", "Any CPU").configuration, "Debug");
}

/// Covers BUILDCONFIG-055 and NEWPROJ-067: when a project is added, what another program has written about the others meanwhile does not count as changed here,
/// so that a save leaves it, and the rules of the new project are those of the file.
#[test]
fn add_projects_when_another_program_changed_another_rule_should_leave_that_to_the_file() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (mut model, _, lib) = standard_model(folder.path());
    let rule = "<BuildType Project=\"Release\" />";
    let text = format!(
        "<Solution><Project Path=\"App/App.csproj\" /><Project Path=\"Lib/Lib.csproj\">{rule}</Project><Project Path=\"New/New.csproj\">{rule}</Project></Solution>"
    );
    let solution = SolutionFile::parse(&folder.path().join("Demo.slnx"), &text).expect("the solution text is valid");
    let new = folder.path().join("New").join("New.csproj");

    // Act
    model.add_projects(&solution, &HashMap::new(), &HashMap::from([(new.clone(), ProjectConfigurations::default())]));

    // Assert
    let saved = model.configurations_to_save();
    let of_lib = [&model.parsed, &saved].map(|configurations| configurations.selection_for(&lib, "Debug", "Any CPU"));
    let of_new = [&model.parsed, &saved].map(|configurations| configurations.selection_for(&new, "Debug", "Any CPU").configuration);
    assert_eq!(of_lib[0], of_lib[1], "nobody changed it here");
    assert_eq!(of_new, ["Release", "Release"]);
}

/// Returns a model of a solution with the project App, both with the configurations Debug and Release.
fn model_with_app() -> (ConfigurationModel, PathBuf) {
    let path = Path::new("Folder").join("Demo.slnx");
    let solution = SolutionFile::parse(&path, "<Solution><Project Path=\"App.csproj\" /></Solution>").expect("the solution text is valid");
    let model = ConfigurationModel::from_solution(&solution, &HashMap::new(), &HashMap::new(), &HashMap::new(), None);
    let app = model.projects.first().expect("the solution has its project").path.clone();
    (model, app)
}

/// Covers BUILDCONFIG-055: a name that is taken away, with another one added, was not renamed, neither in the solution nor in a project.
#[test]
fn remove_configuration_when_another_one_is_added_should_be_no_renaming() {
    // Arrange
    let (mut model, app) = model_with_app();

    // Act
    model.remove_configuration(None, "Release", true).expect("the configuration can be removed");
    model.create_configuration("Release", Some("Debug"), true).expect("the configuration can be added");
    model.rename_configuration(None, "Release", "Live").expect("the configuration can be renamed");
    model.rename_configuration(Some(&app), "Release", "Live").expect("the project's configuration can be renamed");

    // Assert
    let project = model.project(&app).expect("the project is there");
    assert!(project.own.renames().is_empty() && model.renames.is_empty(), "{model:?}");
    assert!(model.project_renames.values().all(ConfigurationRenames::is_empty), "{model:?}");
}

/// Covers BUILDCONFIG-055: a renaming that was written does not count for that file again, whichever of the solution file and the project file was written
/// first, and one that was made meanwhile still does.
#[test]
fn note_saved_when_a_name_was_renamed_meanwhile_should_keep_only_that_renaming() {
    // Arrange
    let (mut model, app) = model_with_app();
    model.rename_platform(Some(&app), "AnyCPU", "ARM64").expect("the project's platform can be renamed");
    model.rename_configuration(Some(&app), "Release", "Test").expect("the project's configuration can be renamed");
    model.rename_configuration(None, "Release", "Test").expect("the configuration can be renamed");
    let saved = model.clone();
    model.rename_configuration(Some(&app), "Test", "Live").expect("the project's configuration can be renamed");

    // Act
    model.note_saved(&saved);
    let of_project = model.project(&app).expect("the project is there").own.renames().clone();
    let saved_project = saved.project(&app).expect("the project is there");
    let project = model.projects.first_mut().expect("the project is there");
    project.note_saved(saved_project);

    // Assert
    assert_eq!(of_project.configurations.renamed().collect::<Vec<_>>(), [("Release", "Live")]);
    assert_eq!(project.own.renames().configurations.renamed().collect::<Vec<_>>(), [("Test", "Live")]);
    assert_eq!(project.initial_configurations, ["Debug", "Test"]);
    assert!(project.is_dirty() && project.own.renames().platforms.renamed().next().is_none());
    let in_solution = model.project_renames.get(&app).expect("the project has renamings");
    assert_eq!(in_solution.configurations.renamed().collect::<Vec<_>>(), [("Test", "Live")]);
    assert!(model.renames.is_empty());
}
