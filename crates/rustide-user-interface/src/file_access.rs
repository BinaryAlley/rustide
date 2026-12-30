//! The [`FileAccess`] type.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::App;
use rustide_commands::{CommandArguments, CommandOrigin, ReadingNeeds};
use rustide_platform::{PathDestination, PathMap, can_be_local_file};

use crate::{
    AgentFolders, ClosedFolder, ClosedFolders, CommandDispatcher, agent_folders::UsableFolders, agent_refusal, document_editors::open_documents, open_document,
    settings_registry::SETTINGS_FOLDER_REFUSAL,
};

/// What an agent is told that tries to use Git's own data folder (GITBASE-098).
pub const GIT_FOLDER_REFUSAL: &str = "This did not run. AI agents cannot use Git's own data folder.";

/// What an agent is told about a path that leads nobody knows where: that could be a closed folder.
const UNKNOWN_PLACE_REFUSAL: &str = "This did not run. Rustide cannot find out where this path leads, so AI agents cannot use it.";

/// What an agent is told about a file in none of the folders it may use (MCPOPTIONS-059).
pub const OUTSIDE_REFUSAL: &str = "This did not run. The file is outside the folders AI agents may use.";

/// What an agent reads in the place of the name of a project that it may not use (REFS-052, NEWPROJ-073).
pub const OUTSIDE_PROJECT: &str = "a project outside the folders AI agents may use";

/// What an agent reads in place of the text of a file in a closed folder (MCPOPTIONS-054).
pub(crate) const WITHHELD_TEXT: &str = "The text is not shown, because the file is in a folder that is closed to AI agents.";

/// What an agent reads in place of what tells something of a file that it may not use, such as the packages of a project (NUGET-100).
pub(crate) const WITHHELD_OUTSIDE: &str = "Withheld from AI agents, because it tells something of a file outside the folders they may use.";

/// Which files somebody may open, change and save: the one place that decides it (MCPOPTIONS-055). People and Rustide itself may use every file. An agent may
/// use what is in the folders it was given or in the open solution's ([`AgentFolders`]), except in a closed folder ([`ClosedFolders`]) or in one named `.git`
/// or `.rt`.
///
/// Whoever is about to use a file takes the value with [`FileAccess::now`] on the user interface thread, while the command runs that wants it, and asks there
/// with [`FileAccess::check`], which costs a person's edit no more than a comparison. The disk can know better, since a link with an ordinary name can lead to
/// a closed folder or out of the usable ones. So the value can go along to the background thread that reads or writes the file, and [`FileAccess::follow`] or
/// [`FileAccess::check_on_disk`] asks again there, right before.
///
/// What is done later belongs to whoever started it: a task either takes this value along, or keeps [`CommandDispatcher::origin`] and goes on with
/// [`CommandDispatcher::run_for`]. Otherwise it would count as done by Rustide, which may do everything.
#[derive(Debug, Clone)]
pub struct FileAccess {
    /// What limits an agent, or `None` for somebody who may use every file.
    limits: Option<AgentLimits>,
}

impl FileAccess {
    /// Returns what the one may do on whose behalf something happens right now.
    pub fn now(app: &App) -> Self {
        Self::of(app, CommandDispatcher::origin(app))
    }

    /// Returns what `origin` may do at this moment, whoever something happens for right now. For whoever asks what somebody else may use without doing
    /// anything for them, as a list does that shows agents less than a person.
    pub fn of(app: &App, origin: CommandOrigin) -> Self {
        let limits = match origin {
            CommandOrigin::Agent(connection) => {
                Some(AgentLimits { usable_folders: AgentFolders::of(app, connection), closed_folders: ClosedFolders::all(app) })
            }
            CommandOrigin::User | CommandOrigin::Rustide => None,
        };
        Self { limits }
    }

    /// Returns whether every file may be used, so that nothing has to be checked.
    pub const fn is_unrestricted(&self) -> bool {
        self.limits.is_none()
    }

    /// Checks whether the file at `path` may be used, without asking the disk. `destination` is where the path was found to lead before, if somebody looked.
    /// Both have to be in a folder that the agent may use. The name decides first, so that nothing is told of a place outside, not even that it is closed or
    /// that nobody can say where it leads (MCPOPTIONS-059, MCPOPTIONS-062).
    ///
    /// # Errors
    ///
    /// Returns why it may not, as the sentence that the agent gets.
    pub fn check(&self, path: &Path, destination: Option<&PathDestination>) -> Result<(), String> {
        let Some(limits) = &self.limits else { return Ok(()) };
        let named = PathDestination::by_name(path);
        if !limits.usable_folders.iter().any(|folder| folder.may_hold(&named)) {
            return Err(OUTSIDE_REFUSAL.to_owned());
        }
        limits.check_not_closed(&named)?;
        destination.map_or(Ok(()), |followed| limits.check_followed(followed))
    }

