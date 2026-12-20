//! The marks of the symbol at the caret (specs/editor/symbol-highlights.md): when the language service is asked for them, and when they go.

use std::{ops::Range, sync::Arc, time::Duration};

use gpui::{App, AppContext, Context, Subscription, Task};
use rustide_commands::{CommandError, CommandId};
use rustide_editor::TextMarks;
use rustide_language::{LanguageServiceError, PendingHighlights, SymbolHighlight, SymbolHighlightKind};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_user_interface::{
    DocumentVisibility, GroupPlace, LanguageKnowledge, MarkedText, OptionsEntry, OptionsItem, OptionsPage, OptionsSetting, Setting, SettingsRegistry,
    TextMarkKind, register_options_page,
};
use serde_json::{Value, json};

use crate::{EditorView, selected_text::register_selected_text};

/// Whether the symbol at the caret is marked (SYMHIGH-021, OPTCSHARP-004).
pub(crate) const HIGHLIGHT_SYMBOL: Setting<bool> = Setting {
    name: "editor.highlight-symbol-references",
    default: true,
    description: "Whether all places in a document are marked that mean the same as the name at the caret. While it is off, nothing is asked for.",
};

/// The page of the options window with the setting.
const ADVANCED_PAGE: OptionsEntry = OptionsEntry {
    id: "text-editor.c-sharp.advanced",
    name: "Advanced",
    parent: Some("text-editor.c-sharp"),
    place: Some(GroupPlace::new(400)),
    search_words: &["highlight", "references"],
};

/// How long the caret must rest before the symbol is asked for (SYMHIGH-003).
const REST_TIME: Duration = Duration::from_millis(200);

/// The longest name that is asked about, in characters, so that a very long line costs nothing.
const LONGEST_NAME: usize = 1_000;

/// The mark of a declaration (SYMHIGH-002).
static DEFINITION: TextMarkKind = TextMarkKind {
    id: "editor.symbol-definition",
    order: 1,
    fill: |colors| colors.symbol_definition,
    border: Some(|colors| colors.symbol_definition_border),
    scroll_bar: None,
};

/// The mark of every other place.
static REFERENCE: TextMarkKind = TextMarkKind {
    id: "editor.symbol-reference",
    order: 2,
    fill: |colors| colors.symbol_reference,
    border: Some(|colors| colors.symbol_reference_border),
    scroll_bar: None,
};

/// The marked symbol of an editor and the request for it.
#[derive(Debug, Default)]
pub(crate) struct SymbolHighlights {
    /// What was asked for last, or is about to be.
    asked: Option<AskedSymbol>,
    /// What is marked.
    shown: Option<SymbolMarks>,
    /// Waits for the caret to rest and then for the answer. Dropping it cancels the request.
    task: Option<Task<()>>,
}

/// What a symbol is asked for with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AskedSymbol {
    /// Where the caret is.
    position: ByteOffset,
    /// What the answer depends on besides.
    state: KnownState,
}

/// What an answer holds for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KnownState {
    /// The version of the text.
    version: TextVersion,
    /// What the language services know, by the number of changes.
    knowledge: u64,
    /// The run of the language service.
    service_run: u64,
}

/// The marks of one symbol, all for the same version of the text.
#[derive(Debug, Clone)]
struct SymbolMarks {
    /// Where it is declared.
    definitions: TextMarks,
    /// Where it is used.
    references: TextMarks,
}

impl SymbolMarks {
    /// Returns the marks for `highlights` of the text at `version`, which is `length` long, or `None` when there are none or they cannot be marked.
    fn new(highlights: &[SymbolHighlight], length: ByteOffset, version: TextVersion) -> Option<Self> {
        if highlights.is_empty() {
            return None;
        }
        if highlights.iter().any(|highlight| highlight.range.end > length) {
            tracing::warn!("a language service found a symbol past the end of the text");
            return None;
        }
        let of_kind = |kind| {
            let ranges: Arc<[Range<ByteOffset>]> = highlights.iter().filter(|highlight| highlight.kind == kind).map(|found| found.range.clone()).collect();
            TextMarks::new(ranges, version)
        };
        match (of_kind(SymbolHighlightKind::Definition), of_kind(SymbolHighlightKind::Reference)) {
            (Ok(definitions), Ok(references)) => Some(Self { definitions, references }),
            (Err(error), _) | (_, Err(error)) => {
                tracing::warn!(%error, "the places of a symbol cannot be marked");
                None
            }
        }
    }

