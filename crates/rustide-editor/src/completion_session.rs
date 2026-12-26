//! The [`CompletionSession`] type.

use std::{cmp::Ordering, collections::HashSet, mem, ops::Range};

use rustide_language::{CompletionItem, CompletionItemKind, CompletionList};

use crate::{
    CompletionHistory,
    completion_matching::{MatchQuality, compare_names, match_name},
};

/// The number of rows a page of the completion list moves the selection by: the rows it shows, counting the partly
/// shown last one (COMPLETION-061, COMPLETION-103).
pub const COMPLETION_PAGE_ROWS: usize = 9;

/// How committing works while the list is open (COMPLETION-080 to COMPLETION-083).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CompletionMode {
    /// Space and punctuation commit the fully selected item.
    #[default]
    Completion,
    /// Only Tab, Enter on a full selection, and a double click commit; the best match is softly selected.
    Suggestion,
}

/// How the completion list was opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionOpening {
    /// By typing (COMPLETION-001 to COMPLETION-009).
    Typed,
    /// By Complete Word, Ctrl+Space (COMPLETION-010).
    CompleteWord,
    /// By List Members, Ctrl+J, which shows every item, the matches first (COMPLETION-011).
    ListMembers,
}

/// Which shown item is selected, and how (COMPLETION-083).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionSelection {
    /// The item at this index of [`CompletionSession::shown_items`] is fully selected: its row is filled.
    Full(usize),
    /// The item at this index is softly selected: its row is outlined.
    Soft(usize),
}

/// An item the completion list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownItem {
    /// The item's index in the list's [`CompletionList::items`].
    pub item_index: usize,
    /// The byte ranges of the item's display text that matched the typed text, drawn bold (COMPLETION-041); in order
    /// and not overlapping.
    pub matched_ranges: Vec<Range<usize>>,
}

/// A button of the filter bar for one kind of item (COMPLETION-160, COMPLETION-161).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindButton {
    /// The kind it filters.
    pub kind: CompletionItemKind,
    /// Whether its filter is on.
    pub is_on: bool,
    /// Whether it is drawn dimmed: another filter is on and this one is off, or no item of its kind matches the typed
    /// text.
    pub is_dimmed: bool,
}

/// A key pressed while the completion list is open, which may commit (COMPLETION-066, COMPLETION-067, COMPLETION-082).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKey {
    /// Tab.
    Tab,
    /// Enter.
    Enter,
    /// A typed character.
    Character(char),
}

/// What a [`CompletionKey`] does to the open list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyDecision {
    /// Commits the selected item. A typed character is then typed after it; Enter and Tab add nothing.
    Commit,
    /// Closes the list without committing; the key then does what it does in the editor.
    Close,
    /// Keeps the list open: the character is part of the word, which filters the list again.
    Filter,
}

/// What the expander makes of the items from namespaces that are not imported (COMPLETION-023, COMPLETION-162).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnimportedItems {
    /// They are added as soon as the word has two letters.
    Waiting,
    /// They are offered, whatever the word's length.
    Added,
    /// They are not offered.
    Off,
}

/// An open completion list: which of its items are shown for the typed text, in which order, which is selected, and
/// what the keys do (specs/editor/completion-list.md). It holds no drawing and no text: the editor tells it the word
/// typed so far and does what it decides.
#[derive(Debug, Clone)]
pub struct CompletionSession {
    /// The list as the language service gave it.
    list: CompletionList,
    /// The mode the list works in.
    mode: CompletionMode,
    /// How the list was opened.
    opening: CompletionOpening,
    /// The word typed so far.
    filter_text: String,
    /// Whether only the user chooses an item fully ([`Self::outlining_only`]).
    is_outlining_only: bool,
    /// The items shown, in order.
    shown_items: Vec<ShownItem>,
    /// The selected item, if any.
    selection: Option<CompletionSelection>,
    /// The index of the first shown item in view.
    first_visible_row: usize,
    /// The kinds whose filter is on.
    kind_filters: Vec<CompletionItemKind>,
    /// Whether items from namespaces that are not imported are offered.
    unimported_items: UnimportedItems,
    /// The number of items that match the typed word.
    match_count: usize,
}

