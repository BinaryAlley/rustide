//! The [`HiddenDiagnostics`] type.

use std::time::Duration;

use gpui::{App, Context, Global, Task, WeakEntity};
use rustide_user_interface::DocumentVisibility;

use crate::EditorView;

/// How long nothing may have been edited before the documents that no tab shows are asked for (DIAG-011).
const REST_TIME: Duration = Duration::from_millis(1_500);

/// How long a document waits before it looks again whether it has its turn.
const LOOK_INTERVAL: Duration = Duration::from_millis(200);

/// The turns in which the open documents that no tab shows are asked for after an edit, so that the Error List has what it has made wrong in them (DIAG-011).
///
/// They are asked for one after the other, once the edits have come to rest and only while nothing on screen waits for the language service. An edit begins
/// anew: it costs one timer however many documents are open, and cancels the one request that may be under way.
#[derive(Debug, Default)]
pub(crate) struct HiddenDiagnostics {
    /// Every editor, those that are closed by now too.
    editors: Vec<WeakEntity<EditorView>>,
    /// The editor that had its turn last.
    asked: Option<WeakEntity<EditorView>>,
    /// Waits for the edits to rest, and gives the turns; dropping it ends them.
    round: Option<Task<()>>,
}

impl Global for HiddenDiagnostics {}

impl HiddenDiagnostics {
    /// Gives `editor` turns from now on.
    pub(crate) fn add(editor: WeakEntity<EditorView>, app: &mut App) {
        let editors = &mut app.default_global::<Self>().editors;
        editors.retain(|known| known.upgrade().is_some());
        editors.push(editor);
    }

    /// Begins anew because a document was edited.
    pub(crate) fn follow_edit(app: &mut App) {
        let executor = app.background_executor().clone();
        let round = app.spawn(async move |task_app| {
            // The editor whose request this cancels may be the one that is edited right now, so it waits for the end of that.
            task_app.update(Self::cancel_request);
            executor.timer(REST_TIME).await;
            for editor in task_app.update(|round_app| Self::editors_to_ask(round_app)) {
                while task_app.update(|round_app| Self::is_somebody_waiting(round_app)) {
                    executor.timer(LOOK_INTERVAL).await;
                }
                task_app.update(|round_app| Self::give_turn(editor, round_app));
            }
        });
        app.default_global::<Self>().round = Some(round);
    }

    /// Cancels the request of the editor that had its turn last, whose answer is out of date.
    fn cancel_request(app: &mut App) {
        if let Some(asked) = app.default_global::<Self>().asked.take().and_then(|asked| asked.upgrade()) {
            asked.update(app, |view, _| view.cancel_hidden_diagnostics());
        }
    }

    /// Returns the editors whose documents nobody sees and that lack an answer about their text.
    fn editors_to_ask(app: &App) -> Vec<WeakEntity<EditorView>> {
        let Some(known) = app.try_global::<Self>() else { return Vec::new() };
        let lacks_answer = |editor: &&WeakEntity<EditorView>| editor.upgrade().is_some_and(|view| view.read(app).lacks_hidden_diagnostics(app));
        known.editors.iter().filter(lacks_answer).cloned().collect()
    }

    /// Returns whether an editor on screen, or the one that had its turn last, waits for the language service.
    fn is_somebody_waiting(app: &App) -> bool {
        let Some(known) = app.try_global::<Self>() else { return false };
        known.editors.iter().filter_map(WeakEntity::upgrade).any(|view| view.read(app).waits_for_language_service())
    }

    /// Lets `editor` ask, unless its document was closed or shown in the meantime.
    fn give_turn(editor: WeakEntity<EditorView>, app: &mut App) {
        let Some(view) = editor.upgrade().filter(|view| view.read(app).lacks_hidden_diagnostics(app)) else { return };
        view.update(app, EditorView::ask_for_hidden_diagnostics);
        app.default_global::<Self>().asked = Some(editor);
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
