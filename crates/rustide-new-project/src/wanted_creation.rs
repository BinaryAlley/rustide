//! The [`WantedCreation`] and [`SolutionPlace`] types.

use std::path::{Component, Path, PathBuf};

use rustide_commands::CommandArguments;
use rustide_host_protocol::{ChosenProjectOption, CreateProjectRequest, NewSolution, OfferedProjectKind, ProjectMessageLimits};
use rustide_user_interface::FileAccess;
use rustide_workspace::{AddedProject, NewItem, ProjectConfigurations, SolutionFile};

use crate::{plain_folder::plain_folder, project_creation_options::ProjectCreationOptions, project_host::REQUEST, wanted_project::folder_names};

/// The two endings of solution files.
const SOLUTION_ENDINGS: [&str; 2] = ["slnx", "sln"];

/// A project that somebody wants created, as the parameters of the command say it (NEWPROJ-089).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WantedCreation {
    /// A short name of the kind, as it was given.
    pub kind: String,
    /// The language, if one was given.
    pub language: Option<String>,
    /// What the .NET SDK names the kind by, if that is known, as in the dialog. The short name does not count then (NEWPROJ-117).
    pub group: Option<String>,
    /// The value of the framework, if one was given.
    pub framework: Option<String>,
    /// The name of the project.
    pub name: String,
    /// The folder of the project (NEWPROJ-023), written plainly.
    pub project_folder: PathBuf,
    /// The chosen options.
    pub options: Vec<ChosenProjectOption>,
    /// The solution that the project belongs to.
    pub solution: SolutionPlace,
}

/// The solution that a created project belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SolutionPlace {
    /// A solution that is created with it.
    New {
        /// Its name.
        name: String,
        /// Its folder.
        folder: PathBuf,
    },
    /// The open one.
    Open {
        /// Its file.
        file: PathBuf,
        /// The solution folder that the project goes to: the names from the top, or none for the solution itself.
        solution_folder: Vec<String>,
    },
}

