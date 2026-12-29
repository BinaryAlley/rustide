//! The [`StartupPage`] type.

use std::{
    collections::{HashMap, HashSet},
    mem,
    path::{Path, PathBuf},
};

use rustide_user_interface::FileKey;
use rustide_workspace::{LaunchAction, LaunchProfile, LaunchProfileChange, LaunchProfileKey, LaunchProfiles, LaunchProject};

use crate::startup_candidate::StartupCandidate;

/// Which of the three ways to say what is started is on in the page (REFS-041).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageChoice {
    /// The project of the item selected in the tree.
    CurrentSelection,
    /// One project.
    Single,
    /// The selected launch profile.
    Multiple,
}

/// Where a row of the table goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowDirection {
    /// One place up.
    Up,
    /// One place down.
    Down,
}

/// What the page says is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PageStart {
    /// Which way is on.
    pub choice: PageChoice,
    /// The single startup project, if there is one.
    pub project: Option<PathBuf>,
    /// The selected launch profile, if there is one.
    pub profile: Option<LaunchProfileKey>,
}

/// What the files hold, as far as the page needs it.
#[derive(Debug, Clone, Default)]
pub(crate) struct PageFiles {
    /// Whether they were read once.
    pub is_read: bool,
    /// The profiles, those of the shared file first.
    pub profiles: Vec<LaunchProfile>,
    /// Whether the shared file cannot be read now.
    pub is_shared_broken: bool,
    /// Whether the user's own file cannot be read now.
    pub is_own_broken: bool,
}

/// A row of the table: a project of the solution and how the profile starts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PageRow {
    /// The place of the project among [`StartupPage::projects`].
    pub project: usize,
    /// How it is started, or `None` when it is not.
    pub action: Option<LaunchAction>,
}

/// A profile as the page has it.
#[derive(Debug, Clone)]
pub(crate) struct PageProfile {
    /// Its name and its file.
    pub key: LaunchProfileKey,
    /// Whether nothing can choose or change it, because one before it has its name (REFS-063).
    pub is_duplicate: bool,
    /// Whether it is in a file already.
    pub is_saved: bool,
    /// What it starts, also projects that the solution does not have.
    pub projects: Vec<LaunchProject>,
    /// Its table, made when it is selected for the first time.
    pub rows: Option<Vec<PageRow>>,
}

/// The draft of the page "Configure Startup Projects" (REFS-066). It keeps what was done as a list of changes, which are made to the files as they are when the
/// page is written (REFS-067). Nothing here writes or starts anything.
#[derive(Debug)]
pub(crate) struct StartupPage {
    /// Which way to say what is started is on.
    choice: PageChoice,
    /// The single startup project.
    single: Option<PathBuf>,
    /// The profiles, those of the shared file first.
    profiles: Vec<PageProfile>,
    /// The place of the selected profile.
    selected: Option<usize>,
    /// The project whose row is selected.
    selected_project: Option<PathBuf>,
    /// What stands in the box while the selected profile is renamed.
    renaming: Option<String>,
    /// The projects of the solution, in its order.
    projects: Vec<StartupCandidate>,
    /// Their places by file.
    places: HashMap<FileKey, usize>,
    /// Whether the files were read, and which are broken. Their profiles are in `profiles`.
    files: PageFiles,
    /// What was done, in order.
    changes: Vec<LaunchProfileChange>,
    /// Whether a profile was deleted that is in a file.
    deletes_saved: bool,
    /// What was started when the page was opened or written last.
    before: PageStart,
    /// Why the page was not written, as a sentence.
    message: Option<String>,
    /// The number of the change that writes the page, and whether the page closes after it.
    writing: Option<(u64, bool)>,
}

