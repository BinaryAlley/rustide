//! Unit tests for writing configuration changes into project files (BUILDCONFIG-050).

use std::{collections::HashMap, path::PathBuf};

use proptest::prelude::*;
use rustide_workspace::{ProjectConfigurations, SolutionFile};

use crate::{
    configuration_files::{change_project_file, edit_project_file},
    configuration_model::{ConfigurationModel, CopiedName, ModelProject},
};

/// Returns a model of `solution` whose projects have `Debug`/`Release` and `AnyCPU`.
fn model_of(solution: &SolutionFile) -> ConfigurationModel {
    let own = ProjectConfigurations::new(vec!["Debug".to_owned(), "Release".to_owned()], vec!["AnyCPU".to_owned()]);
    let projects: HashMap<PathBuf, ProjectConfigurations> = solution.project_paths().into_iter().map(|project| (project, own.clone())).collect();
    ConfigurationModel::from_solution(solution, &HashMap::new(), &projects, &HashMap::new(), None)
}

/// Covers BUILDCONFIG-050: a project file keeps its comments and line endings, and its Configurations and Platforms properties are updated.
#[test]
fn edit_project_file_when_names_change_should_update_properties_and_keep_the_rest() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let text = concat!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n",
        "<Project Sdk=\"Microsoft.NET.Sdk\">\r\n",
        "  <!-- a comment -->\r\n",
        "  <PropertyGroup>\r\n",
        "    <Configurations>Debug;Release</Configurations>\r\n",
        "    <Platforms>AnyCPU;x64</Platforms>\r\n",
        "    <OutputType>Exe</OutputType>\r\n",
        "  </PropertyGroup>\r\n",
        "  <PropertyGroup Condition=\"'$(Configuration)|$(Platform)' == 'Debug|AnyCPU'\">\r\n",
        "    <DefineConstants>DEBUG;TRACE</DefineConstants>\r\n",
        "  </PropertyGroup>\r\n",
        "</Project>\r\n",
    );
    let solution_path = folder.path().join("Demo.slnx");
    let solution_text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&solution_path, solution_text).expect("the solution text is valid");
    let app_path = folder.path().join("App").join("App.csproj");
    let own = HashMap::from([(app_path, ProjectConfigurations::parse(text).expect("the project text is valid"))]);
    let mut model = ConfigurationModel::from_solution(&solution, &HashMap::new(), &own, &HashMap::new(), None);
    let app = model.projects.first().cloned().expect("the solution has its project");

    // Act
    model.create_configuration("Staging", Some("Debug"), true).expect("the name is allowed");
    let project = model.project(&app.path).expect("the project exists").clone();
    let edited = edit_project_file(text, &project);

    // Assert
    assert!(edited.contains("<!-- a comment -->"));
    assert!(edited.contains("<Configurations>Debug;Release;Staging</Configurations>"));
    assert!(edited.contains("<Platforms>AnyCPU;x64</Platforms>"));
    assert!(edited.contains("<OutputType>Exe</OutputType>"));
    assert!(edited.contains("Condition=\"'$(Configuration)|$(Platform)' == 'Staging|AnyCPU'\""), "a group for the copied configuration is added: {edited}");
    assert!(edited.contains("<DefineConstants>DEBUG;TRACE</DefineConstants>"));
    assert!(edited.ends_with("\r\n"));
    assert!(!edited.contains("\r\r\n"));
}

/// Covers BUILDCONFIG-050: a project file without configuration properties gets them in its first `PropertyGroup`.
#[test]
fn edit_project_file_when_properties_are_missing_should_add_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let text = "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <TargetFramework>net11.0</TargetFramework>\n  </PropertyGroup>\n</Project>\n";
    let solution_path = folder.path().join("Demo.slnx");
    let solution_text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <Platform Name=\"Any CPU\" />\n  </Configurations>\n  <Project Path=\"Lib/Lib.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&solution_path, solution_text).expect("the solution text is valid");
    let mut model = model_of(&solution);
    let lib = model.projects.first().cloned().expect("the project exists");

    // Act
    model.create_configuration("Staging", None, true).expect("the name is allowed");
    let project = model.project(&lib.path).expect("the project exists").clone();
    let edited = edit_project_file(text, &project);

    // Assert
    assert!(edited.contains("<Configurations>Debug;Release;Staging</Configurations>"));
    assert!(edited.contains("<Platforms>AnyCPU</Platforms>"));
    assert!(edited.contains("<TargetFramework>net11.0</TargetFramework>"));
}

