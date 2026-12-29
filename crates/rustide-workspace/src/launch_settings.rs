//! The [`LaunchSettings`] type.

use std::{
    collections::BTreeMap,
    fmt,
    path::{MAIN_SEPARATOR, Path, PathBuf},
};

use rustide_text::EncodingDetection;
use serde_json::Value;

use crate::{
    LaunchSettingsError, TextFile,
    limited_file::read_limited,
    ordered_json::OrderedJson,
    plain_json::plain_json,
    solution_file::{file_stem_text, resolve_path},
    split_arguments::split_arguments,
};

/// Where the file is, from the project's folder.
const PLACE: [&str; 2] = ["Properties", "launchSettings.json"];

/// The largest file that is read, in bytes (DEBUGRUN-184).
const MOST_BYTES: usize = 1024 * 1024;

/// The field that holds the profiles.
const PROFILES: &str = "profiles";

/// The field that says what a profile starts.
const COMMAND_NAME: &str = "commandName";

/// The command of the profiles that start the project itself.
const PROJECT_COMMAND: &str = "Project";

/// The field with the arguments.
const ARGUMENTS: &str = "commandLineArgs";

/// The field with the working folder.
const WORKING_DIRECTORY: &str = "workingDirectory";

/// The field with the environment variables.
const ENVIRONMENT: &str = "environmentVariables";

/// Looks an environment variable up by its name.
type Variables<'given> = &'given dyn Fn(&str) -> Option<String>;

/// What the launch settings file of a project says about starting its program: the first profile that starts the project itself (DEBUGRUN-180).
///
/// The arguments, the folder and the values of the variables can hold secrets, so the form for debugging leaves them out.
#[derive(Clone, PartialEq, Eq)]
pub struct LaunchSettings {
    /// The name of the profile.
    pub profile: String,
    /// The arguments that come behind those of the start target (DEBUGRUN-181).
    pub arguments: Vec<String>,
    /// The folder that the program starts in, when the profile names one (DEBUGRUN-183).
    pub working_directory: Option<PathBuf>,
    /// The environment variables that the program gets besides its others (DEBUGRUN-182).
    pub environment: BTreeMap<String, String>,
}

impl LaunchSettings {
    /// Reads the launch settings of the project file at `project`, which belongs to the solution file at `solution`. `variables` is asked for the environment
    /// variables that the file names. Returns `None` when the project has no launch settings that start it. This reads the disk, so it is not called on the
    /// user interface thread.
    ///
    /// # Errors
    ///
    /// Returns why the settings cannot be used, without any value of the file (DEBUGRUN-184).
    pub fn read(project: &Path, solution: &Path, variables: Variables<'_>) -> Result<Option<Self>, LaunchSettingsError> {
        let folder = project.parent().unwrap_or_else(|| Path::new(""));
        let path = PLACE.iter().fold(folder.to_path_buf(), |path, part| path.join(part));
        let Some(bytes) = read_limited(&path, MOST_BYTES)? else { return Ok(None) };
        let text =
            TextFile::decode(&path, &bytes, EncodingDetection::default()).map_err(|error| LaunchSettingsError::Unreadable { reason: error.reason() })?.text;
        let content: OrderedJson =
            serde_json::from_str(&plain_json(&text)).map_err(|error| LaunchSettingsError::Broken { line: error.line(), column: error.column() })?;
        let OrderedJson::Object(_) = content else { return Err(LaunchSettingsError::WrongKind { setting: "the whole file".to_owned() }) };
        let profiles = match content.field(PROFILES) {
            Some(OrderedJson::Object(profiles)) => profiles,
            None => return Ok(None),
            Some(OrderedJson::List(_) | OrderedJson::Plain(_)) => return Err(LaunchSettingsError::WrongKind { setting: PROFILES.to_owned() }),
        };
        let starts_project = |profile: &OrderedJson| profile.field(COMMAND_NAME).and_then(OrderedJson::as_text) == Some(PROJECT_COMMAND);
        let Some((name, profile)) = profiles.iter().find(|(_, profile)| starts_project(profile)) else { return Ok(None) };
        let expansion = Expansion { project, folder, solution, variables };
        let settings = Self::of_profile(name, profile, &expansion)?;
        if settings.working_directory.as_ref().is_some_and(|directory| !directory.is_dir()) {
            return Err(LaunchSettingsError::NoWorkingFolder);
        }
        Ok(Some(settings))
    }

