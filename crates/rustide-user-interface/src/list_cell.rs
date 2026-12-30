//! The [`ListCell`] type.

use std::ops::Range;

use gpui::{FontWeight, HighlightStyle, SharedString, combine_highlights};
use rustide_syntax::Classification;
use rustide_theme::Theme;

use crate::{
    CellTone, CheckState, RowExpansion, ShareBar, single_line,
    single_line::{long_line, single_line_of_parts},
    text_search::matches_ignoring_capitals,
    to_color,
};

/// Where a cell stands in a list with groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CellPlace {
    /// In its column.
    InColumn,
    /// In its column and under the row of a group: behind the strip of the groups and with a guide at its left.
    UnderGroup,
    /// Across all columns, as the only cell of its row.
    AcrossTheColumns,
}

/// What a click on the text of a cell is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextClick {
    /// The row, as a click beside the text is.
    Row,
    /// The text, which is a link.
    Link,
}

/// How the text of a cell and what stands beside it differ from those of other cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct CellLook {
    /// Whether the text is in italics.
    is_italic: bool,
    /// Whether the arrow and the icon before the text are dimmed.
    has_dimmed_icons: bool,
    /// Whether the button is dimmed.
    has_dimmed_button: bool,
}

/// What a row of a [`crate::ColumnList`] shows in one column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListCell {
    /// The text, in one line; for an icon its name in words, which only automation reads.
    text: SharedString,
    /// The icon shown instead of the text, if any.
    icon: Option<&'static str>,
    /// The parts of the text that a search found, in bytes.
    matches: Vec<Range<usize>>,
    /// Whether these parts are the name of a symbol, which has a fill of its own.
    is_match_a_name: bool,
    /// The parts of the text that are code of a kind, in bytes and in their order, each with its classification.
    classifications: Vec<(Range<usize>, Classification)>,
    /// Whether the row stands for a group of the rows under it, and whether these are shown: the cell has an expander then.
    expansion: RowExpansion,
    /// Where the cell stands.
    place: CellPlace,
    /// How far the text is indented, as in a tree.
    level: usize,
    /// Whether the text is bold, as that of a row that stands for the rows under it.
    is_bold: bool,
    /// Which bytes of the text are bold when the whole of it is not.
    bold_part: Range<usize>,
    /// Where the faded ending of the text begins, in bytes, if it has one.
    faded_from: Option<usize>,
    /// How the row is folded, when the cell is that of a row of a tree.
    tree_expansion: Option<RowExpansion>,
    /// What the check box before the text says, if there is one.
    check: Option<CheckState>,
    /// The icon before the text, if any.
    leading_icon: Option<&'static str>,
    /// The place of the color of the mark before the text, if there is one.
    chart_mark: Option<usize>,
    /// The bar behind the text that shows a share, if there is one.
    share_bar: Option<ShareBar>,
    /// The icon of the button behind the text, if there is one.
    button: Option<&'static str>,
    /// Whether the text stands at the right of its column.
    is_aligned_right: bool,
    /// What a tooltip of the button says, if there is anything to say.
    button_explanation: Option<SharedString>,
    /// How the text and what stands beside it differ from those of other cells.
    look: CellLook,
    /// The color of the text.
    tone: CellTone,
    /// What a click on the text is for.
    text_click: TextClick,
    /// Why the row is as it is, if there is something to say about it.
    explanation: Option<SharedString>,
}

impl ListCell {
    /// Creates a cell that shows `text` in one line, cut off at its end when it does not fit.
    pub fn text(text: &str) -> Self {
        Self {
            text: single_line(text),
            icon: None,
            matches: Vec::new(),
            is_match_a_name: false,
            classifications: Vec::new(),
            expansion: RowExpansion::None,
            place: CellPlace::InColumn,
            level: 0,
            is_bold: false,
            bold_part: 0..0,
            faded_from: None,
            tree_expansion: None,
            check: None,
            leading_icon: None,
            chart_mark: None,
            share_bar: None,
            button: None,
            is_aligned_right: false,
            button_explanation: None,
            look: CellLook::default(),
            tone: CellTone::Usual,
            text_click: TextClick::Row,
            explanation: None,
        }
    }

