//! Integration tests for [`LaunchSettings`]: what the launch settings file of a project on the disk says (specs/debugger/running-and-stepping.md, DEBUGRUN-180
//! to DEBUGRUN-184).

use std::{
    collections::BTreeMap,
    fs,
    path::{MAIN_SEPARATOR, Path, PathBuf},
};

use rustide_workspace::{LaunchSettings, LaunchSettingsError};
use tempfile::TempDir;

/// What no message about a file may tell.
const SECRET: &str = "password-7413-of-the-gate";

/// Returns the project file in the folder `River.Gate` of `folder`.
fn project_in(folder: &TempDir) -> PathBuf {
    folder.path().join("River.Gate").join("River.Gate.csproj")
}

/// Returns a folder with a project whose launch settings file holds `content`.
#[expect(clippy::expect_used, reason = "a file that cannot be written must fail the test that reads it")]
fn folder_with(content: impl AsRef<[u8]>) -> TempDir {
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let properties = folder.path().join("River.Gate").join("Properties");
    fs::create_dir_all(&properties).expect("the folder can be made");
    fs::write(properties.join("launchSettings.json"), content).expect("the file can be written");
    folder
}

/// Reads the launch settings of the project in `folder`, for an environment with the variable `WATER` alone.
fn read(folder: &TempDir) -> Result<Option<LaunchSettings>, LaunchSettingsError> {
    let variables = |name: &str| (name == "WATER").then(|| "high %WATER% $(ProjectDir)".to_owned());
    LaunchSettings::read(&project_in(folder), &folder.path().join("River.slnx"), &variables)
}