    /// Returns the path of a file that `arguments` have under `name`, or `None` when a person gives none and has to be asked for one. An agent has to give it,
    /// since no dialog opens for one, and may use the file by its name. This is asked before anything else, so that the refusal tells nothing else.
    ///
    /// # Errors
    ///
    /// Returns why the path cannot be used, or that an agent gives none.
    pub fn path_argument(&self, arguments: &CommandArguments, name: &str) -> Result<Option<PathBuf>, String> {
        let Some(path) = arguments.get(name).map(PathBuf::from) else {
            return if self.is_unrestricted() { Ok(None) } else { Err(agent_refusal("An AI agent has to give the path of the file.")) };
        };
        self.check(&path, None)?;
        if !path.is_absolute() {
            return Err("The file has to be given with its absolute path.".to_owned());
        }
        // Such as a stream of a file that is there, which would change that file.
        if !self.is_unrestricted() && !can_be_local_file(&path) {
            return Err(agent_refusal("The path is not that of an ordinary file on this computer."));
        }
        Ok(Some(path))
    }

    /// Checks whether somebody may be told of the file at `path`, which another program has named, without asking the disk. `known` is where the path was found
    /// to lead. While nobody has found that out, the file counts as outside for an agent, whatever its name says (DEBUGRUN-117).
    ///
    /// # Errors
    ///
    /// Returns why not, as the sentence that the agent gets that wants to use the file.
    pub fn check_told_file(&self, path: &Path, known: Option<&PathDestination>) -> Result<(), String> {
        if self.is_unrestricted() {
            return Ok(());
        }
        self.check(path, known)?;
        known.map(drop).ok_or_else(|| OUTSIDE_REFUSAL.to_owned())
    }

    /// Checks whether somebody may be told of what a path was found to lead to, however the path itself is written (RECENTSLN-013).
    ///
    /// # Errors
    ///
    /// Returns why not, as the sentence that the agent gets that wants to use the file.
    pub(crate) fn check_destination(&self, destination: &PathDestination) -> Result<(), String> {
        self.limits.as_ref().map_or(Ok(()), |limits| limits.check_followed(destination))
    }

    /// Checks that the file at `path` is in no folder that is closed to agents, without asking the disk. `destination` is where the path was found to lead, if
    /// somebody looked. A document that the user has open is no secret from an agent wherever else its file lies (MCPOPTIONS-059), so this alone decides
    /// whether the agent may take its text.
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets that wants to use the file.
    pub fn check_not_closed(&self, path: &Path, destination: Option<&PathDestination>) -> Result<(), String> {
        let Some(limits) = &self.limits else { return Ok(()) };
        limits.check_not_closed(&PathDestination::by_name(path))?;
        destination.map_or(Ok(()), |followed| limits.check_not_closed(followed))
    }

    /// Checks whether a state may tell the text of the file at `path`, or words about it, as [`FileAccess::check_not_closed`] does. Every state that holds the
    /// text of files asks this, and has the answer as `withheld` in the place of the text.
    ///
    /// # Errors
    ///
    /// Returns what stands in the place of the text.
    pub fn check_text(&self, path: &Path, destination: Option<&PathDestination>) -> Result<(), String> {
        self.check_not_closed(path, destination).map_err(|_| WITHHELD_TEXT.to_owned())
    }

    /// Returns what an agent needs to read words that were taken from the file at `path`, wherever they are kept afterwards (MCPOPTIONS-054): no agent may read
    /// them when the file is in a folder that is closed to agents now. `destination` is where the path was found to lead, if somebody looked. The answer does
    /// not depend on who asks.
    pub fn needs_of(app: &App, path: &Path, destination: Option<&PathDestination>) -> ReadingNeeds {
        let is_closed = Self::of(app, CommandOrigin::Agent(None)).check_not_closed(path, destination).is_err();
        if is_closed { ReadingNeeds::of_closed_file() } else { ReadingNeeds::default() }
    }

