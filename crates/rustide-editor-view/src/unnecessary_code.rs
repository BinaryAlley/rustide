//! The fading of unnecessary code (SYNTAX-085 to SYNTAX-090 in specs/editor/syntax-coloring.md): the request that finds it, the settings that decide which of
//! it is faded, and where it is in a frame.

use std::{ops::Range, time::Duration};

use gpui::{App, Context, Subscription, Task};
use rustide_commands::{CommandError, CommandId};
use rustide_editor::{EditorModel, shown_characters};
use rustide_language::{LanguageServiceError, UnnecessaryCode, UnnecessaryCodeKind};
use rustide_text::{LineIndex, TextVersion};
use rustide_user_interface::{DocumentVisibility, LanguageKnowledge, Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::{EditorView, editor_frame::EditorFrame, failed_requests::FailedRequests, inheritance_margin::QUIET_TIME};

/// Whether `using` directives that nothing needs are faded (SYNTAX-089).
pub(crate) const FADE_OUT_UNUSED_USINGS: Setting<bool> =
    Setting { name: "csharp.fade-out-unused-usings", default: true, description: "Whether using directives that nothing in the file needs are drawn faded." };

/// Whether statements that can never run are faded (SYNTAX-089).
pub(crate) const FADE_OUT_UNREACHABLE_CODE: Setting<bool> = Setting {
    name: "csharp.fade-out-unreachable-code",
    default: true,
    description: "Whether statements that can never run, such as those after a return, are drawn faded.",
};

/// Which unnecessary code is faded, as the settings say now (SYNTAX-089).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FadingSettings {
    /// Whether unused `using` directives are.
    unused_usings: bool,
    /// Whether statements that can never run are.
    unreachable_code: bool,
}

impl FadingSettings {
    /// Returns the settings as the settings registry holds them.
    fn read(app: &App) -> Self {
        Self { unused_usings: SettingsRegistry::get(app, &FADE_OUT_UNUSED_USINGS), unreachable_code: SettingsRegistry::get(app, &FADE_OUT_UNREACHABLE_CODE) }
    }

    /// Returns whether code of `kind` is faded.
    const fn fades(self, kind: UnnecessaryCodeKind) -> bool {
        match kind {
            UnnecessaryCodeKind::UnusedUsing => self.unused_usings,
            UnnecessaryCodeKind::UnreachableStatement => self.unreachable_code,
            UnnecessaryCodeKind::RedundantCast | UnnecessaryCodeKind::UnneededThis => true,
        }
    }
}

/// How far the question about the current text and knowledge got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FadingProgress {
    /// The text was edited and has to stay still for [`QUIET_TIME`] first.
    Settling,
    /// It can be asked as soon as the document is on screen and has its colors.
    Due,
    /// It was asked, or is repeated after a pause.
    Asked,
    /// It was answered.
    Answered,
}

/// The request for the unnecessary code of a document, one at a time (SYNTAX-087). The pieces found are in the [`EditorModel`], which moves them.
#[derive(Debug)]
pub(crate) struct UnnecessaryCodeRequests {
    /// Which pieces are faded.
    settings: FadingSettings,
    /// The version of the text and the knowledge of the language services that the rest is about; `None` until the text is open.
    known: Option<(TextVersion, u64)>,
    /// How far the question about them got.
    progress: FadingProgress,
    /// The requests about them that failed in a row.
    failed: FailedRequests,
    /// Waits for the text to stay still, or for the answer; dropping it cancels the request.
    task: Option<Task<()>>,
}

impl UnnecessaryCodeRequests {
    /// Creates those of an editor whose text is not open yet.
    pub(crate) fn new(app: &App) -> Self {
        Self { settings: FadingSettings::read(app), known: None, progress: FadingProgress::Due, failed: FailedRequests::default(), task: None }
    }

    /// Forgets the text, for one that is opened in its place or one that the language service does not have any more, which cancels the request under way.
    pub(crate) fn reset(&mut self) {
        self.known = None;
        self.progress = FadingProgress::Due;
        self.failed = FailedRequests::default();
        self.task = None;
    }
}

/// Registers the settings of the fading.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_unnecessary_code(app: &mut App) -> Result<(), CommandError> {
    let duplicate = |name: &'static str| CommandError::DuplicateId { id: CommandId::new(name) };
    SettingsRegistry::register(app, &FADE_OUT_UNUSED_USINGS).map_err(duplicate)?;
    SettingsRegistry::register(app, &FADE_OUT_UNREACHABLE_CODE).map_err(duplicate)
}