/// Covers BUILDCONFIG-050: an unchanged project file is returned as it is.
#[test]
fn edit_project_file_when_nothing_changed_should_return_the_same_text() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <Platform Name=\"Any CPU\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&path, text).expect("the solution text is valid");
    let model = model_of(&solution);
    let project = model.projects.first().expect("the project exists");

    // Act
    let edited = edit_project_file("<Project />", project);

    // Assert
    assert_eq!(edited, "<Project />");
}

/// Covers BUILDCONFIG-050: a project file with no `PropertyGroup`, a self-closing one, or a single-line one gets its configuration properties inserted.
#[test]
fn edit_project_file_when_property_groups_are_unusual_should_insert_the_properties() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let solution_text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <Platform Name=\"Any CPU\" />\n  </Configurations>\n  <Project Path=\"Lib/Lib.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&path, solution_text).expect("the solution text is valid");
    let mut model = model_of(&solution);
    model.create_configuration("Staging", None, true).expect("the name is allowed");
    let project = model.projects.first().cloned().expect("the project exists");

    // Act
    let added = edit_project_file("<Project Sdk=\"Microsoft.NET.Sdk\">\n</Project>\n", &project);
    let self_closing = edit_project_file("<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup />\n</Project>\n", &project);
    let single_line = edit_project_file(
        "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup>\n</Project>\n",
        &project,
    );

    // Assert
    for edited in [&added, &self_closing, &single_line] {
        assert!(edited.contains("<Configurations>Debug;Release;Staging</Configurations>"), "{edited}");
        assert!(edited.contains("<Platforms>AnyCPU</Platforms>"), "{edited}");
    }
    assert!(added.contains("<PropertyGroup>\n    <Configurations>"), "{added}");
    assert!(self_closing.contains("<PropertyGroup>"), "{self_closing}");
    assert!(!self_closing.contains("/>"), "{self_closing}");
    assert!(single_line.contains("<TargetFramework>net11.0</TargetFramework>"), "{single_line}");
}

/// Covers BUILDCONFIG-050: self-closing Configurations and Platforms elements are filled in place.
#[test]
fn edit_project_file_when_properties_are_empty_elements_should_fill_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let solution_text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&path, solution_text).expect("the solution text is valid");
    let mut model = model_of(&solution);
    model.create_configuration("Staging", None, true).expect("the name is allowed");
    let project = model.projects.first().cloned().expect("the project exists");
    let text = "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <Configurations />\n    <Platforms/>\n  </PropertyGroup>\n</Project>\n";

    // Act
    let edited = edit_project_file(text, &project);

    // Assert
    assert!(edited.contains("<Configurations>Debug;Release;Staging</Configurations>"), "{edited}");
    assert!(edited.contains("<Platforms>AnyCPU</Platforms>"), "{edited}");
}

