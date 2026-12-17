//! The [`EditorModel`] type.

use std::{
    borrow::Cow,
    ops::{Range, RangeInclusive},
};

use rustide_text::{Bias, ByteOffset, LineEnding, LineIndex, TextBuffer, TextEdit, TextSnapshot, TextVersion};

use crate::{
    CopiedText, DisplayRow, EditorError, EditorSettings, Indentation, Movement, Outlining, SavePoint, Selection, SelectionMode, StructureRegion, ZoomLevel,
    caret_navigation::{first_non_space, next_boundary, offset_at_visual_column, previous_boundary, visual_column, word_around, word_left, word_right},
    undo_history::{EditKind, UndoHistory, UndoStep},
};

/// A document being edited, without drawing: its text, the selection, undo, outlining and zoom. Every editing action
/// is a method here, so the editor view, commands and tests all change a document the same way.
#[derive(Debug, Clone)]
pub struct EditorModel {
    /// The text.
    buffer: TextBuffer,
    /// The selection; empty, it is the caret.
    selection: Selection,
    /// The visual column up and down try to keep, set by the first of a run of vertical moves.
    goal_column: Option<usize>,
    /// The line ending new lines get.
    line_ending: LineEnding,
    /// The user's preferences.
    settings: EditorSettings,
    /// How large the text is drawn.
    zoom: ZoomLevel,
    /// What can be undone and redone.
    history: UndoHistory,
    /// The collapsible regions and the rows shown.
    outlining: Outlining,
}

impl EditorModel {
    /// Creates a model of `text`, whose new lines get `line_ending`, with the caret at its start.
    pub fn new(text: &str, line_ending: LineEnding, settings: EditorSettings) -> Self {
        let buffer = TextBuffer::new(text);
        let mut outlining = Outlining::default();
        outlining.rebuild(&buffer.snapshot());
        Self {
            buffer,
            selection: Selection::default(),
            goal_column: None,
            line_ending,
            settings,
            zoom: ZoomLevel::default(),
            history: UndoHistory::default(),
            outlining,
        }
    }

    /// Returns the current text.
    pub fn snapshot(&self) -> TextSnapshot {
        self.buffer.snapshot()
    }

    /// Returns the current version.
    pub const fn version(&self) -> TextVersion {
        self.buffer.version()
    }

    /// Returns the selection.
    pub const fn selection(&self) -> Selection {
        self.selection
    }

    /// Returns the line ending new lines get.
    pub const fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    /// Returns the user's preferences.
    pub const fn settings(&self) -> &EditorSettings {
        &self.settings
    }

    /// Returns how large the text is drawn.
    pub const fn zoom(&self) -> ZoomLevel {
        self.zoom
    }

    /// Sets how large the text is drawn.
    pub const fn set_zoom(&mut self, zoom: ZoomLevel) {
        self.zoom = zoom;
    }

    /// Returns the collapsible regions and the rows shown.
    pub const fn outlining(&self) -> &Outlining {
        &self.outlining
    }

    /// Returns whether the text differs from when it was opened or last saved.
    pub fn is_modified(&self) -> bool {
        self.history.is_modified()
    }