impl EditorView {
    /// Fades by the settings as they change, without asking again (SYNTAX-089), while the returned subscription is kept.
    pub(crate) fn follow_fading_settings(context: &mut Context<'_, Self>) -> Subscription {
        context.observe_global::<SettingsRegistry>(|this, settings_context| {
            let settings = FadingSettings::read(settings_context);
            if this.unnecessary_code.settings != settings {
                this.unnecessary_code.settings = settings;
                settings_context.notify();
            }
        })
    }

    /// Asks the language service for the unnecessary code of the current text once for each text and each knowledge of the language services: when the document
    /// is on screen, has its colors, and an edited text has stayed still for [`QUIET_TIME`] (SYNTAX-087). Something newer cancels the request under way. The
    /// fading that is there stays until the answer.
    pub(crate) fn follow_unnecessary_code(&mut self, context: &mut Context<'_, Self>) {
        let Some(version) = self.model().map(EditorModel::version).filter(|_| self.has_language_document()) else { return };
        self.note_text_and_knowledge(version, LanguageKnowledge::change_count(context), context);
        if self.unnecessary_code.progress != FadingProgress::Due || self.visibility() != DocumentVisibility::Shown || !self.has_colors_in_view() {
            return;
        }
        let service_run = self.service_run();
        let executor = context.background_executor().clone();
        let Some(pause) = self.unnecessary_code.failed.pause(executor.now(), service_run) else { return };
        self.unnecessary_code.progress = FadingProgress::Asked;
        self.unnecessary_code.task = Some(context.spawn(async move |view, task_context| {
            if !pause.is_zero() {
                executor.timer(pause).await;
            }
            let asked = view.update(task_context, |this, _| {
                // What waited to be repeated can wait until the document is shown.
                if this.visibility() != DocumentVisibility::Shown {
                    this.unnecessary_code.progress = FadingProgress::Due;
                    return None;
                }
                let snapshot = this.model()?.snapshot();
                Some(this.language_document()?.find_unnecessary_code(&snapshot))
            });
            let Ok(Some(request)) = asked else { return };
            let answer = request.await;
            if let Err(error) = view.update(task_context, |this, update_context| this.finish_unnecessary_code(answer, version, update_context)) {
                tracing::debug!(%error, "an editor closed before its unnecessary code was found");
            }
        }));
    }

    /// Begins anew when the text at `version` or `knowledge`, what the language services know, is not what was asked about last.
    fn note_text_and_knowledge(&mut self, version: TextVersion, knowledge: u64, context: &mut Context<'_, Self>) {
        let requests = &mut self.unnecessary_code;
        if requests.known == Some((version, knowledge)) {
            return;
        }
        let is_edited = requests.known.is_some_and(|(known_version, _)| known_version != version);
        let is_settling = is_edited || requests.progress == FadingProgress::Settling;
        requests.known = Some((version, knowledge));
        requests.failed = FailedRequests::default();
        if !is_settling {
            requests.progress = FadingProgress::Due;
            requests.task = None;
        } else if is_edited {
            requests.progress = FadingProgress::Settling;
            requests.task = Some(Self::settle_after(QUIET_TIME, context));
        }
    }

    /// Goes on with the question when the text has stayed still for `quiet_time`.
    fn settle_after(quiet_time: Duration, context: &Context<'_, Self>) -> Task<()> {
        let executor = context.background_executor().clone();
        context.spawn(async move |view, task_context| {
            executor.timer(quiet_time).await;
            let settled = view.update(task_context, |this, update_context| {
                this.unnecessary_code.progress = FadingProgress::Due;
                this.follow_unnecessary_code(update_context);
            });
            if let Err(error) = settled {
                tracing::debug!(%error, "an editor closed before its unnecessary code was asked for");
            }
        })
    }

    /// Takes `answer`, the unnecessary code of the text at `version`, in the place of all that is faded. A failure is repeated as [`FailedRequests`] says, and
    /// changes nothing that is shown.
    fn finish_unnecessary_code(&mut self, answer: Result<Vec<UnnecessaryCode>, LanguageServiceError>, version: TextVersion, context: &mut Context<'_, Self>) {
        match answer {
            Ok(pieces) => {
                self.unnecessary_code.progress = FadingProgress::Answered;
                self.unnecessary_code.failed = FailedRequests::default();
                if let Ok(open) = self.model_mut() {
                    open.set_unnecessary_code(pieces, version);
                }
                context.notify();
            }
            Err(error) => {
                tracing::debug!(%error, "the unnecessary code of a document was not found");
                self.unnecessary_code.progress = FadingProgress::Due;
                if matches!(error, LanguageServiceError::Failed { .. } | LanguageServiceError::Unavailable { .. }) {
                    let service_run = self.service_run();
                    self.unnecessary_code.failed.add(context.background_executor().now(), service_run);
                    self.follow_unnecessary_code(context);
                }
            }
        }
    }