impl StartupPage {
    /// Creates the draft of a page that shows `files` and the `projects` of the solution, of which `start` is started.
    pub(crate) fn new(start: PageStart, files: PageFiles, projects: &[StartupCandidate]) -> Self {
        let mut page = Self {
            choice: start.choice,
            single: start.project.clone(),
            profiles: Vec::new(),
            selected: None,
            selected_project: None,
            renaming: None,
            projects: Vec::new(),
            places: HashMap::new(),
            files: PageFiles::default(),
            changes: Vec::new(),
            deletes_saved: false,
            before: start,
            message: None,
            writing: None,
        };
        page.take_projects(projects);
        let wanted = page.before.profile.clone();
        page.show_files(files, wanted.as_ref());
        page.before.profile = page.selected_profile().map(|profile| profile.key.clone());
        page
    }

    /// Returns the page as it goes on after it was written: with what the `files` hold now and nothing changed, and with the same row selected.
    pub(crate) fn written(self, start: PageStart, files: PageFiles) -> Self {
        Self { selected_project: self.selected_project, ..Self::new(start, files, &self.projects) }
    }

    /// Returns which way to say what is started is on.
    pub(crate) const fn choice(&self) -> PageChoice {
        self.choice
    }

    /// Returns the single startup project, if the solution has one.
    pub(crate) fn single_project(&self) -> Option<&StartupCandidate> {
        self.single.as_deref().and_then(|path| self.project_at(path))
    }

    /// Returns why the page was not written, as a sentence, if so.
    pub(crate) fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// Says why the page was not written, or forgets it.
    pub(crate) fn set_message(&mut self, message: Option<String>) {
        self.message = message;
    }

    /// Returns whether the page is being written.
    pub(crate) const fn is_writing(&self) -> bool {
        self.writing.is_some()
    }

    /// Notes that the change `number` writes the page, which closes after it if `closes` says so.
    pub(crate) const fn begin_writing(&mut self, number: u64, closes: bool) {
        self.writing = Some((number, closes));
    }

    /// Ends the writing if the change `number` is what writes the page, and returns whether the page closes after it then.
    pub(crate) fn end_writing(&mut self, number: u64) -> Option<bool> {
        self.writing.take_if(|(writing, _)| *writing == number).map(|(_, closes)| closes)
    }

    /// Returns the projects of the solution, in its order.
    pub(crate) fn projects(&self) -> &[StartupCandidate] {
        &self.projects
    }

    /// Returns the profiles, those of the shared file first.
    pub(crate) fn profiles(&self) -> &[PageProfile] {
        &self.profiles
    }

    /// Returns the place of the selected profile.
    pub(crate) const fn selected_place(&self) -> Option<usize> {
        self.selected
    }

    /// Returns the selected profile.
    pub(crate) fn selected_profile(&self) -> Option<&PageProfile> {
        self.selected.and_then(|place| self.profiles.get(place))
    }

    /// Returns the table of the selected profile, empty without one.
    pub(crate) fn rows(&self) -> &[PageRow] {
        self.selected_profile().and_then(|profile| profile.rows.as_deref()).unwrap_or_default()
    }

    /// Returns the project of `row`.
    pub(crate) fn project_of(&self, row: PageRow) -> Option<&StartupCandidate> {
        self.projects.get(row.project)
    }

    /// Returns the place of the selected row in the table.
    pub(crate) fn selected_row(&self) -> Option<usize> {
        let project = self.place_of(self.selected_project.as_deref()?)?;
        self.rows().iter().position(|row| row.project == project)
    }

    /// Returns what stands in the box while the selected profile is renamed.
    pub(crate) fn renaming(&self) -> Option<&str> {
        self.renaming.as_deref()
    }

    /// Returns why the profile cannot have the name that stands in the box, as a sentence, if so (REFS-063).
    pub(crate) fn renaming_problem(&self) -> Option<String> {
        self.name_problem(self.renaming.as_deref()?)
    }

    /// Returns whether anything of `profile` can be changed (REFS-069).
    pub(crate) const fn can_change(&self, profile: &PageProfile) -> bool {
        !profile.is_duplicate && !self.is_broken(profile.key.is_shared)
    }

    /// Returns whether the parts of "Multiple startup projects" can change the selected profile now.
    pub(crate) fn can_change_selected(&self) -> bool {
        self.choice == PageChoice::Multiple && self.selected_profile().is_some_and(|profile| self.can_change(profile))
    }

