//! Blame (Annotate): the commands that show who changed the lines of a file or of an earlier version of it, the tabs that they open, and the state
//! `git.annotations` (GITLINK-040 to GITLINK-045).

use std::{path::Path, rc::Rc};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Task, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandOrigin, CommandParameter, ParameterKind};
use rustide_user_interface::{
    CommandDispatcher, DocumentEntry, DocumentView as _, FileAccess, StatePart, StateRegistry, SystemEncoding, active_document, open_document,
};
use serde_json::Value;

use crate::{
    GitService, RepositoryPath,
    annotation_reading::{AnnotationReading, ReadTexts, ShownText},
    annotation_tab::AnnotationTab,
    changes_commands::{ANNOTATE_VERSION, TOGGLE_ANNOTATE},
    changes_rows::absolute_os_path,
    compare_commands::{ExistingVersions, WantedComparison, check_file_first},
    repository_snapshot::named_place_in,
    tab_repository::TabRepository,
};

/// The input of the command.
const PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The absolute path of the file; the file of the active document when left out.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// The input of the command for an earlier version.
const VERSION_PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "path", description: "The absolute path that the file has in the commit.", kind: ParameterKind::Path, is_required: true },
    CommandParameter { name: "commit", description: "The id of the commit that has the version.", kind: ParameterKind::Text, is_required: true },
];

/// The state.
const ANNOTATIONS: &str = "git.annotations";

/// What agents read about the state.
const DESCRIPTION: &str = "Who changed each line of the file in the active tab last, when git.toggle-annotate or, for an earlier version, git.annotate-version has opened that, or null. It is only { withheld: true } when the file is closed to the agent. Its list is `lines`, from firstLine on (counted from 0) out of lineCount. Each has its number `line` from 1 and isCommitted: false for a line that was added or changed since `commit`, the last commit; null while Git has not told of it; and true with the commit, author, email, date and message (its first line), and with path and originalLine, where the line was in that commit. path is null and isPathWithheld true when that path is closed to the agent. isHistoryCutOff says that the history on this computer begins with that commit, so the line can be older. While isReading is true, more lines get their notes. problem says why some have none. caretNote is the note beside the caret, or null: firstLine and lastLine of its block, counted from 1, tooltip, which says everything about the change that is open to the agent, and contextMenu, its rows. Parts with the same stateNumber belong together.";

/// What is said of a file that the last commit does not have.
const NOT_IN_COMMIT: &str = "The last commit does not have this file, so there is nobody to name beside its lines.";

/// Registers the commands and the state, which work with `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands is already registered.
pub(crate) fn register_annotate(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    let command = Command::new(TOGGLE_ANNOTATE, "Blame (Annotate)").with_icon("annotate").with_parameters(PARAMETERS).with_agent_access(AgentAccess::Harmless);
    let annotated = service.downgrade();
    let run = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let known = annotated.upgrade().ok_or_else(|| "The Git feature has ended.".to_owned())?;
        known.update(run_app, |git, context| git.annotate(arguments.get("path"), context))
    });
    CommandDispatcher::register(app, command, Some(run))?;
    register_annotate_version(app, service)?;
    for id in [TOGGLE_ANNOTATE, ANNOTATE_VERSION] {
        let enabled = service.downgrade();
        let has_commit = move |enabled_app: &App| {
            enabled.upgrade().is_some_and(|git| git.read(enabled_app).state().usable_snapshot().is_ok_and(|snapshot| snapshot.commit.is_some()))
        };
        CommandDispatcher::set_enablement(app, id, Rc::new(has_commit));
    }
    let reader = |reader_app: &App, part: StatePart| {
        active_annotations(reader_app).map_or(Value::Null, |tab| tab.read(reader_app).to_json(part.start(), |items| part.read_items(items), reader_app))
    };
    if let Err(id) = StateRegistry::register_long(app, ANNOTATIONS, DESCRIPTION, Rc::new(reader)) {
        tracing::error!(id, "the state of the notes beside lines could not be registered");
    }
    let prepare =
        |prepare_app: &mut App| active_annotations(prepare_app).map_or_else(|| Task::ready(()), |tab| tab.update(prepare_app, AnnotationTab::look_for_reading));
    StateRegistry::set_preparation(app, ANNOTATIONS, Rc::new(prepare));
    Ok(())
}

