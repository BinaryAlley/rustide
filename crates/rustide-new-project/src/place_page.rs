//! The [`PlacePage`] and [`ProjectGoal`] types.

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use rustide_commands::CommandArguments;
use rustide_workspace::SolutionFile;

use crate::{
    dialog_form::DialogPurpose,
    kind_name::KindName,
    kind_row::KindRow,
    place_question::{PlaceAnswer, PlaceQuestion},
    plain_folder::plain_folder,
    remembered_places::RememberedPlaces,
    wanted_creation::{WantedCreation, check_folder_names, is_name_free, usable_name},
};

/// The name of a project whose kind suggests none, without its number (NEWPROJ-021).
const GENERAL_NAME: &str = "Project";

/// What a command says that is about the new solution, while there is none.
const NO_NEW_SOLUTION: &str = "The project goes into the open solution, so there is nothing to say about a new one.";

/// The second page of the dialog, where the project gets its name and its place (NEWPROJ-020 to NEWPROJ-030). After every change [`Self::check`] looks at all
/// of it again.
#[derive(Debug, Clone)]
pub(crate) struct PlacePage {
    /// The file of the solution that is open, if one is.
    open_solution: Option<PathBuf>,
    /// The solution folder that the project goes to in the open solution, as the command named it.
    solution_folder: Option<String>,
    /// Whether the user chooses between a new solution and the open one.
    is_goal_free: bool,
    /// Where the project goes.
    goal: ProjectGoal,
    /// The kind that the name was suggested for.
    kind: Option<KindName>,
    /// The project name.
    name: String,
    /// Where that name comes from.
    naming: Naming,
    /// The name of the new solution, once the user has typed one. Until then it is the project's.
    solution_name: Option<String>,
    /// The location of a new solution.
    new_location: String,
    /// The location in the open solution, once the user has typed one. Until then it is the solution's folder.
    open_location: Option<String>,
    /// The locations used before, the last one first.
    locations: Vec<String>,
    /// Whether the new solution and the project go into the same directory.
    is_same_directory: bool,
    /// What of this the user has changed.
    changed: ChangedBoxes,
    /// What is wrong, as far as that is known without the disk.
    problems: PlaceProblems,
    /// What is to be created, when nothing is wrong so far.
    wanted: Option<WantedCreation>,
    /// Whether the disk has answered about what is to be created.
    has_answer: bool,
}

/// What is wrong with the boxes of a [`PlacePage`], each as a sentence (NEWPROJ-027 to NEWPROJ-029).
#[derive(Debug, Clone, Default)]
pub(crate) struct PlaceProblems {
    /// With the project name.
    pub name: Option<String>,
    /// With the location.
    pub location: Option<String>,
    /// With the solution name.
    pub solution_name: Option<String>,
    /// With the folder that comes of all of them.
    pub folder: Option<String>,
}

/// Where a project goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectGoal {
    /// Into a new solution.
    NewSolution,
    /// Into the open one.
    OpenSolution,
}

/// Which of the boxes that begin with what is remembered the user has changed (NEWPROJ-113).
#[derive(Debug, Clone, Copy, Default)]
struct ChangedBoxes {
    /// The location of a new solution.
    is_location_changed: bool,
    /// The box for the same directory.
    is_same_directory_changed: bool,
}

/// Where the project name comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Naming {
    /// Its number is still sought: this is the name without it.
    Suggesting(String),
    /// It was suggested: this is the name without its number.
    Suggested(String),
    /// The user has typed it.
    Typed,
}

impl PlacePage {
    /// Creates the page of a dialog that opens for `purpose` over `open_solution`. A new solution begins at the last one of `remembered`, or in
    /// `projects_folder`.
    pub(crate) fn new(purpose: &DialogPurpose, open_solution: Option<PathBuf>, remembered: &RememberedPlaces, projects_folder: Option<&Path>) -> Self {
        let first = remembered.locations().first().cloned();
        let is_for_open_solution = purpose.is_for_open_solution();
        Self {
            is_goal_free: !is_for_open_solution && open_solution.is_some(),
            open_solution,
            solution_folder: purpose.solution_folder().map(str::to_owned),
            goal: if is_for_open_solution { ProjectGoal::OpenSolution } else { ProjectGoal::NewSolution },
            kind: None,
            name: String::new(),
            naming: Naming::Suggested(String::new()),
            solution_name: None,
            new_location: first.or_else(|| projects_folder.map(text_of)).unwrap_or_default(),
            open_location: None,
            locations: remembered.locations().to_vec(),
            is_same_directory: remembered.is_same_directory(),
            changed: ChangedBoxes::default(),
            problems: PlaceProblems::default(),
            wanted: None,
            has_answer: false,
        }
    }

