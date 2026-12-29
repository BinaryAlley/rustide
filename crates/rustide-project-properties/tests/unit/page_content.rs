//! Unit tests for [`PageContent`].

use std::path::Path;

use super::*;
use crate::property_table::find_row;

/// A project file as a new console program has it.
const TEXT: &str =
    "<Project>\n  <PropertyGroup>\n    <OutputType>Exe</OutputType>\n    <TargetFramework>net9.0</TargetFramework>\n  </PropertyGroup>\n</Project>\n";

/// The path of the project file.
const PROJECT: &str = "Solution/River.Gate/River.Gate.csproj";

/// Returns the content for a project file with `text`.
fn content(text: &str) -> PageContent {
    PageContent::new(Path::new(PROJECT), Path::new("Solution"), file(text))
}

/// Returns the project file with `text`.
fn file(text: &str) -> ProjectFile {
    ProjectFile::read(Path::new(PROJECT), text).expect("the text is a project")
}

/// Returns the project file with `property` beside the others.
fn text_with(property: &str) -> String {
    TEXT.replace("  </PropertyGroup>", &format!("    {property}\n  </PropertyGroup>"))
}

/// Returns what MSBuild makes of `properties` in both configurations: the name, what is written, the value and where it comes from.
fn evaluated(properties: &[(&str, &str, &str, &str)]) -> Vec<EvaluatedConfiguration> {
    let property = |(name, written, value, source): &(&str, &str, &str, &str)| EvaluatedProperty {
        name: (*name).to_owned(),
        value: (*value).to_owned(),
        written: (*written).to_owned(),
        source_path: (!source.is_empty()).then(|| (*source).to_owned()),
    };
    ["Debug", "Release"]
        .map(|configuration| EvaluatedConfiguration {
            pair: ConfigurationPair { configuration: configuration.to_owned(), platform: "AnyCPU".to_owned() },
            properties: properties.iter().map(property).collect(),
        })
        .to_vec()
}

/// Returns the row `id` of `content`, if it shows.
fn shown(content: &PageContent, id: &str) -> Option<ShownRow> {
    content.rows().into_iter().find(|shown| shown.row.id == id)
}

/// Returns the only value of the row `id` of `content`.
fn cell(content: &PageContent, id: &str) -> PropertyCell {
    shown(content, id).and_then(|row| row.cells.into_iter().next()).expect("the row shows a value")
}

/// Returns the row `id` of the table.
fn row(id: &str) -> &'static PropertyRow {
    find_row(id).expect("the table has the row")
}

/// Covers PROJPROP-021.
#[test]
fn rows_when_the_file_sets_some_should_mark_those_alone() {
    // Act
    let set: Vec<&str> = content(TEXT).rows().iter().filter(|shown| shown.cells.iter().any(|cell| cell.is_set)).map(|shown| shown.row.id).collect();

    // Assert
    assert_eq!(set, ["output-type", "target-framework"]);
}

/// Covers PROJPROP-022.
#[test]
fn rows_when_a_value_is_an_expression_should_show_it_with_what_it_comes_to() {
    // Arrange
    let mut content = content(TEXT);
    content.take_evaluation(evaluated(&[("AssemblyName", "$(MSBuildProjectName)", "River.Gate", ""), ("RootNamespace", "River", "River", "")]), Vec::new());

    // Act
    let (name, namespace) = (cell(&content, "assembly-name"), cell(&content, "default-namespace"));

    // Assert
    assert_eq!((name.written.as_str(), name.result.as_deref(), name.is_set), ("$(MSBuildProjectName)", Some("River.Gate"), false));
    assert_eq!((namespace.written.as_str(), namespace.result), ("River", None), "the same text is not shown twice");
}