    /// Returns whether a profile can be added now.
    pub(crate) fn can_add(&self) -> bool {
        self.choice == PageChoice::Multiple && self.files.is_read && !self.files.is_own_broken
    }

    /// Returns whether the selected row can go in `direction`.
    pub(crate) fn can_move(&self, direction: RowDirection) -> bool {
        self.can_change_selected() && self.selected_row().and_then(|row| self.neighbor(row, direction)).is_some()
    }

    /// Returns whether anything was changed in the page.
    pub(crate) fn has_changes(&self) -> bool {
        !self.changes.is_empty() || self.is_start_changed() || self.renaming.as_ref().is_some_and(|text| !self.is_name_of_selected(text))
    }

    /// Returns whether something else is started once the page is written.
    pub(crate) fn is_start_changed(&self) -> bool {
        let is_profile_changed = self.choice == PageChoice::Multiple && self.selected_profile().map(|profile| &profile.key) != self.before.profile.as_ref();
        self.choice != self.before.choice || self.is_single_changed() || is_profile_changed
    }

    /// Returns whether another single startup project was chosen.
    pub(crate) fn is_single_changed(&self) -> bool {
        self.single != self.before.project
    }

    /// Returns what is started once the page is written.
    pub(crate) fn start(&self) -> PageStart {
        PageStart { choice: self.choice, project: self.single.clone(), profile: self.selected_profile().map(|profile| profile.key.clone()) }
    }

    /// Returns the changes of the files, in order.
    pub(crate) fn changes(&self) -> &[LaunchProfileChange] {
        &self.changes
    }

    /// Returns whether writing the page deletes a profile that is in a file.
    pub(crate) const fn deletes_saved(&self) -> bool {
        self.deletes_saved
    }

    /// Returns why the page cannot be written as it is, as a sentence, if so (REFS-069).
    pub(crate) fn problem(&self) -> Option<String> {
        if self.writing.is_some() {
            return Some("The launch profiles are being written.".to_owned());
        }
        if self.choice == PageChoice::Multiple && self.selected.is_none() {
            return Some("There is no launch profile to start. Add one, or choose a single startup project.".to_owned());
        }
        self.renaming_problem()
    }

    /// Takes the `projects` that the solution has now. The rows of those that stay keep their places and actions.
    pub(crate) fn take_projects(&mut self, projects: &[StartupCandidate]) {
        if self.projects == projects {
            return;
        }
        let before = mem::replace(&mut self.projects, projects.to_vec());
        self.places = projects.iter().enumerate().map(|(place, project)| (FileKey::of(&project.path), place)).collect();
        for profile in &mut self.profiles {
            let Some(rows) = profile.rows.take() else { continue };
            let kept = rows.iter().filter_map(|row| {
                let path = &before.get(row.project)?.path;
                self.places.get(&FileKey::of(path)).map(|place| PageRow { project: *place, action: row.action })
            });
            profile.rows = Some(completed(kept.collect(), &profile.projects, &self.places));
        }
    }

    /// Takes what the `files` hold now, of which `start` is started. As long as something was changed in the page, only which of the files are broken is taken
    /// (REFS-066).
    pub(crate) fn take_files(&mut self, start: PageStart, files: PageFiles) {
        let is_touched = self.has_changes() || self.writing.is_some() || self.renaming.is_some();
        if is_touched && self.files.is_read {
            self.files = PageFiles { profiles: Vec::new(), ..files };
            return;
        }
        let shown = self.selected_profile().map(|profile| profile.key.clone());
        let selected = if start.choice == PageChoice::Multiple { start.profile.clone() } else { shown.or_else(|| start.profile.clone()) };
        // Before the first reading no profile can have been changed, but the single project can: that stays.
        if !is_touched {
            self.choice = start.choice;
            self.single.clone_from(&start.project);
            self.before = start;
        }
        self.show_files(files, selected.as_ref());
        self.before.profile = self.selected_profile().map(|profile| profile.key.clone());
    }

