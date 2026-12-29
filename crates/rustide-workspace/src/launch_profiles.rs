//! The [`LaunchProfiles`] type.

use std::{iter, path::Path};

use rustide_platform::is_same_path;

use crate::{
    LaunchAction, LaunchProfile, LaunchProfileChange, LaunchProfileKey, LaunchProfilesError, SolutionSaves,
    launch_profiles_file::{ACTION, LONGEST_NAME, LaunchProfilesFile, NAME, PATH, PROJECTS, WriteCheck, is_name, name_of},
    ordered_json::OrderedJson,
    project_references::path_between,
};

/// The name of a profile that nobody gave one (REFS-043).
const NEW_NAME: &str = "New Profile";
/// How many characters of a name are left free for the number behind it.
const ROOM_FOR_NUMBER: usize = 20;

/// The launch profiles of a solution, in the file that is shared with others and in the user's own, both beside the solution file (REFS-044).
///
/// Reading and writing block, so they run on a background thread, never on the user interface thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchProfiles {
    /// The file that is shared.
    shared: LaunchProfilesFile,
    /// The user's own file.
    own: LaunchProfilesFile,
}

/// What the two files of [`LaunchProfiles`] hold. One that is broken says nothing about the other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchProfilesRead {
    /// The profiles in the file that is shared, or why it cannot be read.
    pub shared: Result<Vec<LaunchProfile>, LaunchProfilesError>,
    /// The profiles in the user's own file, or why it cannot be read.
    pub own: Result<Vec<LaunchProfile>, LaunchProfilesError>,
}

impl LaunchProfiles {
    /// Names the files of the solution at `solution_path`, neither of which has to exist.
    pub fn of_solution(solution_path: &Path) -> Self {
        Self { shared: LaunchProfilesFile::new(solution_path, true), own: LaunchProfilesFile::new(solution_path, false) }
    }

    /// Returns whether `path` is that of one of the files.
    pub fn is_one_of_them(&self, path: &Path) -> bool {
        [&self.shared, &self.own].into_iter().any(|file| is_same_path(file.path(), path))
    }

    /// Reads both files. Nothing that is named in them is opened (REFS-061).
    pub fn read(&self) -> LaunchProfilesRead {
        LaunchProfilesRead { shared: self.shared.read(), own: self.own.read() }
    }

    /// Makes `change` to the files as they are now, writing with `saves` what `check` allows right before, and returns the key of the profile that it was
    /// about, as it is afterwards (REFS-059, REFS-062).
    ///
    /// # Errors
    ///
    /// Returns [`LaunchProfilesError`] with why the change cannot be made. Nothing is written then, except for [`LaunchProfilesError::LeftInBoth`].
    pub fn apply(
        &self,
        change: &LaunchProfileChange,
        saves: &SolutionSaves,
        check: &dyn Fn(&Path) -> Result<(), String>,
    ) -> Result<LaunchProfileKey, LaunchProfilesError> {
        match change {
            LaunchProfileChange::Create { name, is_shared } => self.create(name.as_deref(), *is_shared, saves, check),
            LaunchProfileChange::Copy { profile, name } => self.copy(profile, name.as_deref(), saves, check),
            LaunchProfileChange::Rename { profile, new_name } => self.rename(profile, new_name, saves, check),
            LaunchProfileChange::Delete { profile } => {
                let change = |entries: &mut Vec<OrderedJson>| find(entries, profile).map(|place| drop(entries.remove(place)));
                self.file(profile.is_shared).change(saves, check, change).map(|()| profile.clone())
            }
            LaunchProfileChange::Share { profile, is_shared } => self.share(profile, *is_shared, saves, check),
            LaunchProfileChange::SetAction { profile, project, action } => {
                self.change_profile(profile, saves, check, |file, entry| set_action(file, entry, project, *action))
            }
            LaunchProfileChange::Move { profile, project, position } => {
                self.change_profile(profile, saves, check, |file, entry| move_project(file, entry, project, *position))
            }
        }
    }

    /// Returns the file that is shared, or the user's own.
    const fn file(&self, is_shared: bool) -> &LaunchProfilesFile {
        if is_shared { &self.shared } else { &self.own }
    }

    /// Returns the names in the file that is shared, or in the user's own. One that cannot be read has none that count.
    fn names_in(&self, is_shared: bool) -> Vec<String> {
        self.file(is_shared).read().unwrap_or_default().into_iter().map(|profile| profile.key.name).collect()
    }