    /// Returns what `profile`, which is called `name`, says.
    ///
    /// # Errors
    ///
    /// Returns [`LaunchSettingsError::WrongKind`] and [`LaunchSettingsError::UnknownProperty`].
    fn of_profile(name: &str, profile: &OrderedJson, expansion: &Expansion<'_>) -> Result<Self, LaunchSettingsError> {
        let text_of = |setting: &str| match profile.field(setting) {
            Some(value) => expansion.expand(value, setting),
            None => Ok(String::new()),
        };
        let arguments = split_arguments(&text_of(ARGUMENTS)?);
        let directory = text_of(WORKING_DIRECTORY)?;
        let working_directory = if directory.trim().is_empty() { None } else { Some(resolve_path(expansion.folder, &directory)) };
        let mut environment = BTreeMap::new();
        match profile.field(ENVIRONMENT) {
            Some(OrderedJson::Object(written)) => {
                for (variable, value) in written {
                    // The operating system takes no such name, and starting the program would fail without saying which one it was.
                    if variable.is_empty() || variable.contains(['=', '\0']) {
                        return Err(LaunchSettingsError::WrongKind { setting: ENVIRONMENT.to_owned() });
                    }
                    let value = expansion.expand(value, &format!("{ENVIRONMENT}, {variable}"))?;
                    set_variable(&mut environment, variable, value);
                }
            }
            Some(OrderedJson::Plain(Value::Null)) | None => {}
            Some(OrderedJson::List(_) | OrderedJson::Plain(_)) => return Err(LaunchSettingsError::WrongKind { setting: ENVIRONMENT.to_owned() }),
        }
        Ok(Self { profile: name.to_owned(), arguments, working_directory, environment })
    }

    /// Returns `present`, the variables that a program gets anyway, with those of the profile, which win (DEBUGRUN-182).
    pub fn environment_over(&self, present: BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut environment = present;
        for (name, value) in &self.environment {
            set_variable(&mut environment, name, value.clone());
        }
        environment
    }
}

impl fmt::Debug for LaunchSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&String> = self.environment.keys().collect();
        formatter.debug_struct("LaunchSettings").field("profile", &self.profile).field("variable_names", &names).finish_non_exhaustive()
    }
}

/// What stands for the names that the text of a setting can have in it (DEBUGRUN-181).
struct Expansion<'given> {
    /// The project file.
    project: &'given Path,
    /// The folder of the project.
    folder: &'given Path,
    /// The solution file.
    solution: &'given Path,
    /// The environment variables.
    variables: Variables<'given>,
}

impl Expansion<'_> {
    /// Returns the text `value` of the setting called `setting` with what its names stand for. What is put in is not looked at again.
    ///
    /// # Errors
    ///
    /// Returns [`LaunchSettingsError::WrongKind`] when the value is no text, and [`LaunchSettingsError::UnknownProperty`].
    fn expand(&self, value: &OrderedJson, setting: &str) -> Result<String, LaunchSettingsError> {
        let mut rest = match value {
            OrderedJson::Plain(Value::Null) => "",
            OrderedJson::Object(_) | OrderedJson::List(_) | OrderedJson::Plain(_) => {
                value.as_text().ok_or_else(|| LaunchSettingsError::WrongKind { setting: setting.to_owned() })?
            }
        };
        let mut expanded = String::new();
        while let Some(place) = rest.find(['%', '$']) {
            let (before, from) = rest.split_at_checked(place).unwrap_or((rest, ""));
            expanded.push_str(before);
            if let Some(named) = from.strip_prefix("$(") {
                let property = named.split_once(')').and_then(|(name, after)| Some((self.property(name)?, after)));
                let (value, after) = property.ok_or_else(|| LaunchSettingsError::UnknownProperty { setting: setting.to_owned() })?;
                expanded.push_str(&value);
                rest = after;
            } else if let Some((value, after)) = from.strip_prefix('%').and_then(|named| self.variable(named)) {
                expanded.push_str(&value);
                rest = after;
            } else {
                let mut signs = from.chars();
                expanded.extend(signs.next());
                rest = signs.as_str();
            }
        }
        expanded.push_str(rest);
        Ok(expanded)
    }

    /// Returns the value of the environment variable whose name `named` begins with, up to a percent sign, and what follows that. Returns `None` when there is
    /// no such variable.
    fn variable<'text>(&self, named: &'text str) -> Option<(String, &'text str)> {
        let (name, after) = named.split_once('%')?;
        if name.is_empty() { None } else { (self.variables)(name).map(|value| (value, after)) }
    }

    /// Returns the value of the property `name` of MSBuild, if it is known without MSBuild.
    fn property(&self, name: &str) -> Option<String> {
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let file_name = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // These two end with a slash, as MSBuild documents it.
        let with_slash = |folder: &Path| {
            let folder = text(folder);
            if folder.ends_with(MAIN_SEPARATOR) { folder } else { format!("{folder}{MAIN_SEPARATOR}") }
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "projectdir" => Some(with_slash(self.folder)),
            "projectname" | "msbuildprojectname" => Some(file_stem_text(self.project)),
            "projectpath" | "msbuildprojectfullpath" => Some(text(self.project)),
            "projectfilename" | "msbuildprojectfile" => Some(file_name(self.project)),
            "msbuildprojectdirectory" => Some(text(self.folder)),
            "solutiondir" => self.solution.parent().map(with_slash),
            "solutionpath" => Some(text(self.solution)),
            _ => None,
        }
    }
}

/// Gives the variable `name` of `environment` the value `value`, in place of one that the operating system takes as the same.
fn set_variable(environment: &mut BTreeMap<String, String>, name: &str, value: String) {
    if cfg!(windows) {
        environment.retain(|known, _| !known.eq_ignore_ascii_case(name));
    }
    environment.insert(name.to_owned(), value);
}