/// Covers PROJPROP-025: a library has no startup object, and the path of the documentation shows only when there is one.
#[test]
fn rows_when_another_row_decides_should_come_and_go() {
    // Act
    let of_program = content(TEXT);
    let of_library = content(&TEXT.replace("Exe", "Library"));
    let with_documentation = content(&text_with("<GenerateDocumentationFile>true</GenerateDocumentationFile>"));
    let for_windows = content(&TEXT.replace("net9.0", "net9.0-windows"));

    // Assert
    let has = |content: &PageContent, id: &str| shown(content, id).is_some();
    assert!(has(&of_program, "startup-object") && !has(&of_library, "startup-object"));
    assert!(has(&with_documentation, "documentation-file-path") && !has(&of_program, "documentation-file-path"));
    assert!(has(&for_windows, "target-system-version") && has(&for_windows, "supported-system-version") && !has(&of_program, "target-system-version"));
}

/// Covers PROJPROP-024 and PROJPROP-033.
#[test]
fn rows_when_a_row_varies_should_have_a_value_for_each_configuration() {
    // Arrange
    let group = "<PropertyGroup Condition=\"'$(Configuration)|$(Platform)'=='Release|AnyCPU'\"><Nullable>disable</Nullable></PropertyGroup></Project>";
    let varied = content(&text_with("<Nullable>enable</Nullable>").replace("</Project>", group));

    // Act
    let labels = |id: &str| shown(&varied, id).map(|row| row.cells.iter().map(|cell| cell.place.label().unwrap_or_default()).collect::<Vec<String>>());
    let nullable: Vec<String> = shown(&varied, "nullable").map_or_default(|row| row.cells.iter().map(|cell| cell.written.clone()).collect());

    // Assert
    assert_eq!(labels("nullable"), Some(vec!["Debug".to_owned(), "Release".to_owned()]));
    assert_eq!(nullable, ["enable", "disable"]);
    assert_eq!(labels("optimize-code"), labels("nullable"), "this one usually varies");
    assert_eq!(labels("unsafe-code"), Some(vec![String::new()]));
    assert!(!shown(&varied, "nullable").is_some_and(|row| row.can_vary_by_platform), "there is one platform");
}

/// Covers PROJPROP-024: what was chosen on the page shows until the file says something else.
#[test]
fn set_variation_when_the_file_has_values_for_configurations_should_not_hide_them() {
    // Arrange
    let mut content = content(&text_with("<Nullable>enable</Nullable>"));
    content.set_variation(row("nullable"), Variation { by_configuration: true, by_platform: false });
    let chosen = shown(&content, "nullable").map(|row| row.cells.len());

    // Act
    content.set_variation(row("nullable"), Variation::default());
    let unified = shown(&content, "nullable").map(|row| row.cells.len());
    let group = "<PropertyGroup Condition=\"'$(Configuration)|$(Platform)'=='Release|AnyCPU'\"><Nullable>disable</Nullable></PropertyGroup></Project>";
    content.take_file(file(&text_with("<Nullable>enable</Nullable>").replace("</Project>", group)));

    // Assert
    assert_eq!((chosen, unified, shown(&content, "nullable").map(|row| row.cells.len())), (Some(2), Some(1), Some(2)));
}

/// Covers PROJPROP-036: a value from another file of the solution names it, one from .NET itself does not.
#[test]
fn rows_when_a_value_comes_from_another_file_should_name_it() {
    // Arrange
    let mut content = content(TEXT);
    let shared = Path::new("Solution").join("Directory.Build.props");
    let properties = [("Nullable", "enable", "enable", shared.to_str().unwrap_or_default()), ("WarningLevel", "9", "9", "Sdks/Microsoft.CSharp.props")];

    // Act
    content.take_evaluation(evaluated(&properties), Vec::new());

    // Assert
    let nullable = cell(&content, "nullable");
    assert_eq!((nullable.written.as_str(), nullable.is_set, nullable.origin.as_deref()), ("enable", false, Some("From Directory.Build.props")));
    assert_eq!(cell(&content, "warning-level").origin, None);
}

