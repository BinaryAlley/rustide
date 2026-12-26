//! Unit tests for writing configurations into `.slnx` files.

use std::{collections::HashMap, path::Path};

use crate::{
    ProjectMapping, ProjectSelection, SolutionConfigurations, XmlElements,
    slnx_edits::{edit_slnx, is_slnx_kept},
};

/// A pair of the solution, and the project's own configuration and platform and whether it is built.
type Chosen<'name> = ((&'name str, &'name str), (&'name str, &'name str, bool));

/// Returns `names` as a list of owned names.
fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Returns the names and the project App with `selections`.
fn configurations_with(configurations: &[&str], platforms: &[&str], selections: &[Chosen<'_>]) -> SolutionConfigurations {
    let chosen = selections.iter().map(|((configuration, platform), (own_configuration, own_platform, is_built))| {
        let selection = ProjectSelection { configuration: (*own_configuration).to_owned(), platform: (*own_platform).to_owned(), is_built: *is_built };
        ((*configuration).to_owned(), (*platform).to_owned(), selection)
    });
    let mappings = HashMap::from([(Path::new("Folder").join("App.csproj"), ProjectMapping::new(chosen))]);
    SolutionConfigurations::new(owned(configurations), owned(platforms), mappings)
}

/// Returns a solution with the names Debug, Release, Any CPU and x64 whose project App has the lines `rules`.
fn solution_with(rules: &str) -> String {
    format!(
        "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <BuildType Name='Release' />\n    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />\n  </Configurations>\n  <Project Path=\"App.csproj\">\n{rules}  </Project>\n</Solution>\n"
    )
}

/// Covers BUILDCONFIG-055: a rule that is for one pair, or whose pairs all change to the same, gets another value where it is. One for several pairs gives way
/// to one for each when they differ.
#[test]
fn edit_slnx_when_a_rule_exists_should_change_it_in_place_or_split_it() {
    let app = |configuration: &'static str, is_built: bool| (configuration, "Any CPU", is_built);
    let cases = [
        (
            "one pair",
            "    <BuildType Project='Release' Solution=\"Debug|Any CPU\"/> <!-- a -->\n",
            vec![(("Debug", "Any CPU"), app("Debug", true))],
            "    <BuildType Project='Debug' Solution=\"Debug|Any CPU\"/> <!-- a -->\n",
        ),
        (
            "all pairs alike",
            "    <Build Solution=\"*|x64\" Project=\"false\" />\n",
            vec![(("Debug", "x64"), ("Debug", "x64", true)), (("Release", "x64"), ("Release", "x64", true))],
            "    <Build Solution=\"*|x64\" Project=\"true\" />\n",
        ),
        (
            "pairs that differ",
            "    <Platform Solution=\"*|x64\" Project=\"ARM\" />\n",
            vec![(("Debug", "x64"), ("Debug", "x64", true))],
            "    <Platform Solution=\"Debug|x64\" Project=\"x64\" />\n    <Platform Solution=\"Release|x64\" Project=\"ARM\" />\n",
        ),
        (
            "a rule without a value",
            "    <Build Solution=\"Debug|x64\" />\n",
            vec![(("Debug", "x64"), ("Debug", "x64", false))],
            "    <Build Solution=\"Debug|x64\" Project=\"false\" />\n",
        ),
        ("nothing", "    <Platform Project=\"ARM\" />\n", vec![(("Debug", "x64"), ("Debug", "ARM", true))], "    <Platform Project=\"ARM\" />\n"),
    ];
    for (case, old, selections, new) in cases {
        // Arrange
        let wanted = configurations_with(&["Debug", "Release"], &["Any CPU", "x64"], &selections);

        // Act
        let edited = edit_slnx(Path::new("Folder"), &solution_with(old), &wanted);

        // Assert
        assert_eq!(edited, solution_with(new), "case: {case}");
    }
}

/// Covers BUILDCONFIG-055: names are renamed where they stand, new ones come behind those before them, and gone ones go with the rules that name them.
#[test]
fn edit_slnx_when_names_change_should_change_only_these_elements() {
    // Arrange
    let text = solution_with("    <Build Solution=\"Release|*\" Project=\"false\" />\n    <Deploy Solution=\"Release|*\" />\n");
    let wanted = configurations_with(&["Dev"], &["Any CPU", "ARM", "x64"], &[(("Dev", "ARM"), ("Debug", "ARM", true))]);

    // Act
    let edited = edit_slnx(Path::new("Folder"), &text, &wanted);

    // Assert
    let rules = concat!(
        "    <Deploy Solution=\"Release|*\" />\n",
        "    <BuildType Solution=\"Dev|ARM\" Project=\"Debug\" />\n",
        "    <Platform Solution=\"Dev|ARM\" Project=\"ARM\" />\n",
        "    <Platform Solution=\"Dev|x64\" Project=\"x64\" />\n",
    );
    let any = "    <Platform Name=\"Any CPU\" />\n";
    let expected = solution_with(rules)
        .replace("Name=\"Debug\"", "Name=\"Dev\"")
        .replace("    <BuildType Name='Release' />\n", "")
        .replace(any, &format!("{any}    <Platform Name=\"ARM\" />\n"));
    assert_eq!(edited, expected);
}

/// Covers BUILDCONFIG-055: a file that names only configurations, only platforms or nothing gets both lists once one of them changes, and a new first name
/// comes first.
#[test]
fn edit_slnx_when_a_list_is_missing_should_write_it_too() {
    let wanted = configurations_with(&["Early", "Debug"], &["x64"], &[]);
    let both = "<BuildType Name=\"Early\" /><BuildType Name=\"Debug\" />";
    let cases = [
        ("<BuildType Name=\"Debug\" />", format!("{both}<Platform Name=\"x64\" />")),
        ("<Platform Name=\"x64\" />", format!("{both}<Platform Name=\"x64\" />")),
    ];
    for (names, expected) in cases {
        // Act
        let text = |inside: &str| format!("<Solution><Configurations>{inside}</Configurations></Solution>");
        let edited = edit_slnx(Path::new("Folder"), &text(names), &wanted);

        // Assert
        assert_eq!(edited, text(&expected));
    }
    let usual = "<Solution>\n</Solution>\n";
    assert_eq!(edit_slnx(Path::new("Folder"), usual, &configurations_with(&["Debug", "Release"], &["Any CPU"], &[])), usual, "the usual names need no list");
}

/// Covers BUILDCONFIG-056: only names and the rules of projects that Rustide knows may be missing afterwards.
#[test]
fn is_slnx_kept_when_something_is_lost_should_be_false_unless_it_is_rustides() {
    // Arrange
    let text = solution_with("    <Build Project=\"false\" />\n    <Deploy />\n")
        .replace("</Solution>", "  <Project Path=\"Other.csproj\"><Build /></Project>\n</Solution>");
    let changed = configurations_with(&["Debug"], &["Any CPU"], &[]);
    let is_kept = |lost: &str| is_slnx_kept(Path::new("Folder"), &XmlElements::of(&text), &XmlElements::of(&text.replace(lost, "")), &changed);

    // Act
    let kept = ["<BuildType Name=\"Debug\" />", "<Platform Name=\"x64\" />", "<Build Project=\"false\" />"].map(is_kept);
    let lost = ["<Deploy />", "<Build />", "<Project Path=\"Other.csproj\"><Build /></Project>"].map(is_kept);

    // Assert
    assert_eq!((kept, lost), ([true; 3], [false; 3]));
}