/// The rows the list shows whole: the last of [`COMPLETION_PAGE_ROWS`] is shown in part.
const WHOLE_ROWS: usize = COMPLETION_PAGE_ROWS - 1;

/// The fewest typed characters that add the items from namespaces that are not imported (COMPLETION-023), and for a list of
/// the matches only (COMPLETION-032).
const MATCHES_ONLY_LENGTH: usize = 2;

impl CompletionSession {
    /// Opens `list`, opened as `opening`, with `filter_text` the word typed so far, in `mode` unless the list requires
    /// suggestion mode, choosing the selection with `history` (COMPLETION-030 to COMPLETION-034).
    pub fn open(list: CompletionList, filter_text: &str, opening: CompletionOpening, mode: CompletionMode, history: &CompletionHistory) -> Self {
        let mode = if list.is_suggestion_mode_required { CompletionMode::Suggestion } else { mode };
        let mut session = Self {
            list,
            mode,
            opening,
            filter_text: filter_text.to_owned(),
            is_outlining_only: false,
            shown_items: Vec::new(),
            selection: None,
            first_visible_row: 0,
            kind_filters: Vec::new(),
            unimported_items: UnimportedItems::Waiting,
            match_count: 0,
        };
        session.refilter(history, None);
        session
    }

    /// Returns the list selecting softly whatever it selects by itself, in every mode, so that only the item that the user chose is ever committed by Enter or
    /// punctuation (IMMEDIATE-035).
    #[must_use]
    pub fn outlining_only(mut self) -> Self {
        self.is_outlining_only = true;
        self.selection = self.selection_index().map(CompletionSelection::Soft);
        self
    }

    /// Returns the list as the language service gave it.
    pub const fn list(&self) -> &CompletionList {
        &self.list
    }

    /// Returns the mode the list works in: suggestion mode when the list requires it, otherwise the mode it was opened
    /// in.
    pub const fn mode(&self) -> CompletionMode {
        self.mode
    }

    /// Returns the word typed so far.
    pub fn filter_text(&self) -> &str {
        &self.filter_text
    }

    /// Returns the items shown, in order (COMPLETION-030 to COMPLETION-032, COMPLETION-040, COMPLETION-043).
    pub fn shown_items(&self) -> &[ShownItem] {
        &self.shown_items
    }

    /// Returns the list's item that `shown` shows.
    pub fn item(&self, shown: &ShownItem) -> Option<&CompletionItem> {
        self.list.items.get(shown.item_index)
    }

    /// Returns the selected item and how it is selected, or `None` when nothing is shown.
    pub const fn selection(&self) -> Option<CompletionSelection> {
        self.selection
    }

    /// Returns the index of the first shown item in view; the list shows [`COMPLETION_PAGE_ROWS`] rows from it, the
    /// last partly.
    pub const fn first_visible_row(&self) -> usize {
        self.first_visible_row
    }

    /// Filters the list again for the word `filter_text`, after a letter was typed or deleted (COMPLETION-040 to
    /// COMPLETION-044).
    pub fn set_filter_text(&mut self, filter_text: &str, history: &CompletionHistory) {
        let previous = self.selected_index();
        filter_text.clone_into(&mut self.filter_text);
        self.refilter(history, previous);
    }

    /// Returns the selected item, fully or softly selected.
    pub fn selected_item(&self) -> Option<&CompletionItem> {
        self.selected_index().and_then(|index| self.list.items.get(index))
    }

    /// Returns the one item that matches the typed word, when exactly one does: Complete Word commits it at once
    /// instead of opening the list (COMPLETION-010).
    pub fn sole_match(&self) -> Option<&CompletionItem> {
        if self.match_count != 1 {
            return None;
        }
        self.shown_items.iter().find(|shown| !shown.matched_ranges.is_empty()).and_then(|shown| self.item(shown))
    }