impl WantedCreation {
    /// Returns what `arguments` want: a project in a new solution, or in the solution file `open` when that is given. Nothing is asked of the disk.
    ///
    /// # Errors
    ///
    /// Returns the sentence of the first rule that is broken (NEWPROJ-090).
    pub(crate) fn of(arguments: &CommandArguments, open: Option<&Path>) -> Result<Self, String> {
        let given = |name: &str| arguments.get(name).map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned);
        let kind = given("kind").ok_or("The kind of the project is missing. Give one of its short names, such as console, as kind.")?;
        let name = usable_name(arguments.get("name").unwrap_or_default(), "project")?;
        let options = chosen_options(arguments.get("options").unwrap_or_default())?;
        let framework = given("framework");
        if framework.as_ref().is_some_and(|value| value.chars().count() > ProjectMessageLimits::NAME_LENGTH) {
            return Err("The framework has too many characters.".to_owned());
        }
        let location = given("location");
        let (project_folder, solution) = if let Some(file) = open {
            let folder = file.parent().unwrap_or_else(|| Path::new(""));
            let place = location.map_or_else(|| Some(folder.to_path_buf()), |text| plain_folder(&text, Some(folder)));
            let place = place.ok_or("The location is no folder in which a project can be.")?;
            check_folder_names(&place, Some(folder))?;
            (place.join(&name), SolutionPlace::Open { file: file.to_path_buf(), solution_folder: folder_names(arguments.get("folder")) })
        } else {
            let text = location.ok_or("The location is missing. Give the folder for the new solution as location, as a full path.")?;
            let place = plain_folder(&text, None).ok_or("The location has to be a full path, and one of a folder.")?;
            check_folder_names(&place, None)?;
            let is_same_directory = is_true(arguments, "sameDirectory")?;
            let solution_name = match given("solutionName").filter(|_| !is_same_directory) {
                Some(own) => usable_name(&own, "solution")?,
                None => name.clone(),
            };
            let folder = place.join(&solution_name);
            (if is_same_directory { folder.clone() } else { folder.join(&name) }, SolutionPlace::New { name: solution_name, folder })
        };
        if project_folder.to_string_lossy().chars().count() > ProjectMessageLimits::PATH_LENGTH {
            return Err("The location has too many characters.".to_owned());
        }
        Ok(Self { kind, language: given("language"), group: None, framework, name, project_folder, options, solution })
    }

    /// Returns it with `framework` and `options` as what was chosen on the third page of the dialog.
    #[must_use]
    pub(crate) fn with_choices(mut self, framework: Option<&str>, options: Vec<ChosenProjectOption>) -> Self {
        self.framework = framework.map(str::to_owned);
        self.options = options;
        self
    }

    /// Returns whether the project goes into the open solution.
    pub(crate) const fn is_for_open_solution(&self) -> bool {
        matches!(self.solution, SolutionPlace::Open { .. })
    }

    /// Returns the places that whoever wants this must be allowed to use: the project's folder, and the folder of a new solution or the file of the open one.
    pub(crate) fn places(&self) -> Vec<PathBuf> {
        let solution = match &self.solution {
            SolutionPlace::New { folder, .. } => folder,
            SolutionPlace::Open { file, .. } => file,
        };
        vec![self.project_folder.clone(), solution.clone()]
    }

    /// Checks by their names whether all places may be used by the one that `access` is of.
    ///
    /// # Errors
    ///
    /// Returns the sentence for the agent that may not.
    pub(crate) fn check_names(&self, access: &FileAccess) -> Result<(), String> {
        self.places().iter().try_for_each(|place| access.check(place, None))
    }

    /// Checks where the names of all places lead now. This reads the disk when there is something to check, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns the sentence for the agent that may not use one of them.
    pub(crate) fn check_on_disk(&self, access: &FileAccess) -> Result<(), String> {
        self.places().iter().try_for_each(|place| access.check_on_disk(place))
    }

    /// Checks that `open`, which the project goes into, has the solution folder and no project of the same name. A new solution has nothing in the way.
    ///
    /// # Errors
    ///
    /// Returns what is in the way.
    pub(crate) fn check_place_in(&self, open: &SolutionFile) -> Result<(), String> {
        let SolutionPlace::Open { solution_folder, .. } = &self.solution else { return Ok(()) };
        check_project_place(open, &self.project_folder, &self.name, solution_folder)
    }

    /// Returns the solution folder that the projects go to.
    pub(crate) fn solution_folder(&self) -> Vec<String> {
        match &self.solution {
            SolutionPlace::New { .. } => Vec::new(),
            SolutionPlace::Open { solution_folder, .. } => solution_folder.clone(),
        }
    }

    /// Returns the files that a new solution could have, of which none may be there. The open solution has none.
    pub(crate) fn possible_solution_files(&self) -> Vec<PathBuf> {
        match &self.solution {
            SolutionPlace::New { name, folder } => SOLUTION_ENDINGS.map(|ending| folder.join(format!("{name}.{ending}"))).to_vec(),
            SolutionPlace::Open { .. } => Vec::new(),
        }
    }

    /// Returns the request to create a project of `kind` for this, with the kinds of the user left out when it `is_for_agent` (NEWPROJ-097).
    pub(crate) fn request(&self, kind: &OfferedProjectKind, options: &ProjectCreationOptions, is_for_agent: bool) -> CreateProjectRequest {
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let solution = match &self.solution {
            SolutionPlace::New { name, folder } => Some(NewSolution { name: name.clone(), folder: text(folder) }),
            SolutionPlace::Open { .. } => None,
        };
        CreateProjectRequest {
            request_id: REQUEST,
            cache_folder: text(&options.cache_folder),
            user_settings_folder: options.user_settings_folder_for(is_for_agent),
            group: kind.group.clone(),
            language: kind.language.clone(),
            framework: self.framework.clone(),
            project_name: self.name.clone(),
            project_folder: text(&self.project_folder),
            options: self.options.clone(),
            solution,
        }
    }
}