/// Covers PROJPROP-036: a condition of another kind is shown with the value.
#[test]
fn rows_when_an_entry_has_a_condition_of_another_kind_should_show_it() {
    // Arrange
    let mut content = content(&text_with("<Nullable Condition=\"'$(CI)'==''\">enable</Nullable>"));

    // Act
    content.take_evaluation(evaluated(&[("Nullable", "enable", "enable", PROJECT)]), Vec::new());

    // Assert
    let nullable = cell(&content, "nullable");
    assert_eq!((nullable.written.as_str(), nullable.is_set), ("enable", true));
    assert_eq!(nullable.origin.as_deref(), Some("Set in River.Gate.csproj when '$(CI)'==''"));
}

/// Covers the edge case of several frameworks: they show as they are written, and only the file changes them.
#[test]
fn rows_when_there_are_several_frameworks_should_lock_the_rows_of_the_framework() {
    // Arrange
    let content = content(&TEXT.replace("<TargetFramework>net9.0</TargetFramework>", "<TargetFrameworks>net8.0;net9.0</TargetFrameworks>"));

    // Act
    let framework = shown(&content, "target-framework").expect("the row shows");

    // Assert
    assert_eq!(framework.cells.iter().map(|cell| cell.written.as_str()).collect::<Vec<_>>(), ["net8.0;net9.0"]);
    assert!(framework.lock.is_some_and(|text| text.contains("River.Gate.csproj")));
    assert!(shown(&content, "target-system").is_some_and(|row| row.lock.is_some()));
}

/// Covers PROJPROP-041: a framework that is not installed is said, not hidden.
#[test]
fn rows_when_the_framework_is_later_than_the_sdk_should_have_a_note() {
    // Arrange
    let mut late = content(&TEXT.replace("net9.0", "net10.0"));
    let mut known = content(TEXT);
    let latest = [(LATEST_FRAMEWORK, "9.0", "9.0", "")];

    // Act
    late.take_evaluation(evaluated(&latest), Vec::new());
    known.take_evaluation(evaluated(&latest), Vec::new());

    // Assert
    assert!(shown(&late, "target-framework").and_then(|row| row.note).is_some_and(|note| note.contains("9.0")));
    assert_eq!(shown(&known, "target-framework").and_then(|row| row.note), None);
}

/// Covers PROJPROP-041: the box has the symbols of the project, the result all of them.
#[test]
fn rows_when_symbols_are_added_should_show_them_apart_from_the_others() {
    // Arrange
    let mut content = content(&text_with("<DefineConstants>$(DefineConstants);FAST</DefineConstants>"));

    // Act
    content.take_evaluation(evaluated(&[("DefineConstants", "$(DefineConstants);FAST", "TRACE;DEBUG;FAST", PROJECT)]), Vec::new());

    // Assert
    let symbols = cell(&content, "conditional-symbols");
    assert_eq!((symbols.written.as_str(), symbols.result.as_deref()), ("FAST", Some("TRACE;DEBUG;FAST")));
}

/// Covers PROJPROP-041: a target that does more than run commands is changed in the file.
#[test]
fn rows_when_a_target_does_something_else_should_lock_the_event() {
    // Arrange
    let target = "<Target Name=\"PostBuild\" AfterTargets=\"PostBuildEvent\"><Copy SourceFiles=\"a\" DestinationFolder=\"b\" /></Target></Project>";

    // Act
    let content = content(&TEXT.replace("</Project>", target));

    // Assert
    assert!(shown(&content, "post-build-event").is_some_and(|row| row.lock.is_some() && !row.can_be_reset()));
    assert!(shown(&content, "pre-build-event").is_some_and(|row| row.lock.is_none()));
}

/// Covers PROJPROP-021: what MSBuild made of an older text does not show beside a new one.
#[test]
fn take_file_when_a_value_changed_should_not_show_the_old_result() {
    // Arrange
    let mut content = content(&text_with("<AssemblyName>$(A)</AssemblyName>"));
    content.take_evaluation(evaluated(&[("AssemblyName", "$(A)", "One", PROJECT)]), Vec::new());

    // Act
    content.take_file(file(&text_with("<AssemblyName>$(B)</AssemblyName>")));

    // Assert
    let name = cell(&content, "assembly-name");
    assert_eq!((name.written.as_str(), name.result), ("$(B)", None));
}