    /// Returns the text shown on the top row in suggestion mode: the word as typed (COMPLETION-081); `None` in
    /// completion mode.
    pub fn typed_text_row(&self) -> Option<&str> {
        (self.mode == CompletionMode::Suggestion).then_some(self.filter_text.as_str())
    }

    /// Moves the selection to the next item, or makes a soft selection full (COMPLETION-060).
    pub fn select_next(&mut self) {
        self.step(1);
    }

    /// Moves the selection to the previous item, or makes a soft selection full (COMPLETION-060).
    pub fn select_previous(&mut self) {
        self.step(-1);
    }

    /// Moves the selection down by a page (COMPLETION-061).
    pub fn select_next_page(&mut self) {
        let Some(current) = self.selection_index() else { return };
        let target = (current + COMPLETION_PAGE_ROWS).min(self.shown_items.len().saturating_sub(1));
        self.selection = Some(CompletionSelection::Full(target));
        // The selected item becomes the last row, the one shown in part (COMPLETION-061).
        self.first_visible_row = target.saturating_sub(COMPLETION_PAGE_ROWS - 1).min(self.last_first_row());
    }

    /// Moves the selection up by a page (COMPLETION-061).
    pub fn select_previous_page(&mut self) {
        let Some(current) = self.selection_index() else { return };
        let target = current.saturating_sub(COMPLETION_PAGE_ROWS);
        self.selection = Some(CompletionSelection::Full(target));
        self.first_visible_row = target.min(self.last_first_row());
    }

    /// Fully selects the shown item at `index`, as a click does (COMPLETION-063); an index past the shown items
    /// changes nothing.
    pub fn select_shown(&mut self, index: usize) {
        if index < self.shown_items.len() {
            self.selection = Some(CompletionSelection::Full(index));
            self.keep_selection_in_view();
        }
    }

    /// Scrolls the list by `rows`, down when positive, keeping the selection (COMPLETION-064).
    pub fn scroll_by(&mut self, rows: isize) {
        let first = self.first_visible_row.saturating_add_signed(rows);
        self.first_visible_row = first.min(self.last_first_row());
    }

    /// Returns the filter bar's kind buttons, one per kind in the list, in the bar's order (COMPLETION-160,
    /// COMPLETION-161).
    pub fn kind_buttons(&self) -> Vec<KindButton> {
        let mut kinds: Vec<CompletionItemKind> = self.list.items.iter().map(|item| item.kind).filter(|kind| *kind != CompletionItemKind::Other).collect();
        kinds.sort();
        kinds.dedup();
        let is_any_on = !self.kind_filters.is_empty();
        kinds
            .into_iter()
            .map(|kind| {
                let is_on = self.kind_filters.contains(&kind);
                let has_match = self.filter_text.is_empty()
                    || self
                        .list
                        .items
                        .iter()
                        .any(|item| item.kind == kind && self.is_offered(item) && match_name(&self.filter_text, &item.filter_text).is_some());
                KindButton { kind, is_on, is_dimmed: (is_any_on && !is_on) || !has_match }
            })
            .collect()
    }

    /// Turns the filter of `kind` on or off (COMPLETION-161); a kind with no button changes nothing.
    pub fn toggle_kind_filter(&mut self, kind: CompletionItemKind, history: &CompletionHistory) {
        if !self.kind_buttons().iter().any(|button| button.kind == kind) {
            return;
        }
        if let Some(position) = self.kind_filters.iter().position(|on| *on == kind) {
            self.kind_filters.remove(position);
        } else {
            self.kind_filters.push(kind);
        }
        let previous = self.selected_index();
        self.refilter(history, previous);
    }

    /// Returns whether items from namespaces that are not imported are offered, or will be once the word has two letters. The
    /// expander turns this on and off; it is on when the list opens (COMPLETION-162).
    pub const fn is_expander_enabled(&self) -> bool {
        !matches!(self.unimported_items, UnimportedItems::Off)
    }

    /// Returns whether the expander button is filled: such items are among the shown items (COMPLETION-162).
    pub fn is_expander_filled(&self) -> bool {
        self.shown_items.iter().any(|shown| self.item(shown).is_some_and(|item| item.is_from_unimported_namespace))
    }