/// Covers BUILDCONFIG-050: a copied configuration without a platform and a copied platform with one get their conditions changed on the right side.
#[test]
fn edit_project_file_when_copying_conditions_should_change_configuration_and_platform_conditions() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let solution_text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&path, solution_text).expect("the solution text is valid");
    let mut model = model_of(&solution);
    let text = concat!(
        "<Project Sdk=\"Microsoft.NET.Sdk\">\n",
        "  <PropertyGroup>\n",
        "    <Configurations>Debug;Release</Configurations>\n",
        "    <Platforms>AnyCPU</Platforms>\n",
        "  </PropertyGroup>\n",
        "  <PropertyGroup Condition=\"'$(Configuration)' == 'Debug'\">\n",
        "    <DefineConstants>CFG</DefineConstants>\n",
        "  </PropertyGroup>\n",
        "  <PropertyGroup Condition=\"'$(Configuration)|$(Platform)' == 'Debug|AnyCPU'\">\n",
        "    <DefineConstants>PLAT</DefineConstants>\n",
        "  </PropertyGroup>\n",
        "</Project>\n",
    );
    model.create_configuration("Staging", Some("Debug"), true).expect("the name is allowed");
    model.create_platform("ARM64", Some("Any CPU"), true).expect("the name is allowed");
    let project = model.projects.first().cloned().expect("the project exists");

    // Act
    let edited = edit_project_file(text, &project);

    // Assert
    assert!(edited.contains("Condition=\"'$(Configuration)' == 'Staging'\""), "{edited}");
    assert!(edited.contains("Condition=\"'$(Configuration)|$(Platform)' == 'Staging|AnyCPU'\""), "{edited}");
    assert!(edited.contains("Condition=\"'$(Configuration)|$(Platform)' == 'Debug|ARM64'\""), "{edited}");
    assert!(edited.contains("<Platforms>AnyCPU;ARM64</Platforms>"), "{edited}");
}

/// Covers BUILDCONFIG-050: a copied group whose condition is not quoted or has no closing quote is copied as it is.
#[test]
fn edit_project_file_when_conditions_are_malformed_should_keep_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let solution_text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <Platform Name=\"Any CPU\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let solution = SolutionFile::parse(&path, solution_text).expect("the solution text is valid");
    let mut model = model_of(&solution);
    let text = concat!(
        "<Project Sdk=\"Microsoft.NET.Sdk\">\n",
        "  <PropertyGroup>\n",
        "    <Configurations>Debug;Release</Configurations>\n",
        "    <Platforms>AnyCPU</Platforms>\n",
        "  </PropertyGroup>\n",
        "  <PropertyGroup Condition=\"'$(Configuration)' == Debug\">\n",
        "    <DefineConstants>UNQUOTED</DefineConstants>\n",
        "  </PropertyGroup>\n",
        "  <PropertyGroup Condition=\"'$(Configuration)' == 'Debug\">\n",
        "    <DefineConstants>UNCLOSED</DefineConstants>\n",
        "  </PropertyGroup>\n",
        "</Project>\n",
    );
    model.create_configuration("Staging", Some("Debug"), true).expect("the name is allowed");
    let project = model.projects.first().cloned().expect("the project exists");

    // Act
    let edited = edit_project_file(text, &project);

    // Assert
    assert!(edited.contains("Condition=\"'$(Configuration)' == Debug\""), "{edited}");
    assert!(edited.contains("Condition=\"'$(Configuration)' == 'Debug\""), "{edited}");
    assert!(edited.contains("<DefineConstants>UNQUOTED</DefineConstants>"), "{edited}");
}

/// Returns a project whose own configurations differ from the initial ones.
fn dirty_project(own: ProjectConfigurations, copied_configurations: Vec<CopiedName>, copied_platforms: Vec<CopiedName>) -> ModelProject {
    ModelProject {
        path: PathBuf::from("App.csproj"),
        name: "App".to_owned(),
        own,
        initial_configurations: vec!["Debug".to_owned()],
        initial_platforms: vec!["AnyCPU".to_owned()],
        copied_configurations,
        copied_platforms,
        is_usable: true,
    }
}

