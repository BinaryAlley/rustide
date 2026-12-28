//! The errors, warnings and messages in the text (specs/editor/diagnostics.md): the request that finds them and what agents read of them.

use std::{path::PathBuf, rc::Rc};

use gpui::{App, BorrowAppContext as _, Context, Global, Subscription};
use rustide_editor::EditorModel;
use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics, LanguageDocument};
use rustide_text::{TextSnapshot, TextVersion};
use rustide_user_interface::{DocumentVisibility, ErrorListService, LanguageKnowledge};
use serde_json::{Value, json};

use crate::{
    EditorView,
    change_tracking::ScrollBarLayout,
    diagnostic_lines::{DiagnosticLine, lines_in_view},
    diagnostic_marks::{DiagnosticMark, DiagnosticMarks},
    editor_frame::EditorFrame,
    file_health::ReachedIssue,
    followed_settings::EditorSwitch,
    hidden_diagnostics::HiddenDiagnostics,
    whole_text_request::{AskedAbout, PendingAnswer, WholeTextQuestion, WholeTextRequest},
};

/// How often open documents were edited, which every document on screen observes, because an edit in one can change what is wrong in another (DIAG-011).
#[derive(Debug, Default)]
struct DocumentEdits {
    /// The number of edits of all documents since Rustide was started.
    count: u64,
}

impl Global for DocumentEdits {}

/// The request for the diagnostics of a document (DIAG-010). Those found are in the [`EditorModel`], which moves them.
#[derive(Debug, Default)]
pub(crate) struct DiagnosticsRequests {
    /// The request.
    pub(crate) request: WholeTextRequest,
    /// The version of the text that is counted in [`DocumentEdits`]; `None` until the text is open.
    counted: Option<TextVersion>,
    /// How many of the edits in [`DocumentEdits`] are this document's own.
    own_edits: u64,
    /// The diagnostics that the Error List was told last, while it shows them.
    listed: Option<ListedDiagnostics>,
    /// The marks in the vertical scroll bar.
    pub(crate) marks: DiagnosticMarks,
    /// The error or warning that a command went to last.
    pub(crate) reached: Option<ReachedIssue>,
}

/// The diagnostics of a document as the Error List was told them.
#[derive(Debug)]
struct ListedDiagnostics {
    /// The file.
    path: PathBuf,
    /// How many there were.
    count: usize,
    /// The version of the text in which they were at these places.
    version: TextVersion,
}

impl DiagnosticsRequests {
    /// Forgets the text, for one that is opened in its place or one that the language service does not have any more, which cancels the request under way.
    pub(crate) fn reset(&mut self) {
        self.request = WholeTextRequest::default();
        self.counted = None;
    }
}

/// The question what is wrong in a text.
#[derive(Debug)]
enum DiagnosticsQuestion {}

impl WholeTextQuestion for DiagnosticsQuestion {
    type Answer = DocumentDiagnostics;

    fn request_of(view: &mut EditorView) -> &mut WholeTextRequest {
        &mut view.diagnostics.request
    }

    fn ask(document: &mut dyn LanguageDocument, snapshot: &TextSnapshot) -> PendingAnswer<Self::Answer> {
        document.find_diagnostics(snapshot)
    }

    fn take(view: &mut EditorView, answer: Self::Answer, version: TextVersion, context: &mut Context<'_, EditorView>) {
        if let Ok(open) = view.model_mut() {
            open.set_diagnostics(answer, version);
        }
        view.show_in_error_list(context);
        view.follow_diagnostics_in_box(context);
    }
}

impl EditorView {
    /// Asks again when another document was edited, while this one is on screen and the returned subscription is kept (DIAG-011). A hidden one asks when it is
    /// shown, or when it has its turn.
    pub(crate) fn follow_other_documents(context: &mut Context<'_, Self>) -> Subscription {
        HiddenDiagnostics::add(context.weak_entity(), context);
        context.observe_global::<DocumentEdits>(|this, edits_context| {
            if this.visibility() == DocumentVisibility::Shown {
                this.follow_diagnostics(edits_context);
                this.follow_quick_actions(edits_context);
            }
        })
    }

    /// Asks the language service for the diagnostics of the current text, as [`Self::follow_whole_text`] does, or lets the editor of the document do it. Those
    /// that are there stay until the answer.
    pub(crate) fn follow_diagnostics(&mut self, context: &mut Context<'_, Self>) {
        self.count_edits(context);
        self.follow_in_error_list(context);
        if self.let_owner_ask(Self::follow_diagnostics, context) {
            return;
        }
        if let Some(about) = self.diagnostics_asked_about(context) {
            self.follow_whole_text::<DiagnosticsQuestion>(about, context);
        }
    }

    /// Tells the other documents when the text has changed since the last call. An editor that shows the text of another one counts nothing, because that one
    /// does.
    pub(crate) fn count_edits(&mut self, context: &mut Context<'_, Self>) {
        let Some(version) = self.model().map(EditorModel::version).filter(|_| self.owns_language_document()) else { return };
        let is_edited = self.diagnostics.counted.is_some_and(|counted| counted != version);
        self.diagnostics.counted = Some(version);
        if is_edited {
            self.diagnostics.own_edits = self.diagnostics.own_edits.saturating_add(1);
            context.update_default_global::<DocumentEdits, _>(|edits, _| edits.count = edits.count.saturating_add(1));
            HiddenDiagnostics::begin(context);
        }
    }