    /// Turns the way `choice` on. With several startup projects and no profile there is a first one then (REFS-043).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why no first profile can be made. The choice stays as it was then.
    pub(crate) fn choose(&mut self, choice: PageChoice) -> Result<(), String> {
        self.take_typed_name()?;
        let before = mem::replace(&mut self.choice, choice);
        if choice == PageChoice::Multiple && self.selected.is_none() {
            self.add_new().inspect_err(|_| self.choice = before)?;
        }
        Ok(())
    }

    /// Chooses the project at `path` as the single one.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot be.
    pub(crate) fn choose_single(&mut self, path: &Path) -> Result<(), String> {
        if self.choice != PageChoice::Single {
            return Err("\"Single startup project\" is not chosen in the page.".to_owned());
        }
        self.single = Some(self.known_project(path)?.path.clone());
        Ok(())
    }

    /// Selects the profile called `name`, in the file that `is_shared` says, if it says one.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot be selected.
    pub(crate) fn select_profile(&mut self, name: &str, is_shared: Option<bool>) -> Result<(), String> {
        self.check_multiple()?;
        self.take_typed_name()?;
        let is_meant =
            |profile: &PageProfile| !profile.is_duplicate && profile.key.name == name && is_shared.is_none_or(|wanted| wanted == profile.key.is_shared);
        let mut found = self.profiles.iter().enumerate().filter(|(_, profile)| is_meant(profile)).map(|(place, _)| place);
        let place = found.next().ok_or_else(|| format!("There is no launch profile \"{name}\" that can be selected."))?;
        if found.next().is_some() {
            return Err(format!("There are two launch profiles \"{name}\". Say with \"shared\" which one is meant."));
        }
        self.select_place(Some(place));
        Ok(())
    }

    /// Adds a profile that starts nothing, and selects it.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why none can be added.
    pub(crate) fn add_new(&mut self) -> Result<(), String> {
        self.check_multiple()?;
        self.take_typed_name()?;
        if !self.files.is_read {
            return Err("The launch profiles are still being read.".to_owned());
        }
        self.check_not_broken(false)?;
        let name = LaunchProfiles::free_name(None, &self.names_but(None));
        self.changes.push(LaunchProfileChange::Create { name: Some(name.clone()), is_shared: false });
        self.insert(PageProfile { key: LaunchProfileKey { name, is_shared: false }, is_duplicate: false, is_saved: false, projects: Vec::new(), rows: None });
        Ok(())
    }

    /// Adds a copy of the selected profile to its file, and selects it.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot be copied.
    pub(crate) fn copy_selected(&mut self) -> Result<(), String> {
        self.take_typed_name()?;
        let original = self.changeable()?.clone();
        let name = LaunchProfiles::free_name(Some(&original.key.name), &self.names_but(None));
        self.changes.push(LaunchProfileChange::Copy { profile: original.key.clone(), name: Some(name.clone()) });
        let key = LaunchProfileKey { name, is_shared: original.key.is_shared };
        self.insert(PageProfile { key, is_saved: false, ..original });
        Ok(())
    }

    /// Deletes the selected profile, and selects the one that takes its place.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot be deleted.
    pub(crate) fn delete_selected(&mut self) -> Result<(), String> {
        let (key, is_saved) = self.changeable().map(|profile| (profile.key.clone(), profile.is_saved))?;
        self.renaming = None;
        let place = self.selected.unwrap_or_default();
        self.profiles.remove(place);
        self.changes.push(LaunchProfileChange::Delete { profile: key });
        self.deletes_saved |= is_saved;
        self.mark_duplicates();
        let is_choosable = |index: &usize| self.profiles.get(*index).is_some_and(|profile| !profile.is_duplicate);
        let next = (place..self.profiles.len()).find(is_choosable).or_else(|| (0..place).rev().find(is_choosable));
        self.select_place(next);
        Ok(())
    }

