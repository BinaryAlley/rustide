//! How much is selected, as the bottom bar and automation say it (specs/editor/selection-count.md).

use gpui::{AnyElement, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, Window, div};
use rustide_editor::{EditorModel, Selections};
use rustide_text::{ByteOffset, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{Setting, text_width};
use serde_json::Value;

use crate::{
    EditorView,
    followed_settings::EditorSwitch,
    text_room::{TextRoom, all_nines},
};

/// Whether the bottom bar says how much is selected (SELCOUNT-006).
pub(crate) const SHOW_SELECTION_COUNT: Setting<bool> = Setting {
    name: "editor.show-selection-count",
    default: true,
    description: "Whether the bottom bar of the text editor shows how many characters are selected and how many carets there are.",
};

/// The number of characters that the item counts with where the place of the horizontal scroll bar is decided (SELCOUNT-003).
const WIDEST_COUNT: usize = 9_999_999;

/// What was counted in one pane, with the room of the text that says it.
#[derive(Debug, Default)]
pub(crate) struct CountedSelections {
    /// The version of the text and the selections in it that were counted.
    source: Option<(TextVersion, Selections)>,
    /// How many characters are selected.
    characters: usize,
    /// The room of the text.
    room: TextRoom,
}

impl EditorView {
    /// Counts what is selected when the selections or the text changed since the last frame, and makes room for the item (SELCOUNT-003, SELCOUNT-004).
    pub(crate) fn follow_selection_count(&mut self, theme: &Theme, window: &Window) {
        if !self.followed_settings.shows_in_bottom_bar(EditorSwitch::ShowSelectionCount) {
            return;
        }
        let Some(model) = self.model() else { return };
        let (version, selections, snapshot) = (model.version(), model.selections(), model.snapshot());
        let is_known = self.counted_selections.source.as_ref().is_some_and(|(of, counted)| *of == version && counted == selections);
        let recounted = (!is_known).then(|| (selections.clone(), selected_character_count(model)));
        let carets = if selections.is_single() { 1 } else { all_nines(selections.count()) };
        let widest = selection_count_text(all_nines(snapshot.character_count_in(ByteOffset::default()..snapshot.length())), carets);
        let counted = &mut self.counted_selections;
        if let Some((source, characters)) = recounted {
            counted.source = Some((version, source));
            counted.characters = characters;
        }
        counted.room.fit(widest, theme, window);
    }

    /// Returns how much room the item takes in the bottom bar, with the gap beside it, whatever is selected and however long the text is.
    pub(crate) fn selection_count_room(&self, theme: &Theme, window: &Window) -> f32 {
        if !self.followed_settings.shows_in_bottom_bar(EditorSwitch::ShowSelectionCount) {
            return 0.0;
        }
        f32::from(text_width(window, theme, &selection_count_text(WIDEST_COUNT, 1))) + theme.metrics.editor_bottom_bar_gap.get()
    }

    /// Returns the item, which says how much is selected, or `None` when it is not shown or the bar is too narrow for it (SELCOUNT-001, SELCOUNT-003).
    pub(crate) fn render_selection_count(&self, model: &EditorModel) -> Option<AnyElement> {
        if !self.followed_settings.shows_in_bottom_bar(EditorSwitch::ShowSelectionCount) || self.bottom_bar_room < 0.0 {
            return None;
        }
        let counted = &self.counted_selections;
        let text = selection_count_text(counted.characters, model.selections().count());
        let shown = div().debug_selector(|| "editor-selection-count".to_owned()).flex_none().min_w(counted.room.width()).flex().justify_end().child(text);
        Some(shown.into_any_element())
    }
}

/// Returns `state` of an editor of `model` with how much is selected added (SELCOUNT-007).
pub(crate) fn with_selection_count(mut state: Value, model: Option<&EditorModel>) -> Value {
    if let (Some(fields), Some(model)) = (state.as_object_mut(), model) {
        fields.insert("selectedCharacterCount".to_owned(), selected_character_count(model).into());
        fields.insert("caretCount".to_owned(), model.selections().count().into());
    }
    state
}

/// Returns how many characters are selected in `model`, in all selections together. No text is walked through (SELCOUNT-002, SELCOUNT-004).
fn selected_character_count(model: &EditorModel) -> usize {
    let snapshot = model.snapshot();
    model.selections().all().filter(|selection| !selection.is_empty()).map(|selection| snapshot.character_count_in(selection.range())).sum()
}

/// Returns what the item says for `characters` that are selected and `carets`.
fn selection_count_text(characters: usize, carets: usize) -> String {
    if carets > 1 { format!("Sel: {characters}   Carets: {carets}") } else { format!("Sel: {characters}") }
}
