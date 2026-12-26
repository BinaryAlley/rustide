//! Unit tests for writing configurations into `.sln` files.

use std::{collections::HashMap, path::Path};

use crate::{
    ProjectMapping, ProjectSelection, SolutionConfigurations,
    sln_edits::{edit_sln, is_sln_kept},
};

/// A solution with the project App, which has a rule for each kind.
const SOLUTION: &str = concat!(
    "Project(\"{A}\") = \"App\", \"App.csproj\", \"{b}\"\n",
    "EndProject\n",
    "Global\n",
    "  GlobalSection(SolutionConfigurationPlatforms) = preSolution\n",
    "    Debug|Any CPU = Debug|Any CPU\n",
    "    Release|Any CPU = Release|Any CPU\n",
    "  EndGlobalSection\n",
    "  GlobalSection(ProjectConfigurationPlatforms) = postSolution\n",
    "    {b}.Debug|Any CPU.ActiveCfg=Debug|Any CPU\n",
    "    {b}.Debug|Any CPU.Build.0 = Debug|Any CPU\n",
    "    {b}.Debug|Any CPU.Deploy.0 = Debug|Any CPU\n",
    "    {b}.Release|Any CPU.ActiveCfg = Release|Any CPU\n",
    "  EndGlobalSection\n",
    "EndGlobal\n",
);

/// Returns the configurations `configurations` and the platform Any CPU, with the project App built in each pair of `selections` as it says.
fn configurations_with(configurations: &[&str], selections: &[(&str, &str, bool)]) -> SolutionConfigurations {
    let chosen = selections.iter().map(|(pair, own, is_built)| {
        let selection = ProjectSelection { configuration: (*own).to_owned(), platform: "Any CPU".to_owned(), is_built: *is_built };
        ((*pair).to_owned(), "Any CPU".to_owned(), selection)
    });
    let mappings = HashMap::from([(Path::new("Folder").join("App.csproj"), ProjectMapping::new(chosen))]);
    SolutionConfigurations::new(configurations.iter().map(|name| (*name).to_owned()).collect(), vec!["Any CPU".to_owned()], mappings)
}

/// Covers BUILDCONFIG-055: only the lines of the pair that differs change, and they stay where they are.
#[test]
fn edit_sln_when_one_pair_differs_should_change_only_its_lines() {
    let both = "    {b}.Debug|Any CPU.ActiveCfg=Debug|Any CPU\n    {b}.Debug|Any CPU.Build.0 = Debug|Any CPU\n";
    let release = "    {b}.Release|Any CPU.ActiveCfg = Release|Any CPU\n";
    let cases = [
        ("nothing", ("Debug", "Debug", true), both, both.to_owned()),
        (
            "another configuration",
            ("Debug", "Release", true),
            both,
            both.replace("ActiveCfg=Debug", "ActiveCfg= Release").replace("Build.0 = Debug", "Build.0 = Release"),
        ),
        ("not built", ("Debug", "Debug", false), both, "    {b}.Debug|Any CPU.ActiveCfg=Debug|Any CPU\n".to_owned()),
        ("built", ("Release", "Release", true), release, format!("{release}    {{b}}.Release|Any CPU.Build.0 = Release|Any CPU\n")),
    ];
    for (case, selection, old, new) in cases {
        // Act
        let edited = edit_sln(Path::new("Folder"), SOLUTION, &configurations_with(&["Debug", "Release"], &[selection])).expect("the file can be edited");

        // Assert
        assert_eq!(edited, SOLUTION.replace(old, &new), "case: {case}");
    }
}

/// Covers BUILDCONFIG-055: a name that is new gets its pairs and rules behind the others, and the lines of one that is gone go, except those that Rustide does
/// not know.
#[test]
fn edit_sln_when_names_change_should_change_only_their_lines() {
    // Arrange
    let wanted = configurations_with(&["Release", "Staging"], &[("Staging", "Debug", true)]);

    // Act
    let edited = edit_sln(Path::new("Folder"), SOLUTION, &wanted).expect("the file can be edited");

    // Assert
    let gone = ["    Debug|Any CPU = Debug|Any CPU\n", "    {b}.Debug|Any CPU.ActiveCfg=Debug|Any CPU\n", "    {b}.Debug|Any CPU.Build.0 = Debug|Any CPU\n"];
    let pair = "    Release|Any CPU = Release|Any CPU\n";
    let rule = "    {b}.Release|Any CPU.ActiveCfg = Release|Any CPU\n";
    let without = gone.iter().fold(SOLUTION.to_owned(), |text, line| text.replace(line, ""));
    let expected = without
        .replace(pair, &format!("{pair}    Staging|Any CPU = Staging|Any CPU\n"))
        .replace(rule, &format!("{rule}    {{b}}.Staging|Any CPU.ActiveCfg = Debug|Any CPU\n    {{b}}.Staging|Any CPU.Build.0 = Debug|Any CPU\n"));
    assert_eq!(edited, expected);
}

/// Covers BUILDCONFIG-055: a name that takes the place of another one is written in its line.
#[test]
fn edit_sln_when_a_configuration_is_renamed_should_keep_its_place() {
    // Act
    let edited = edit_sln(Path::new("Folder"), SOLUTION, &configurations_with(&["Dev", "Release"], &[("Dev", "Debug", true)])).expect("the file can be edited");

    // Assert
    assert!(edited.contains("    Dev|Any CPU = Dev|Any CPU\n    Release|Any CPU = Release|Any CPU\n"), "{edited}");
    assert!(edited.contains("    {b}.Dev|Any CPU.ActiveCfg = Debug|Any CPU\n    {b}.Dev|Any CPU.Build.0 = Debug|Any CPU\n"), "{edited}");
}

/// Covers BUILDCONFIG-056: a declaration, another section, a comment or a rule of a kind that Rustide does not know is missed when it is lost. The rules and
/// pairs that it writes are not.
#[test]
fn is_sln_kept_when_a_line_is_lost_should_be_false_unless_it_is_rustides() {
    // Arrange
    let changed = configurations_with(&["Debug", "Release"], &[]);
    let is_kept = |line: &str| is_sln_kept(Path::new("Folder"), SOLUTION, &SOLUTION.replace(line, ""), &changed);

    // Act
    let kept = ["    Debug|Any CPU = Debug|Any CPU\n", "    {b}.Debug|Any CPU.Build.0 = Debug|Any CPU\n"].map(is_kept);
    let lost = ["EndProject\n", "    {b}.Debug|Any CPU.Deploy.0 = Debug|Any CPU\n", "EndGlobal\n"].map(is_kept);

    // Assert
    assert_eq!((kept, lost), ([true; 2], [false; 3]));
}