    /// Moves the selected profile to the file that is shared, or to the user's own.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot be moved.
    pub(crate) fn share_selected(&mut self, is_shared: bool) -> Result<(), String> {
        self.take_typed_name()?;
        let key = self.changeable()?.key.clone();
        if key.is_shared == is_shared {
            return Ok(());
        }
        self.check_not_broken(is_shared)?;
        let there: Vec<String> = self.profiles.iter().filter(|profile| profile.key.is_shared == is_shared).map(|profile| profile.key.name.clone()).collect();
        LaunchProfiles::check_name(&key.name, &there).map_err(|error| sentence(&error.to_string()))?;
        let mut profile = self.profiles.remove(self.selected.unwrap_or_default());
        profile.key.is_shared = is_shared;
        self.changes.push(LaunchProfileChange::Share { profile: key, is_shared });
        self.insert(profile);
        Ok(())
    }

    /// Begins to rename the selected profile, with its name in the box.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot be renamed.
    pub(crate) fn begin_renaming(&mut self) -> Result<(), String> {
        let name = self.changeable()?.key.name.clone();
        if self.renaming.is_none() {
            self.renaming = Some(name);
        }
        Ok(())
    }

    /// Takes `text` as what stands in the box.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that no profile is being renamed.
    pub(crate) fn type_name(&mut self, text: &str) -> Result<(), String> {
        let renaming = self.renaming.as_mut().ok_or_else(|| "No launch profile is being renamed.".to_owned())?;
        text.clone_into(renaming);
        Ok(())
    }

    /// Gives the renaming up.
    pub(crate) fn give_renaming_up(&mut self) {
        self.renaming = None;
    }

    /// Gives the selected profile the name in the box, if it is being renamed.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot have the name. The box stays open then.
    pub(crate) fn take_typed_name(&mut self) -> Result<(), String> {
        let Some(name) = self.renaming.clone() else { return Ok(()) };
        self.rename_selected(&name)?;
        self.renaming = None;
        Ok(())
    }

    /// Gives the selected profile the name `name`.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot have it.
    pub(crate) fn rename_selected(&mut self, name: &str) -> Result<(), String> {
        let key = self.changeable()?.key.clone();
        if key.name == name {
            return Ok(());
        }
        if let Some(problem) = self.name_problem(name) {
            return Err(problem);
        }
        if let Some(profile) = self.selected.and_then(|place| self.profiles.get_mut(place)) {
            name.clone_into(&mut profile.key.name);
        }
        self.changes.push(LaunchProfileChange::Rename { profile: key, new_name: name.to_owned() });
        self.mark_duplicates();
        Ok(())
    }

    /// Selects the row of the project at `path`.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot be selected.
    pub(crate) fn select_row(&mut self, path: &Path) -> Result<(), String> {
        self.check_multiple()?;
        self.selected_project = Some(self.known_project(path)?.path.clone());
        Ok(())
    }

    /// Says how the selected profile starts the project at `path`, or the one whose row is selected. The row stays where it is (REFS-068).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot be said.
    pub(crate) fn set_action(&mut self, path: Option<&Path>, action: Option<LaunchAction>) -> Result<(), String> {
        let profile = self.changeable()?.key.clone();
        let wanted = path.or(self.selected_project.as_deref()).ok_or_else(|| "No project is selected in the table.".to_owned())?;
        let project = self.known_project(wanted)?.path.clone();
        let place = self.place_of(&project);
        let Some(row) = self.rows_mut().iter_mut().find(|row| Some(row.project) == place) else { return Ok(()) };
        let before = mem::replace(&mut row.action, action);
        if before == action {
            return Ok(());
        }
        if let Some(changed) = self.selected.and_then(|selected| self.profiles.get_mut(selected)) {
            let file = FileKey::of(&project);
            changed.projects.retain(|known| FileKey::of(&known.path) != file);
            changed.projects.extend(action.map(|action| LaunchProject { path: project.clone(), action }));
        }
        self.changes.push(LaunchProfileChange::SetAction { profile, project, action });
        if before.is_none() {
            self.note_order();
        }
        Ok(())
    }