/// Checks that `open` has the solution folder `solution_folder` and no project called `name`, for a project in `project_folder`.
///
/// # Errors
///
/// Returns what is in the way.
fn check_project_place(open: &SolutionFile, project_folder: &Path, name: &str, solution_folder: &[String]) -> Result<(), String> {
    // Which ending the file will have is the kind's matter, and only the name counts here.
    let path = project_folder.join(format!("{name}.csproj"));
    let project = AddedProject { path, solution_folder: solution_folder.to_vec(), configurations: ProjectConfigurations::new(Vec::new(), Vec::new()) };
    project.check_place(open).map_err(|error| error.to_string())
}

/// Returns whether a project in a folder of its own in `location` can be called `name` as far as the other projects of `open` go.
pub(crate) fn is_name_free(open: &SolutionFile, location: &Path, name: &str) -> bool {
    check_project_place(open, &location.join(name), name, &[]).is_ok()
}

/// Checks that each folder in the location `place` has a name that can be used on every system (NEWPROJ-028). Those on the way to `known`, where a solution is
/// already, can be called as they like.
///
/// # Errors
///
/// Returns which one cannot be used, and why.
pub(crate) fn check_folder_names(place: &Path, known: Option<&Path>) -> Result<(), String> {
    let own = known.and_then(|folder| place.strip_prefix(folder).ok()).unwrap_or(place);
    let names = own.components().filter_map(|part| if let Component::Normal(name) = part { Some(name.to_string_lossy()) } else { None });
    for name in names {
        NewItem::folder(&name).map_err(|error| format!("The location has the folder {name}, which is no name for one. {error}"))?;
    }
    Ok(())
}

/// Returns the name `text` of a `thing`, without the spaces around it, if it can be one (NEWPROJ-027, NEWPROJ-028).
///
/// # Errors
///
/// Returns why it cannot.
pub(crate) fn usable_name(text: &str, thing: &str) -> Result<String, String> {
    let name = text.trim();
    if name.is_empty() {
        return Err(format!("The name of the {thing} is missing."));
    }
    // A name of that kind would lead out of its folder.
    let is_way_up = matches!(name, "." | "..");
    let checked = if is_way_up { Err("It names another folder.".to_owned()) } else { NewItem::folder(name).map_err(|error| error.to_string()) };
    checked.map_err(|reason| format!("{name} cannot be the name of the {thing}. {reason}"))?;
    Ok(name.to_owned())
}

/// Returns the options that `text` names, one in each line.
///
/// # Errors
///
/// Returns which line is wrong, and why.
fn chosen_options(text: &str) -> Result<Vec<ChosenProjectOption>, String> {
    let mut options: Vec<ChosenProjectOption> = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let parts = line.split_once('=').map(|(name, value)| (name.trim(), value)).filter(|(name, _)| !name.is_empty());
        let Some((name, value)) = parts else { return Err(format!("Each line of options has to be name=value, and this one is not: {line}")) };
        if options.iter().any(|known| known.name == name) {
            return Err(format!("The option {name} is given twice."));
        }
        if name.chars().count() > ProjectMessageLimits::NAME_LENGTH || value.chars().count() > ProjectMessageLimits::TEXT_LENGTH {
            return Err("The name or the value of an option has too many characters.".to_owned());
        }
        options.push(ChosenProjectOption { name: name.to_owned(), value: value.to_owned() });
    }
    if options.len() > ProjectMessageLimits::CHOSEN_OPTION_COUNT {
        return Err(format!("There can be at most {} options.", ProjectMessageLimits::CHOSEN_OPTION_COUNT));
    }
    Ok(options)
}

/// Returns whether the argument `name` is `true`. Left out it is `false`.
///
/// # Errors
///
/// Returns that it is neither of the two.
pub(crate) fn is_true(arguments: &CommandArguments, name: &str) -> Result<bool, String> {
    match arguments.get(name).map_or_default(str::trim) {
        "true" => Ok(true),
        "false" | "" => Ok(false),
        other => Err(format!("{name} has to be true or false, and not {other}.")),
    }
}

#[cfg(test)]
#[path = "../tests/unit/wanted_creation.rs"]
mod tests;