    /// Takes over that `row` was chosen on the first page. Another kind suggests another name, unless the user has typed one (NEWPROJ-038).
    pub(crate) fn set_kind(&mut self, row: &KindRow) {
        if self.kind.as_ref() == Some(&row.name) {
            return;
        }
        self.kind = Some(row.name.clone());
        if self.naming != Naming::Typed {
            let base = base_name(row.kind.suggested_name.as_deref());
            self.name = format!("{base}1");
            self.naming = Naming::Suggesting(base);
        }
    }

    /// Takes over what is `remembered` now, as far as the user has not changed it, and returns whether that changed something in the boxes (NEWPROJ-113).
    pub(crate) fn follow_remembered(&mut self, remembered: &RememberedPlaces) -> bool {
        remembered.locations().clone_into(&mut self.locations);
        let last = remembered.locations().first().filter(|last| !self.changed.is_location_changed && **last != self.new_location);
        let is_other_location = last.is_some();
        if let Some(last) = last {
            self.new_location.clone_from(last);
            self.seek_name_again();
        }
        let is_other_directory = !self.changed.is_same_directory_changed && self.is_same_directory != remembered.is_same_directory();
        if is_other_directory {
            self.is_same_directory = remembered.is_same_directory();
        }
        is_other_location || is_other_directory
    }

    /// Returns the file of the solution that is open, if one is.
    pub(crate) fn open_solution(&self) -> Option<&Path> {
        self.open_solution.as_deref()
    }

    /// Takes over that `solution` is open now, or none. A project that was to go to another one goes to a new solution then (NEWPROJ-108).
    pub(crate) fn set_open_solution(&mut self, solution: Option<PathBuf>) {
        self.is_goal_free = solution.is_some();
        self.open_solution = solution;
        self.open_location = None;
        self.goal = ProjectGoal::NewSolution;
        self.seek_name_again();
    }

    /// Returns where the project goes.
    pub(crate) const fn goal(&self) -> ProjectGoal {
        self.goal
    }

    /// Returns whether the user chooses between a new solution and the open one (NEWPROJ-024).
    pub(crate) const fn is_goal_free(&self) -> bool {
        self.is_goal_free
    }

    /// Lets the project go to `goal`.
    ///
    /// # Errors
    ///
    /// Returns that there is nothing to choose.
    pub(crate) fn set_goal(&mut self, goal: ProjectGoal) -> Result<(), String> {
        if !self.is_goal_free {
            return Err("There is no choice between a new solution and the open one here.".to_owned());
        }
        if self.goal != goal {
            self.goal = goal;
            self.seek_name_again();
        }
        Ok(())
    }

    /// Returns the project name.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Names the project `name`, as the user types it.
    pub(crate) fn set_name(&mut self, name: &str) {
        name.clone_into(&mut self.name);
        self.naming = Naming::Typed;
    }

    /// Returns the name of the solution, or `None` when the page does not show it. The open one keeps its name.
    pub(crate) fn solution_name(&self) -> Option<String> {
        match self.goal {
            ProjectGoal::NewSolution => Some(self.solution_name.as_ref().filter(|_| !self.is_same_directory).unwrap_or(&self.name).clone()),
            ProjectGoal::OpenSolution if self.is_goal_free => self.open_solution.as_deref()?.file_stem().map(|stem| stem.to_string_lossy().into_owned()),
            ProjectGoal::OpenSolution => None,
        }
    }

    /// Returns whether the user can type a name for the solution.
    pub(crate) fn can_name_solution(&self) -> bool {
        self.goal == ProjectGoal::NewSolution && !self.is_same_directory
    }

    /// Names the new solution `name`, which no longer follows the project then (NEWPROJ-022).
    ///
    /// # Errors
    ///
    /// Returns why it has no name of its own.
    pub(crate) fn set_solution_name(&mut self, name: &str) -> Result<(), String> {
        if !self.can_name_solution() {
            let is_new = self.goal == ProjectGoal::NewSolution;
            return Err(if is_new { "A solution in the directory of its project has the project's name." } else { NO_NEW_SOLUTION }.to_owned());
        }
        self.solution_name = Some(name.to_owned());
        Ok(())
    }