    /// Moves the selected row by one place.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot be moved.
    pub(crate) fn move_row(&mut self, direction: RowDirection) -> Result<(), String> {
        self.changeable()?;
        let row = self.selected_row().ok_or_else(|| "No project is selected in the table.".to_owned())?;
        let other = self.neighbor(row, direction).ok_or_else(|| "The project cannot be moved further.".to_owned())?;
        let rows = self.rows_mut();
        rows.swap(row, other);
        let are_both_started = [row, other].into_iter().all(|place| rows.get(place).is_some_and(|moved| moved.action.is_some()));
        if are_both_started {
            self.note_order();
        }
        Ok(())
    }

    /// Returns the project of the solution at `path`.
    fn project_at(&self, path: &Path) -> Option<&StartupCandidate> {
        self.place_of(path).and_then(|place| self.projects.get(place))
    }

    /// Returns the place of the project at `path` in the solution.
    fn place_of(&self, path: &Path) -> Option<usize> {
        self.places.get(&FileKey::of(path)).copied()
    }

    /// Returns the project of the solution at `path`.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that there is none.
    fn known_project(&self, path: &Path) -> Result<&StartupCandidate, String> {
        self.project_at(path).ok_or_else(|| format!("The open solution has no project at {}.", path.display()))
    }

    /// Returns whether the file that is shared, or the user's own, cannot be read now.
    const fn is_broken(&self, is_shared: bool) -> bool {
        if is_shared { self.files.is_shared_broken } else { self.files.is_own_broken }
    }

    /// Returns the place beside `row` in `direction`, if the table has one.
    fn neighbor(&self, row: usize, direction: RowDirection) -> Option<usize> {
        let other = match direction {
            RowDirection::Up => row.checked_sub(1)?,
            RowDirection::Down => row.checked_add(1)?,
        };
        (other < self.rows().len()).then_some(other)
    }

    /// Returns whether `text` is the name of the selected profile.
    fn is_name_of_selected(&self, text: &str) -> bool {
        self.selected_profile().is_some_and(|profile| profile.key.name == text)
    }

    /// Returns why the selected profile cannot have the name `name`, as a sentence, if so.
    fn name_problem(&self, name: &str) -> Option<String> {
        if self.is_name_of_selected(name) {
            return None;
        }
        LaunchProfiles::check_name(name, &self.names_but(self.selected)).err().map(|error| sentence(&error.to_string()))
    }

    /// Returns the names of all profiles but the one at `place`.
    fn names_but(&self, place: Option<usize>) -> Vec<String> {
        self.profiles.iter().enumerate().filter(|(index, _)| Some(*index) != place).map(|(_, profile)| profile.key.name.clone()).collect()
    }

    /// Checks that "Multiple startup projects" is chosen, without which its parts are disabled (REFS-041).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that it is not.
    fn check_multiple(&self) -> Result<(), String> {
        if self.choice == PageChoice::Multiple { Ok(()) } else { Err("\"Multiple startup projects\" is not chosen in the page.".to_owned()) }
    }

    /// Checks that the file that is shared, or the user's own, can be read, without which nothing in it is changed (REFS-061).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that it cannot.
    fn check_not_broken(&self, is_shared: bool) -> Result<(), String> {
        let file = if is_shared { "shared" } else { "not shared" };
        if self.is_broken(is_shared) { Err(format!("The file with the profiles that are {file} cannot be read, so it is not changed.")) } else { Ok(()) }
    }

    /// Returns the selected profile, provided that it can be changed.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why not.
    fn changeable(&self) -> Result<&PageProfile, String> {
        self.check_multiple()?;
        let profile = self.selected_profile().ok_or_else(|| "No launch profile is selected.".to_owned())?;
        self.check_not_broken(profile.key.is_shared)?;
        Ok(profile)
    }

    /// Returns the table of the selected profile.
    fn rows_mut(&mut self) -> &mut [PageRow] {
        self.selected.and_then(|place| self.profiles.get_mut(place)).and_then(|profile| profile.rows.as_deref_mut()).unwrap_or_default()
    }