/// Covers adversarial input: copied groups with no matching or no closed condition group are skipped and the other properties still change.
#[test]
fn edit_project_file_when_copied_groups_are_missing_or_unclosed_should_skip_them() {
    // Arrange
    let text = concat!(
        "<Project Sdk=\"Microsoft.NET.Sdk\">\n",
        "  <PropertyGroup Condition=\"'$(Configuration)|$(Platform)' == 'Open|AnyCPU'\">\n",
        "    <DefineConstants>OPEN</DefineConstants>\n",
        "  <PropertyGroup>\n",
        "    <TargetFramework>net11.0</TargetFramework>\n",
        "  </PropertyGroup>\n",
        "</Project>\n",
    );
    let project = dirty_project(
        ProjectConfigurations::new(vec!["Debug".to_owned(), "Staging".to_owned()], vec!["AnyCPU".to_owned()]),
        vec![
            CopiedName { name: "Staging".to_owned(), copied_from: Some("Open".to_owned()) },
            CopiedName { name: "Ghost".to_owned(), copied_from: Some("Missing".to_owned()) },
        ],
        Vec::new(),
    );

    // Act
    let edited = edit_project_file(text, &project);

    // Assert
    assert_eq!(edited.matches("<DefineConstants>OPEN</DefineConstants>").count(), 1, "the unclosed group is not copied");
    assert!(edited.contains("<Configurations>Debug;Staging</Configurations>"), "{edited}");
}

/// Returns the project App with a new configuration Staging that copies nothing.
fn project_with_staging() -> ModelProject {
    let own = ProjectConfigurations::new(vec!["Debug".to_owned(), "Staging".to_owned()], vec!["AnyCPU".to_owned()]);
    dirty_project(own, Vec::new(), Vec::new())
}

/// Covers BUILDCONFIG-050: the names of the configurations hold for the whole project, so they are not written where a condition, a target or a comment
/// decides whether they are there.
#[test]
fn edit_project_file_when_the_first_group_does_not_always_hold_should_write_the_names_elsewhere() {
    let cases = [
        ("a condition", "  <PropertyGroup Condition=\"'$(OS)' == 'Unix'\">\n    <DefineConstants>UNIX</DefineConstants>\n  </PropertyGroup>\n"),
        ("a target", "  <Target Name=\"Prepare\">\n    <PropertyGroup>\n      <IsPrepared>true</IsPrepared>\n    </PropertyGroup>\n  </Target>\n"),
        ("a comment", "  <!--\n  <PropertyGroup>\n  </PropertyGroup>\n  -->\n"),
    ];
    let mut wrong = Vec::new();
    for (case, first) in cases {
        // Arrange
        let text = format!(
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n{first}  <PropertyGroup>\n    <TargetFramework>net11.0</TargetFramework>\n  </PropertyGroup>\n</Project>\n"
        );

        // Act
        let edited = edit_project_file(&text, &project_with_staging());

        if !edited.contains("<Configurations>Debug;Staging</Configurations>") || !edited.contains(first) {
            wrong.push(format!("{case}: {edited}"));
        }
    }

    // Assert
    assert!(wrong.is_empty(), "the names stand where they do not always hold:\n{}", wrong.join("\n"));
}

/// Covers BUILDCONFIG-050: a comment that shows the property stays as it is.
#[test]
fn edit_project_file_when_the_property_is_in_a_comment_should_keep_the_comment() {
    // Arrange
    let comment = "    <!-- before: <Configurations>Debug;Old</Configurations> -->\n";
    let text = format!("<Project>\n  <PropertyGroup>\n{comment}    <Configurations>Debug</Configurations>\n  </PropertyGroup>\n</Project>\n");

    // Act
    let edited = edit_project_file(&text, &project_with_staging());

    // Assert
    assert!(edited.contains("    <Configurations>Debug;Staging</Configurations>\n"), "{edited}");
    assert!(edited.contains(comment), "{edited}");
}

/// Covers BUILDCONFIG-050: a project file whose lines end differently keeps the ending of every line that does not change.
#[test]
fn edit_project_file_when_line_endings_are_mixed_should_keep_each() {
    // Arrange
    let text =
        "<Project>\r\n  <!-- one -->\n  <!-- two -->\r\n  <PropertyGroup>\r\n    <Configurations>Debug</Configurations>\r\n  </PropertyGroup>\r\n</Project>\n";

    // Act
    let edited = edit_project_file(text, &project_with_staging());

    // Assert
    assert!(edited.contains("  <!-- one -->\n  <!-- two -->\r\n"), "{edited:?}");
}