    /// Removes the items from namespaces that are not imported when they have been added, else adds them, whatever the word's length
    /// (COMPLETION-023, COMPLETION-162).
    pub fn toggle_expander(&mut self, history: &CompletionHistory) {
        self.unimported_items = match self.unimported_items {
            UnimportedItems::Added => UnimportedItems::Off,
            UnimportedItems::Waiting | UnimportedItems::Off => UnimportedItems::Added,
        };
        let previous = self.selected_index();
        self.refilter(history, previous);
    }

    /// Leaves out the items from namespaces that are not imported until the expander adds them (COMPLETION-162).
    pub fn turn_expander_off(&mut self, history: &CompletionHistory) {
        self.unimported_items = UnimportedItems::Off;
        let previous = self.selected_index();
        self.refilter(history, previous);
    }

    /// Returns what `key` does to the list (COMPLETION-066, COMPLETION-067, COMPLETION-082).
    pub fn decide(&self, key: CompletionKey) -> KeyDecision {
        let is_full = matches!(self.selection, Some(CompletionSelection::Full(_)));
        match key {
            CompletionKey::Character(character) if is_name_character(character) => KeyDecision::Filter,
            CompletionKey::Character(_) | CompletionKey::Enter if is_full => KeyDecision::Commit,
            CompletionKey::Tab if self.selection.is_some() => KeyDecision::Commit,
            CompletionKey::Character(_) | CompletionKey::Enter | CompletionKey::Tab => KeyDecision::Close,
        }
    }

    /// Returns the index in the list of the selected item.
    fn selected_index(&self) -> Option<usize> {
        self.selection_index().and_then(|index| self.shown_items.get(index)).map(|shown| shown.item_index)
    }

    /// Returns the index among the shown items of the selection.
    const fn selection_index(&self) -> Option<usize> {
        match self.selection {
            Some(CompletionSelection::Full(index) | CompletionSelection::Soft(index)) => Some(index),
            None => None,
        }
    }

    /// Moves the selection by `step` items, or makes a soft selection full (COMPLETION-060).
    fn step(&mut self, step: isize) {
        self.selection = match self.selection {
            Some(CompletionSelection::Soft(index)) => Some(CompletionSelection::Full(index)),
            Some(CompletionSelection::Full(index)) => {
                Some(CompletionSelection::Full(index.saturating_add_signed(step).min(self.shown_items.len().saturating_sub(1))))
            }
            None => None,
        };
        self.keep_selection_in_view();
    }

    /// Returns the largest first row in view: the one that shows the last item whole.
    fn last_first_row(&self) -> usize {
        self.shown_items.len().saturating_sub(WHOLE_ROWS)
    }

    /// Scrolls so the selected item is shown whole.
    fn keep_selection_in_view(&mut self) {
        let Some(index) = self.selection_index() else { return };
        if index < self.first_visible_row {
            self.first_visible_row = index;
        } else if index >= self.first_visible_row + WHOLE_ROWS {
            self.first_visible_row = index + 1 - WHOLE_ROWS;
        }
        self.first_visible_row = self.first_visible_row.min(self.last_first_row());
    }

    /// Returns whether `item` may be shown at all: its kind's filter is on or none is, and an item from a namespace
    /// that is not imported only once such items have been added (COMPLETION-023, COMPLETION-161).
    fn is_offered(&self, item: &CompletionItem) -> bool {
        let kind_passes = self.kind_filters.is_empty() || self.kind_filters.contains(&item.kind);
        let namespace_passes = !item.is_from_unimported_namespace || self.unimported_items == UnimportedItems::Added;
        kind_passes && namespace_passes
    }