    /// Lets the Error List show the diagnostics of the text as it is (DIAG-050).
    fn show_in_error_list(&mut self, context: &mut Context<'_, Self>) {
        let Some(model) = self.model() else { return };
        let Some(found) = model.shared_diagnostics() else { return };
        let snapshot = model.snapshot();
        let path = self.file_path().to_path_buf();
        let listed = Some(ListedDiagnostics { path: path.clone(), count: found.diagnostics.len(), version: snapshot.version() });
        ErrorListService::report_document(context, &path, snapshot, found);
        self.diagnostics.listed = listed;
    }

    /// Brings the Error List up to date after something else than an answer (DIAG-051): after an edit it is told where the diagnostics are now, and a document
    /// that is another one now, or whose text was read anew, has no entries until its next answer. The list moves the places by itself, but as those of a
    /// build, so what text belongs to an entry is decided here, by the same rule as for the wavy lines (DIAG-020).
    fn follow_in_error_list(&mut self, context: &mut Context<'_, Self>) {
        let Some(listed) = &self.diagnostics.listed else { return };
        let open = self.model().filter(|_| listed.path == self.file_path() && self.owns_language_document());
        let now = open.and_then(|model| Some((model.diagnostics()?.diagnostics.len(), model.version())));
        match now {
            Some((count, version)) if count == listed.count && (count == 0 || version == listed.version) => {}
            Some(_) => self.show_in_error_list(context),
            None => self.take_from_error_list(context),
        }
    }

    /// Takes what the Error List shows of this document away, because it was closed (DIAG-051).
    pub(crate) fn take_from_error_list(&mut self, app: &mut App) {
        if let Some(listed) = self.diagnostics.listed.take() {
            ErrorListService::close_document(app, &listed.path);
        }
    }

    /// Returns the number of edits of the other documents since Rustide was started.
    pub(crate) fn edits_elsewhere(&self, app: &App) -> u64 {
        let edits = app.try_global::<DocumentEdits>().map_or(0, |edits| edits.count);
        edits.saturating_sub(self.diagnostics.own_edits)
    }

    /// Returns what decides the diagnostics of the document now, or `None` while no text is open.
    pub(crate) fn diagnostics_asked_about(&self, app: &App) -> Option<AskedAbout> {
        Some(AskedAbout { version: self.model()?.version(), knowledge: LanguageKnowledge::change_count(app), edits_elsewhere: self.edits_elsewhere(app) })
    }

    /// Returns the wavy lines of `frame`, which shows `model`, as [`lines_in_view`] does; none while the setting hides them (DIAG-035).
    pub(crate) fn diagnostic_lines(&self, model: &EditorModel, frame: &EditorFrame, column_count: usize) -> Vec<DiagnosticLine> {
        let shown = model.diagnostics().filter(|_| self.followed_settings.is_on(EditorSwitch::ShowErrorSquiggles));
        shown.map_or_default(|found| lines_in_view(&found.diagnostics, model, frame, column_count))
    }

    /// Returns everything that the scroll bar shows of `model`, whose marks are laid out as `layout` says; none while the setting hides them (DIAG-060).
    pub(crate) fn diagnostic_marks(&self, model: &EditorModel, layout: ScrollBarLayout) -> Rc<[DiagnosticMark]> {
        if self.followed_settings.is_on(EditorSwitch::ShowErrorsInScrollBar) { self.diagnostics.marks.of(model, layout) } else { Rc::from([]) }
    }

    /// Returns `state` with what is wrong in the text, in bytes of it, and whether that is known for the text as it is; `null` before the first answer
    /// (DIAG-036). Also with what the file health indicator tells of it (DIAG-061).
    pub(crate) fn with_diagnostics(&self, mut state: Value, app: &App) -> Value {
        if let Some(fields) = state.as_object_mut() {
            let is_current = self.diagnostics_asked_about(app).is_some_and(|about| self.diagnostics.request.is_answered(about));
            let found = self.model().and_then(EditorModel::diagnostics).map(|found| {
                json!({
                    "items": found.diagnostics.iter().map(item_state).collect::<Vec<_>>(),
                    "omittedCount": found.omitted_count,
                    "isSyntaxOnly": found.is_syntax_only,
                    "isCurrent": is_current,
                })
            });
            fields.insert("diagnostics".to_owned(), found.unwrap_or_default());
            fields.insert("fileHealth".to_owned(), self.file_health_state());
        }
        state
    }
}

/// Returns `diagnostic` for automation.
fn item_state(diagnostic: &Diagnostic) -> Value {
    json!({
        "start": diagnostic.range.start.get(),
        "end": diagnostic.range.end.get(),
        "id": &*diagnostic.id,
        "severity": severity_name(diagnostic.severity),
        "message": &*diagnostic.message,
        "helpAddress": diagnostic.help_address.as_deref(),
    })
}

/// Returns the name of `severity` in the state for automation.
pub(crate) const fn severity_name(severity: DiagnosticSeverity) -> &'static str {
    match severity {
        DiagnosticSeverity::Error => "error",
        DiagnosticSeverity::Warning => "warning",
        DiagnosticSeverity::Message => "message",
    }
}