    /// Records that the text was saved as it is now.
    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
    }

    /// Returns where the history is now, for a save that starts now and ends later.
    pub fn save_point(&self) -> SavePoint {
        self.history.save_point()
    }

    /// Records that the text was saved as it was at `point`.
    pub const fn mark_saved_at(&mut self, point: SavePoint) {
        self.history.mark_saved_at(point);
    }

    /// Returns whether there is something to undo.
    pub const fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// Returns whether there is something to redo.
    pub const fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Returns the caret's line.
    pub fn caret_line(&self) -> LineIndex {
        self.buffer.snapshot().line_of(self.selection.head)
    }

    /// Returns the number of characters before the caret on its line.
    pub fn caret_character_column(&self) -> usize {
        let snapshot = self.buffer.snapshot();
        let start = snapshot.line_start(snapshot.line_of(self.selection.head)).unwrap_or_default();
        snapshot.text_in(start..self.selection.head).map_or(0, |before| before.chars().count())
    }

    /// Selects `selection`, kept inside the text and on character boundaries.
    pub fn set_selection(&mut self, selection: Selection) {
        let snapshot = self.buffer.snapshot();
        self.selection = Selection::new(snapshot.floor_to_character(selection.anchor), snapshot.floor_to_character(selection.head));
        self.goal_column = None;
        self.history.break_merging();
    }

    /// Moves the caret by `movement`, moving or extending the selection by `mode`. Collapsed regions are stepped over
    /// as a whole.
    pub fn move_caret(&mut self, movement: Movement, mode: SelectionMode) {
        let snapshot = self.buffer.snapshot();
        self.history.break_merging();
        if mode == SelectionMode::Move && !self.selection.is_empty() && matches!(movement, Movement::Left | Movement::Right) {
            let edge = if movement == Movement::Left { self.selection.start() } else { self.selection.end() };
            self.selection = Selection::caret(edge);
            self.goal_column = None;
            return;
        }
        let head = self.selection.head;
        let (mut target, goal) = self.target_of(movement, &snapshot);
        if let Some(hidden) = self.outlining.collapsed_range_containing(target, &snapshot) {
            target = if target > head { hidden.end } else { hidden.start };
        }
        self.selection = match mode {
            SelectionMode::Move => Selection::caret(target),
            SelectionMode::Extend => Selection::new(self.selection.anchor, target),
        };
        self.goal_column = goal;
    }

    /// Selects the whole text.
    pub fn select_all(&mut self) {
        self.set_selection(Selection::new(ByteOffset::default(), self.buffer.snapshot().length()));
    }

    /// Selects the word, punctuation or spaces around `offset`, as a double click does.
    pub fn select_word_at(&mut self, offset: ByteOffset) {
        let snapshot = self.buffer.snapshot();
        let (start, end) = word_around(&snapshot, snapshot.floor_to_character(offset));
        self.set_selection(Selection::new(start, end));
    }

    /// Selects the line of `offset` with its line break.
    pub fn select_line_at(&mut self, offset: ByteOffset) {
        let snapshot = self.buffer.snapshot();
        let line = snapshot.line_of(offset);
        let start = snapshot.line_start(line).unwrap_or_default();
        let end = snapshot.line_start(LineIndex::new(line.get().saturating_add(1))).unwrap_or_else(|| snapshot.length());
        self.set_selection(Selection::new(start, end));
    }

    /// Replaces the selection with `text`, as typing does; typed characters join one undo step until the caret moves.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn insert_text(&mut self, text: &str) -> Result<(), EditorError> {
        let kind = if text.chars().count() == 1 && !text.contains(['\n', '\r']) { EditKind::Typing } else { EditKind::Other };
        let text = self.with_line_ending(text);
        self.replace_selection(&text, kind)
    }

    /// Starts a new line at the caret, indented like the caret's line.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn insert_newline(&mut self) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let line = snapshot.line_of(self.selection.start());
        let indentation_end = first_non_space(&snapshot, line).min(self.selection.start());
        let indentation = snapshot.text_in(snapshot.line_start(line).unwrap_or_default()..indentation_end).map_or_else(|_| String::new(), Cow::into_owned);
        let text = format!("{}{indentation}", self.line_ending.as_str());
        self.replace_selection(&text, EditKind::Other)
    }

    /// Deletes the selection, or the character before the caret.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn delete_backward(&mut self) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let range = if self.selection.is_empty() { previous_boundary(&snapshot, self.selection.head)..self.selection.head } else { self.selection.range() };
        self.delete_range(range)
    }

    /// Deletes the selection, or the character after the caret.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn delete_forward(&mut self) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let range = if self.selection.is_empty() { self.selection.head..next_boundary(&snapshot, self.selection.head) } else { self.selection.range() };
        self.delete_range(range)
    }

    /// Deletes the selection, or back to the start of the word before the caret, as Ctrl+Backspace does.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn delete_word_backward(&mut self) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let range = if self.selection.is_empty() { word_left(&snapshot, self.selection.head)..self.selection.head } else { self.selection.range() };
        self.delete_range(range)
    }

    /// Deletes the selection, or on to the start of the next word, as Ctrl+Delete does.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn delete_word_forward(&mut self) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let range = if self.selection.is_empty() { self.selection.head..word_right(&snapshot, self.selection.head) } else { self.selection.range() };
        self.delete_range(range)
    }

    /// Deletes the lines the selection touches, or the caret's line, with their line breaks, as Ctrl+Shift+L does.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn delete_lines(&mut self) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let range = self.lines_range(&snapshot);
        self.delete_range(range)
    }

    /// Cuts the lines the selection touches, or the caret's line, as Ctrl+L does: returns them as whole lines.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn cut_lines(&mut self) -> Result<CopiedText, EditorError> {
        let snapshot = self.buffer.snapshot();
        let lines = self.selected_lines(&snapshot);
        let start = snapshot.line_start(*lines.start()).unwrap_or_default();
        let next = snapshot.line_start(LineIndex::new(lines.end().get().saturating_add(1)));
        let mut text = snapshot.text_in(start..next.unwrap_or_else(|| snapshot.length())).map_or_else(|_| String::new(), Cow::into_owned);
        if next.is_none() {
            text.push_str(self.line_ending.as_str());
        }
        self.delete_lines()?;
        Ok(CopiedText { text, is_whole_line: true })
    }

    /// Clears the selection, leaving the caret where it is, as Esc does (EDITOR-058).
    pub fn clear_selection(&mut self) {
        self.set_selection(Selection::caret(self.selection.head));
    }

    /// Indents the selected lines one level when the selection spans lines; otherwise inserts indentation at the
    /// caret, up to the next indentation stop, as Tab does.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn indent(&mut self) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let lines = self.selected_lines(&snapshot);
        if lines.start() == lines.end() {
            let unit = match self.settings.indentation {
                Indentation::Tabs => "\t".to_owned(),
                Indentation::Spaces => {
                    let size = self.settings.indent_size.max(1);
                    " ".repeat(size.saturating_sub(visual_column(&snapshot, self.selection.start(), self.settings.tab_size) % size))
                }
            };
            return self.replace_selection(&unit, EditKind::Other);
        }
        let unit = self.indent_unit();
        let edits: Vec<TextEdit> = (lines.start().get()..=lines.end().get())
            .map(LineIndex::new)
            .filter(|line| snapshot.line_length(*line).is_some_and(|length| length.get() > 0))
            .filter_map(|line| snapshot.line_start(line).map(|start| TextEdit::insert(start, unit.clone())))
            .collect();
        self.apply_lines_edit(edits)
    }

    /// Removes one level of indentation from the selected lines, or from the caret's line, as Shift+Tab does.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn outdent(&mut self) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let lines = self.selected_lines(&snapshot);
        let size = self.settings.indent_size.max(1);
        let edits: Vec<TextEdit> = (lines.start().get()..=lines.end().get())
            .map(LineIndex::new)
            .filter_map(|line| {
                let text = snapshot.line_text(line)?;
                let removed = if text.starts_with('\t') { 1 } else { text.chars().take(size).take_while(|character| *character == ' ').count() };
                let start = snapshot.line_start(line)?;
                (removed > 0).then(|| TextEdit::delete(start..ByteOffset::new(start.get().saturating_add(removed))))
            })
            .collect();
        if edits.is_empty() {
            return Ok(());
        }
        self.apply_lines_edit(edits)
    }

    /// Undoes the newest action. Returns whether there was one.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the undoing edits.
    pub fn undo(&mut self) -> Result<bool, EditorError> {
        let Some(entry) = self.history.take_undo() else { return Ok(false) };
        for step in entry.steps.iter().rev() {
            self.apply_to_buffer(&step.inverse)?;
        }
        self.selection = entry.before;
        self.goal_column = None;
        Ok(true)
    }

    /// Redoes the most recently undone action. Returns whether there was one.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edits.
    pub fn redo(&mut self) -> Result<bool, EditorError> {
        let Some(entry) = self.history.take_redo() else { return Ok(false) };
        for step in &entry.steps {
            self.apply_to_buffer(&step.edits)?;
        }
        self.selection = entry.after;
        self.goal_column = None;
        Ok(true)
    }

    /// Returns the selected text, or the caret's whole line when nothing is selected.
    pub fn copy(&self) -> CopiedText {
        let snapshot = self.buffer.snapshot();
        if !self.selection.is_empty() {
            let text = snapshot.text_in(self.selection.range()).map_or_else(|_| String::new(), Cow::into_owned);
            return CopiedText { text, is_whole_line: false };
        }
        let line = snapshot.line_of(self.selection.head);
        let start = snapshot.line_start(line).unwrap_or_default();
        let next = snapshot.line_start(LineIndex::new(line.get().saturating_add(1)));
        let mut text = snapshot.text_in(start..next.unwrap_or_else(|| snapshot.length())).map_or_else(|_| String::new(), Cow::into_owned);
        if next.is_none() {
            text.push_str(self.line_ending.as_str());
        }
        CopiedText { text, is_whole_line: true }
    }

    /// Copies as [`Self::copy`] does and deletes what was copied.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn cut(&mut self) -> Result<CopiedText, EditorError> {
        let copied = self.copy();
        let snapshot = self.buffer.snapshot();
        let range = if self.selection.is_empty() { self.lines_range(&snapshot) } else { self.selection.range() };
        self.delete_range(range)?;
        Ok(copied)
    }

    /// Pastes `copied`: a whole line, with nothing selected, goes above the caret's line; anything else replaces the
    /// selection. Line breaks become this document's.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn paste(&mut self, copied: &CopiedText) -> Result<(), EditorError> {
        let text = self.with_line_ending(&copied.text);
        if !copied.is_whole_line || !self.selection.is_empty() {
            return self.replace_selection(&text, EditKind::Other);
        }
        let snapshot = self.buffer.snapshot();
        let line_start = snapshot.line_start(snapshot.line_of(self.selection.head)).unwrap_or_default();
        let caret = self.selection.head;
        let moved = ByteOffset::new(caret.get().saturating_add(text.len()));
        self.apply_edits(vec![TextEdit::insert(line_start, text)], EditKind::Other, |_| Selection::caret(moved))
    }

    /// Takes the regions `regions`, found in the text at `version`, moving them to the current version first.
    pub fn set_regions(&mut self, regions: Vec<StructureRegion>, version: TextVersion) {
        let map = |offset: ByteOffset| self.buffer.map_offset(offset, version, Bias::Right);
        let mapped: Vec<StructureRegion> = regions
            .into_iter()
            .filter_map(|region| {
                Some(StructureRegion { header: map(region.header).ok()?, open: map(region.open).ok()?, close: map(region.close).ok()?, kind: region.kind })
            })
            .collect();
        self.outlining.set_regions(mapped, &self.buffer.snapshot());
    }

    /// Collapses or expands the region whose glyph is on `line`, as clicking the glyph does. Returns whether there is one.
    pub fn toggle_outlining_at_line(&mut self, line: LineIndex) -> bool {
        let toggled = self.outlining.toggle_at_header(line, &self.buffer.snapshot());
        self.keep_selection_visible();
        toggled
    }

    /// Collapses or expands the innermost region around the caret. Returns whether there is one.
    pub fn toggle_outlining_expansion(&mut self) -> bool {
        let toggled = self.outlining.toggle_innermost(self.caret_line(), &self.buffer.snapshot());
        self.keep_selection_visible();
        toggled
    }

    /// Expands every region when any is collapsed, and otherwise collapses them all (EDITOR-074).
    pub fn toggle_all_outlining(&mut self) {
        self.outlining.toggle_all(&self.buffer.snapshot());
        self.keep_selection_visible();
    }

    /// Turns outlining off: every region expands and the glyphs go until outlining is turned on again.
    pub fn stop_outlining(&mut self) {
        self.outlining.expand_all(&self.buffer.snapshot());
        self.settings.should_show_outlining = false;
    }

    /// Turns outlining back on.
    pub const fn start_outlining(&mut self) {
        self.settings.should_show_outlining = true;
    }

    /// Returns where `movement` takes the caret, and the goal column to keep for vertical moves.
    fn target_of(&self, movement: Movement, snapshot: &TextSnapshot) -> (ByteOffset, Option<usize>) {
        let head = self.selection.head;
        let line = snapshot.line_of(head);
        match movement {
            Movement::Left => (previous_boundary(snapshot, head), None),
            Movement::Right => (next_boundary(snapshot, head), None),
            Movement::WordLeft => (word_left(snapshot, head), None),
            Movement::WordRight => (word_right(snapshot, head), None),
            Movement::LineStart => {
                let first = first_non_space(snapshot, line);
                (if head == first { snapshot.line_start(line).unwrap_or_default() } else { first }, None)
            }
            Movement::LineEnd => (snapshot.line_end(line).unwrap_or(head), None),
            Movement::DocumentStart => (ByteOffset::default(), None),
            Movement::DocumentEnd => (snapshot.length(), None),
            Movement::Up => self.vertical_target(snapshot, -1),
            Movement::Down => self.vertical_target(snapshot, 1),
            Movement::Row(row) => {
                let goal = self.goal_column.unwrap_or_else(|| visual_column(snapshot, head, self.settings.tab_size));
                let row_line = self.outlining.display_map().line_of_row(row);
                (offset_at_visual_column(snapshot, row_line, goal, self.settings.tab_size), Some(goal))
            }
            Movement::PageUp(rows) => self.vertical_target(snapshot, -isize::try_from(rows).unwrap_or(isize::MAX)),
            Movement::PageDown(rows) => self.vertical_target(snapshot, isize::try_from(rows).unwrap_or(isize::MAX)),
        }
    }

    /// Returns the offset `rows` rows below the caret (above when negative), at the goal column.
    fn vertical_target(&self, snapshot: &TextSnapshot, rows: isize) -> (ByteOffset, Option<usize>) {
        let display = self.outlining.display_map();
        let goal = self.goal_column.unwrap_or_else(|| visual_column(snapshot, self.selection.head, self.settings.tab_size));
        let row = display.row_of_line(snapshot.line_of(self.selection.head)).get();
        let target = row.saturating_add_signed(rows).min(display.row_count().saturating_sub(1));
        let line = display.line_of_row(DisplayRow::new(target));
        (offset_at_visual_column(snapshot, line, goal, self.settings.tab_size), Some(goal))
    }

    /// Returns the lines the selection touches; a selection ending at a line's start leaves that line out.
    fn selected_lines(&self, snapshot: &TextSnapshot) -> RangeInclusive<LineIndex> {
        let start = snapshot.line_of(self.selection.start());
        let mut end = snapshot.line_of(self.selection.end());
        if end > start && snapshot.line_start(end) == Some(self.selection.end()) {
            end = LineIndex::new(end.get().saturating_sub(1));
        }
        start..=end
    }

    /// Returns one level of indentation.
    fn indent_unit(&self) -> String {
        match self.settings.indentation {
            Indentation::Tabs => "\t".to_owned(),
            Indentation::Spaces => " ".repeat(self.settings.indent_size.max(1)),
        }
    }

    /// Returns `text` with its line breaks made this document's.
    fn with_line_ending(&self, text: &str) -> String {
        if !text.contains('\r') && self.line_ending == LineEnding::LineFeed {
            return text.to_owned();
        }
        text.replace("\r\n", "\n").replace('\r', "\n").replace('\n', self.line_ending.as_str())
    }

    /// Returns the range deleting the selected lines takes: the lines and the line break after them, or the break
    /// before them when they end the text.
    fn lines_range(&self, snapshot: &TextSnapshot) -> Range<ByteOffset> {
        let lines = self.selected_lines(snapshot);
        let start = snapshot.line_start(*lines.start()).unwrap_or_default();
        match snapshot.line_start(LineIndex::new(lines.end().get().saturating_add(1))) {
            Some(next) => start..next,
            None => lines.start().get().checked_sub(1).and_then(|previous| snapshot.line_end(LineIndex::new(previous))).unwrap_or(start)..snapshot.length(),
        }
    }

    /// Deletes `range`, leaving the caret at its start.
    fn delete_range(&mut self, range: Range<ByteOffset>) -> Result<(), EditorError> {
        if range.is_empty() {
            return Ok(());
        }
        let start = range.start;
        self.apply_edits(vec![TextEdit::delete(range)], EditKind::Other, |_| Selection::caret(start))
    }

    /// Replaces the selection with `text`, leaving the caret after it.
    fn replace_selection(&mut self, text: &str, kind: EditKind) -> Result<(), EditorError> {
        let start = self.selection.start();
        let caret = ByteOffset::new(start.get().saturating_add(text.len()));
        self.apply_edits(vec![TextEdit::new(self.selection.range(), text)], kind, |_| Selection::caret(caret))
    }

    /// Applies edits at line starts, keeping the selection on the same text: an end at a line start stays at it.
    fn apply_lines_edit(&mut self, edits: Vec<TextEdit>) -> Result<(), EditorError> {
        let before = self.selection;
        let version = self.buffer.version();
        let snapshot = self.buffer.snapshot();
        let is_line_start = |offset: ByteOffset| snapshot.line_start(snapshot.line_of(offset)) == Some(offset);
        let anchor_bias = if is_line_start(before.anchor) { Bias::Left } else { Bias::Right };
        let head_bias = if is_line_start(before.head) { Bias::Left } else { Bias::Right };
        self.apply_edits(edits, EditKind::Other, |buffer| {
            let map = |offset: ByteOffset, bias: Bias| buffer.map_offset(offset, version, bias).unwrap_or(offset);
            Selection::new(map(before.anchor, anchor_bias), map(before.head, head_bias))
        })
    }

    /// Applies `edits` as one undoable step of `kind`, then selects what `selection_after` gives for the new text.
    fn apply_edits(&mut self, edits: Vec<TextEdit>, kind: EditKind, selection_after: impl FnOnce(&TextBuffer) -> Selection) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let mut inverse = Vec::with_capacity(edits.len());
        let (mut removed_before, mut inserted_before) = (0_usize, 0_usize);
        for edit in &edits {
            let removed = snapshot.text_in(edit.range.clone())?.into_owned();
            let start = edit.range.start.get().saturating_sub(removed_before).saturating_add(inserted_before);
            inverse.push(TextEdit::new(ByteOffset::new(start)..ByteOffset::new(start.saturating_add(edit.text.len())), removed.clone()));
            removed_before = removed_before.saturating_add(removed.len());
            inserted_before = inserted_before.saturating_add(edit.text.len());
        }
        self.apply_to_buffer(&edits)?;
        let before = self.selection;
        let after = selection_after(&self.buffer);
        self.selection = after;
        self.goal_column = None;
        self.history.record(UndoStep { edits, inverse, before, after }, kind);
        Ok(())
    }

    /// Applies `edits` to the buffer and moves the outlining along.
    fn apply_to_buffer(&mut self, edits: &[TextEdit]) -> Result<(), EditorError> {
        let version = self.buffer.version();
        self.buffer.apply(edits)?;
        let (mut removed_before, mut inserted_before) = (0_usize, 0_usize);
        let edited: Vec<Range<ByteOffset>> = edits
            .iter()
            .map(|edit| {
                let start = edit.range.start.get().saturating_sub(removed_before).saturating_add(inserted_before);
                removed_before = removed_before.saturating_add(edit.range.end.get().saturating_sub(edit.range.start.get()));
                inserted_before = inserted_before.saturating_add(edit.text.len());
                ByteOffset::new(start)..ByteOffset::new(start.saturating_add(edit.text.len()).max(start.saturating_add(1)))
            })
            .collect();
        self.outlining.map_forward(&self.buffer, version, &edited);
        Ok(())
    }

    /// Moves the selection's ends out of collapsed regions, to the end of their header lines.
    fn keep_selection_visible(&mut self) {
        let snapshot = self.buffer.snapshot();
        let visible = |offset: ByteOffset| self.outlining.collapsed_range_containing(offset, &snapshot).map_or(offset, |hidden| hidden.start);
        self.selection = Selection::new(visible(self.selection.anchor), visible(self.selection.head));
    }
}

#[cfg(test)]
#[path = "../tests/unit/editor_model.rs"]
mod tests;