    /// Adds a profile that starts nothing.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::apply`] returns.
    fn create(&self, name: Option<&str>, is_shared: bool, saves: &SolutionSaves, check: WriteCheck<'_>) -> Result<LaunchProfileKey, LaunchProfilesError> {
        let others = self.names_in(!is_shared);
        let name = self.file(is_shared).change(saves, check, |entries| {
            let taken = names_of(entries, &others);
            let name = name.map_or_else(|| Ok(free_name(NEW_NAME, true, &taken)), |given| usable_name(given, &taken))?;
            entries.push(OrderedJson::Object(vec![(NAME.to_owned(), OrderedJson::text(&name)), (PROJECTS.to_owned(), OrderedJson::List(Vec::new()))]));
            Ok(name)
        })?;
        Ok(LaunchProfileKey { name, is_shared })
    }

    /// Adds a copy of `profile`, with everything that is in it, to the same file.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::apply`] returns.
    fn copy(
        &self,
        profile: &LaunchProfileKey,
        name: Option<&str>,
        saves: &SolutionSaves,
        check: WriteCheck<'_>,
    ) -> Result<LaunchProfileKey, LaunchProfilesError> {
        let others = self.names_in(!profile.is_shared);
        let name = self.file(profile.is_shared).change(saves, check, |entries| {
            let place = find(entries, profile)?;
            let taken = names_of(entries, &others);
            let name = name.map_or_else(|| Ok(free_name(&profile.name, false, &taken)), |given| usable_name(given, &taken))?;
            let copies: Vec<OrderedJson> = entries.get(place).cloned().into_iter().collect();
            entries.extend(copies.into_iter().map(|mut copied| {
                copied.set_field(NAME, OrderedJson::text(&name));
                copied
            }));
            Ok(name)
        })?;
        Ok(LaunchProfileKey { name, is_shared: profile.is_shared })
    }

    /// Gives `profile` the name `new_name`.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::apply`] returns.
    fn rename(
        &self,
        profile: &LaunchProfileKey,
        new_name: &str,
        saves: &SolutionSaves,
        check: WriteCheck<'_>,
    ) -> Result<LaunchProfileKey, LaunchProfilesError> {
        let others = self.names_in(!profile.is_shared);
        let name = self.file(profile.is_shared).change(saves, check, |entries| {
            let place = find(entries, profile)?;
            let mut taken = names_of(entries, &others);
            // The profile's own name is free for it, once.
            if let Some(own) = taken.iter().position(|known| *known == profile.name) {
                taken.remove(own);
            }
            let name = usable_name(new_name, &taken)?;
            if let Some(entry) = entries.get_mut(place) {
                entry.set_field(NAME, OrderedJson::text(&name));
            }
            Ok(name)
        })?;
        Ok(LaunchProfileKey { name, is_shared: profile.is_shared })
    }

    /// Moves `profile` to the file that is shared, or to the user's own, as it is. It is added there before it is taken out here, so that it is never lost.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::apply`] returns.
    fn share(
        &self,
        profile: &LaunchProfileKey,
        is_shared: bool,
        saves: &SolutionSaves,
        check: WriteCheck<'_>,
    ) -> Result<LaunchProfileKey, LaunchProfilesError> {
        let (source, target) = (self.file(profile.is_shared), self.file(is_shared));
        let shown = source.entries()?;
        let moved = find(&shown, profile).map(|place| shown.get(place).cloned())?;
        if profile.is_shared == is_shared {
            return Ok(profile.clone());
        }
        target.change(saves, check, |entries| {
            let taken = names_of(entries, &[]);
            usable_name(&profile.name, &taken)?;
            entries.extend(moved.clone());
            Ok(())
        })?;
        let taken_out = source.change(saves, check, |entries| {
            let place = find(entries, profile)?;
            if entries.get(place) != moved.as_ref() {
                return Err(LaunchProfilesError::ChangedMeanwhile);
            }
            entries.remove(place);
            Ok(())
        });
        match taken_out {
            Ok(()) => Ok(LaunchProfileKey { name: profile.name.clone(), is_shared }),
            Err(error) => Err(LaunchProfilesError::LeftInBoth { reason: error.to_string() }),
        }
    }

    /// Makes `change` to the entry of `profile` in its file.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::apply`] returns.
    fn change_profile(
        &self,
        profile: &LaunchProfileKey,
        saves: &SolutionSaves,
        check: WriteCheck<'_>,
        change: impl Fn(&LaunchProfilesFile, &mut OrderedJson) -> Result<(), LaunchProfilesError>,
    ) -> Result<LaunchProfileKey, LaunchProfilesError> {
        let file = self.file(profile.is_shared);
        file.change(saves, check, |entries| {
            let place = find(entries, profile)?;
            entries.get_mut(place).map_or(Ok(()), |entry| change(file, entry))
        })?;
        Ok(profile.clone())
    }
}

