//! The [`UnsavedWork`] type.

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, EntityId, Subscription, Task, WeakEntity};
use rustide_text::TextSnapshot;
use rustide_workspace::{CopiedDocument, CopyOutcome, RecoveryError, RecoveryStore};

use crate::{
    DocumentEntry, DocumentWell, ExitWork, RecoveryService, SettingsRegistry, SolutionService, SolutionState, StatusMessage,
    copy_schedule::CopySchedule,
    exiting::is_ended_by_system,
    recovery_keeper::{KeptCopies, RecoveryKeeper},
    recovery_settings::{KEEP_UNSAVED_WORK, copy_interval},
    register_exit_work,
};

/// How long Rustide waits for the copies when it exits (EXITING-011).
const PATIENCE: Duration = Duration::from_secs(10);

/// Keeps copies of the documents with unsaved changes while Rustide runs, so that a crash does not take them (specs/shell/recovering-unsaved-work.md).
///
/// The application calls [`Self::start`] once, for a Rustide with a window. An editor takes part with [`crate::DocumentView::unsaved_text`].
#[derive(Debug)]
pub struct UnsavedWork {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// What reads and writes the copies.
    keeper: RecoveryKeeper,
    /// The open documents that are followed, by their views.
    followed: HashMap<EntityId, FollowedDocument>,
    /// The arrangement of the documents that was seen last.
    seen_arrangement: Option<u64>,
    /// Whether copies are written: not before the settings are read, while they are switched off, and while Rustide exits.
    is_keeping: bool,
    /// What waits for the next copy that is due, and until when.
    alarm: Option<(Instant, Task<()>)>,
    /// Follow the documents and the settings.
    _subscriptions: [Subscription; 2],
}

/// An open document that is copied while it has unsaved changes.
#[derive(Debug)]
struct FollowedDocument {
    /// The document.
    entry: DocumentEntry,
    /// When it is copied.
    schedule: CopySchedule,
    /// What the user was told already about why it is not copied (RECOVER-015).
    told: HashSet<String>,
    /// Follows its changes.
    _subscription: Subscription,
}

impl UnsavedWork {
    /// Begins to keep copies of the documents with unsaved changes in `documents`, in the folder for what belongs to this computer, which has to be known
    /// already ([`SolutionState::start`]). Without that folder nothing is copied (RECOVER-010). It is closed to agents, and so are the copies (RECOVER-011).
    /// When Rustide exits, it waits until the copies are gone, and until then the service lives.
    ///
    /// Copies that another Rustide has left behind are offered by [`RecoveryService::offer`], which this starts too.
    pub fn start(app: &mut App, solution: &Entity<SolutionService>, documents: &Entity<DocumentWell>) {
        let Some(folder) = SolutionState::key_folder(app) else {
            tracing::warn!("no folder for what belongs to this computer is known, so unsaved changes are not kept for a crash");
            return;
        };
        let store = RecoveryStore::new(&folder);
        let service = app.new(|context| Self {
            documents: documents.clone(),
            solution: solution.clone(),
            keeper: RecoveryKeeper::new(store, context),
            followed: HashMap::new(),
            seen_arrangement: None,
            is_keeping: false,
            alarm: None,
            _subscriptions: [
                context.observe(documents, |this: &mut Self, _, documents_context| this.follow_documents(documents_context)),
                context.observe_global::<SettingsRegistry>(Self::follow_settings),
            ],
        });
        let finishing = service.clone();
        let finish = Rc::new(move |finish_app: &mut App| finishing.update(finish_app, Self::finish));
        if let Err(error) = register_exit_work(app, ExitWork { name: "Unsaved work", limit: PATIENCE, finish }) {
            tracing::error!(%error, "Rustide does not wait for the copies of unsaved changes when it exits");
        }
        RecoveryService::start(app, service.clone(), solution, documents);
        let settings_loaded = SettingsRegistry::loaded(app);
        let started = service;
        app.spawn(async move |task_app| {
            settings_loaded.await;
            task_app.update(|loaded_app| started.update(loaded_app, Self::follow_settings));
        })
        .detach();
    }

    /// Returns what reads and writes the copies.
    pub(crate) const fn keeper(&self) -> &RecoveryKeeper {
        &self.keeper
    }

    /// Returns whether documents are copied now.
    pub(crate) const fn is_keeping(&self) -> bool {
        self.is_keeping
    }