    /// Returns the location.
    pub(crate) fn location(&self) -> String {
        match self.goal {
            ProjectGoal::NewSolution => self.new_location.clone(),
            ProjectGoal::OpenSolution => self.open_location.clone().or_else(|| self.solution_directory().map(text_of)).unwrap_or_default(),
        }
    }

    /// Makes `location` the location.
    pub(crate) fn set_location(&mut self, location: &str) {
        if self.location() == location {
            return;
        }
        match self.goal {
            ProjectGoal::NewSolution => {
                location.clone_into(&mut self.new_location);
                self.changed.is_location_changed = true;
            }
            ProjectGoal::OpenSolution => self.open_location = Some(location.to_owned()),
        }
        self.seek_name_again();
    }

    /// Returns the locations used before, the last one first.
    pub(crate) fn locations(&self) -> &[String] {
        &self.locations
    }

    /// Returns whether the new solution and the project go into the same directory, or `None` when the page does not ask that.
    pub(crate) fn is_same_directory(&self) -> Option<bool> {
        (self.goal == ProjectGoal::NewSolution).then_some(self.is_same_directory)
    }

    /// Lets the new solution and the project go into the same directory, or not. The solution is called as the project again (NEWPROJ-022).
    ///
    /// # Errors
    ///
    /// Returns that there is no new solution.
    pub(crate) fn set_same_directory(&mut self, is_same_directory: bool) -> Result<(), String> {
        if self.goal == ProjectGoal::OpenSolution {
            return Err(NO_NEW_SOLUTION.to_owned());
        }
        if self.is_same_directory != is_same_directory {
            self.is_same_directory = is_same_directory;
            self.changed.is_same_directory_changed = true;
            self.solution_name = None;
        }
        Ok(())
    }

    /// Returns what is wrong.
    pub(crate) const fn problems(&self) -> &PlaceProblems {
        &self.problems
    }

    /// Returns the folder of the project with a separator at its end, or `None` while something is wrong with a name or the location (NEWPROJ-023).
    pub(crate) fn folder(&self) -> Option<String> {
        let wanted = self.wanted.as_ref().filter(|_| self.problems.location.is_none())?;
        Some(format!("{}{MAIN_SEPARATOR}", wanted.project_folder.display()))
    }

    /// Returns what is to be created, without a framework and options, unless something is wrong as far as that is known without the disk.
    pub(crate) const fn wanted(&self) -> Option<&WantedCreation> {
        self.wanted.as_ref()
    }

    /// Returns whether nothing is wrong, also as far as the disk goes.
    pub(crate) fn is_right(&self) -> bool {
        self.wanted.is_some() && self.has_answer && self.problems.location.is_none() && self.problems.folder.is_none() && self.question().is_none()
    }

    /// Returns what the disk has to be asked, until it has answered.
    pub(crate) fn question(&self) -> Option<PlaceQuestion> {
        if matches!(self.naming, Naming::Suggesting(_)) {
            return self.plain_location().ok().map(PlaceQuestion::TakenNames);
        }
        self.wanted.clone().filter(|_| !self.has_answer).map(|wanted| PlaceQuestion::Ground(Box::new(wanted)))
    }

    /// Looks at everything again as far as that goes without the disk, with `open` as the solution that is open.
    pub(crate) fn check(&mut self, open: Option<&SolutionFile>) {
        self.has_answer = false;
        if self.plain_location().is_err()
            && let Naming::Suggesting(base) = &self.naming
        {
            // There is no folder to look for a free number in.
            self.naming = Naming::Suggested(base.clone());
        }
        let is_new = self.goal == ProjectGoal::NewSolution;
        self.problems = PlaceProblems {
            name: usable_name(&self.name, "project").err(),
            location: self.plain_location().err(),
            solution_name: self.solution_name().filter(|_| is_new).and_then(|name| usable_name(&name, "solution").err()),
            folder: None,
        };
        self.wanted = None;
        if self.problems.name.is_some() || self.problems.location.is_some() || self.problems.solution_name.is_some() {
            return;
        }
        match WantedCreation::of(&self.arguments(), self.solution_file()) {
            Ok(wanted) => match open.filter(|_| !is_new).map_or(Ok(()), |solution| wanted.check_place_in(solution)) {
                Ok(()) => self.wanted = Some(WantedCreation { group: self.kind.as_ref().and_then(|name| name.group.clone()), ..wanted }),
                // Another name is on its way.
                Err(_) if matches!(self.naming, Naming::Suggesting(_)) => {}
                Err(reason) => self.problems.name = Some(reason),
            },
            // With names that can be used only the length of the whole path is left.
            Err(reason) => self.problems.location = Some(reason),
        }
    }