    /// Returns whether `position` of the text at `version` is in one of the places or right behind it.
    fn touch(&self, position: ByteOffset, version: TextVersion) -> bool {
        let is_at = |marks: &TextMarks| marks.version() == version && !marks.touching(position..position, |offset, _| offset).is_empty();
        is_at(&self.definitions) || is_at(&self.references)
    }
}

/// Registers the settings of the marks of a symbol and of a selected text, and their pages of the options window.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when a setting or a page is already registered.
pub(crate) fn register_highlights(app: &mut App) -> Result<(), CommandError> {
    register_selected_text(app)?;
    let duplicate = |id| CommandError::DuplicateId { id: CommandId::new(id) };
    SettingsRegistry::register(app, &HIGHLIGHT_SYMBOL).map_err(duplicate)?;
    let setting = OptionsSetting::check_box(&HIGHLIGHT_SYMBOL, "Highlight references to symbol under cursor").harmless_for_agents();
    register_options_page(app, OptionsPage { entry: ADVANCED_PAGE, contents: vec![OptionsItem::Setting(setting)] }).map_err(|_| duplicate(ADVANCED_PAGE.id))
}

impl EditorView {
    /// Shows or takes away both kinds of marks when their settings change, while the returned subscription is kept (SYMHIGH-021).
    pub(crate) fn follow_highlight_settings(context: &mut Context<'_, Self>) -> Subscription {
        context.observe_global::<SettingsRegistry>(Self::follow_highlights)
    }

    /// Brings the marks of the symbol at the caret and those of the selected text up to date with the text, the caret and the settings. Costs next to nothing
    /// when none of them has changed.
    pub(crate) fn follow_highlights(&mut self, context: &mut Context<'_, Self>) {
        self.follow_symbol(context);
        self.follow_selected_text(context);
    }

    /// Gives up the request for the symbol, if there is one, because the document is not on the screen any more. It is asked for again when it is.
    pub(crate) fn pause_symbol(&mut self) {
        if self.marks.symbol.task.take().is_some() {
            self.marks.symbol.asked = None;
        }
    }

    /// Returns what is marked in view, for automation (SYMHIGH-022).
    pub(crate) fn highlights_state(&self) -> Value {
        json!({ "symbol": self.symbol_state(), "selection": { "count": self.marks.selected_text.count() } })
    }

    /// Returns the marks of the symbol in view, in the order of the text.
    fn symbol_state(&self) -> Vec<Value> {
        let (Some(model), Some(shown)) = (self.model(), &self.marks.symbol.shown) else { return Vec::new() };
        let in_view = self.lines_in_view(model, &model.snapshot());
        let mut places = Vec::new();
        for (marks, kind) in [(&shown.definitions, "definition"), (&shown.references, "reference")] {
            let touching = if model.knows(marks) { marks.touching(in_view.clone(), model.map_from(marks)) } else { Vec::new() };
            places.extend(touching.into_iter().map(|place| (place, kind)));
        }
        places.sort_by_key(|(place, _)| place.start);
        places.into_iter().map(|(place, kind)| json!({ "start": place.start.get(), "end": place.end.get(), "kind": kind })).collect()
    }

    /// Marks the symbol at the caret once it has rested there, and takes the marks away when they are not for this place any more (SYMHIGH-003).
    fn follow_symbol(&mut self, context: &mut Context<'_, Self>) {
        if self.visibility() != DocumentVisibility::Shown {
            return;
        }
        let Some(asked) = self.symbol_at_caret(context) else {
            self.marks.symbol.asked = None;
            self.marks.symbol.task = None;
            self.show_symbol(None, context);
            return;
        };
        let is_marked = self.marks.symbol.shown.as_ref().is_some_and(|shown| shown.touch(asked.position, asked.state.version));
        let is_known = self.marks.symbol.asked.is_some_and(|known| known == asked || (is_marked && known.state == asked.state));
        if is_known {
            return;
        }
        if !is_marked {
            self.show_symbol(None, context);
        }
        self.ask_for_symbol(asked, context);
    }