    /// Creates a cell that shows the texts of `parts` one after the other in one line, as [`Self::text`] shows a text. A part with a classification is
    /// drawn in the color that the theme gives that classification in the editor, and a part without one in the color of the list's text (GODEF-018).
    pub fn classified_text<'part>(parts: impl IntoIterator<Item = (&'part str, Option<Classification>), IntoIter: Clone>) -> Self {
        let parts = parts.into_iter();
        let mut kinds = parts.clone().map(|(_, classification)| classification);
        let (mut classifications, mut start) = (Vec::new(), 0);
        let text = single_line_of_parts(parts.map(|(text, _)| text), |end| {
            if let Some(Some(classification)) = kinds.next()
                && start < end
            {
                classifications.push((start..end, classification));
            }
            start = end;
        });
        Self { text, classifications, ..Self::text("") }
    }

    /// Creates a cell that shows `text` in one line to its end, for a list of plain text that scrolls to the side ([`crate::ColumnListLook::Text`]).
    pub fn long_text(text: &str) -> Self {
        Self { text: long_line(text), ..Self::text("") }
    }

    /// Creates a cell that shows the icon `icon`, which automation reads as `meaning`.
    pub fn icon(icon: &'static str, meaning: &'static str) -> Self {
        Self { icon: Some(icon), ..Self::text(meaning) }
    }

    /// Returns the cell with the parts `matches` of its text filled as what a search found, in their order. What lies behind the end of the text is left out.
    #[must_use]
    pub fn with_matches(mut self, matches: impl IntoIterator<Item = Range<usize>>) -> Self {
        let is_in_text = |found: &Range<usize>| !found.is_empty() && self.text.get(found.clone()).is_some();
        self.matches = matches.into_iter().filter(is_in_text).collect();
        self
    }

    /// Returns the cell with every place of its text filled where `needle` stands, whatever the capitals, as what the search box of the list found. `needle` is
    /// in small letters, and an empty one is nowhere.
    #[must_use]
    pub fn with_search(self, needle: &str) -> Self {
        let matches = matches_ignoring_capitals(&self.text, needle);
        self.with_matches(matches)
    }

    /// Returns the cell with the part `name` of its text filled as the name of a symbol whose uses were searched (FINDREF-008). A part that is not in the text
    /// is left out.
    #[must_use]
    pub fn with_found_name(self, name: Range<usize>) -> Self {
        Self { is_match_a_name: true, ..self.with_matches([name]) }
    }

    /// Returns the cell with its text indented by `level` steps.
    #[must_use]
    pub const fn at_level(mut self, level: usize) -> Self {
        self.level = level;
        self
    }

    /// Returns the cell with a bold text.
    #[must_use]
    pub const fn bold(mut self) -> Self {
        self.is_bold = true;
        self
    }

    /// Returns the cell with the first `length` bytes of its text bold, as the word that says what kind of thing the row is about (DIAGTOOLS-071). A length
    /// that ends behind the text or within a character makes nothing bold.
    #[must_use]
    pub const fn with_bold_beginning(self, length: usize) -> Self {
        self.with_bold_part(0..length)
    }

    /// Returns the cell with the bytes `part` of its text bold, as the name of a file behind its folder (REFHINT-054). A part that ends behind the text or
    /// begins or ends within a character makes nothing bold.
    #[must_use]
    pub const fn with_bold_part(mut self, part: Range<usize>) -> Self {
        self.bold_part = part;
        self
    }

    /// Returns the cell with its text faded from the byte `start` on, for something that counts less than the beginning, such as the namespace behind the name
    /// of a type (MEMPROF-050). In a selected row it is drawn like the rest, as with [`CellTone::Faded`]. A start behind the text or within a character fades
    /// nothing.
    #[must_use]
    pub const fn with_faded_ending(mut self, start: usize) -> Self {
        self.faded_from = Some(start);
        self
    }

    /// Returns the cell as that of a row that stands for a group of the rows under it: before its text it has the expander that says whether these are
    /// shown (GODEF-017). With [`RowExpansion::None`] it has none.
    #[must_use]
    pub const fn with_expansion(mut self, expansion: RowExpansion) -> Self {
        self.expansion = expansion;
        self
    }

    /// Returns the cell as that of a row that stands under the row of a group: its text begins behind the strip of the groups, where the first heading
    /// of a list with groups begins ([`crate::ColumnList::with_groups`]), and a guide stands at its left (GODEF-017).
    #[must_use]
    pub const fn under_group(mut self) -> Self {
        self.place = CellPlace::UnderGroup;
        self
    }

    /// Returns the cell as the whole row of a group in a list whose groups stand inside each other ([`crate::ColumnList::set_group_levels`]): it is drawn
    /// from the left edge of the list across all columns, whether its own is hidden or not, with its expander ([`Self::with_expansion`]) before the text, and
    /// further right by its level ([`Self::at_level`]). It is the first cell of its row, and the others are not drawn (TASKLIST-038).
    #[must_use]
    pub const fn across_the_columns(mut self) -> Self {
        self.place = CellPlace::AcrossTheColumns;
        self
    }

    /// Returns the cell as that of a row of a tree with any number of levels: all of it is indented by its level, and before its icon and its text it has
    /// the room of the arrow that folds a row, and the arrow itself unless `expansion` is [`RowExpansion::None`]. A click on the arrow activates the row
    /// ([`crate::ColumnListEvent::Activated`]) and selects nothing, unless the owner wants to hear of it by itself
    /// ([`crate::ColumnList::with_fold_clicks`]). A list with groups ([`Self::with_expansion`]) has its expanders in a strip of their own instead
    /// (TESTEXP-020).
    #[must_use]
    pub const fn in_tree(mut self, expansion: RowExpansion) -> Self {
        self.tree_expansion = Some(expansion);
        self
    }

    /// Returns the cell with a check box before its text, behind the arrow of a row of a tree and before an icon. A click on the box is told as
    /// [`crate::ColumnListEvent::CheckClicked`] and selects nothing. The list changes nothing itself: the owner does, and draws the list again.
    #[must_use]
    pub const fn with_check(mut self, check: CheckState) -> Self {
        self.check = Some(check);
        self
    }

    /// Returns the cell with the icon `icon` before its text.
    #[must_use]
    pub const fn with_leading_icon(mut self, icon: &'static str) -> Self {
        self.leading_icon = Some(icon);
        self
    }

    /// Returns the cell with a small square before its text, in the color of the part of the chart beside the list that the row stands for: the one at `place`
    /// among those of the charts of the Memory Profiler (MEMPROF-071).
    #[must_use]
    pub const fn with_chart_mark(mut self, place: usize) -> Self {
        self.chart_mark = Some(place);
        self
    }

    /// Returns the cell with a bar at its right end that shows a share, which its text says in words. The text has the rest of the room (COVERAGE-053).
    #[must_use]
    pub const fn with_share_bar(mut self, bar: ShareBar) -> Self {
        self.share_bar = Some(bar);
        self
    }

    /// Returns the cell with a button that shows `icon` at its right end. A click on it is told as [`crate::ColumnListPointerEvent::ButtonClicked`] and selects
    /// nothing. The text has the rest of the room (VARIABLES-087).
    #[must_use]
    pub const fn with_button(mut self, icon: &'static str) -> Self {
        self.button = Some(icon);
        self
    }

    /// Returns the cell with `explanation` as the tooltip of its button ([`Self::with_button`]).
    #[must_use]
    pub fn with_button_explained(mut self, explanation: impl Into<SharedString>) -> Self {
        self.button_explanation = Some(explanation.into());
        self
    }

    /// Returns the cell with its button dimmed, as one that can do nothing now. A click on it is still told.
    #[must_use]
    pub const fn with_dimmed_button(mut self) -> Self {
        self.look.has_dimmed_button = true;
        self
    }

    /// Returns the cell with the arrow that folds its row and the icon before its text dimmed, as those of a row whose text is faded.
    #[must_use]
    pub const fn with_dimmed_icons(mut self) -> Self {
        self.look.has_dimmed_icons = true;
        self
    }

    /// Returns the cell with its text in italics, as one that stands for something that is not there yet.
    #[must_use]
    pub const fn italic(mut self) -> Self {
        self.look.is_italic = true;
        self
    }

    /// Returns the cell with its text at the right of its column, as a number has it. What does not fit is hidden at its left, without a mark.
    #[must_use]
    pub const fn aligned_right(mut self) -> Self {
        self.is_aligned_right = true;
        self
    }

    /// Returns the cell with its text in the color of `tone`.
    #[must_use]
    pub const fn with_tone(mut self, tone: CellTone) -> Self {
        self.tone = tone;
        self
    }

    /// Returns the cell with its text as a link, in the color of one: a click on the text is told as [`crate::ColumnListPointerEvent::LinkClicked`] and
    /// selects nothing, and a click beside it is one on the row (MEMPROF-042).
    #[must_use]
    pub const fn linked(mut self) -> Self {
        self.text_click = TextClick::Link;
        self.tone = CellTone::Link;
        self
    }

    /// Returns the cell with `explanation` as the tooltip of its text, also when the text fits: why the row cannot be changed, for example (REFS-009).
    #[must_use]
    pub fn explained(mut self, explanation: impl Into<SharedString>) -> Self {
        self.explanation = Some(explanation.into());
        self
    }

    /// Returns why the row is as it is, if there is something to say about it.
    pub(crate) const fn explanation(&self) -> Option<&SharedString> {
        self.explanation.as_ref()
    }

    /// Returns whether the text is a link.
    pub(crate) const fn is_link(&self) -> bool {
        matches!(self.text_click, TextClick::Link)
    }

    /// Returns the text, or what the icon means.
    pub(crate) const fn shown_text(&self) -> &SharedString {
        &self.text
    }

    /// Returns the parts of the text that a search found.
    pub(crate) fn matches(&self) -> &[Range<usize>] {
        &self.matches
    }

    /// Returns the parts of the text that are code of a kind, each with its classification.
    pub(crate) fn classifications(&self) -> &[(Range<usize>, Classification)] {
        &self.classifications
    }

    /// Returns how the parts of the text are drawn that do not look like the rest of it, in their order and without two of them for one piece: the bold
    /// part (DIAGTOOLS-071, REFHINT-054), the fill of `theme` behind what a search found, and each classified part in the color of its classification in the
    /// editor, which it has in a selected row too (GODEF-018).
    pub(crate) fn highlights(&self, theme: &Theme) -> Vec<(Range<usize>, HighlightStyle)> {
        let colored = self.colored_parts(theme);
        if self.bold_part.is_empty() || self.text.get(self.bold_part.clone()).is_none() {
            return colored;
        }
        let bold = HighlightStyle { font_weight: Some(FontWeight::BOLD), ..HighlightStyle::default() };
        combine_highlights([(self.bold_part.clone(), bold)], colored).collect()
    }

    /// Returns what [`Self::highlights`] does, and for a row that is not selected the faded ending in the color of `theme`.
    pub(crate) fn highlights_in_row(&self, is_selected: bool, theme: &Theme) -> Vec<(Range<usize>, HighlightStyle)> {
        let highlights = self.highlights(theme);
        let ending = self.faded_from.map(|start| start..self.text.len()).filter(|ending| !ending.is_empty() && self.text.get(ending.clone()).is_some());
        let Some(ending) = ending.filter(|_| !is_selected) else { return highlights };
        let faded = HighlightStyle { color: Some(to_color(theme.colors.list_faded_text)), ..HighlightStyle::default() };
        combine_highlights([(ending, faded)], highlights).collect()
    }

    /// Returns what [`Self::highlights`] does without the bold part.
    fn colored_parts(&self, theme: &Theme) -> Vec<(Range<usize>, HighlightStyle)> {
        let fill_color = if self.is_match_a_name { theme.colors.found_name_fill } else { theme.colors.search_match_fill };
        let fill = HighlightStyle { background_color: Some(to_color(fill_color)), ..HighlightStyle::default() };
        let filled = self.matches().iter().map(|found| (found.clone(), fill));
        if self.classifications().is_empty() {
            return filled.collect();
        }
        let colored = self.classifications().iter().filter_map(|(range, classification)| {
            let style = theme.classification_styles.style_for(classification.name())?;
            Some((range.clone(), HighlightStyle { color: Some(to_color(style.color)), ..HighlightStyle::default() }))
        });
        if self.matches.is_empty() { colored.collect() } else { combine_highlights(colored, filled).collect() }
    }

    /// Returns the cell with only the bytes `part` of its text, and with what of the matches, of the classified parts, of the bold part and of the faded
    /// ending is in them.
    pub(crate) fn part(&self, part: Range<usize>) -> Self {
        let in_part = |offset: usize| offset.clamp(part.start, part.end).saturating_sub(part.start);
        let matches = self.matches.iter().map(|found| in_part(found.start)..in_part(found.end));
        let classified = self.classifications.iter().map(|(range, classification)| (in_part(range.start)..in_part(range.end), *classification));
        let classifications = classified.filter(|(range, _)| !range.is_empty()).collect();
        let (text, bold_part) = (self.text.get(part.clone()).unwrap_or_default().to_owned(), in_part(self.bold_part.start)..in_part(self.bold_part.end));
        Self { text: text.into(), classifications, bold_part, faded_from: self.faded_from.map(in_part), ..self.clone() }.with_matches(matches)
    }

    /// Returns whether the row stands for a group, and whether the rows under it are shown.
    pub(crate) const fn expansion(&self) -> RowExpansion {
        self.expansion
    }

    /// Returns whether the row stands under the row of a group.
    pub(crate) const fn is_under_group(&self) -> bool {
        matches!(self.place, CellPlace::UnderGroup)
    }

    /// Returns whether the cell is the only one of its row and stands across all columns.
    pub(crate) const fn is_across_the_columns(&self) -> bool {
        matches!(self.place, CellPlace::AcrossTheColumns)
    }

    /// Returns how far the text is indented.
    pub(crate) const fn level(&self) -> usize {
        self.level
    }

    /// Returns whether the text is bold.
    pub(crate) const fn is_bold(&self) -> bool {
        self.is_bold
    }

    /// Returns how the row is folded, when the cell is that of a row of a tree.
    pub(crate) const fn tree_expansion(&self) -> Option<RowExpansion> {
        self.tree_expansion
    }

    /// Returns whether all that the cell shows is indented by its level, and not its text alone: the cell of a row of a tree, one across all columns,
    /// or a text with an icon before it.
    pub(crate) const fn is_indented_as_a_whole(&self) -> bool {
        self.tree_expansion.is_some() || self.leading_icon.is_some() || self.is_across_the_columns()
    }

    /// Returns what the check box before the text says.
    pub(crate) const fn check(&self) -> Option<CheckState> {
        self.check
    }

    /// Returns the name of the icon before the text.
    pub(crate) const fn leading_icon(&self) -> Option<&'static str> {
        self.leading_icon
    }

    /// Returns the place of the color of the mark before the text.
    pub(crate) const fn chart_mark(&self) -> Option<usize> {
        self.chart_mark
    }

    /// Returns the bar behind the text that shows a share, if there is one.
    pub(crate) const fn share_bar(&self) -> Option<ShareBar> {
        self.share_bar
    }

    /// Returns the name of the icon of the button behind the text.
    pub(crate) const fn button(&self) -> Option<&'static str> {
        self.button
    }

    /// Returns what the tooltip of the button says, if there is anything to say.
    pub(crate) const fn button_explanation(&self) -> Option<&SharedString> {
        self.button_explanation.as_ref()
    }

    /// Returns whether the button is dimmed.
    pub(crate) const fn has_dimmed_button(&self) -> bool {
        self.look.has_dimmed_button
    }

    /// Returns whether the arrow and the icon before the text are dimmed.
    pub(crate) const fn has_dimmed_icons(&self) -> bool {
        self.look.has_dimmed_icons
    }

    /// Returns whether the text is in italics.
    pub(crate) const fn is_italic(&self) -> bool {
        self.look.is_italic
    }

    /// Returns whether the text stands at the right of its column.
    pub(crate) const fn is_aligned_right(&self) -> bool {
        self.is_aligned_right
    }

    /// Returns the color of the text.
    pub(crate) const fn tone(&self) -> CellTone {
        self.tone
    }

    /// Returns the name of the icon shown instead of the text.
    pub(crate) const fn shown_icon(&self) -> Option<&'static str> {
        self.icon
    }
}

#[cfg(test)]
#[path = "../tests/unit/list_cell.rs"]
mod tests;