    /// Begins or ends to write copies, as the settings say. When they are switched off, those of this Rustide go at once (RECOVER-060).
    fn follow_settings(&mut self, context: &mut Context<'_, Self>) {
        let is_wanted = SettingsRegistry::get(context, &KEEP_UNSAVED_WORK);
        if SettingsRegistry::is_loading(context) || crate::exit_progress(context) != crate::ExitProgress::Running {
            return;
        }
        if is_wanted == self.is_keeping {
            // The interval can be another one.
            self.alarm = None;
            self.set_alarm(context);
            return;
        }
        self.is_keeping = is_wanted;
        self.alarm = None;
        self.followed.clear();
        self.seen_arrangement = None;
        if is_wanted {
            self.follow_documents(context);
        } else {
            let removed = self.keeper.ask(KeptCopies::remove_all);
            context.background_spawn(async move { log_removal(removed.await.unwrap_or(Ok(()))) }).detach();
        }
    }

    /// Follows the documents that are open now. The copies of those that were closed go, since nobody closes unsaved changes without being asked (RECOVER-006).
    /// A document that is that of another file now is followed anew, so that a copy says that file (FILECMD-049).
    fn follow_documents(&mut self, context: &mut Context<'_, Self>) {
        let well = self.documents.read(context);
        let arrangement = Some(well.arrangement());
        if !self.is_keeping || arrangement == self.seen_arrangement {
            return;
        }
        self.seen_arrangement = arrangement;
        let open: HashMap<EntityId, DocumentEntry> = well.documents().into_iter().map(|entry| (entry.view().entity_id(), entry.clone())).collect();
        for (view, closed) in self.followed.extract_if(|view, known| open.get(view).is_none_or(|entry| entry.path() != known.entry.path())) {
            if closed.schedule.is_unsaved() {
                self.keeper.remove(view);
            }
        }
        for (view, entry) in open {
            if self.followed.contains_key(&view) {
                continue;
            }
            let service = context.weak_entity();
            let changed = Rc::new(move |changed_app: &mut App| {
                if service.update(changed_app, |this, changed_context| this.look_at(view, changed_context)).is_err() {
                    tracing::debug!("a document changed after nobody kept its unsaved changes any more");
                }
            });
            let subscription = entry.observe(context, changed);
            self.followed.insert(view, FollowedDocument { entry, schedule: CopySchedule::default(), told: HashSet::new(), _subscription: subscription });
            self.look_at(view, context);
        }
    }

    /// Takes in whether the document in `view` has unsaved changes now. This runs with every key that is typed, so it only compares.
    fn look_at(&mut self, view: EntityId, context: &mut Context<'_, Self>) {
        let now = context.background_executor().now();
        let Some(followed) = self.followed.get_mut(&view) else { return };
        let unsaved = followed.entry.is_dirty(context).then(|| followed.entry.text_snapshot(context)).flatten();
        if let Some(text) = unsaved {
            followed.schedule.note_unsaved(text.version(), now);
            let due = followed.schedule.due_at(copy_interval(context));
            self.wake_up_at(due, context);
        } else if followed.schedule.note_saved() {
            self.keeper.remove(view);
        }
    }

    /// Makes sure that the copies that are due next are written then.
    fn set_alarm(&mut self, context: &mut Context<'_, Self>) {
        let interval = copy_interval(context);
        let next = self.followed.values().filter_map(|followed| followed.schedule.due_at(interval)).min();
        self.wake_up_at(next, context);
    }

