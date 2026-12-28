//! The [`HiddenDiagnostics`] type.

use std::{
    collections::HashMap,
    mem,
    time::{Duration, Instant},
};

use gpui::{App, Context, EntityId, Global, Subscription, Task, WeakEntity};
use rustide_user_interface::{DocumentVisibility, LanguageKnowledge};

use crate::EditorView;

/// How long nothing may have been edited, and the language services may have learned nothing, before the documents that no tab shows are asked for (DIAG-011).
const REST_TIME: Duration = Duration::from_millis(1_500);

/// How long a document waits before it looks again whether it has its turn.
const LOOK_INTERVAL: Duration = Duration::from_millis(200);

/// How long the others wait for a document whose answer does not come (DIAG-011).
const PATIENCE: Duration = Duration::from_secs(20);

/// The turns in which the open documents that no tab shows are asked for after an edit, or when the language services have learned something new, so that the
/// Error List has what is wrong in them now (DIAG-011).
///
/// They are asked for one after the other, once everything has come to rest and only while nothing on screen waits for the language service. Another edit or
/// something else learned begins anew: it costs one timer however many documents are open, and cancels the requests that may be under way. While a solution
/// loads, what is learned costs nothing, because the end of the load counts as learned too.
#[derive(Debug, Default)]
pub(crate) struct HiddenDiagnostics {
    /// Every editor, those that are closed by now too.
    editors: Vec<WeakEntity<EditorView>>,
    /// The editors that had their turn since the last beginning. Several of them can wait for an answer, when one does not come.
    asked: Vec<WeakEntity<EditorView>>,
    /// Waits for everything to rest, and gives the turns; dropping it ends them.
    round: Option<Task<()>>,
    /// Begins anew when the language services have learned something, since the first editor.
    knowledge: Option<Subscription>,
}

impl Global for HiddenDiagnostics {}

impl HiddenDiagnostics {
    /// Gives `editor` turns from now on.
    pub(crate) fn add(editor: WeakEntity<EditorView>, app: &mut App) {
        let editors = &mut app.default_global::<Self>().editors;
        editors.retain(|known| known.upgrade().is_some());
        editors.push(editor);
        if app.default_global::<Self>().knowledge.is_none() {
            let following = app.observe_global::<LanguageKnowledge>(Self::follow_knowledge);
            app.default_global::<Self>().knowledge = Some(following);
        }
    }

    /// Begins anew because the language services know something else, unless they are still loading a solution, whose end is told here too.
    fn follow_knowledge(app: &mut App) {
        if !LanguageKnowledge::is_loading(app) {
            Self::begin(app);
        }
    }

    /// Begins anew because a document was edited, or something else has changed what can be wrong in the others.
    pub(crate) fn begin(app: &mut App) {
        let executor = app.background_executor().clone();
        let round = app.spawn(async move |task_app| {
            // The editor whose request this cancels may be the one that is edited right now, so it waits for the end of that.
            task_app.update(Self::cancel_requests);
            executor.timer(REST_TIME).await;
            let mut waiting_since = HashMap::new();
            for editor in task_app.update(|round_app| Self::editors_to_ask(round_app)) {
                while task_app.update(|round_app| Self::is_held_up(&mut waiting_since, executor.now(), round_app)) {
                    executor.timer(LOOK_INTERVAL).await;
                }
                task_app.update(|round_app| Self::give_turn(editor, round_app));
            }
        });
        app.default_global::<Self>().round = Some(round);
    }

    /// Cancels the requests of the editors that had their turn, whose answers are out of date.
    fn cancel_requests(app: &mut App) {
        for asked in mem::take(&mut app.default_global::<Self>().asked).iter().filter_map(WeakEntity::upgrade) {
            asked.update(app, |view, _| view.cancel_hidden_diagnostics());
        }
    }

    /// Returns the editors whose documents nobody sees and that lack an answer about their text.
    fn editors_to_ask(app: &App) -> Vec<WeakEntity<EditorView>> {
        let Some(known) = app.try_global::<Self>() else { return Vec::new() };
        let lacks_answer = |editor: &&WeakEntity<EditorView>| editor.upgrade().is_some_and(|view| view.read(app).lacks_hidden_diagnostics(app));
        known.editors.iter().filter(lacks_answer).cloned().collect()
    }

    /// Returns whether an editor on screen, or one that had its turn, waits for the language service, and has done so for less than [`PATIENCE`].
    /// `waiting_since` is when each that waits was first seen to do so, which this brings up to date for the time `now`.
    fn is_held_up(waiting_since: &mut HashMap<EntityId, Instant>, now: Instant, app: &App) -> bool {
        let Some(known) = app.try_global::<Self>() else { return false };
        let views = known.editors.iter().filter_map(WeakEntity::upgrade);
        let waiting: Vec<EntityId> = views.filter(|view| view.read(app).waits_for_language_service()).map(|view| view.entity_id()).collect();
        waiting_since.retain(|view, _| waiting.contains(view));
        for view in waiting {
            waiting_since.entry(view).or_insert(now);
        }
        waiting_since.values().any(|since| now.saturating_duration_since(*since) < PATIENCE)
    }

    /// Lets `editor` ask, unless its document was closed or shown in the meantime.
    fn give_turn(editor: WeakEntity<EditorView>, app: &mut App) {
        let Some(view) = editor.upgrade().filter(|view| view.read(app).lacks_hidden_diagnostics(app)) else { return };
        view.update(app, EditorView::ask_for_hidden_diagnostics);
        app.default_global::<Self>().asked.push(editor);
    }
}

impl EditorView {
    /// Returns whether no tab shows this document, whose text is open and has no answer about what is wrong in it now.
    fn lacks_hidden_diagnostics(&self, app: &App) -> bool {
        let is_hidden = self.visibility() == DocumentVisibility::Hidden && self.owns_language_document();
        is_hidden && self.diagnostics_asked_about(app).is_some_and(|about| !self.diagnostics.request.is_answered(about))
    }

    /// Returns whether a request about the colors in view or about what is wrong is under way or begins soon.
    fn waits_for_language_service(&self) -> bool {
        self.diagnostics.request.is_under_way() || (self.visibility() == DocumentVisibility::Shown && self.is_coloring_by_meaning())
    }

    /// Asks what is wrong in this document although no tab shows it.
    fn ask_for_hidden_diagnostics(&mut self, context: &mut Context<'_, Self>) {
        self.update_language_document();
        self.diagnostics.request.let_ask_while_hidden();
        self.follow_diagnostics(context);
    }

    /// Cancels a request that [`Self::ask_for_hidden_diagnostics`] has begun, unless the document was shown in the meantime.
    fn cancel_hidden_diagnostics(&mut self) {
        if self.visibility() == DocumentVisibility::Hidden {
            self.diagnostics.request.cancel();
        }
    }
}
