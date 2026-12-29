//! The [`LaunchProfiles`] type.

use std::{
    collections::HashMap,
    iter,
    path::{Path, PathBuf},
};

use rustide_platform::is_same_path;

use crate::{
    FileSave, LaunchAction, LaunchProfile, LaunchProfileChange, LaunchProfileKey, LaunchProfilesError, SolutionSaves,
    launch_profiles_file::{ACTION, Content, LONGEST_NAME, LaunchProfilesFile, MOST_ATTEMPTS, NAME, PATH, PROJECTS, WriteCheck, is_name, key_of, name_of},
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
                self.file(profile.is_shared).change(saves, check, |entries| take_out(entries, profile).map(drop)).map(|()| profile.clone())
            }
            LaunchProfileChange::Share { profile, is_shared } => self.share(profile, *is_shared, saves, check),
            LaunchProfileChange::SetAction { profile, project, action } => {
                self.change_profile(profile, saves, check, |file, entry| set_action(file, entry, project, *action))
            }
            LaunchProfileChange::Move { profile, project, position } => {
                self.change_profile(profile, saves, check, |file, entry| move_project(file, entry, project, *position))
            }
            LaunchProfileChange::Order { profile, projects } => self.change_profile(profile, saves, check, |file, entry| order_projects(file, entry, projects)),
        }
    }

    /// Makes all of `changes`, each to what those before it have made, to the files as they are now, or none of them, and returns for each the key of its
    /// profile afterwards. It writes with `saves` what `check` allows right before, each file in one piece (REFS-067).
    ///
    /// # Errors
    ///
    /// Returns [`LaunchProfilesError`] with why they cannot be made. The files hold what they held then, except for [`LaunchProfilesError::HalfWritten`].
    pub fn apply_all(
        &self,
        changes: &[LaunchProfileChange],
        saves: &SolutionSaves,
        check: &dyn Fn(&Path) -> Result<(), String>,
    ) -> Result<Vec<LaunchProfileKey>, LaunchProfilesError> {
        // A profile that moves is in the file that it moves to before it is out of the other one, so that it is never lost.
        let is_shared_first = changes.iter().any(|change| matches!(change, LaunchProfileChange::Share { is_shared: true, .. }));
        for _ in 0..MOST_ATTEMPTS {
            let mut both = BothContents { shared: self.shared.content(), own: self.own.content() };
            let before = [true, false].map(|is_shared| both.entries(is_shared).cloned().ok());
            let keys = changes.iter().map(|change| self.change_contents(&mut both, change)).collect::<Result<Vec<LaunchProfileKey>, _>>()?;
            let [shared_before, own_before] = before;
            let files = [(true, &both.shared, shared_before), (false, &both.own, own_before)];
            let mut to_write: Vec<(&LaunchProfilesFile, &Content)> = files
                .into_iter()
                .filter_map(|(is_shared, content, entries_before)| {
                    let read = content.as_ref().ok()?;
                    (Some(read.entries()) != entries_before.as_ref()).then(|| (self.file(is_shared), read))
                })
                .collect();
            if !is_shared_first {
                to_write.reverse();
            }
            if write_together(&to_write, saves, check)? {
                return Ok(keys);
            }
        }
        Err(LaunchProfilesError::KeepsChanging { file: self.file(is_shared_first).name() })
    }

    /// Checks that a profile can have the name `name` while others have the names `taken` (REFS-063).
    ///
    /// # Errors
    ///
    /// Returns [`LaunchProfilesError::BadName`] and [`LaunchProfilesError::NameTaken`].
    pub fn check_name(name: &str, taken: &[String]) -> Result<(), LaunchProfilesError> {
        usable_name(name, taken).map(drop)
    }

    /// Returns the name that a copy of the profile called `original` gets, or a new profile when it is `None`, while others have the names `taken` (REFS-043,
    /// REFS-059).
    pub fn free_name(original: Option<&str>, taken: &[String]) -> String {
        free_name(original.unwrap_or(NEW_NAME), original.is_none(), taken)
    }

    /// Makes `change` to what the files hold in `both`, without writing, and returns the key of its profile afterwards.
    ///
    /// # Errors
    ///
    /// Returns why the change does not fit, or why a file that it is about cannot be read.
    fn change_contents(&self, both: &mut BothContents, change: &LaunchProfileChange) -> Result<LaunchProfileKey, LaunchProfilesError> {
        match change {
            LaunchProfileChange::Create { name, is_shared } => {
                let others = both.names(!is_shared);
                let given = add_new(both.entries(*is_shared)?, name.as_deref(), &others)?;
                Ok(LaunchProfileKey { name: given, is_shared: *is_shared })
            }
            LaunchProfileChange::Copy { profile, name } => {
                let others = both.names(!profile.is_shared);
                let given = add_copy(both.entries(profile.is_shared)?, profile, name.as_deref(), &others)?;
                Ok(LaunchProfileKey { name: given, is_shared: profile.is_shared })
            }
            LaunchProfileChange::Rename { profile, new_name } => {
                let others = both.names(!profile.is_shared);
                let renamed = give_name(both.entries(profile.is_shared)?, profile, new_name, &others);
                renamed.map(|name| LaunchProfileKey { name, is_shared: profile.is_shared })
            }
            LaunchProfileChange::Delete { profile } => take_out(both.entries(profile.is_shared)?, profile).map(|_| profile.clone()),
            LaunchProfileChange::Share { profile, is_shared } => {
                find(both.entries(profile.is_shared)?, profile)?;
                if profile.is_shared != *is_shared {
                    let taken = names_of(both.entries(*is_shared)?, &[]);
                    usable_name(&profile.name, &taken)?;
                    let moved = take_out(both.entries(profile.is_shared)?, profile)?;
                    both.entries(*is_shared)?.push(moved);
                }
                Ok(LaunchProfileKey { name: profile.name.clone(), is_shared: *is_shared })
            }
            LaunchProfileChange::SetAction { profile, project, action } => {
                self.change_entry(both, profile, |file, entry| set_action(file, entry, project, *action))
            }
            LaunchProfileChange::Move { profile, project, position } => {
                self.change_entry(both, profile, |file, entry| move_project(file, entry, project, *position))
            }
            LaunchProfileChange::Order { profile, projects } => self.change_entry(both, profile, |file, entry| order_projects(file, entry, projects)),
        }
    }

    /// Makes `change` to the entry of `profile` in `both`, without writing.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::change_contents`] returns.
    fn change_entry(
        &self,
        both: &mut BothContents,
        profile: &LaunchProfileKey,
        change: impl Fn(&LaunchProfilesFile, &mut OrderedJson) -> Result<(), LaunchProfilesError>,
    ) -> Result<LaunchProfileKey, LaunchProfilesError> {
        let entries = both.entries(profile.is_shared)?;
        let place = find(entries, profile)?;
        entries.get_mut(place).map_or(Ok(()), |entry| change(self.file(profile.is_shared), entry))?;
        Ok(profile.clone())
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
        let name = self.file(is_shared).change(saves, check, |entries| add_new(entries, name, &others))?;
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
        let name = self.file(profile.is_shared).change(saves, check, |entries| add_copy(entries, profile, name, &others))?;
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
        let name = self.file(profile.is_shared).change(saves, check, |entries| give_name(entries, profile, new_name, &others))?;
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

/// What the two files hold while changes are made to it, or why one cannot be read, which only matters to changes that are about it.
struct BothContents {
    /// The file that is shared.
    shared: Result<Content, LaunchProfilesError>,
    /// The user's own file.
    own: Result<Content, LaunchProfilesError>,
}

impl BothContents {
    /// Returns the entries of the file that is shared, or of the user's own.
    ///
    /// # Errors
    ///
    /// Returns why the file cannot be read.
    fn entries(&mut self, is_shared: bool) -> Result<&mut Vec<OrderedJson>, LaunchProfilesError> {
        let content = if is_shared { &mut self.shared } else { &mut self.own };
        content.as_mut().map(Content::entries_mut).map_err(|error| error.clone())
    }

    /// Returns the names in the file that is shared, or in the user's own. One that cannot be read has none that count.
    fn names(&mut self, is_shared: bool) -> Vec<String> {
        self.entries(is_shared).map_or_default(|entries| names_of(entries, &[]))
    }
}

/// Writes each of the files `changed` with its content, or none of them, and returns whether they are written. They are not when another program has written
/// one of them meanwhile.
///
/// # Errors
///
/// Returns why a file cannot be written. One that was written before it holds again what it held, unless it is [`LaunchProfilesError::HalfWritten`].
fn write_together(changed: &[(&LaunchProfilesFile, &Content)], saves: &SolutionSaves, check: WriteCheck<'_>) -> Result<bool, LaunchProfilesError> {
    let mut written = Vec::new();
    for (file, content) in changed {
        let failure = match file.write(content, saves, check) {
            Ok(FileSave::Saved(fingerprint)) => {
                written.push((file, content, fingerprint));
                continue;
            }
            Ok(FileSave::Changed(_)) => None,
            Err(error) => Some(error),
        };
        for (earlier, held, fingerprint) in written {
            if !earlier.put_back(held, fingerprint, saves) {
                let reason = failure.map_or_else(|| "another program has changed the other one".to_owned(), |error| error.to_string());
                return Err(LaunchProfilesError::HalfWritten { file: earlier.name(), reason });
            }
        }
        return failure.map_or(Ok(false), Err);
    }
    Ok(true)
}

/// Adds a profile that starts nothing to `entries`, while the other file has the names `others`, and returns its name.
///
/// # Errors
///
/// Returns why it cannot have the name `name`.
fn add_new(entries: &mut Vec<OrderedJson>, name: Option<&str>, others: &[String]) -> Result<String, LaunchProfilesError> {
    let taken = names_of(entries, others);
    let name = name.map_or_else(|| Ok(free_name(NEW_NAME, true, &taken)), |given| usable_name(given, &taken))?;
    entries.push(OrderedJson::Object(vec![(NAME.to_owned(), OrderedJson::text(&name)), (PROJECTS.to_owned(), OrderedJson::List(Vec::new()))]));
    Ok(name)
}

/// Adds a copy of `profile`, with everything that is in it, to `entries`, while the other file has the names `others`, and returns its name.
///
/// # Errors
///
/// Returns that `profile` is not there, or why the copy cannot have the name `name`.
fn add_copy(entries: &mut Vec<OrderedJson>, profile: &LaunchProfileKey, name: Option<&str>, others: &[String]) -> Result<String, LaunchProfilesError> {
    let place = find(entries, profile)?;
    let taken = names_of(entries, others);
    let name = name.map_or_else(|| Ok(free_name(&profile.name, false, &taken)), |given| usable_name(given, &taken))?;
    if let Some(mut copied) = entries.get(place).cloned() {
        copied.set_field(NAME, OrderedJson::text(&name));
        entries.push(copied);
    }
    Ok(name)
}

/// Gives `profile` among `entries` the name `new_name`, while the other file has the names `others`, and returns it.
///
/// # Errors
///
/// Returns that `profile` is not there, or why it cannot have the name.
fn give_name(entries: &mut [OrderedJson], profile: &LaunchProfileKey, new_name: &str, others: &[String]) -> Result<String, LaunchProfilesError> {
    let place = find(entries, profile)?;
    let mut taken = names_of(entries, others);
    // The profile's own name is free for it, once.
    if let Some(own) = taken.iter().position(|known| *known == profile.name) {
        taken.remove(own);
    }
    let name = usable_name(new_name, &taken)?;
    if let Some(entry) = entries.get_mut(place) {
        entry.set_field(NAME, OrderedJson::text(&name));
    }
    Ok(name)
}

/// Takes `profile` out of `entries` and returns it.
///
/// # Errors
///
/// Returns that it is not there.
fn take_out(entries: &mut Vec<OrderedJson>, profile: &LaunchProfileKey) -> Result<OrderedJson, LaunchProfilesError> {
    find(entries, profile).map(|place| entries.remove(place))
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

/// Puts those of `projects` that the profile `entry` of `file` starts in their order there, into the places that they have among them (REFS-068).
///
/// # Errors
///
/// Returns [`LaunchProfilesError::NotUnderstood`].
fn order_projects(file: &LaunchProfilesFile, entry: &mut OrderedJson, projects: &[PathBuf]) -> Result<(), LaunchProfilesError> {
    let ranks: HashMap<Vec<String>, usize> = projects.iter().enumerate().map(|(rank, path)| (key_of(path), rank)).collect();
    let started = file.projects_of(entry).into_iter();
    let mut ranked: Vec<(usize, usize)> = started.filter_map(|(place, project)| ranks.get(&key_of(&project.path)).map(|rank| (*rank, place))).collect();
    let places: Vec<usize> = ranked.iter().map(|(_, place)| *place).collect();
    ranked.sort_unstable();
    let listed = entry.field_mut(PROJECTS).and_then(OrderedJson::as_list_mut).ok_or(LaunchProfilesError::NotUnderstood)?;
    let ordered: Vec<OrderedJson> = ranked.iter().filter_map(|(_, place)| listed.get(*place).cloned()).collect();
    for (place, value) in places.into_iter().zip(ordered) {
        if let Some(slot) = listed.get_mut(place) {
            *slot = value;
        }
    }
    Ok(())
}