/// Returns the project App whose file had the configurations `initial` and the platform `AnyCPU`, with `own` now, of which Staging copies Debug.
fn project_from(initial: &[&str], own: &[&str]) -> ModelProject {
    let owned = |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).to_owned()).collect() };
    let copied = vec![CopiedName { name: "Staging".to_owned(), copied_from: Some("Debug".to_owned()) }];
    let project = dirty_project(ProjectConfigurations::new(owned(own), vec!["AnyCPU".to_owned()]), copied, Vec::new());
    ModelProject { initial_configurations: owned(initial), ..project }
}

/// Covers BUILDCONFIG-055: in the list of names only those that changed do, whatever else is in it and however it is written.
#[test]
fn change_project_file_when_a_name_changes_should_change_only_that() {
    let cases = [
        ("added", "Debug; Release", &["Debug", "Release", "Live"][..], "Debug; Release; Live"),
        ("renamed", "Debug;$(Others);release", &["Debug", "Test"], "Debug;$(Others);Test"),
        ("gone", "Debug;\n      Release\n    ", &["Debug"], "Debug\n    "),
        ("pulled", "Debug;Nightly;Release;", &["Debug", "Release", "A&B"], "Debug;Nightly;Release;A&amp;B"),
        ("there already", "Debug;Release;Live", &["Debug", "Release", "Live"], "Debug;Release;Live"),
    ];
    for (case, old, own, new) in cases {
        // Arrange
        let file = |names: &str| {
            format!(
                "<Project>\r\n  <PropertyGroup Label='a'><Configurations>{names}</Configurations>\n    <Platforms>AnyCPU</Platforms></PropertyGroup>\r\n</Project>"
            )
        };

        // Act
        let changed = change_project_file(&file(old), &project_from(&["Debug", "Release"], own));

        // Assert
        assert_eq!(changed, Ok(file(new)), "case: {case}");
    }
}

/// Covers BUILDCONFIG-055: the settings of a new configuration are copied once, with everything in them, and not again when the file has that one already.
#[test]
fn change_project_file_when_a_new_configuration_was_saved_already_should_not_copy_again() {
    // Arrange
    let group =
        |name: &str| format!("  <PropertyGroup Condition='&apos;$(Configuration)&apos; == &apos;{name}&apos;'>\n    <A /> <!-- b -->\n  </PropertyGroup>\n");
    let file = |names: &str, groups: &str| {
        format!("<Project>\n  <PropertyGroup>\n    <Configurations>{names}</Configurations>\n    <Platforms />\n  </PropertyGroup>\n{groups}</Project>\n")
    };

    // Act
    let first = change_project_file(&file("Debug", &group("Debug")), &project_from(&["Debug"], &["Debug", "Staging"])).expect("the file can be changed");
    let second = change_project_file(&first, &project_from(&["Debug", "Staging"], &["Debug", "Staging", "Live"])).expect("the file can be changed");

    // Assert
    let expected = |names: &str| file(names, &[group("Debug"), group("Staging")].concat()).replace("<Platforms />", "<Platforms>AnyCPU</Platforms>");
    assert_eq!((first, second), (expected("Debug;Staging"), expected("Debug;Staging;Live")));
}