    /// Does what [`FileAccess::check_text`] does for a file of which nobody knows where its path leads, unless it is open as a document.
    ///
    /// # Errors
    ///
    /// Returns what stands in the place of the text.
    pub fn check_listed_text(&self, app: &App, path: &Path) -> Result<(), String> {
        if self.is_unrestricted() {
            return Ok(());
        }
        self.check_text(path, listed_destination(app, path).as_ref())
    }

    /// Returns what an agent needs to read words about the file at `path` that were listed somewhere, as [`FileAccess::check_listed_text`] decides it.
    pub fn needs_of_listed_text(app: &App, path: &Path) -> ReadingNeeds {
        Self::needs_of(app, path, listed_destination(app, path).as_ref())
    }

    /// Returns what decides as [`FileAccess::check_listed_text`] does, by the documents that are open now. It can go along to a background thread, for
    /// somebody who asks about many lines.
    pub fn for_listed_texts(self, app: &App) -> impl Fn(&Path) -> Result<(), String> + Send + use<> {
        let destinations = if self.is_unrestricted() { PathMap::default() } else { open_destinations(app) };
        move |path| if self.is_unrestricted() { Ok(()) } else { self.check_text(path, destinations.get(path)) }
    }

    /// Checks whether somebody may be told what another program has found in the file at `path`, which leads to `known`: what an agent may know is in a file
    /// that it may use, by its name and where that leads. A document that the user has open is no secret from it wherever it lies, unless it is in a closed
    /// folder (COVERAGE-120).
    ///
    /// # Errors
    ///
    /// Returns why not.
    pub fn check_named_text(&self, app: &App, path: &Path, known: &PathDestination) -> Result<(), String> {
        if self.is_unrestricted() {
            return Ok(());
        }
        let opened = listed_destination(app, path);
        self.check_named(path, known, opened.as_ref())
    }

    /// Returns what decides as [`FileAccess::check_named_text`] does, by the documents that are open now. It can go along to a background thread, for somebody
    /// who asks about many files.
    pub fn for_named_texts(self, app: &App) -> impl Fn(&Path, &PathDestination) -> Result<(), String> + Send + use<> {
        let destinations = if self.is_unrestricted() { PathMap::default() } else { open_destinations(app) };
        move |path, known| self.check_named(path, known, destinations.get(path))
    }

    /// Does what [`FileAccess::check_named_text`] does, with `opened` for where the path of the document leads if the file is open.
    ///
    /// # Errors
    ///
    /// Returns why not.
    fn check_named(&self, path: &Path, known: &PathDestination, opened: Option<&PathDestination>) -> Result<(), String> {
        if opened.is_some() { self.check_text(path, opened) } else { self.check(path, Some(known)) }
    }

    /// Finds out where `path` leads, for everybody, and checks whether the file there may be used. Whoever opens a file keeps the result, so that
    /// [`FileAccess::check`] can decide later about others who want to change it. The disk is asked about the path only when its name may be used, since
    /// already the question reaches another computer when the path names one. This reads the disk, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why the file may not be used, as the sentence that the agent gets.
    pub fn follow(&self, path: &Path) -> Result<PathDestination, String> {
        // Links can have changed since the folders were closed or given.
        self.with_followed_folders().follow_in_folders(path)
    }

    /// Does what [`FileAccess::follow`] does with folders that were followed already ([`FileAccess::with_followed_folders`]), for whoever asks for many files
    /// at once. This reads the disk, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why the file may not be used, as the sentence that the agent gets.
    pub fn follow_in_folders(&self, path: &Path) -> Result<PathDestination, String> {
        self.check(path, None)?;
        let destination = PathDestination::of(path);
        self.check(path, Some(&destination))?;
        Ok(destination)
    }

    /// Returns the same access with its folders, the closed ones and those that an agent may use, also where their names lead now. Whoever asks for many files
    /// at once, as a search does, follows the folders once with this and each file with [`FileAccess::follow_in_folders`]. This reads the disk, so it belongs
    /// on a background thread.
    #[must_use]
    pub fn with_followed_folders(&self) -> Self {
        Self { limits: self.limits.as_ref().map(AgentLimits::follow) }
    }

    /// Returns what the same one may use now, for work that goes on: the folder of the solution is the one that is open now, and folders can have been closed
    /// since. The folders that an agent was given stay, also when its connection has ended, since they belong to what it has started ([`AgentFolders`]).
    pub(crate) fn renewed(&self, app: &App) -> Self {
        let renew = |limits: &AgentLimits| AgentLimits { usable_folders: limits.usable_folders.renewed(app), closed_folders: ClosedFolders::all(app) };
        Self { limits: self.limits.as_ref().map(renew) }
    }