/// Registers the command that annotates an earlier version, which works with `service`.
fn register_annotate_version(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    let command = Command::new(ANNOTATE_VERSION, "Annotate This Version")
        .with_icon("annotate")
        .with_parameters(VERSION_PARAMETERS)
        .with_agent_access(AgentAccess::Harmless);
    let annotated = service.downgrade();
    let run = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let known = annotated.upgrade().ok_or_else(|| "The Git feature has ended.".to_owned())?;
        let path = arguments.get("path").ok_or_else(|| "The path is missing.".to_owned())?;
        let commit = arguments.get("commit").ok_or_else(|| "The commit is missing.".to_owned())?;
        known.update(run_app, |git, context| git.annotate_version(path, commit, context))
    });
    CommandDispatcher::register(app, command, Some(run))
}

/// Returns the active tab when it shows who changed the lines of a file.
fn active_annotations(app: &App) -> Option<Entity<AnnotationTab>> {
    active_document(app)?.view().clone().downcast::<AnnotationTab>().ok()
}

impl GitService {
    /// Shows the file at `path`, or that of the active document, with who changed its lines last, once it is read. What goes wrong then is said in the message
    /// bar. For an agent the file has to be in its folders: its name decides here, and where it leads is looked up before Git reads anything (GITBASE-098).
    ///
    /// # Errors
    ///
    /// Returns why nothing is shown: there is no usable repository or no commit, the path names no file that the last commit has, or an agent may not use it.
    fn annotate(&mut self, path: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (origin, access) = (CommandDispatcher::origin(context), FileAccess::now(context));
        let of_tab = if path.is_none() { active_annotations(context).map(|tab| tab.read(context).file().to_string_lossy().into_owned()) } else { None };
        let path = path.or(of_tab.as_deref());
        check_file_first(path, &access, context)?;
        let (place, wanted) = self.wanted_annotation(path, context).inspect_err(|message| {
            if !matches!(origin, CommandOrigin::Agent(_)) {
                self.show_information(message.clone(), context);
            }
        })?;
        access.check(&wanted.file, None)?;
        let shown = open_document(context, &wanted.file).and_then(|entry| entry.text_snapshot(context)).map_or(ShownText::OnDisk, ShownText::Open);
        let reading = self.annotation_reading(wanted, shown, access);
        Self::show_annotations(place, reading, context);
        Ok(())
    }

    /// Shows the file at `path` as `commit` has it, with who changed its lines last, once it is read (GITLINK-043). The same holds for an agent as in
    /// [`Self::annotate`]. A commit that the active tab names is one of the repository of that tab (GITBASE-104).
    ///
    /// # Errors
    ///
    /// Returns why nothing is shown: there is no usable repository, the path is not in it, or an agent may not use it.
    fn annotate_version(&self, path: &str, commit: &str, context: &Context<'_, Self>) -> Result<(), String> {
        let access = FileAccess::now(context);
        if Path::new(path).is_absolute() {
            // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
            access.check(Path::new(path), None)?;
        }
        let top_folder = match self.commit_in_active_tab(path, Some(commit), context) {
            Some((_, repository)) => repository.top_folder,
            None => self.state().usable_snapshot()?.top_folder.clone(),
        };
        let place = named_place_in(&top_folder, path)?.ok_or_else(|| "This is not a file of the repository.".to_owned())?;
        let file = absolute_os_path(&top_folder, &place).ok_or_else(|| "The file cannot be opened on this computer.".to_owned())?;
        access.check(&file, None)?;
        let reading = AnnotationReading {
            reader: self.repository_reader(),
            guard: self.reading_guard(),
            top_folder,
            commit: commit.to_owned(),
            committed_place: place.clone(),
            file,
            detection: SystemEncoding::detection(context),
            shown: ShownText::Stored,
            access,
        };
        Self::show_annotations(place, reading, context);
        Ok(())
    }

