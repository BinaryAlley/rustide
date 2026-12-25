//! The fading of unnecessary code (SYNTAX-085 to SYNTAX-090 in specs/editor/syntax-coloring.md): the request that finds it, the settings that decide which of
//! it is faded, and where it is in a frame.

use std::ops::Range;

use gpui::{App, Context, Subscription};
use rustide_commands::{CommandError, CommandId};
use rustide_editor::{EditorModel, shown_characters};
use rustide_language::{LanguageDocument, UnnecessaryCode, UnnecessaryCodeKind};
use rustide_text::{LineIndex, TextSnapshot, TextVersion};
use rustide_user_interface::{LanguageKnowledge, Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    EditorView,
    editor_frame::EditorFrame,
    whole_text_request::{AskedAbout, PendingAnswer, WholeTextQuestion, WholeTextRequest},
};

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

/// The request for the unnecessary code of a document (SYNTAX-087), and what of it is faded. The pieces found are in the [`EditorModel`], which moves them.
#[derive(Debug)]
pub(crate) struct UnnecessaryCodeRequests {
    /// Which pieces are faded.
    settings: FadingSettings,
    /// The request.
    request: WholeTextRequest,
}

impl UnnecessaryCodeRequests {
    /// Creates those of an editor whose text is not open yet.
    pub(crate) fn new(app: &App) -> Self {
        Self { settings: FadingSettings::read(app), request: WholeTextRequest::default() }
    }

    /// Forgets the text, for one that is opened in its place or one that the language service does not have any more, which cancels the request under way.
    pub(crate) fn reset(&mut self) {
        self.request = WholeTextRequest::default();
    }
}

/// The question which code of a text is unnecessary.
#[derive(Debug)]
enum UnnecessaryCodeQuestion {}

impl WholeTextQuestion for UnnecessaryCodeQuestion {
    type Answer = Vec<UnnecessaryCode>;

    fn request_of(view: &mut EditorView) -> &mut WholeTextRequest {
        &mut view.unnecessary_code.request
    }

    fn ask(document: &mut dyn LanguageDocument, snapshot: &TextSnapshot) -> PendingAnswer<Self::Answer> {
        document.find_unnecessary_code(snapshot)
    }

    fn take(view: &mut EditorView, answer: Self::Answer, version: TextVersion, _context: &mut Context<'_, EditorView>) {
        if let Ok(open) = view.model_mut() {
            open.set_unnecessary_code(answer, version);
        }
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

    /// Asks the language service for the unnecessary code of the current text, as [`Self::follow_whole_text`] does, or lets the editor of the document do it.
    /// The fading that is there stays until the answer.
    pub(crate) fn follow_unnecessary_code(&mut self, context: &mut Context<'_, Self>) {
        if self.let_owner_ask(Self::follow_unnecessary_code, context) {
            return;
        }
        let Some(version) = self.model().map(EditorModel::version) else { return };
        let about = AskedAbout { version, knowledge: LanguageKnowledge::change_count(context), edits_elsewhere: 0 };
        self.follow_whole_text::<UnnecessaryCodeQuestion>(about, context);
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