    /// Chooses the shown items and the selection for the typed word; `previous` is the list index of the item selected
    /// before (COMPLETION-030 to COMPLETION-034, COMPLETION-040 to COMPLETION-044).
    fn refilter(&mut self, history: &CompletionHistory, previous: Option<usize>) {
        let typed_length = self.filter_text.chars().count();
        if self.unimported_items == UnimportedItems::Waiting && typed_length >= MATCHES_ONLY_LENGTH {
            self.unimported_items = UnimportedItems::Added;
        }
        let (matches, best_count) = self.offered_matches(typed_length);
        self.match_count = matches.len();
        let previous_shown = mem::take(&mut self.shown_items);
        if typed_length == 0 {
            self.show_everything(history, previous);
        } else if matches.is_empty() {
            self.show_without_match(previous_shown, typed_length);
        } else {
            self.show_matches(matches, best_count, history, typed_length);
        }
        self.keep_selection_in_view();
    }

    /// Returns the items that may be shown without matching the typed word, but for those of `left_out`, in alphabetical order with nothing bold
    /// (COMPLETION-030). While a single letter is typed, items from namespaces that are not imported are not among them, unless the list was opened with List
    /// Members (COMPLETION-032).
    fn offered_alphabetically(&self, typed_length: usize, left_out: &[ShownItem]) -> Vec<ShownItem> {
        let left_out: HashSet<usize> = left_out.iter().map(|shown| shown.item_index).collect();
        let has_unimported = typed_length != 1 || self.opening == CompletionOpening::ListMembers;
        let mut offered: Vec<(usize, &CompletionItem)> = self
            .list
            .items
            .iter()
            .enumerate()
            .filter(|(item_index, item)| self.is_offered(item) && (has_unimported || !item.is_from_unimported_namespace) && !left_out.contains(item_index))
            .collect();
        offered.sort_by(|(_, first), (_, second)| compare_alphabetically(first, second));
        offered.into_iter().map(|(item_index, _)| ShownItem { item_index, matched_ranges: Vec::new() }).collect()
    }

