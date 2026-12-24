//! How much is selected, as the bottom bar and automation say it (specs/editor/selection-count.md).

use gpui::{AnyElement, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, Window, div};
use rustide_editor::{EditorModel, Selections};
use rustide_text::{ByteOffset, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::Setting;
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
    description: "Whether the bottom bar of the text editor shows how many characters are selected, and how many carets there are when there is more than one.",
};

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
        // The number of characters is there too when nothing is selected, so that the item keeps its width while a rectangle gets one.
        let widest = selection_count_text(all_nines(snapshot.character_count_in(ByteOffset::default()..snapshot.length())), carets);
        let counted = &mut self.counted_selections;
        if let Some((source, characters)) = recounted {
            counted.source = Some((version, source));
            counted.characters = characters;
        }
        counted.room.fit(widest.unwrap_or_default(), theme, window);
    }

    /// Returns the item, which says how much is selected, or `None` when there is nothing to say, the setting is off, or the bar is too narrow for it beside
    /// the others (SELCOUNT-001, SELCOUNT-003).
    pub(crate) fn render_selection_count(&self, model: &EditorModel, theme: &Theme, window: &Window) -> Option<AnyElement> {
        if !self.followed_settings.shows_in_bottom_bar(EditorSwitch::ShowSelectionCount) {
            return None;
        }
        let counted = &self.counted_selections;
        let text = selection_count_text(counted.characters, model.selections().count())?;
        let width = counted.room.width();
        let needed = f32::from(width) + theme.metrics.editor_bottom_bar_gap.get() + self.typing_mode_room(theme, window);
        if self.bottom_bar_room < needed {
            return None;
        }
        let shown = div().debug_selector(|| "editor-selection-count".to_owned()).flex_none().min_w(width).flex().justify_end().child(text);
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

/// Returns what the item says for `characters` that are selected and `carets`, or `None` when that is nothing: with one caret and nothing selected.
fn selection_count_text(characters: usize, carets: usize) -> Option<String> {
    match (characters > 0, carets > 1) {
        (false, false) => None,
        (true, false) => Some(format!("Sel: {characters}")),
        (false, true) => Some(format!("Carets: {carets}")),
        (true, true) => Some(format!("Sel: {characters}   Carets: {carets}")),
    }
}

#[cfg(test)]
#[path = "../tests/unit/selection_count.rs"]
mod tests;