    /// Writes the copies that are due at `due`, if anything is. When something is due earlier already, that comes first, and what comes next is found out then.
    fn wake_up_at(&mut self, due: Option<Instant>, context: &mut Context<'_, Self>) {
        let Some(due) = due.filter(|due| self.alarm.as_ref().is_none_or(|(earlier, _)| due < earlier)) else { return };
        let wait = due.saturating_duration_since(context.background_executor().now());
        let waiting = context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            task_context.background_executor().timer(wait).await;
            if service.update(task_context, Self::copy_what_is_due).is_err() {
                tracing::debug!("a copy of unsaved changes was due after nobody kept any more");
            }
        });
        self.alarm = Some((due, waiting));
    }

    /// Writes every copy that is due.
    fn copy_what_is_due(&mut self, context: &mut Context<'_, Self>) {
        self.alarm = None;
        let (now, interval) = (context.background_executor().now(), copy_interval(context));
        let is_due = |followed: &FollowedDocument| followed.schedule.due_at(interval).is_some_and(|due| due <= now);
        let due: Vec<EntityId> = self.followed.iter().filter(|(_, followed)| is_due(followed)).map(|(view, _)| *view).collect();
        for view in due {
            self.copy(view, context).detach();
        }
        self.set_alarm(context);
    }

    /// Writes the copy of the document in `view` with the text that it has now. The returned task ends when it is written, with whether it is.
    pub(crate) fn copy(&mut self, view: EntityId, context: &mut Context<'_, Self>) -> Task<bool> {
        let now = context.background_executor().now();
        let Some((document, text)) = self.followed.get(&view).and_then(|followed| self.what_to_copy(&followed.entry, context)) else {
            return Task::ready(false);
        };
        if let Some(followed) = self.followed.get_mut(&view) {
            followed.schedule.begin(now);
        }
        let written = self.keeper.ask(move |copies| copies.write(view, &document, &text.to_text()));
        context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let Ok(outcome) = written.await else { return false };
            let is_written = outcome.is_ok();
            let told = service.update(task_context, |this, written_context| this.copy_ended(view, outcome, written_context));
            told.is_ok() && is_written
        })
    }

    /// Returns what is copied of `entry`, or `None` when its editor has no text to keep.
    fn what_to_copy(&self, entry: &DocumentEntry, app: &App) -> Option<(CopiedDocument, TextSnapshot)> {
        let unsaved = entry.unsaved_text(app)?;
        let document = CopiedDocument {
            path: entry.is_file_document().then(|| entry.path().to_path_buf()),
            name: entry.title(app).to_string(),
            encoding: unsaved.encoding,
            line_ending: unsaved.line_ending,
            base: unsaved.disk_content,
            solution: self.solution.read(app).session().map(|session| session.solution().path().to_path_buf()),
        };
        Some((document, unsaved.text))
    }

    /// Takes in what came of writing the copy of the document in `view`, and says in the status bar why there is none, once for each reason (RECOVER-015).
    fn copy_ended(&mut self, view: EntityId, outcome: Result<CopyOutcome, RecoveryError>, context: &mut Context<'_, Self>) {
        let Some(followed) = self.followed.get_mut(&view) else { return };
        followed.schedule.end();
        if let Err(error) = outcome {
            tracing::warn!(%error, "the unsaved changes of a document are not kept for a crash");
            let message = refusal_of(&followed.entry.title(context), &error);
            if followed.told.insert(message.clone()) {
                StatusMessage::set(context, message);
            }
        }
        let due = followed.schedule.due_at(copy_interval(context));
        self.wake_up_at(due, context);
    }

    /// Ends to keep copies. After a normal end there are none. When the operating system ends Rustide, nobody was asked about what is unsaved, so the copies
    /// get the newest texts and stay (RECOVER-006).
    fn finish(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        if is_ended_by_system(context) {
            for (view, followed) in self.followed.iter().filter(|(_, followed)| followed.schedule.is_unsaved()) {
                if let Some((document, text)) = self.what_to_copy(&followed.entry, context) {
                    let id = *view;
                    drop(self.keeper.ask(move |copies| {
                        if let Err(error) = copies.write(id, &document, &text.to_text()) {
                            tracing::warn!(%error, "the last unsaved changes of a document are not kept");
                        }
                    }));
                }
            }
        }
        let is_left = is_ended_by_system(context);
        self.is_keeping = false;
        self.alarm = None;
        self.followed.clear();
        let ended = self.keeper.ask(move |copies| if is_left { Ok(()) } else { copies.remove_all() });
        context.background_spawn(async move {
            ended.await.map_err(|_| "copies of unsaved changes are not kept any more".to_owned())?.map_err(|error| error.to_string())
        })
    }
}

/// Logs why copies are still there that were to be removed, if they are.
fn log_removal(removed: Result<(), RecoveryError>) {
    if let Err(error) = removed {
        tracing::warn!(%error, "some copies of unsaved changes could not be removed");
    }
}

/// Returns what the status bar says when the document called `name` was not copied because of `error` (RECOVER-015).
fn refusal_of(name: &str, error: &RecoveryError) -> String {
    match error {
        RecoveryError::TooLarge { .. } => format!("{name} is too large to be kept for a crash. Save it often."),
        RecoveryError::Unwritable { reason } => format!("Unsaved changes in {name} cannot be kept for a crash: {reason}"),
        RecoveryError::AllTooLarge { .. }
        | RecoveryError::TooMany { .. }
        | RecoveryError::Unreadable { .. }
        | RecoveryError::Damaged { .. }
        | RecoveryError::Newer
        | RecoveryError::Gone => format!("Unsaved changes in {name} cannot be kept for a crash: {error}"),
    }
}

#[cfg(test)]
#[path = "../tests/unit/unsaved_work.rs"]
mod tests;