    /// Returns where to write the file at `path`, once it is checked that it may be used. For somebody who is limited that is the place that was checked, and
    /// not its name, which another program can make lead elsewhere meanwhile. This reads the disk when there is something to check, so it belongs on a
    /// background thread.
    ///
    /// # Errors
    ///
    /// Returns why the file may not be used, as the sentence that the agent gets.
    pub fn place_to_write(&self, path: &Path) -> Result<PathBuf, String> {
        if self.is_unrestricted() {
            return Ok(path.to_path_buf());
        }
        let destination = self.follow(path)?;
        destination.path().map(Path::to_path_buf).ok_or_else(|| UNKNOWN_PLACE_REFUSAL.to_owned())
    }

    /// Checks whether the file that `path` leads to now may be used. This reads the disk when there is something to check, so it belongs on a background
    /// thread.
    ///
    /// # Errors
    ///
    /// Returns why it may not, as the sentence that the agent gets.
    pub fn check_on_disk(&self, path: &Path) -> Result<(), String> {
        if self.is_unrestricted() { Ok(()) } else { self.follow(path).map(drop) }
    }

    /// Checks whether what lies at `path` may be deleted, as [`FileAccess::check_on_disk`] does it, but a link counts for itself: it may go when it lies in a
    /// usable folder, wherever it leads, since what it leads to is not touched (FILEOP-212). This reads the disk when there is something to check, so it
    /// belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why it may not, as the sentence that the agent gets.
    pub fn check_itself_on_disk(&self, path: &Path) -> Result<(), String> {
        if self.is_unrestricted() {
            return Ok(());
        }
        // The disk is asked about nothing that may not be used by its name.
        self.check(path, None)?;
        let is_link = fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_symlink());
        match path.parent() {
            Some(folder) if is_link => self.follow(folder).map(drop),
            Some(_) | None => self.follow(path).map(drop),
        }
    }
}

/// Returns where the paths of the documents that are open lead, as far as that is known.
fn open_destinations(app: &App) -> PathMap<PathDestination> {
    let mut destinations = PathMap::default();
    for entry in open_documents(app) {
        if let Some(destination) = entry.destination(app) {
            destinations.insert(entry.path(), destination);
        }
    }
    destinations
}

/// Returns where the path of the file at `path` leads, which is known only while it is open as a document.
fn listed_destination(app: &App, path: &Path) -> Option<PathDestination> {
    open_document(app, path)?.destination(app)
}

/// What limits the files that an agent may use.
#[derive(Debug, Clone)]
struct AgentLimits {
    /// The folders that it may use.
    usable_folders: UsableFolders,
    /// The folders that are closed to it, also inside of those.
    closed_folders: Arc<[ClosedFolder]>,
}

impl AgentLimits {
    /// Finds out where the folders lead as far as that can have changed or is not known. This reads the disk.
    fn follow(&self) -> Self {
        // Links can have changed since the folders were closed.
        let closed_folders = self.closed_folders.iter().cloned().map(ClosedFolder::follow).collect();
        Self { usable_folders: self.usable_folders.follow(), closed_folders }
    }

    /// Checks that `destination` is in no folder that is closed.
    fn check_not_closed(&self, destination: &PathDestination) -> Result<(), String> {
        let refusal = if destination.is_in_git_folder() {
            Some(GIT_FOLDER_REFUSAL)
        } else if destination.is_in_rustide_folder() {
            Some(SETTINGS_FOLDER_REFUSAL)
        } else if destination.path().is_none() {
            Some(UNKNOWN_PLACE_REFUSAL)
        } else {
            self.closed_folders.iter().find(|folder| folder.contains(destination)).map(ClosedFolder::refusal)
        };
        refusal.map_or(Ok(()), |sentence| Err(sentence.to_owned()))
    }

    /// Checks that `destination`, where a path in a usable folder was found to lead, may be used: it is in a usable folder and in no closed one.
    fn check_followed(&self, destination: &PathDestination) -> Result<(), String> {
        if destination.path().is_none() {
            return Err(UNKNOWN_PLACE_REFUSAL.to_owned());
        }
        if !self.usable_folders.iter().any(|folder| folder.holds(destination)) {
            return Err(OUTSIDE_REFUSAL.to_owned());
        }
        self.check_not_closed(destination)
    }
}

#[cfg(test)]
#[path = "../tests/unit/file_access.rs"]
mod tests;