/// Returns the settings of a file whose only profile starts the project and has the fields `fields` too.
#[expect(clippy::expect_used, reason = "a profile that does not start the project must fail the test that reads it")]
fn read_profile(fields: &str) -> Result<LaunchSettings, LaunchSettingsError> {
    let folder = folder_with(format!(r#"{{ "profiles": {{ "Gate": {{ "commandName": "Project", {fields} }} }} }}"#));
    read(&folder).map(|settings| settings.expect("the profile starts the project"))
}

/// Returns `path` as text.
fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Covers DEBUGRUN-180: the first profile of the file that starts the project counts, not the first by name, and what Rustide does not know is passed over.
#[test]
fn read_when_there_are_several_profiles_should_take_the_first_that_starts_the_project() {
    // Arrange
    let folder = folder_with(concat!(
        "\u{FEFF}{ // written by hand\n",
        r#""$schema": "http://json.schemastore.org/launchsettings.json", "profiles": {"#,
        r#""Web": { "commandName": "IISExpress", "commandLineArgs": "web" },"#,
        r#""Lower": { "commandName": "project", "commandLineArgs": "lower" },"#,
        r#""Nothing": 7,"#,
        r#""Zeta": { "commandName": "Project", "commandLineArgs": "zeta", "launchBrowser": true, },"#,
        r#""Alpha": { "commandName": "Project", "commandLineArgs": "alpha" }, } }"#,
    ));

    // Act
    let settings = read(&folder);

    // Assert
    let settings = settings.expect("the file is valid").expect("a profile starts the project");
    assert_eq!((settings.profile.as_str(), settings.arguments), ("Zeta", vec!["zeta".to_owned()]));
    assert_eq!((settings.working_directory, settings.environment), (None, BTreeMap::new()));
}

/// Covers DEBUGRUN-180: without a file, or without a profile that starts the project, there are no launch settings.
#[test]
fn read_when_nothing_starts_the_project_should_return_none() {
    let empty = tempfile::tempdir().expect("a temporary folder can be created");
    let cases = [
        ("no file", empty),
        ("no profiles", folder_with("{}")),
        ("an empty list", folder_with(r#"{ "profiles": {} }"#)),
        ("another command", folder_with(r#"{ "profiles": { "Tool": { "commandName": "Executable" } } }"#)),
    ];
    for (name, folder) in cases {
        // Act
        let settings = read(&folder);

        // Assert
        assert_eq!(settings, Ok(None), "case: {name}");
    }
}

/// Covers DEBUGRUN-181: arguments are split, names are replaced once, and a name that nobody knows stays.
#[test]
fn read_when_the_arguments_hold_names_should_replace_them_and_split_the_text() {
    let cases: [(&str, &[&str]); 5] = [
        (r#"--gate \"two words\""#, &["--gate", "two words"]),
        ("--level %WATER%", &["--level", "high", "%WATER%", "$(ProjectDir)"]),
        ("%NOBODY% 100% $HOME $", &["%NOBODY%", "100%", "$HOME", "$"]),
        ("$(ProjectName) $(msbuildprojectname) $(ProjectFileName)", &["River.Gate", "River.Gate", "River.Gate.csproj"]),
        ("", &[]),
    ];
    for (written, expected) in cases {
        // Act
        let settings = read_profile(&format!(r#""commandLineArgs": "{written}""#));

        // Assert
        assert_eq!(settings.map(|settings| settings.arguments), Ok(expected.iter().map(|&argument| argument.to_owned()).collect()), "arguments: {written}");
    }
}

/// Covers DEBUGRUN-181 and DEBUGRUN-182: the known properties are the places of the project and of the solution, also in the values of variables.
#[test]
fn read_when_variables_name_properties_should_tell_the_places() {
    // Arrange
    let names = ["ProjectDir", "SolutionDir", "MSBuildProjectDirectory", "ProjectPath", "SolutionPath"];
    let written: Vec<String> = names.iter().map(|name| format!(r#""{name}": "$({name})""#)).collect();
    let folder = folder_with(format!(r#"{{ "profiles": {{ "Gate": {{ "commandName": "Project", "environmentVariables": {{ {} }} }} }} }}"#, written.join(",")));

    // Act
    let settings = read(&folder);

    // Assert
    let environment = settings.expect("the file is valid").expect("the profile starts the project").environment;
    let project_folder = text(&folder.path().join("River.Gate"));
    let expected = [
        format!("{project_folder}{MAIN_SEPARATOR}"),
        format!("{}{MAIN_SEPARATOR}", text(folder.path())),
        project_folder,
        text(&project_in(&folder)),
        text(&folder.path().join("River.slnx")),
    ];
    assert_eq!(names.map(|name| environment.get(name).cloned().unwrap_or_default()), expected);
}

/// Covers DEBUGRUN-183: a relative folder goes from the project's, an empty one counts as none, and one that is not there is an error.
#[test]
fn read_when_the_profile_names_a_working_folder_should_resolve_and_check_it() {
    let write = |directory: &str| folder_with(format!(r#"{{ "profiles": {{ "Gate": {{ "commandName": "Project", "workingDirectory": "{directory}" }} }} }}"#));
    let cases = [("Properties", Some("Properties")), ("./Properties/", Some("Properties")), ("", None), ("  ", None)];
    for (directory, expected) in cases {
        // Arrange
        let folder = write(directory);

        // Act
        let settings = read(&folder);

        // Assert
        let found = settings.expect("the file is valid").expect("the profile starts the project").working_directory;
        assert_eq!(found, expected.map(|name| folder.path().join("River.Gate").join(name)), "folder: {directory}");
    }
    assert_eq!(read(&write("nowhere")), Err(LaunchSettingsError::NoWorkingFolder));
}

/// Covers DEBUGRUN-182: a variable of the profile wins over one of the same name, and on Windows letter case makes no other name.
#[test]
fn environment_over_when_a_name_is_there_already_should_let_the_profile_win() {
    // Arrange
    let settings = read_profile(r#""environmentVariables": { "Water": "low", "EMPTY": "" }"#).expect("the file is valid");
    let present = BTreeMap::from([("WATER".to_owned(), "high".to_owned()), ("STONE".to_owned(), "gray".to_owned())]);

    // Act
    let environment = settings.environment_over(present);

    // Assert
    assert_eq!(environment.get("Water").map(String::as_str), Some("low"));
    assert_eq!(environment.get("EMPTY").map(String::as_str), Some(""));
    assert_eq!(environment.get("STONE").map(String::as_str), Some("gray"));
    assert_eq!(environment.contains_key("WATER"), !cfg!(windows));
}

/// Covers DEBUGRUN-184: what is wrong is told with its place or its setting, and never with a value of the file.
#[test]
fn read_when_the_file_is_broken_should_say_where_without_a_value() {
    let kind = |setting: &str| LaunchSettingsError::WrongKind { setting: setting.to_owned() };
    let unknown = |setting: &str| LaunchSettingsError::UnknownProperty { setting: setting.to_owned() };
    let profile = |fields: &str| format!(r#"{{ "profiles": {{ "Gate": {{ "commandName": "Project", {fields} }} }} }}"#);
    let cases = [
        (format!("{{ \"{SECRET}\": \n {SECRET} }}"), LaunchSettingsError::Broken { line: 2, column: 2 }),
        (format!("[\"{SECRET}\"]"), kind("the whole file")),
        (format!(r#"{{ "profiles": "{SECRET}" }}"#), kind("profiles")),
        (profile(&format!(r#""commandLineArgs": ["{SECRET}"]"#)), kind("commandLineArgs")),
        (profile(r#""workingDirectory": 7413"#), kind("workingDirectory")),
        (profile(&format!(r#""environmentVariables": ["{SECRET}"]"#)), kind("environmentVariables")),
        (profile(&format!(r#""environmentVariables": {{ "A=B": "{SECRET}" }}"#)), kind("environmentVariables")),
        (profile(r#""environmentVariables": { "WATER": 7413 }"#), kind("environmentVariables, WATER")),
        (profile(&format!(r#""commandLineArgs": "$({SECRET})""#)), unknown("commandLineArgs")),
        (profile(&format!(r#""environmentVariables": {{ "WATER": "$({SECRET}" }}"#)), unknown("environmentVariables, WATER")),
    ];
    for (content, expected) in cases {
        // Arrange
        let folder = folder_with(&content);

        // Act
        let settings = read(&folder);

        // Assert
        let error = settings.expect_err("the file cannot be used");
        assert_eq!(error, expected, "content: {content}");
        assert!(!error.to_string().contains("7413"), "the message tells a value: {error}");
        assert!(error.to_string().contains("launchSettings.json"), "the message does not name the file: {error}");
    }
}

/// Covers DEBUGRUN-185: what is written into a log of the settings holds no value of them.
#[test]
fn fmt_when_the_settings_hold_secrets_should_leave_them_out() {
    // Arrange
    let settings = read_profile(&format!(r#""commandLineArgs": "{SECRET}", "environmentVariables": {{ "WATER": "{SECRET}" }}"#)).expect("the file is valid");

    // Act
    let written = format!("{settings:?}");

    // Assert
    assert!(written.contains("Gate") && written.contains("WATER"), "{written}");
    assert!(!written.contains(SECRET), "{written}");
}