    /// Reads what `reading` says of the file at `place` in the repository, and shows it on behalf of whoever this happens for. What goes wrong is said in the
    /// message bar.
    fn show_annotations(place: RepositoryPath, mut reading: AnnotationReading, context: &Context<'_, Self>) {
        // Git separates the folders with slashes. The state and the identifier of the tab have the separators of the system (GITLINK-045).
        reading.file = reading.file.components().collect();
        let origin = CommandDispatcher::origin(context);
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let (known, texts) = read_in_background(reading, task_context).await;
                let opened = service.update(task_context, |git, update_context| match texts {
                    Ok(read) => {
                        let this = update_context.weak_entity();
                        CommandDispatcher::run_for(update_context, origin, |origin_app| git.open_annotations(this, place, &known, read, origin_app));
                        // Another commit can have been checked out while the texts were read.
                        git.follow_last_commit(update_context);
                    }
                    Err(message) => git.show_information(message, update_context),
                });
                if let Err(error) = opened {
                    tracing::debug!(%error, "Git ended before it told who changed the lines of a file");
                }
            })
            .detach();
    }

    /// Returns the file at `path`, or that of the active document, with its version in the last commit.
    ///
    /// # Errors
    ///
    /// Returns why there is no such version, in a sentence.
    fn wanted_annotation(&self, path: Option<&str>, app: &App) -> Result<(RepositoryPath, WantedComparison), String> {
        if self.state().usable_snapshot()?.commit.is_none() {
            return Err("The repository has no commit yet, so there is nobody to name beside the lines.".to_owned());
        }
        let (place, wanted) = self.wanted_comparison(path, app)?;
        match wanted.existing {
            ExistingVersions::Both => Ok((place, wanted)),
            ExistingVersions::Present => Err(NOT_IN_COMMIT.to_owned()),
            ExistingVersions::Committed => Err("This file was deleted, so there are no lines to put notes beside.".to_owned()),
        }
    }

    /// Returns what it takes to read the texts of `wanted`, of which `shown` gets the notes, for whoever has `access`.
    fn annotation_reading(&self, wanted: WantedComparison, shown: ShownText, access: FileAccess) -> AnnotationReading {
        AnnotationReading {
            reader: self.repository_reader(),
            guard: self.reading_guard(),
            top_folder: wanted.top_folder,
            commit: wanted.commit,
            committed_place: wanted.committed_place,
            file: wanted.file,
            detection: wanted.detection,
            shown,
            access,
        }
    }

    /// Shows what `reading` has read of the file at `place` in its tab, and brings that to the front. `this` is the feature itself.
    fn open_annotations(&mut self, this: WeakEntity<Self>, place: RepositoryPath, reading: &AnnotationReading, texts: ReadTexts, app: &mut App) {
        let documents = self.documents_well();
        let is_version = matches!(reading.shown, ShownText::Stored);
        let tabs = self.open_annotations.iter().filter_map(WeakEntity::upgrade);
        let known = tabs.into_iter().find(|tab| tab.read(app).is_of(&reading.file, is_version.then_some((&reading.top_folder, &texts.commit))));
        if let Some(tab) = known {
            if !is_version {
                tab.update(app, |shown, context| shown.take(place, reading, texts, context));
            }
            let identifier = tab.read(app).path().to_owned();
            if let Err(error) = documents.update(app, |well, context| well.activate(&identifier, context)) {
                tracing::debug!(%error, "the tab with who changed the lines of a file is gone");
            }
            return;
        }
        self.open_annotations.retain(|open| open.upgrade().is_some());
        let mut names = (0_usize..).map(|number| AnnotationTab::identifier_of(&reading.file, is_version.then_some(number)));
        let Some(identifier) = names.find(|name| documents.read(app).find(name).is_none()) else { return };
        let tab = app.new(|context| AnnotationTab::new(this, identifier, place, reading, texts, context));
        self.open_annotations.push(tab.downgrade());
        let entry = DocumentEntry::new(&tab, app);
        documents.update(app, |well, context| well.open(entry, context));
    }

    /// Returns the repository of the active tab with notes, when it names `commit` and its file is open to whoever this happens for (GITBASE-104).
    pub(crate) fn repository_of_noted_commit(&self, commit: &str, app: &App) -> Option<TabRepository> {
        let tab = active_annotations(app)?;
        let shown = tab.read(app);
        let is_told = FileAccess::now(app).check(shown.file(), None).is_ok() && shown.names_commit(commit);
        is_told.then(|| TabRepository::at(shown.top_folder(), self))
    }

    /// Reads the notes again in every open tab that has those of another commit than `commit`, for the text that it shows (GITLINK-041). The tab of an earlier
    /// version stays as it is, and so does that of a file of another repository than the one that is shown (GITBASE-104).
    pub(crate) fn follow_annotations(&mut self, commit: &str, context: &mut Context<'_, Self>) {
        self.open_annotations.retain(|open| open.upgrade().is_some());
        let is_outdated = |tab: &AnnotationTab| tab.is_outdated(commit) && self.follows_shown_repository(tab.top_folder(), tab.file());
        let outdated: Vec<Entity<AnnotationTab>> =
            self.open_annotations.iter().filter_map(WeakEntity::upgrade).filter(|tab| is_outdated(tab.read(context))).collect();
        for tab in outdated {
            let file = tab.read(context).file().to_string_lossy().into_owned();
            let shown = tab.read(context).text(context);
            tab.update(context, |known, _| commit.clone_into(&mut known.wanted_commit));
            let wanted = self.wanted_annotation(Some(&file), context).and_then(|(place, found)| Ok((place, found, shown.ok_or("The tab has no text.")?)));
            // This goes on with what is open, whoever has opened it. Agents are told of it by the paths as they are then.
            let access = FileAccess::of(context, CommandOrigin::Rustide);
            match wanted {
                Ok((place, found, text)) => {
                    Self::read_again(tab.downgrade(), place, self.annotation_reading(found, ShownText::Open(text), access), context);
                }
                Err(reason) => tab.update(context, |known, tab_context| known.fail(reason, tab_context)),
            }
        }
    }

    /// Reads what `reading` says of the file at `place` for `tab`, unless yet another commit is checked out by then.
    fn read_again(tab: WeakEntity<AnnotationTab>, place: RepositoryPath, reading: AnnotationReading, context: &Context<'_, Self>) {
        context
            .spawn(async move |_, task_context: &mut AsyncApp| {
                let (known, texts) = read_in_background(reading, task_context).await;
                let taken = tab.update(task_context, |shown, tab_context| {
                    if shown.wanted_commit == known.commit {
                        match texts {
                            Ok(read) => shown.take(place, &known, read, tab_context),
                            Err(reason) => shown.fail(reason, tab_context),
                        }
                    }
                });
                if let Err(error) = taken {
                    tracing::debug!(%error, "a tab with who changed the lines was closed before it was brought up to date");
                }
            })
            .detach();
    }
}

/// Reads what `reading` says away from the user interface thread, and returns both.
async fn read_in_background(reading: AnnotationReading, context: &AsyncApp) -> (AnnotationReading, Result<ReadTexts, String>) {
    context
        .background_spawn(async move {
            let texts = reading.read();
            (reading, texts)
        })
        .await
}

/// The tabs that show who changed the lines of a file.
pub(crate) type OpenAnnotations = Vec<WeakEntity<AnnotationTab>>;