    /// Returns the items that may be shown and match the typed word of `typed_length` letters, and how many of them match best: best match first, then
    /// imported before unimported, then alphabetically. For a single letter all imported ones come first (COMPLETION-031, COMPLETION-032, COMPLETION-040).
    fn offered_matches(&self, typed_length: usize) -> (Vec<ShownItem>, usize) {
        let is_behind = |item: &CompletionItem| typed_length < MATCHES_ONLY_LENGTH && item.is_from_unimported_namespace;
        let mut matches: Vec<(&CompletionItem, MatchQuality, ShownItem)> = self
            .list
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| self.is_offered(item))
            .filter_map(|(item_index, item)| {
                let (quality, filter_ranges) = match_name(&self.filter_text, &item.filter_text)?;
                let matched_ranges = if item.filter_text == item.display_text {
                    filter_ranges
                } else if let Some((_, display_ranges)) = match_name(&self.filter_text, &item.display_text) {
                    display_ranges
                } else {
                    Vec::new()
                };
                Some((item, quality, ShownItem { item_index, matched_ranges }))
            })
            .collect();
        matches.sort_by(|(first, first_quality, _), (second, second_quality, _)| {
            is_behind(first)
                .cmp(&is_behind(second))
                .then_with(|| first_quality.cmp(second_quality))
                .then_with(|| first.is_from_unimported_namespace.cmp(&second.is_from_unimported_namespace))
                .then_with(|| compare_alphabetically(first, second))
        });
        let best_quality = matches.first().map(|(_, quality, _)| *quality);
        let best_count = matches.iter().take_while(|(_, quality, _)| Some(*quality) == best_quality).count();
        (matches.into_iter().map(|(_, _, shown)| shown).collect(), best_count)
    }

    /// Shows every offered item, for an empty word: the preselected item selected, else the item selected before or the
    /// one committed most recently, softly (COMPLETION-010, COMPLETION-011, COMPLETION-033).
    fn show_everything(&mut self, history: &CompletionHistory, previous: Option<usize>) {
        self.shown_items = self.offered_alphabetically(0, &[]);
        let positions: Vec<usize> = (0..self.shown_items.len()).collect();
        let preselected = positions.iter().copied().find(|position| self.shown_item_at(*position).is_some_and(|item| item.is_preselected));
        let remembered = previous.and_then(|item_index| self.position_of(item_index)).or_else(|| self.most_recent(history, &positions));
        self.selection = match (preselected, remembered) {
            (Some(position), _) => Some(self.selection_of_best(position)),
            (None, Some(position)) => Some(CompletionSelection::Soft(position)),
            (None, None) => (!self.shown_items.is_empty()).then_some(CompletionSelection::Soft(0)),
        };
    }

    /// Shows the items when nothing matches the typed word: the items shown before when the word is long enough to
    /// show only matches, otherwise every offered item, with the first selected softly (COMPLETION-043).
    fn show_without_match(&mut self, previous_shown: Vec<ShownItem>, typed_length: usize) {
        self.shown_items = if typed_length >= MATCHES_ONLY_LENGTH && !previous_shown.is_empty() {
            previous_shown.into_iter().map(|shown| ShownItem { item_index: shown.item_index, matched_ranges: Vec::new() }).collect()
        } else {
            self.offered_alphabetically(typed_length, &[])
        };
        self.selection = (!self.shown_items.is_empty()).then_some(CompletionSelection::Soft(0));
        self.first_visible_row = 0;
    }

    /// Shows the matches, the first `best_count` of them the best, followed by the other offered items while the word is short or the list was opened with List
    /// Members, and selects the preselected or most recently committed of the best matches, else the first
    /// (COMPLETION-011, COMPLETION-033, COMPLETION-034, COMPLETION-041, COMPLETION-042).
    fn show_matches(&mut self, matches: Vec<ShownItem>, best_count: usize, history: &CompletionHistory, typed_length: usize) {
        let shows_everything = self.opening == CompletionOpening::ListMembers || typed_length < MATCHES_ONLY_LENGTH;
        let unmatched = if shows_everything { self.offered_alphabetically(typed_length, &matches) } else { Vec::new() };
        self.shown_items = matches;
        self.shown_items.extend(unmatched);
        let best: Vec<usize> = (0..best_count).collect();
        let preselected = best.iter().copied().find(|position| self.shown_item_at(*position).is_some_and(|item| item.is_preselected));
        let chosen = preselected.or_else(|| self.most_recent(history, &best)).unwrap_or(0);
        self.selection = Some(self.selection_of_best(chosen));
        self.first_visible_row = 0;
    }

    /// Returns how the list selects the shown item at `position` by itself, as the one that fits best.
    const fn selection_of_best(&self, position: usize) -> CompletionSelection {
        match self.mode {
            CompletionMode::Completion if !self.is_outlining_only => CompletionSelection::Full(position),
            CompletionMode::Completion | CompletionMode::Suggestion => CompletionSelection::Soft(position),
        }
    }

    /// Returns the list's item shown at `position`.
    fn shown_item_at(&self, position: usize) -> Option<&CompletionItem> {
        self.shown_items.get(position).and_then(|shown| self.item(shown))
    }

    /// Returns the position among the shown items of the list's item `item_index`.
    fn position_of(&self, item_index: usize) -> Option<usize> {
        self.shown_items.iter().position(|shown| shown.item_index == item_index)
    }

    /// Returns which of the shown items at `positions` was committed most recently.
    fn most_recent(&self, history: &CompletionHistory, positions: &[usize]) -> Option<usize> {
        positions
            .iter()
            .filter_map(|position| self.shown_item_at(*position).and_then(|item| history.recency(item)).map(|recency| (*position, recency)))
            .max_by_key(|(_, recency)| *recency)
            .map(|(position, _)| position)
    }
}

/// Orders two items alphabetically, by sort text, then by name (COMPLETION-030).
fn compare_alphabetically(first: &CompletionItem, second: &CompletionItem) -> Ordering {
    compare_names(&first.sort_text, &second.sort_text).then_with(|| compare_names(&first.display_text, &second.display_text))
}

/// Returns whether `character` can be part of a name, so typing it filters the list instead of committing.
pub(crate) fn is_name_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

#[cfg(test)]
#[path = "../tests/unit/completion_session.rs"]
mod tests;