    /// Returns what to ask for: the caret's place when it is in a name or directly behind it and nothing beyond that name is selected; `None` when nothing is
    /// to be marked.
    fn symbol_at_caret(&mut self, app: &App) -> Option<AskedSymbol> {
        if !SettingsRegistry::get(app, &HIGHLIGHT_SYMBOL) {
            return None;
        }
        let model = self.model().filter(|model| model.selections().is_single())?;
        let (snapshot, selection) = (model.snapshot(), model.selection());
        let name = name_around(&snapshot, selection.head)?;
        if selection.start() < name.start || name.end < selection.end() {
            return None;
        }
        self.language_document()?;
        let state = KnownState { version: snapshot.version(), knowledge: LanguageKnowledge::change_count(app), service_run: self.service_run() };
        Some(AskedSymbol { position: selection.head, state })
    }

    /// Asks for the symbol once the caret has rested, in place of any earlier request, and marks the answer.
    fn ask_for_symbol(&mut self, asked: AskedSymbol, context: &mut Context<'_, Self>) {
        let resting = context.background_executor().timer(REST_TIME);
        let task = context.spawn(async move |view, task_context| {
            resting.await;
            let Ok(Some((request, length))) = view.update(task_context, |this, _| this.request_symbol(asked)) else { return };
            let answer = request.await;
            // There can be very many places, and making marks looks at each.
            let marks = task_context.background_spawn(async move { marks_of(answer, length, asked.state.version) }).await;
            let shown = view.update(task_context, |this, update_context| {
                this.marks.symbol.task = None;
                let is_current = this.model().is_some_and(|model| model.version() == asked.state.version);
                this.show_symbol(marks.filter(|_| is_current), update_context);
            });
            if let Err(error) = shown {
                tracing::debug!(%error, "an editor closed before its symbol was marked");
            }
        });
        self.marks.symbol.asked = Some(asked);
        self.marks.symbol.task = Some(task);
    }

    /// Sends the request for `asked`, and returns it with the length of the text, or `None` when the text is another one now.
    fn request_symbol(&mut self, asked: AskedSymbol) -> Option<(PendingHighlights, ByteOffset)> {
        let snapshot = self.model()?.snapshot();
        if snapshot.version() != asked.state.version {
            return None;
        }
        Some((self.language_document()?.highlight_symbol(&snapshot, asked.position), snapshot.length()))
    }

    /// Shows `marks` in place of those before, or takes these away.
    fn show_symbol(&mut self, marks: Option<SymbolMarks>, context: &mut Context<'_, Self>) {
        if marks.is_none() && self.marks.symbol.shown.is_none() {
            return;
        }
        self.marks.set(&DEFINITION, marks.as_ref().map(|shown| shown.definitions.clone()));
        self.marks.set(&REFERENCE, marks.as_ref().map(|shown| shown.references.clone()));
        self.marks.symbol.shown = marks;
        context.notify();
    }
}

/// Returns the marks for `answer` about the text at `version`, which is `length` long; `None` when the service could not answer (SYMHIGH-005).
fn marks_of(answer: Result<Vec<SymbolHighlight>, LanguageServiceError>, length: ByteOffset, version: TextVersion) -> Option<SymbolMarks> {
    match answer {
        Ok(highlights) => SymbolMarks::new(&highlights, length, version),
        Err(error) => {
            tracing::debug!(%error, "the symbol at the caret was not found");
            None
        }
    }
}

/// Returns the letters, digits and underscores around `offset`, or `None` when there are none or far too many for a name.
fn name_around(snapshot: &TextSnapshot, offset: ByteOffset) -> Option<Range<ByteOffset>> {
    let is_in_name = |character: &char| character.is_alphanumeric() || *character == '_';
    let length_of = |characters: &mut dyn Iterator<Item = char>| {
        let (count, length) = characters
            .take(LONGEST_NAME)
            .fold((0_usize, 0_usize), |(count, length), character| (count.saturating_add(1), length.saturating_add(character.len_utf8())));
        (count < LONGEST_NAME).then_some(length)
    };
    let before = length_of(&mut snapshot.chars_before(offset).take_while(is_in_name))?;
    let after = length_of(&mut snapshot.chars_after(offset).take_while(is_in_name))?;
    let name = ByteOffset::new(offset.get().saturating_sub(before))..ByteOffset::new(offset.get().saturating_add(after));
    (!name.is_empty()).then_some(name)
}