    /// Returns the pieces of `model` that are faded, in the order of the text.
    fn faded_code<'model>(&self, model: &'model EditorModel) -> impl Iterator<Item = &'model UnnecessaryCode> + use<'model> {
        let settings = self.unnecessary_code.settings;
        model.unnecessary_code().iter().filter(move |piece| settings.fades(piece.kind))
    }

    /// Returns the columns of `frame` whose text is faded, as [`columns_of`] does.
    pub(crate) fn faded_columns(&self, model: &EditorModel, frame: &EditorFrame, column_count: usize) -> Vec<(usize, Range<usize>)> {
        columns_of(self.faded_code(model), model, frame, column_count)
    }

    /// Returns which text is faded and why, for automation, in bytes of the text (SYNTAX-090).
    pub(crate) fn faded_code_state(&self) -> Value {
        let Some(model) = self.model() else { return Value::Null };
        self.faded_code(model).map(|piece| json!({ "start": piece.range.start.get(), "end": piece.range.end.get(), "kind": kind_name(piece.kind) })).collect()
    }
}

/// Returns the columns of `frame` whose text is in one of `pieces`, each with the number of its line, in order and none over another, so that text in several
/// pieces is faded once (SYNTAX-090). `pieces` are in the order of the text of `model`, which `frame` shows, of each line at most `column_count` columns.
fn columns_of<'model>(
    pieces: impl Iterator<Item = &'model UnnecessaryCode>,
    model: &EditorModel,
    frame: &EditorFrame,
    column_count: usize,
) -> Vec<(usize, Range<usize>)> {
    let snapshot = model.snapshot();
    let line_of = |number: usize| LineIndex::new(number.saturating_sub(1));
    let (Some(first), Some(last)) = (frame.rows.first(), frame.rows.last()) else { return Vec::new() };
    let (Some(start), Some(end)) = (snapshot.line_start(line_of(first.number)), snapshot.line_end(line_of(last.number))) else { return Vec::new() };
    let in_view: Vec<_> = pieces.take_while(|piece| piece.range.start < end).filter(|piece| piece.range.end > start).map(|piece| &piece.range).collect();
    if in_view.is_empty() {
        return Vec::new();
    }
    let mut faded: Vec<(usize, Range<usize>)> = Vec::new();
    // The name of a collapsed region stands in the place of its line, whose text is not drawn then.
    for row in frame.rows.iter().filter(|row| !row.text.is_empty()) {
        let line = line_of(row.number);
        let (Some(line_start), Some(line_end)) = (snapshot.line_start(line), snapshot.line_end(line)) else { continue };
        let mut of_line = in_view.iter().filter(|range| range.start < line_end && range.end > line_start).peekable();
        if of_line.peek().is_none() {
            continue;
        }
        let text = snapshot.line_text(line).unwrap_or_default();
        let mut faded_until = line_start;
        for character in shown_characters(&text, row.first_column..row.first_column.saturating_add(column_count), model.settings().column_layout()) {
            let offset = line_start.get().saturating_add(character.offset);
            while let Some(piece) = of_line.next_if(|range| range.start.get() <= offset) {
                faded_until = faded_until.max(piece.end);
            }
            if offset >= faded_until.get() {
                continue;
            }
            let columns = character.column..character.column.saturating_add(character.count);
            match faded.last_mut().filter(|(number, before)| *number == row.number && before.end == columns.start) {
                Some((_, before)) => before.end = columns.end,
                None => faded.push((row.number, columns)),
            }
        }
    }
    faded
}

/// Returns the name of `kind` in the state for automation.
const fn kind_name(kind: UnnecessaryCodeKind) -> &'static str {
    match kind {
        UnnecessaryCodeKind::UnusedUsing => "unusedUsing",
        UnnecessaryCodeKind::RedundantCast => "redundantCast",
        UnnecessaryCodeKind::UnneededThis => "unneededThis",
        UnnecessaryCodeKind::UnreachableStatement => "unreachableStatement",
    }
}

#[cfg(test)]
#[path = "../tests/unit/unnecessary_code.rs"]
mod tests;