/// Covers BUILDCONFIG-056: a file that is no valid project file, or that gives the names under a condition, is refused with the reason.
#[test]
fn change_project_file_when_the_place_is_not_certain_should_say_why() {
    let under_condition = "it gives its Configurations under a condition.";
    let cases = [
        ("<Project><PropertyGroup></Project>", "it is no valid project file: "),
        ("<Other />", "it is no valid project file: there is no <Project> element"),
        ("", "it is no valid project file: there is no <Project> element"),
        ("<Project><PropertyGroup Condition=\"a\"><Configurations>Debug</Configurations></PropertyGroup></Project>", under_condition),
        ("<Project><PropertyGroup><Configurations Condition=\"a\">Debug</Configurations></PropertyGroup></Project>", under_condition),
        ("<Project><Choose><When Condition=\"a\"><PropertyGroup><configurations /></PropertyGroup></When></Choose></Project>", under_condition),
        ("<Project><PropertyGroup><Configurations>Debug<!-- ;Old --></Configurations></PropertyGroup></Project>", "it is written in a way"),
    ];
    for (text, expected) in cases {
        // Act
        let result = change_project_file(text, &project_from(&["Debug", "Old"], &["Debug"]));

        // Assert
        let error = result.expect_err("the file is not changed");
        assert!(error.to_string().starts_with(expected), "case: {text}: {error}");
    }
}

/// Covers BUILDCONFIG-055: a condition on what does not change does not matter, and neither does a property inside a target.
#[test]
fn change_project_file_when_only_other_names_are_conditional_should_change_the_file() {
    // Arrange
    let text = "<Project>\n  <PropertyGroup>\n    <Configurations>Debug</Configurations>\n    <Platforms Condition=\"a\">x64</Platforms>\n  </PropertyGroup>\n  <Target Name=\"T\"><PropertyGroup><Configurations>Other</Configurations></PropertyGroup></Target>\n</Project>\n";

    // Act
    let changed = change_project_file(text, &project_from(&["Debug"], &["Debug", "Live"]));

    // Assert
    assert_eq!(changed, Ok(text.replace(">Debug<", ">Debug;Live<")));
}

/// Returns the text of a project file from parts in unusual spellings, which has the configurations Debug and Release.
fn project_text() -> impl Strategy<Value = String> {
    let part = prop::sample::select(vec![
        "  <!-- <PropertyGroup><Configurations>Old</Configurations></PropertyGroup> -->",
        "  <PropertyGroup Condition=\"'$(Configuration)' == 'Release'\"><A>1</A></PropertyGroup>",
        "  <ItemGroup\n    Label='b' ><None Include=\"a;b\"/></ItemGroup>",
        "  <Target Name=\"T\">\n    <PropertyGroup><Platforms>T</Platforms></PropertyGroup>\n  </Target>",
        "",
    ]);
    let names = prop::sample::select(vec![
        "  <PropertyGroup><Configurations>Debug;Release</Configurations><Platforms>AnyCPU</Platforms></PropertyGroup>",
        "  <PropertyGroup>\n    <Platforms>AnyCPU</Platforms>\n    <Configurations\n      >\n      Debug;\n      Release;\n    </Configurations>\n  </PropertyGroup>",
    ]);
    let ending = prop::sample::select(vec!["\n", "\r\n"]);
    let parts = prop::collection::vec((part, ending), 0..4);
    (prop::sample::select(vec!["", "\u{FEFF}"]), parts.clone(), names, parts).prop_map(|(mark, before, names, after)| {
        let lines = |chosen: Vec<(&str, &str)>| -> String { chosen.into_iter().flat_map(<[&str; 2]>::from).collect() };
        format!("{mark}<Project>\n{}{names}\r\n{}</Project>", lines(before), lines(after))
    })
}

proptest! {
    /// Covers BUILDCONFIG-055: without a change no byte differs, and a new name changes nothing outside the list of the names.
    #[test]
    fn change_project_file_when_a_name_is_added_should_change_only_the_list(text in project_text()) {
        // Arrange
        let both = ["Debug", "Release"];

        // Act
        let same = change_project_file(&text, &project_from(&both, &both));
        let changed = change_project_file(&text, &project_from(&both, &["Debug", "Release", "Live"])).expect("the file can be changed");

        // Assert
        prop_assert_eq!(same, Ok(text.clone()));
        let without = |file: &str, new: &str| file.replacen(new, "", 1);
        let candidates = [without(&changed, ";Live"), without(&changed, "\n      Live")];
        prop_assert!(candidates.contains(&text), "{:?} became {:?}", text, changed);
    }
}