/// Covers PROJPROP-050.
#[test]
fn place_when_a_configuration_is_unknown_should_refuse() {
    // Arrange
    let content = content(TEXT);

    // Act
    let places =
        [("nullable", Some("debug"), None), ("nullable", Some("Other"), None), ("nullable", None, Some("x64")), ("assembly-name", Some("Debug"), None)]
            .map(|(id, configuration, platform)| content.place(row(id), configuration, platform));

    // Assert
    let [known, unknown, platform, fixed] = places;
    assert_eq!(known.map(|(place, pairs)| (place.label(), pairs.map(|covered| covered.len()))), Ok((Some("Debug".to_owned()), Some(1))));
    assert!(unknown.is_err() && platform.is_err() && fixed.is_err());
}

/// Covers PROJPROP-041.
#[test]
fn choices_when_the_program_has_types_with_a_start_should_list_them_after_none() {
    // Arrange
    let mut content = content(TEXT);

    // Act
    content.take_evaluation(Vec::new(), vec!["River.Gate.Program".to_owned()]);

    // Assert
    let labels: Vec<String> = content.choices(row("startup-object")).into_iter().map(|(_, label)| label).collect();
    assert_eq!(labels, ["(Not set)", "River.Gate.Program"]);
    assert_eq!(content.choices(row("assembly-name")), []);
}

/// Covers PROJPROP-043: the usings of the project come first, then those of others, with the place of those that belong to the solution.
#[test]
fn usings_when_msbuild_knows_more_should_put_them_behind_the_own_ones() {
    // Arrange
    let mut content = content(&TEXT.replace("</Project>", "  <ItemGroup>\n    <Using Include=\"River\" />\n  </ItemGroup>\n</Project>"));
    let using = |name: &str, source_path: &str| EvaluatedUsing { name: name.to_owned(), alias: None, is_static: false, source_path: source_path.to_owned() };
    content.take_usings(vec![using("System", "Tools/Sdk.props"), using("Water", "Solution/Directory.Build.props"), using("River", PROJECT)]);

    // Act
    let usings = content.usings();

    // Assert
    let shown: Vec<(&str, bool, Option<String>)> = usings.iter().map(|own| (own.using.name.as_str(), own.can_change(), own.note())).collect();
    assert_eq!(shown, [("River", true, None), ("System", false, None), ("Water", false, Some("From Directory.Build.props".to_owned()))]);
}

/// Covers PROJPROP-042: a chosen way to name the license holds through other changes, until the file names one.
#[test]
fn choose_license_when_the_file_changes_should_hold_until_it_names_a_license() {
    // Arrange
    let mut content = content(TEXT);
    let has = |own: &PageContent, id: &str| shown(own, id).is_some();

    // Act
    content.choose_license(LicenseKind::File);
    content.take_file(file(&text_with("<Nullable>enable</Nullable>")));
    let held = has(&content, "license-file");
    content.take_file(file(&text_with("<PackageLicenseExpression>MIT</PackageLicenseExpression>")));

    // Assert
    assert!(held);
    assert!(has(&content, "license-expression") && !has(&content, "license-file"));
    assert_eq!(cell(&content, "package-license").written, "expression");
}

/// Covers PROJPROP-042 and PROJPROP-036: a license of another file shows with that file.
#[test]
fn rows_when_another_file_names_the_license_should_say_which() {
    // Arrange
    let mut content = content(TEXT);
    content.take_evaluation(evaluated(&[("PackageLicenseExpression", "MIT", "MIT", "Solution/Directory.Build.props")]), Vec::new());

    // Act
    let license = cell(&content, "package-license");

    // Assert
    assert_eq!((license.written.as_str(), license.is_set, license.origin.as_deref()), ("expression", false, Some("From Directory.Build.props")));
}