    /// Takes over the `answer` of the disk to the last [`Self::question`], with `open` as the solution that is open.
    pub(crate) fn take_answer(&mut self, answer: PlaceAnswer, open: Option<&SolutionFile>) {
        match answer {
            PlaceAnswer::TakenNames(taken) => {
                let Naming::Suggesting(base) = &self.naming else { return };
                let Ok(location) = self.plain_location() else { return };
                let solution = open.filter(|_| self.goal == ProjectGoal::OpenSolution);
                let is_free = |name: &String| !taken.contains(&location.join(name)) && solution.is_none_or(|file| is_name_free(file, &location, name));
                let free = (1..=u64::MAX).map(|number| format!("{base}{number}")).find(is_free);
                self.name = free.unwrap_or_else(|| base.clone());
                self.naming = Naming::Suggested(base.clone());
                self.check(open);
            }
            PlaceAnswer::Free => self.has_answer = true,
            PlaceAnswer::NoRoot => {
                self.has_answer = true;
                self.problems.location = Some("The drive or the share of this location is not there.".to_owned());
            }
            PlaceAnswer::InTheWay(reason) => {
                self.has_answer = true;
                self.problems.folder = Some(reason);
            }
        }
    }

    /// Has the number of a suggested name sought again, since other names can be taken now. A name that the user has typed stays (NEWPROJ-106).
    fn seek_name_again(&mut self) {
        // Before a kind was chosen there is no name.
        if let Naming::Suggested(base) = &self.naming
            && self.kind.is_some()
        {
            self.naming = Naming::Suggesting(base.clone());
        }
    }

    /// Returns the parameters with which the commands that create say the same as this page (NEWPROJ-089).
    fn arguments(&self) -> CommandArguments {
        let kind = self.kind.as_ref();
        let named = CommandArguments::default()
            .with("kind", kind.map_or_default(|name| name.kind.clone()))
            .with("name", self.name.clone())
            .with("location", self.location());
        let of_language = kind.and_then(|name| name.language.clone()).into_iter().fold(named, |known, language| known.with("language", language));
        match self.goal {
            ProjectGoal::NewSolution => {
                let of_solution = of_language.with("solutionName", self.solution_name().unwrap_or_default());
                of_solution.with("sameDirectory", if self.is_same_directory { "true" } else { "false" })
            }
            ProjectGoal::OpenSolution => self.solution_folder.iter().fold(of_language, |known, folder| known.with("folder", folder.clone())),
        }
    }

    /// Returns the location as a folder.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with it.
    fn plain_location(&self) -> Result<PathBuf, String> {
        let text = self.location();
        if text.trim().is_empty() {
            return Err("The location is missing.".to_owned());
        }
        let place = plain_folder(&text, None).ok_or("The location has to be a full path, and one of a folder.")?;
        check_folder_names(&place, self.solution_file().and_then(Path::parent))?;
        Ok(place)
    }

    /// Returns the file of the solution that the project goes into, if that one is open.
    fn solution_file(&self) -> Option<&Path> {
        self.open_solution().filter(|_| self.goal == ProjectGoal::OpenSolution)
    }

    /// Returns the folder of the open solution.
    fn solution_directory(&self) -> Option<&Path> {
        self.open_solution().and_then(Path::parent)
    }
}

impl ProjectGoal {
    /// Both, in the order of the list.
    pub(crate) const ALL: [Self; 2] = [Self::NewSolution, Self::OpenSolution];

    /// Returns what the commands and states call it.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::NewSolution => "new",
            Self::OpenSolution => "open",
        }
    }

    /// Returns its row in the list.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::NewSolution => "Create new solution",
            Self::OpenSolution => "Add to solution",
        }
    }
}

/// Returns `suggested`, the name that a kind suggests, without the number at its end, or a general one when nothing usable is left (NEWPROJ-021).
fn base_name(suggested: Option<&str>) -> String {
    let base = suggested.unwrap_or_default().trim().trim_end_matches(|character: char| character.is_ascii_digit());
    usable_name(base, "project").unwrap_or_else(|_| GENERAL_NAME.to_owned())
}

/// Returns `path` as text.
fn text_of(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
#[path = "../tests/unit/place_page.rs"]
mod tests;