    /// Notes the order in which the selected profile starts its projects: that of its rows. Only the last order of several counts.
    fn note_order(&mut self) {
        let Some(key) = self.selected_profile().map(|profile| profile.key.clone()) else { return };
        let started = self.rows().iter().filter(|row| row.action.is_some());
        let projects: Vec<PathBuf> = started.filter_map(|row| self.projects.get(row.project)).map(|project| project.path.clone()).collect();
        if let Some(LaunchProfileChange::Order { profile, projects: noted }) = self.changes.last_mut()
            && *profile == key
        {
            *noted = projects;
        } else if projects.len() > 1 {
            self.changes.push(LaunchProfileChange::Order { profile: key, projects });
        }
    }

    /// Puts `profile` behind the others of its file, as the file gets it, and selects it.
    fn insert(&mut self, profile: PageProfile) {
        let shared_count = self.profiles.iter().filter(|known| known.key.is_shared).count();
        let place = if profile.key.is_shared { shared_count } else { self.profiles.len() };
        self.profiles.insert(place, profile);
        self.mark_duplicates();
        self.select_place(Some(place));
    }

    /// Selects the profile at `place`, and makes its table if it has none yet.
    fn select_place(&mut self, place: Option<usize>) {
        self.selected = place;
        if let Some(profile) = place.and_then(|index| self.profiles.get_mut(index))
            && profile.rows.is_none()
        {
            let mut known = HashSet::new();
            let started = profile.projects.iter().filter_map(|project| {
                let row = PageRow { project: *self.places.get(&FileKey::of(&project.path))?, action: Some(project.action) };
                known.insert(row.project).then_some(row)
            });
            profile.rows = Some(completed(started.collect(), &profile.projects, &self.places));
        }
    }

    /// Finds out which profiles have the name of one before them in the same file.
    fn mark_duplicates(&mut self) {
        let mut names = HashSet::new();
        for profile in &mut self.profiles {
            profile.is_duplicate = !names.insert(profile.key.clone());
        }
    }

    /// Shows what the `files` hold, with the profile `selected` selected, or else the first one.
    fn show_files(&mut self, files: PageFiles, selected: Option<&LaunchProfileKey>) {
        let PageFiles { is_read, profiles, is_shared_broken, is_own_broken } = files;
        self.profiles = profiles
            .into_iter()
            .map(|LaunchProfile { key, is_duplicate, projects }| PageProfile { key, is_duplicate, is_saved: true, projects, rows: None })
            .collect();
        self.files = PageFiles { is_read, profiles: Vec::new(), is_shared_broken, is_own_broken };
        let place_where = |is_meant: &dyn Fn(&PageProfile) -> bool| self.profiles.iter().position(|profile| !profile.is_duplicate && is_meant(profile));
        let place = place_where(&|profile| Some(&profile.key) == selected).or_else(|| place_where(&|_| true));
        self.select_place(place);
    }
}

/// Returns `rows` with a row for each project that has none, those of the solution being at `places`, with the action that `projects` has for it.
fn completed(mut rows: Vec<PageRow>, projects: &[LaunchProject], places: &HashMap<FileKey, usize>) -> Vec<PageRow> {
    let shown: HashSet<usize> = rows.iter().map(|row| row.project).collect();
    let actions: HashMap<usize, LaunchAction> =
        projects.iter().filter_map(|project| places.get(&FileKey::of(&project.path)).map(|place| (*place, project.action))).collect();
    let missing = (0..places.len()).filter(|place| !shown.contains(place));
    rows.extend(missing.map(|project| PageRow { project, action: actions.get(&project).copied() }));
    rows
}

/// Returns `message`, a fragment, as a sentence.
fn sentence(message: &str) -> String {
    let mut characters = message.chars();
    let first: String = characters.next().into_iter().flat_map(char::to_uppercase).collect();
    format!("{first}{}.", characters.as_str())
}

#[cfg(test)]
#[path = "../tests/unit/startup_page.rs"]
mod tests;
