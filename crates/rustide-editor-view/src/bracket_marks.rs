//! The marks of the brackets at the carets (BRACKET-010 to BRACKET-015 in specs/editor/brackets.md).

use std::{ops::Range, sync::Arc};

use gpui::Context;
use rustide_editor::{EditorModel, TextMarks};
use rustide_text::{ByteOffset, TextVersion};
use rustide_user_interface::{MarkBorder, TextMarkKind};
use serde_json::{Value, json};

use crate::{EditorView, followed_settings::EditorSwitch};

/// The mark of a bracket, which lies over those of a symbol and of a selected text and under those of a search (BRACKET-014).
static MATCHING_BRACKET: TextMarkKind = TextMarkKind {
    id: "editor.matching-bracket",
    order: 4,
    fill: |colors| colors.matching_bracket,
    border: Some(MarkBorder::Solid(|colors| colors.matching_bracket_border)),
    scroll_bar: None,
    text: None,
    margin_icon: None,
    line_bar: None,
};

/// The brackets that are marked in an editor.
#[derive(Debug, Default)]
pub(crate) struct BracketMarks {
    /// Where they are, in the order of the text, and the version of that text; `None` when there are none.
    shown: Option<(Vec<Range<ByteOffset>>, TextVersion)>,
}

impl EditorView {
    /// Marks the brackets at the carets as the text, its colors, the carets and the setting are now (BRACKET-015). It does not search the text for a partner,
    /// so it is quick wherever that is (BRACKET-031).
    pub(crate) fn follow_brackets(&mut self, context: &mut Context<'_, Self>) {
        let brackets = self.brackets_to_mark();
        let version = self.model().map_or_default(EditorModel::version);
        let wanted = (!brackets.is_empty()).then_some((brackets, version));
        if self.marks.brackets.shown == wanted {
            return;
        }
        let marks = wanted.as_ref().and_then(|(places, of_version)| TextMarks::new(Arc::from(places.as_slice()), *of_version).ok());
        self.marks.set(&MATCHING_BRACKET, marks);
        self.marks.brackets.shown = wanted;
        context.notify();
    }

    /// Returns the marked brackets, for automation (BRACKET-032).
    pub(crate) fn matching_brackets_state(&self) -> Value {
        self.brackets_to_mark().into_iter().map(|place| json!({ "start": place.start.get(), "end": place.end.get() })).collect()
    }

    /// Returns where the brackets are that belong to the carets, in the order of the text and each once.
    fn brackets_to_mark(&self) -> Vec<Range<ByteOffset>> {
        let Some(model) = self.model().filter(|_| self.followed_settings.is_on(EditorSwitch::AutomaticDelimiterHighlighting)) else { return Vec::new() };
        let (brackets, selections) = (model.brackets(), model.selections());
        let carets = selections.all().zip(selections.virtual_spaces()).filter(|(selection, space)| selection.is_empty() && space.head == 0);
        let mut places: Vec<Range<ByteOffset>> = carets.filter_map(|(selection, _)| brackets.pair_at(selection.head)).flatten().collect();
        places.sort_unstable_by_key(|place| place.start);
        places.dedup();
        places
    }
}