/// Returns the place of `profile` among `entries`, those of its file: the first with its name.
///
/// # Errors
///
/// Returns [`LaunchProfilesError::NoProfile`].
fn find(entries: &[OrderedJson], profile: &LaunchProfileKey) -> Result<usize, LaunchProfilesError> {
    let place = entries.iter().position(|entry| name_of(entry) == Some(profile.name.as_str()));
    place.ok_or_else(|| LaunchProfilesError::NoProfile { name: profile.name.clone() })
}

/// Returns the names of the profiles in `entries`, and `others`.
fn names_of(entries: &[OrderedJson], others: &[String]) -> Vec<String> {
    entries.iter().filter_map(name_of).map(str::to_owned).chain(others.iter().cloned()).collect()
}

/// Returns `name`, provided that a profile can have it while others have the names `taken` (REFS-063).
///
/// # Errors
///
/// Returns [`LaunchProfilesError::BadName`] and [`LaunchProfilesError::NameTaken`].
fn usable_name(name: &str, taken: &[String]) -> Result<String, LaunchProfilesError> {
    if !is_name(name) {
        return Err(LaunchProfilesError::BadName);
    }
    let lower = name.to_lowercase();
    if taken.iter().any(|known| known.to_lowercase() == lower) {
        return Err(LaunchProfilesError::NameTaken { name: name.to_owned() });
    }
    Ok(name.to_owned())
}

/// Returns `base`, if `can_be_plain`, or else `base` with the first number behind it that makes a name that none of `taken` is.
fn free_name(base: &str, can_be_plain: bool, taken: &[String]) -> String {
    let short: String = base.chars().take(LONGEST_NAME - ROOM_FOR_NUMBER).collect();
    let plain = can_be_plain.then(|| base.to_owned());
    // One of these is free, since there is one more of them than there are names.
    let numbered = (1..=taken.len().saturating_add(1)).map(|number| format!("{} ({number})", short.trim_end()));
    iter::empty().chain(plain).chain(numbered).find(|name| usable_name(name, taken).is_ok()).unwrap_or_else(|| base.to_owned())
}

/// Says in the profile `entry` of `file` that `project` is started as `action` says, or is not.
///
/// # Errors
///
/// Returns [`LaunchProfilesError::PathNotText`] and [`LaunchProfilesError::NotUnderstood`].
fn set_action(file: &LaunchProfilesFile, entry: &mut OrderedJson, project: &Path, action: Option<LaunchAction>) -> Result<(), LaunchProfilesError> {
    if entry.field(PROJECTS).is_none() {
        entry.set_field(PROJECTS, OrderedJson::List(Vec::new()));
    }
    let projects = entry.field_mut(PROJECTS).and_then(OrderedJson::as_list_mut).ok_or(LaunchProfilesError::NotUnderstood)?;
    let is_project = |value: &OrderedJson| file.project_path_of(value).is_some_and(|path| is_same_path(&path, project));
    let Some(action) = action else {
        projects.retain(|value| !is_project(value));
        return Ok(());
    };
    let word = OrderedJson::text(action.word());
    if let Some(present) = projects.iter_mut().find(|value| is_project(value)) {
        present.set_field(ACTION, word);
        return Ok(());
    }
    let path = path_between(file.folder(), project, "\\").ok_or(LaunchProfilesError::PathNotText)?;
    projects.push(OrderedJson::Object(vec![(PATH.to_owned(), OrderedJson::text(&path)), (ACTION.to_owned(), word)]));
    Ok(())
}

/// Puts `project` at the place `position`, the first being 1, among the projects that the profile `entry` of `file` starts.
///
/// # Errors
///
/// Returns [`LaunchProfilesError::NoProject`] and [`LaunchProfilesError::NoPosition`].
fn move_project(file: &LaunchProfilesFile, entry: &mut OrderedJson, project: &Path, position: usize) -> Result<(), LaunchProfilesError> {
    let started = file.projects_of(entry);
    let (from, _) = started.iter().find(|(_, known)| is_same_path(&known.path, project)).ok_or(LaunchProfilesError::NoProject)?;
    let wanted = position.checked_sub(1).and_then(|index| started.get(index));
    let (to, _) = wanted.ok_or(LaunchProfilesError::NoPosition { count: started.len() })?;
    if let Some(projects) = entry.field_mut(PROJECTS).and_then(OrderedJson::as_list_mut) {
        // Taking it out moves those behind it up, so that it ends behind the one at the place when it moves down, and before it when it moves up.
        let moved = projects.remove(*from);
        projects.insert(*to, moved);
    }
    Ok(())
}
