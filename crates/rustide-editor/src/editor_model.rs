//! The [`EditorModel`] type.

use std::{
    borrow::Cow,
    collections::BTreeSet,
    mem,
    ops::{Range, RangeInclusive},
    sync::Arc,
};

use rustide_language::{CallingMethod, DocumentDiagnostics, ReferenceCount, UnnecessaryCode};
use rustide_syntax::{ClassificationUpdate, ClassifiedSpan};
use rustide_text::{
    Bias, ByteOffset, ChangedPlaces, EditedText, LineEnding, LineIndex, ReversibleEdits, TextBuffer, TextChange, TextEdit, TextSnapshot, TextVersion,
    compose_edits,
};

use crate::{
    BracketPair, Brackets, ClassificationMap, ClassificationToUpdate, ColoredCopy, ColumnLayout, ComparedRows, CopiedText, DisplayRow, DrawnNames, EditorError,
    EditorSettings, Indentation, IndentationProvider, InvisibleCharacters, LineLayout, LineMeasuring, LineSpacing, LineWidths, Movement, NavigationOutline,
    OpeningBraceStyle, Outlining, PaneCarets, PreparedChange, RectangleEditing, ReferenceHints, RegionIndex, RowRooms, SavePoint, Selection, SelectionMode,
    Selections, StepId, StructureKind, StructureRegion, TextToChange, TypingMode, TypingOverSelection, UpdatedClassification, VirtualSpace, ZoomLevel,
    bracket_pair::{InsertedPair, inserts_closer, wraps_selection},
    caret_navigation::{
        first_non_space, next_boundary, offset_at_visual_column, previous_boundary, visual_column, word_around, word_deletion_end, word_deletion_start,
        word_left, word_part_around, word_right,
    },
    caret_steps::home_offset,
    classification_to_update::{moved_by_meaning, moved_to_current},
    indentation_provider::{block_indentation, line_indentation},
    selections::{Caret, Padding},
    text_followers::TextFollowers,
    text_search::{matching_bracket, next_occurrence, occurrences, word_and_next},
    text_to_change::inverse_of,
    undo_history::{EditKind, EditRecord, HistoryDirection, OtherSide, RegionReach, UndoEntry, UndoHistory, UndoStep},
    visual_columns::text_columns,
};

/// From how many edits on a step keeps the text on its other side, with what follows it, so that going there does not walk through the edits. What it costs to
/// keep does not depend on the number of edits, so that is not worth it for few.
const EDITS_OF_A_LARGE_CHANGE: usize = 1_000;

/// What the step is called that a completion makes.
const COMPLETION_STEP: &str = "Completion";

/// A document being edited, without drawing: its text, its carets and selections, undo, outlining and zoom. Every
/// editing action is a method here, so the editor view, commands and tests all change a document the same way. With
/// several carets, each action applies at every caret as one undo step (EDITOR-100).
#[derive(Debug, Clone)]
pub struct EditorModel {
    /// The text.
    buffer: TextBuffer,
    /// The carets and their selections.
    selections: Selections,
    /// The rectangle the column caret commands extend, while they run one after another (EDITOR-103).
    column_selection: Option<ColumnSelection>,
    /// Whether the carets are those of a rectangle, which typing leaves as it is (EDITOR-144).
    has_rectangle: bool,
    /// How a rectangle is edited (EDITOR-144).
    rectangle_editing: RectangleEditing,
    /// The selections Expand Selection grew from, most recent last, for Contract Selection (EDITOR-108).
    expansions: Vec<Selections>,
    /// The line ending new lines get.
    line_ending: LineEnding,
    /// The user's preferences.
    settings: EditorSettings,
    /// How large the text is drawn.
    zoom: ZoomLevel,
    /// What can be undone and redone.
    history: UndoHistory,
    /// What is worked out from the text: the regions and rows, the widest line and the colors.
    followers: TextFollowers,
    /// The types and members the navigation bar shows and lists, moved along with the edits; `None` when the language offers none (DOCWELL-042,
    /// DOCWELL-046).
    navigation: Option<NavigationOutline>,
    /// Counts the changes of the regions, of which of them are collapsed, and of how the lines are measured, that no edit made.
    revision: u64,
    /// Counts what was found out about the text by itself, such as its colors and its errors, which a change that was worked out before does not know.
    findings: u64,
    /// The version since which the classifications can lack something that is not near an edit, so that the next update has to be about the whole text.
    whole_to_classify_since: Option<TextVersion>,
    /// Decides the indentation a line needs (EDITOR-129); without one, a line needs that of the nearest line above it
    /// with text.
    indentation_provider: Option<Arc<dyn IndentationProvider>>,
    /// The brackets and quotes whose closers typing inserts (EDITOR-124); none pairs nothing.
    bracket_pairs: &'static [BracketPair],
    /// The pairs typing inserted that a caret is still between (EDITOR-125, EDITOR-126).
    inserted_pairs: Vec<InsertedPair>,
    /// Where Enter between braces puts the `{` (EDITOR-127).
    opening_brace_style: OpeningBraceStyle,
    /// What an opening character typed over a selection does with it (EDITOR-124).
    typing_over_selection: TypingOverSelection,
    /// What a typed character does to the one behind the caret (OVERWRITE-002).
    typing_mode: TypingMode,
    /// The name that is drawn in place of the one at some places, and the version of the text that it is drawn in (RENAME-011). An edit ends it.
    drawn_names: Option<(DrawnNames, TextVersion)>,
}

impl EditorModel {
    /// Creates a model of `text`, whose new lines get `line_ending`, with the caret at its start.
    pub fn new(text: &str, line_ending: LineEnding, settings: EditorSettings) -> Self {
        Self::of_buffer(TextBuffer::new(text), line_ending, settings)
    }

    /// Creates a model of the text `snapshot`, at its version, without copying it: for an editor that shows the text of another. New lines get
    /// `line_ending`, and the caret is at the start. The model knows no version before that one.
    pub fn of_snapshot(snapshot: TextSnapshot, line_ending: LineEnding, settings: EditorSettings) -> Self {
        Self::of_buffer(TextBuffer::from_snapshot(snapshot), line_ending, settings)
    }

    /// Creates a model of the text in `buffer`.
    fn of_buffer(buffer: TextBuffer, line_ending: LineEnding, settings: EditorSettings) -> Self {
        let followers = TextFollowers::new(&buffer.snapshot(), settings.column_layout());
        Self {
            buffer,
            selections: Selections::default(),
            column_selection: None,
            has_rectangle: false,
            rectangle_editing: RectangleEditing::default(),
            expansions: Vec::new(),
            line_ending,
            settings,
            zoom: ZoomLevel::default(),
            history: UndoHistory::default(),
            followers,
            navigation: None,
            revision: 0,
            findings: 0,
            whole_to_classify_since: None,
            indentation_provider: None,
            bracket_pairs: &[],
            inserted_pairs: Vec::new(),
            opening_brace_style: OpeningBraceStyle::default(),
            typing_over_selection: TypingOverSelection::default(),
            typing_mode: TypingMode::default(),
            drawn_names: None,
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

    /// Returns the primary selection, which the bottom bar's caret position shows.
    pub fn selection(&self) -> Selection {
        self.selections.primary()
    }

    /// Returns every caret and its selection.
    pub const fn selections(&self) -> &Selections {
        &self.selections
    }

    /// Returns what is selected in each line of the rectangle that is selected, from top to bottom, without the lines where that is nothing; or `None` when the
    /// selection is no rectangle.
    pub fn selected_rectangle(&self) -> Option<Vec<Range<ByteOffset>>> {
        self.column_selection.map(|_| self.selections.all().map(|selection| selection.range()).filter(|range| !range.is_empty()).collect())
    }

    /// Returns the line ending new lines get.
    pub const fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    /// Returns the user's preferences.
    pub const fn settings(&self) -> &EditorSettings {
        &self.settings
    }

    /// Shows the characters that cannot be seen as `shown` says from now on.
    /// When that changes how many columns characters take, the lines are measured anew: those of a long text in the background ([`Self::line_measuring`]).
    pub fn show_invisible_characters(&mut self, shown: InvisibleCharacters) {
        self.settings.invisible_characters = shown;
        self.follow_column_layout();
    }

    /// Returns how large the text is drawn.
    pub const fn zoom(&self) -> ZoomLevel {
        self.zoom
    }

    /// Sets how large the text is drawn.
    pub const fn set_zoom(&mut self, zoom: ZoomLevel) {
        self.zoom = zoom;
    }

    /// Sets how much higher the rows are than the text needs (LINESPACE-001).
    pub const fn set_line_spacing(&mut self, spacing: LineSpacing) {
        self.settings.line_spacing = spacing;
    }

    /// Sets how many columns a tab spans and a level of indentation is, and what indentation is written with from now on (CONVENTION-030, CONVENTION-031,
    /// EDITOR-143). The text stays as it is, and a caret at the indentation of an empty line goes to the new one (EDITOR-130). When a tab spans another number
    /// of columns, the lines are measured anew: those of a long text in the background ([`Self::line_measuring`]).
    pub fn set_indentation(&mut self, tab_size: usize, indent_size: usize, indentation: Indentation) {
        let settings = EditorSettings { tab_size, indent_size, indentation, ..self.settings };
        if settings == self.settings {
            return;
        }
        self.settings = settings;
        self.follow_column_layout();
        let is_at_indentation = |caret: &Caret| caret.padding == Padding::Indentation && caret.selection.is_empty();
        if !self.selections.carets().iter().any(is_at_indentation) {
            return;
        }
        let snapshot = self.buffer.snapshot();
        let without_space = |caret: Caret| Caret { virtual_space: VirtualSpace::default(), padding: Padding::Spaces, ..caret };
        let placed = |caret: &Caret| if is_at_indentation(caret) { self.caret_at_indentation(&snapshot, without_space(*caret)) } else { *caret };
        let carets: Vec<Caret> = self.selections.carets().iter().map(placed).collect();
        self.selections = Selections::from_carets(carets, self.selections.primary_index());
    }

    /// Sets what decides the indentation a line needs (EDITOR-129); `None` indents a line like the nearest line above it
    /// that holds text.
    pub fn set_indentation_provider(&mut self, provider: Option<Arc<dyn IndentationProvider>>) {
        self.indentation_provider = provider;
    }

    /// Sets the brackets and quotes whose closers typing inserts (EDITOR-124); none pairs nothing.
    pub fn set_bracket_pairs(&mut self, pairs: &'static [BracketPair]) {
        self.bracket_pairs = pairs;
        self.inserted_pairs.clear();
    }

    /// Sets where Enter between braces puts the `{` (EDITOR-127); a new model keeps it at the end of its line.
    pub const fn set_opening_brace_style(&mut self, style: OpeningBraceStyle) {
        self.opening_brace_style = style;
    }

    /// Returns whether typing inserts or overwrites.
    pub const fn typing_mode(&self) -> TypingMode {
        self.typing_mode
    }

    /// Sets whether typing inserts or overwrites. Another mode ends the run of typing (OVERWRITE-014).
    pub fn set_typing_mode(&mut self, mode: TypingMode) {
        if self.typing_mode != mode {
            self.typing_mode = mode;
            self.history.break_merging();
        }
    }

    /// Returns the collapsible regions and the rows shown.
    pub const fn outlining(&self) -> &Outlining {
        &self.followers.outlining
    }

    /// Returns the types and members the navigation bar shows and lists, or `None` when the language offers none.
    pub const fn navigation_outline(&self) -> Option<&NavigationOutline> {
        self.navigation.as_ref()
    }

    /// Replaces the types and members the navigation bar shows and lists with `outline`, moved to the current text first when it was found in an earlier
    /// version (AGENTS.md rule 25). `None` says that the language offers no navigation bar.
    pub fn set_navigation_outline(&mut self, outline: Option<NavigationOutline>) {
        self.navigation = outline.map(|mut outline| {
            let version = outline.version();
            outline.map_forward(&self.buffer, version);
            outline
        });
    }

    /// Returns how many columns the widest line of the text spans, without the lines that are hidden in collapsed regions (EDITOR-136). Until the lines of a
    /// long text were measured ([`Self::line_measuring`]), it is the widest line known so far. While other names are drawn ([`Self::draw_names`]), the lines
    /// that these make longer count as they are drawn, also hidden ones.
    pub fn widest_columns(&self) -> usize {
        let of_text = self.followers.widest_line.columns();
        self.drawn_names().map_or(of_text, |names| names.widest_columns().max(of_text))
    }

    /// Draws a name in place of the one at some places of the text as it is now, or the text's own again (RENAME-011). The text, its version and its history
    /// stay as they are. What goes by columns follows, and an edit ends it. This costs the same however many places there are.
    pub fn draw_names(&mut self, names: Option<DrawnNames>) {
        self.drawn_names = names.map(|names| (names, self.version()));
    }

    /// Returns the name that is drawn in place of others, and where, if one is.
    pub fn drawn_names(&self) -> Option<&DrawnNames> {
        self.drawn_names.as_ref().filter(|(_, version)| *version == self.version()).map(|(names, _)| names)
    }

    /// Returns how `line` is drawn.
    pub fn line_layout(&self, line: LineIndex) -> LineLayout<'_> {
        let characters = self.settings.column_layout();
        let Some(names) = self.drawn_names() else { return characters.into() };
        let snapshot = self.buffer.snapshot();
        let (Some(start), Some(end)) = (snapshot.line_start(line), snapshot.line_end(line)) else { return characters.into() };
        let places = names.places().ranges();
        let on_line = places.partition_point(|place| place.start < start)..places.partition_point(|place| place.start < end);
        LineLayout::with_names(characters, start, places.get(on_line).unwrap_or_default(), names.name(), names.columns())
    }

    /// Returns the visual column of `offset` on its line as that is drawn.
    pub fn visual_column(&self, offset: ByteOffset) -> usize {
        let snapshot = self.buffer.snapshot();
        visual_column(&snapshot, offset, self.line_layout(snapshot.line_of(offset)))
    }

    /// Returns the offset on `line` closest to the visual column `column` of the line as it is drawn, not past its end.
    pub fn offset_at_visual_column(&self, line: LineIndex, column: usize) -> ByteOffset {
        offset_at_visual_column(&self.buffer.snapshot(), line, column, self.line_layout(line))
    }

    /// Returns the measuring of a text that was too long for measuring it while it was opened, until [`Self::finish_line_measuring`] gets its result.
    pub fn line_measuring(&self) -> Option<LineMeasuring> {
        self.followers.widest_line.measuring()
    }

    /// Takes over `widths`, the result of [`Self::line_measuring`]. Every edit made since the text was opened counts all the same.
    pub fn finish_line_measuring(&mut self, widths: LineWidths) {
        self.followers.widest_line.finish_measuring(widths, self.followers.outlining.display_map());
        self.revision = self.revision.saturating_add(1);
    }

    /// Returns whether the text differs from when it was opened or last saved.
    pub fn is_modified(&self) -> bool {
        self.history.is_modified()
    }

    /// Records that the text was saved as it is now.
    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
    }

    /// Records that the document counts as changed although its text stands at its save point, because its file is gone from the disk (OUTSIDE-030).
    pub fn mark_modified(&mut self) {
        self.history.mark_modified();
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

    /// Returns the primary caret's line.
    pub fn caret_line(&self) -> LineIndex {
        self.buffer.snapshot().line_of(self.selection().head)
    }

    /// Returns the number of characters before the primary caret on its line.
    pub fn caret_character_column(&self) -> usize {
        let snapshot = self.buffer.snapshot();
        let head = self.selection().head;
        let start = snapshot.line_start(snapshot.line_of(head)).unwrap_or_default();
        let characters = snapshot.text_in(start..head).map_or(0, |before| before.chars().count());
        characters.saturating_add(self.selections.primary_virtual_space().head)
    }

    /// Returns where the caret stands that is put at `offset`: before the character that this is in, of which a CRLF line break is one, so that it never stands
    /// past the end of its line (EDITOR-116, OVERWRITE-010).
    pub fn caret_place_at(&self, offset: ByteOffset) -> ByteOffset {
        let snapshot = self.snapshot();
        let place = snapshot.floor_to_character(offset);
        let is_inside_line_break = snapshot.character_before(place) == Some('\r') && snapshot.character_after(place) == Some('\n');
        if is_inside_line_break { previous_boundary(&snapshot, ByteOffset::new(place.get().saturating_add(1))) } else { place }
    }

    /// Selects `selection` as the only caret, kept inside the text and on character boundaries. A caret placed on a
    /// line that is empty, or holds white space shorter than the indentation the line needs, stands at that
    /// indentation, past the line's end, without changing the text (EDITOR-130).
    pub fn set_selection(&mut self, selection: Selection) {
        self.set_selections(&Selections::new(selection));
        self.place_caret_at_indentation();
    }

    /// Selects `selections`, each kept inside the text and on character boundaries.
    pub fn set_selections(&mut self, selections: &Selections) {
        let snapshot = self.buffer.snapshot();
        let fitted =
            selections.all().map(|selection| Selection::new(snapshot.floor_to_character(selection.anchor), snapshot.floor_to_character(selection.head)));
        self.replace_selections(Selections::from_selections(fitted, selections.primary_index()));
    }

    /// Swaps the carets and selections with `carets`, those of the other pane of a split editor, so that the model edits at the other pane's carets
    /// and `carets` holds what the model had (SPLIT-012). Nothing of what is under way is lost: a rectangle that is selected, the selections that
    /// Expand Selection grew from and the pairs that typing inserted go along. The run of typing goes on too, so this can be done just to look at the other
    /// pane; [`Self::end_typing_run`] ends it.
    ///
    /// When the text has changed since `carets` were given in exchange, they are moved along first (AGENTS.md rule 25), and only the carets and their
    /// selections are left of them.
    pub fn exchange_carets(&mut self, carets: &mut PaneCarets) {
        let version = self.buffer.version();
        if carets.version != version {
            *carets = PaneCarets::new(carets.selections_in(&self.buffer), version);
        }
        mem::swap(&mut self.selections, &mut carets.selections);
        mem::swap(&mut self.column_selection, &mut carets.column_selection);
        mem::swap(&mut self.has_rectangle, &mut carets.has_rectangle);
        mem::swap(&mut self.expansions, &mut carets.expansions);
        mem::swap(&mut self.inserted_pairs, &mut carets.inserted_pairs);
    }

    /// Returns where `carets`, those of the other pane of a split editor, and their selections are in the text as it is now (SPLIT-012).
    pub fn selections_of(&self, carets: &PaneCarets) -> Selections {
        carets.selections_in(&self.buffer)
    }

    /// Ends the run of typing, so that what is typed next is a step of its own to undo, as moving the caret does.
    pub const fn end_typing_run(&mut self) {
        self.history.break_merging();
    }

    /// Adds a caret with `selection`, keeping the others, as Ctrl+Alt+click and Ctrl+Alt+drag do; the new caret becomes
    /// the primary one. A click on an existing caret removes it instead, unless it is the only one (EDITOR-096).
    pub fn add_selection(&mut self, selection: Selection) {
        let snapshot = self.buffer.snapshot();
        let added = Selection::new(snapshot.floor_to_character(selection.anchor), snapshot.floor_to_character(selection.head));
        let existing = self.selections.all().position(|current| added.is_empty() && current == added);
        let mut carets: Vec<Selection> = self.selections.all().collect();
        let primary = match existing {
            Some(index) if carets.len() > 1 => {
                carets.remove(index);
                carets.len().saturating_sub(1)
            }
            Some(index) => index,
            None => {
                carets.push(added);
                carets.len().saturating_sub(1)
            }
        };
        self.replace_selections(Selections::from_selections(carets, primary));
    }

    /// Replaces the primary selection with `selection`, keeping the other carets, as Ctrl+Alt+drag does
    /// (EDITOR-096). Carets it comes to touch merge into it.
    pub fn set_primary_selection(&mut self, selection: Selection) {
        let snapshot = self.buffer.snapshot();
        let replaced = Selection::new(snapshot.floor_to_character(selection.anchor), snapshot.floor_to_character(selection.head));
        let primary = self.selections.primary_index();
        let carets = self.selections.all().enumerate().map(|(index, current)| if index == primary { replaced } else { current });
        let selections = Selections::from_selections(carets.collect::<Vec<Selection>>(), primary);
        self.replace_selections(selections);
    }

    /// Moves every caret by `movement`, moving or extending its selection by `mode`. Collapsed regions are stepped over
    /// as a whole, and carets that come to touch merge (EDITOR-100). A box is left first, for its primary caret (EDITOR-144).
    pub fn move_caret(&mut self, movement: Movement, mode: SelectionMode) {
        let snapshot = self.buffer.snapshot();
        self.history.break_merging();
        if self.has_box() {
            self.selections = Selections::new(self.selection());
        }
        let has_virtual_space = !self.selections.is_single() && self.selections.virtual_spaces().any(|space| space != VirtualSpace::default());
        let carets: Vec<Caret> = self
            .selections
            .carets()
            .iter()
            .map(|caret| {
                let is_column_caret = has_virtual_space && caret.padding == Padding::Spaces;
                let stepped = (is_column_caret && mode == SelectionMode::Move).then(|| step_past_line_end(*caret, movement, &snapshot)).flatten();
                stepped.unwrap_or_else(|| self.moved_caret(*caret, movement, mode, &snapshot))
            })
            .collect();
        let primary = self.selections.primary_index();
        let moved = Selections::from_carets(carets, primary);
        self.selections = if moved.is_single() { moved.without_virtual_space() } else { moved };
        self.column_selection = None;
        self.has_rectangle = false;
        self.expansions.clear();
        if mode == SelectionMode::Move && matches!(movement, Movement::Up | Movement::Down | Movement::LineStart | Movement::LineEnd) {
            self.place_caret_at_indentation();
        }
        self.forget_pairs_left();
    }

    /// Returns the visual column that the primary caret keeps while it moves up and down.
    pub fn goal_column(&self) -> usize {
        let caret = self.selections.carets().get(self.selections.primary_index());
        let goal = caret.and_then(|known| known.goal_column);
        goal.unwrap_or_else(|| self.visual_column(self.selection().head))
    }

    /// Selects `selection`, whose head came up or down to where it is and goes on in the visual column `goal` from there.
    pub fn set_selection_with_goal(&mut self, selection: Selection, goal: usize) {
        self.set_selection(selection);
        let kept = self.selections.carets().iter().map(|caret| Caret { goal_column: Some(goal), ..*caret }).collect();
        self.selections = Selections::from_carets(kept, self.selections.primary_index());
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

    /// Selects the part of the name that the character after `offset` is in, such as `Name` in `fileName`, as a double click does with the setting for it.
    /// Where there is no name it selects what [`Self::select_word_at`] does (EDITOR-060).
    pub fn select_word_part_at(&mut self, offset: ByteOffset) {
        let snapshot = self.buffer.snapshot();
        let (start, end) = word_part_around(&snapshot, snapshot.floor_to_character(offset));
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

    /// Clears the selections as Esc does: the first press removes every caret but the primary one, the next clears
    /// its selection (EDITOR-058, EDITOR-102).
    pub fn clear_selection(&mut self) {
        let primary = self.selection();
        if self.selections.is_single() {
            self.set_selection(Selection::caret(primary.head));
        } else {
            self.set_selections(&Selections::new(primary));
        }
    }

    /// Adds a selection at the next occurrence of the primary selection's text, after it and wrapping at the end of
    /// the text; it becomes the primary one. With nothing selected, selects the word at the caret instead. Returns
    /// whether anything changed (EDITOR-097).
    pub fn insert_next_matching_caret(&mut self) -> bool {
        let Some(needle) = self.needle_or_select_word() else { return true };
        let snapshot = self.buffer.snapshot();
        let from = self.selection().end();
        let taken: Vec<Range<ByteOffset>> = self.selections.all().map(|selection| selection.range()).collect();
        let Some(found) = next_occurrence(&snapshot, &needle, from, |found| taken.iter().all(|range| found.end <= range.start || found.start >= range.end))
        else {
            return false;
        };
        self.add_selection(Selection::new(found.start, found.end));
        true
    }

    /// Moves the primary selection to the next occurrence of its text, skipping the current one. Returns whether there
    /// was one (EDITOR-098).
    pub fn skip_next_matching_caret(&mut self) -> bool {
        let primary = self.selection();
        let snapshot = self.buffer.snapshot();
        let needle = snapshot.text_in(primary.range()).map_or_else(|_| String::new(), Cow::into_owned);
        let others: Vec<Range<ByteOffset>> = self.selections.all().filter(|selection| *selection != primary).map(|selection| selection.range()).collect();
        let Some(found) = next_occurrence(&snapshot, &needle, primary.end(), |found| {
            *found != primary.range() && others.iter().all(|range| found.end <= range.start || found.start >= range.end)
        }) else {
            return false;
        };
        let mut carets: Vec<Selection> = self.selections.all().filter(|selection| *selection != primary).collect();
        carets.push(Selection::new(found.start, found.end));
        let primary_index = carets.len().saturating_sub(1);
        self.replace_selections(Selections::from_selections(carets, primary_index));
        true
    }

    /// Selects every occurrence of the primary selection's text, taking the word at the caret first when nothing is
    /// selected. Returns whether there was anything to select (EDITOR-099).
    pub fn insert_carets_at_all_matching(&mut self) -> bool {
        if self.selection().is_empty() {
            self.select_word_at_primary();
        }
        let snapshot = self.buffer.snapshot();
        let primary = self.selection();
        if primary.is_empty() {
            return false;
        }
        let needle = snapshot.text_in(primary.range()).map_or_else(|_| String::new(), Cow::into_owned);
        let found = occurrences(&snapshot, &needle);
        let primary_index = found.iter().position(|range| *range == primary.range()).unwrap_or(0);
        if found.is_empty() {
            return false;
        }
        self.replace_selections(Selections::from_selections(found.into_iter().map(|range| Selection::new(range.start, range.end)), primary_index));
        true
    }

    /// Extends the column selection by `movement`, starting one from the primary selection when none is under way:
    /// Up and Down add rows, Left and Right a character, the word movements a word, and the line movements reach the
    /// start or end of each line. Every row of the rectangle gets a caret (EDITOR-103).
    pub fn extend_column_selection(&mut self, movement: Movement) {
        let snapshot = self.buffer.snapshot();
        let layout = self.settings.column_layout();
        let under_way = self.column_selection.map(|column| column.laid_out(&snapshot, layout));
        let mut column = under_way.unwrap_or_else(|| {
            let primary = self.selection();
            let anchor = (snapshot.line_of(primary.anchor), self.visual_column(primary.anchor));
            let head = (snapshot.line_of(primary.head), ColumnEdge::At(self.visual_column(primary.head)));
            ColumnSelection { anchor, head, layout }
        });
        column.head = column.moved_head(movement, &snapshot, self.line_layout(column.head.0));
        self.select_column(column.anchor, column.head);
        self.column_selection = Some(column);
    }

    /// Selects the rectangle from `anchor` to `head`, each a line and a visual column, with one caret per line, as
    /// Alt+drag and Shift+Alt+drag do (EDITOR-104). On lines shorter than the rectangle the carets stand past the line's
    /// end, at the rectangle's columns (EDITOR-116).
    pub fn select_column_rectangle(&mut self, anchor: (LineIndex, usize), head: (LineIndex, usize)) {
        self.select_column(anchor, (head.0, ColumnEdge::At(head.1)));
        self.column_selection = Some(ColumnSelection { anchor, head: (head.0, ColumnEdge::At(head.1)), layout: self.settings.column_layout() });
    }

    /// Replaces each selection with `text`, as typing does; typed characters join one undo step until a caret moves.
    /// Typing a character of the language's pairs inserts its closer too, or steps over the closer typing inserted
    /// (EDITOR-124, EDITOR-125). While overwriting, one typed character takes the place of the one behind the caret (OVERWRITE-010), and more than one are
    /// inserted.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn insert_text(&mut self, text: &str) -> Result<(), EditorError> {
        let mut characters = text.chars();
        let typed = characters.next().filter(|character| characters.next().is_none() && *character != '\n' && *character != '\r');
        if let Some(character) = typed
            && (!self.bracket_pairs.is_empty() || self.typing_mode == TypingMode::Overwriting)
        {
            return self.type_with_pairs(character);
        }
        let record = if typed.is_some() { EditRecord::TYPING } else { EditRecord::step("Typing") };
        let text = self.line_ending.apply_to(text);
        self.type_at_carets(record, |_| text.clone())
    }

    /// Breaks the line at each caret (EDITOR-066). The text after the caret moves to the new line without the white
    /// space before it, after the indentation the new line needs; a new line left empty gets no white space, and its
    /// caret stands at that indentation (EDITOR-130). That is one undo step. Between `{` and `}`, with at most blanks beside the
    /// caret, which go away, and when the language pairs them, a second undo step follows: an empty line opens between the braces, and in the own-line style a
    /// `{` that follows other text moves to a line of its own (EDITOR-127, EDITOR-128).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn insert_newline(&mut self) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let line_ending = self.line_ending.as_str();
        let pairs_braces = self.bracket_pairs.iter().any(|pair| pair.open == '{' && pair.close == '}');
        let mut opens_block = Vec::with_capacity(self.selections.count());
        let edits: Vec<CaretEdit> = self
            .selections
            .all()
            .map(|selection| {
                let (start, end) = (selection.start(), selection.end());
                let block = if pairs_braces && selection.is_empty() { blanks_between_braces(&snapshot, start) } else { None };
                opens_block.push(block.is_some());
                let caret = line_ending.len();
                CaretEdit {
                    range: block.unwrap_or_else(|| start..ByteOffset::new(end.get().saturating_add(leading_blanks(snapshot.chars_after(end)).0))),
                    text: line_ending.to_owned(),
                    anchor: caret,
                    head: caret,
                    virtual_space: VirtualSpace::default(),
                }
            })
            .collect();
        self.apply_caret_edits(edits, EditRecord::step("New Line"))?;
        self.indent_new_lines()?;
        if opens_block.contains(&true) {
            self.open_blocks(&opens_block)?;
        }
        Ok(())
    }

    /// Returns whether nothing is selected and the main caret is between a `{` and a `}` in the same line, with at most spaces and tabs beside it, whatever
    /// the language pairs.
    #[must_use]
    pub fn is_between_braces(&self) -> bool {
        let selection = self.selection();
        selection.is_empty() && blanks_between_braces(&self.buffer.snapshot(), selection.head).is_some()
    }

    /// Deletes each selection, or the character before each caret; right between the two characters of a pair typing
    /// inserted, deletes both (EDITOR-126).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn delete_backward(&mut self) -> Result<(), EditorError> {
        let pairs = self.inserted_pairs.clone();
        self.delete_past_line_ends(true, |snapshot, head| {
            pairs
                .iter()
                .find(|inserted| inserted.is_empty_at(head))
                .map_or_else(|| previous_boundary(snapshot, head)..head, |inserted| inserted.open..inserted.end())
        })
    }

    /// Deletes each selection, or the character after each caret.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn delete_forward(&mut self) -> Result<(), EditorError> {
        self.delete_past_line_ends(false, |snapshot, head| head..next_boundary(snapshot, head))
    }

    /// Deletes each selection, or back to the start of the word before each caret, as Ctrl+Backspace does. At the start of a line that word is the last one of
    /// the line before, and the line break goes too. A bracket or an operator of the language, as the syntax classifications tell, goes by itself, and other
    /// signs go as a run (EDITOR-065).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn delete_word_backward(&mut self) -> Result<(), EditorError> {
        self.delete_word_at_carets(|snapshot, head, classifications| word_deletion_start(snapshot, head, classifications)..head)
    }

    /// Deletes each selection, or on to the start of the next word, as Ctrl+Delete does, with signs as [`Self::delete_word_backward`] has them.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn delete_word_forward(&mut self) -> Result<(), EditorError> {
        self.delete_word_at_carets(|snapshot, head, classifications| head..word_deletion_end(snapshot, head, classifications))
    }

    /// Deletes the lines the selections touch, or the carets' lines, with their line breaks, as Ctrl+Shift+L does.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn delete_lines(&mut self) -> Result<(), EditorError> {
        self.delete_line_blocks("Line Delete")
    }

    /// Cuts the lines the selections touch, or the carets' lines, as Ctrl+L does: returns them as whole lines.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn cut_lines(&mut self) -> Result<CopiedText, EditorError> {
        let snapshot = self.buffer.snapshot();
        let text: String = self.line_blocks(&snapshot).into_iter().map(|lines| self.whole_lines_text(&snapshot, &lines)).collect();
        self.delete_line_blocks("Line Cut")?;
        Ok(CopiedText { text, is_whole_line: true })
    }

    /// Indents the selected lines one level when a selection spans lines; otherwise inserts indentation at each caret,
    /// up to the next indentation stop, as Tab does. A level that is not as wide as a tab is written with tabs and spaces (CONVENTION-031).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn indent(&mut self) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let spans_lines = self.selections.all().any(|selection| {
            let lines = selected_lines(&snapshot, selection);
            lines.start() != lines.end()
        });
        if !spans_lines && self.has_mixed_levels() {
            let edits = self.selections.carets().iter().map(|caret| self.mixed_level_edit(&snapshot, caret)).collect();
            return self.apply_caret_edits(edits, EditRecord::step("Indent"));
        }
        if !spans_lines {
            let edits: Vec<CaretEdit> = self
                .selections
                .carets()
                .iter()
                .map(|caret| {
                    // A caret at the indentation of an empty line indents from the column it stands in, after filling the
                    // line up to it, as typing there does (EDITOR-131).
                    let is_at_indentation = caret.padding == Padding::Indentation && caret.selection.is_empty();
                    let past_line_end = if is_at_indentation { caret.virtual_space.head } else { 0 };
                    let column = visual_column(&snapshot, caret.selection.start(), self.settings.tab_size).saturating_add(past_line_end);
                    let unit = match self.settings.indentation {
                        Indentation::Tabs => "\t".to_owned(),
                        Indentation::Spaces => {
                            let size = self.settings.indent_size.max(1);
                            " ".repeat(size.saturating_sub(column % size))
                        }
                    };
                    if is_at_indentation { self.typing_edit(&snapshot, caret, &unit, unit.len()) } else { CaretEdit::replace(caret.selection.range(), unit) }
                })
                .collect();
            return self.apply_caret_edits(edits, EditRecord::step("Indent"));
        }
        if self.has_mixed_levels() {
            return self.move_mixed_levels("Indent", usize::saturating_add);
        }
        let unit = self.indent_unit();
        let edits: Vec<TextEdit> = self
            .selected_line_set(&snapshot)
            .into_iter()
            .filter(|line| snapshot.line_length(*line).is_some_and(|length| length.get() > 0))
            .filter_map(|line| snapshot.line_start(line).map(|start| TextEdit::insert(start, unit.clone())))
            .collect();
        self.apply_line_edits(edits, "Indent")
    }

    /// Removes one level of indentation from the selected lines, or from the carets' lines, as Shift+Tab does.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn outdent(&mut self) -> Result<(), EditorError> {
        if self.has_mixed_levels() {
            return self.move_mixed_levels("Outdent", usize::saturating_sub);
        }
        let snapshot = self.buffer.snapshot();
        let size = self.settings.indent_size.max(1);
        let edits: Vec<TextEdit> = self
            .selected_line_set(&snapshot)
            .into_iter()
            .filter_map(|line| {
                let text = snapshot.line_text(line)?;
                let removed = if text.starts_with('\t') { 1 } else { text.chars().take(size).take_while(|character| *character == ' ').count() };
                let start = snapshot.line_start(line)?;
                (removed > 0).then(|| TextEdit::delete(start..ByteOffset::new(start.get().saturating_add(removed))))
            })
            .collect();
        self.apply_line_edits(edits, "Outdent")
    }

    /// Measures the lines anew when that was done with characters that took another number of columns than they take now.
    fn follow_column_layout(&mut self) {
        let layout = self.settings.column_layout();
        if self.followers.widest_line.layout() != layout {
            self.followers.lay_out(&self.buffer.snapshot(), layout);
            self.revision = self.revision.saturating_add(1);
        }
    }

    /// Returns whether the file is indented with tabs that are not as wide as a level, so that levels are written with tabs and spaces (CONVENTION-031).
    fn has_mixed_levels(&self) -> bool {
        self.settings.indentation == Indentation::Tabs && self.settings.indent_size.max(1) != self.settings.tab_size.max(1)
    }

    /// Returns the edit that indents at `caret` up to the next level. The white space right before it is written anew with it, so that tabs come before
    /// spaces. With several carets it stays, since two of them can stand in the same white space.
    fn mixed_level_edit(&self, snapshot: &TextSnapshot, caret: &Caret) -> CaretEdit {
        let (selected, size) = (caret.selection.range(), self.settings.indent_size.max(1));
        let line_start = snapshot.line_start(snapshot.line_of(selected.start)).unwrap_or_default();
        let is_at_indentation = caret.padding == Padding::Indentation && caret.selection.is_empty();
        let before = snapshot.text_in(line_start..selected.start).unwrap_or_default();
        let kept = if is_at_indentation || self.selections.is_single() { before.trim_end_matches([' ', '\t']).len() } else { before.len() };
        let tab_size = self.settings.tab_size;
        let past_line_end = if is_at_indentation { caret.virtual_space.head } else { 0 };
        let column = text_columns(&before, tab_size).saturating_add(past_line_end);
        let next = column.saturating_sub(column % size).saturating_add(size);
        let from = before.get(..kept).map_or(0, |text| text_columns(text, tab_size));
        let start = ByteOffset::new(line_start.get().saturating_add(kept));
        CaretEdit::replace(start..selected.end, self.white_space_between(from, next))
    }

    /// Returns the tabs and then spaces that go from the display column `from` to the column `to`.
    fn white_space_between(&self, from: usize, to: usize) -> String {
        let tab_size = self.settings.tab_size.max(1);
        let tabs = (to / tab_size).saturating_sub(from / tab_size);
        let spaces = if tabs == 0 { to.saturating_sub(from) } else { to % tab_size };
        format!("{}{}", "\t".repeat(tabs), " ".repeat(spaces))
    }

    /// Writes the indentation of the selected lines, or of the carets' lines, with the columns that `moved` makes of those it has and those of a level, as
    /// one step called `name`. Empty lines stay empty.
    fn move_mixed_levels(&mut self, name: &'static str, moved: impl Fn(usize, usize) -> usize) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let edits: Vec<TextEdit> = self
            .selected_line_set(&snapshot)
            .into_iter()
            .filter(|line| snapshot.line_length(*line).is_some_and(|length| length.get() > 0))
            .filter_map(|line| {
                let old = indentation_of(&snapshot, line);
                let new = self.indentation_text(moved(text_columns(&old, self.settings.tab_size), self.settings.indent_size.max(1)));
                let start = snapshot.line_start(line)?;
                (new != old).then(|| TextEdit::new(start..ByteOffset::new(start.get().saturating_add(old.len())), new))
            })
            .collect();
        self.apply_line_edits(edits, name)
    }

    /// Returns the number of steps that can be undone.
    pub const fn undo_step_count(&self) -> usize {
        self.history.undo_count()
    }

    /// Returns the number of steps that can be redone.
    pub const fn redo_step_count(&self) -> usize {
        self.history.redo_count()
    }

    /// Returns the names of the steps that can be undone at the positions `range`, the newest step at 0; positions past
    /// the last step are left out (UNDOREDO-030).
    pub fn undo_step_names(&self, range: Range<usize>) -> Vec<&'static str> {
        self.history.undo_names(range)
    }

    /// Returns the names of the steps that can be redone at the positions `range`, the step [`Self::redo`] would make
    /// again at 0; positions past the last step are left out (UNDOREDO-030).
    pub fn redo_step_names(&self, range: Range<usize>) -> Vec<&'static str> {
        self.history.redo_names(range)
    }

    /// Returns which steps can be undone at the positions `range`, the newest step at 0; positions past the last step are left out.
    pub fn undo_step_ids(&self, range: Range<usize>) -> Vec<StepId> {
        self.history.undo_ids(range)
    }

    /// Returns which steps can be redone at the positions `range`, the step [`Self::redo`] would make again at 0; positions past the last step are left out.
    pub fn redo_step_ids(&self, range: Range<usize>) -> Vec<StepId> {
        self.history.redo_ids(range)
    }

    /// Undoes the newest step. Returns whether there was one.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the undoing edits; nothing changes then.
    pub fn undo(&mut self) -> Result<bool, EditorError> {
        self.undo_steps(1)
    }

    /// Redoes the step undone last. Returns whether there was one.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edits; nothing changes then.
    pub fn redo(&mut self) -> Result<bool, EditorError> {
        self.redo_steps(1)
    }

    /// Undoes the newest `count` steps, leaving what undoing them one by one leaves (UNDOREDO-035). They change the text
    /// together, as one new version, except that a step with very many edits is one of its own. Returns whether there were that many;
    /// otherwise, and for a count of 0, nothing changes.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the undoing edits; nothing changes then.
    pub fn undo_steps(&mut self, count: usize) -> Result<bool, EditorError> {
        if count > self.history.undo_count() {
            return Ok(false);
        }
        let last = self.go_through_history(HistoryDirection::Undo, count)?;
        Ok(self.restore_selections(last.map(|entry| entry.before)))
    }

    /// Redoes the `count` steps undone last, leaving what redoing them one by one leaves (UNDOREDO-035), as
    /// [`Self::undo_steps`] undoes them. Returns whether there were that many; otherwise, and for a count of 0, nothing
    /// changes.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edits; nothing changes then.
    pub fn redo_steps(&mut self, count: usize) -> Result<bool, EditorError> {
        if count > self.history.redo_count() {
            return Ok(false);
        }
        let last = self.go_through_history(HistoryDirection::Redo, count)?;
        Ok(self.restore_selections(last.map(|entry| entry.after)))
    }

    /// Sets how a rectangle is edited (EDITOR-144), which counts at once for one that is selected.
    pub const fn set_rectangle_editing(&mut self, editing: RectangleEditing) {
        self.rectangle_editing = editing;
    }

    /// Returns whether a rectangle of several lines is selected that is edited as one box (EDITOR-144).
    pub fn has_box(&self) -> bool {
        self.has_rectangle && self.rectangle_editing == RectangleEditing::Box && !self.selections.is_single()
    }

    /// Returns the selected texts, one per line in text order when there are several selections, or the carets' whole
    /// lines when nothing is selected (EDITOR-071, EDITOR-101). A box also has a line for each row without text (EDITOR-144).
    pub fn copy(&self) -> CopiedText {
        let snapshot = self.buffer.snapshot();
        if self.selections.all().all(|selection| selection.is_empty()) {
            let text: String = self.line_blocks(&snapshot).into_iter().map(|lines| self.whole_lines_text(&snapshot, &lines)).collect();
            return CopiedText { text, is_whole_line: true };
        }
        let texts: Vec<String> = self
            .selections
            .all()
            .filter(|selection| !selection.is_empty() || self.has_box())
            .filter_map(|selection| snapshot.text_in(selection.range()).ok())
            .map(Cow::into_owned)
            .collect();
        CopiedText { text: texts.join(self.line_ending.as_str()), is_whole_line: false }
    }

    /// Returns what the text that [`Self::copy`] returns is colored by, or, when `takes_lines`, the one that [`Self::cut_lines`] does (EDITOR-145). It has to
    /// be asked for before the text is cut.
    pub fn colored_copy(&self, takes_lines: bool) -> ColoredCopy {
        let snapshot = self.buffer.snapshot();
        let are_whole_lines = takes_lines || self.selections.all().all(|selection| selection.is_empty());
        let ranges = if are_whole_lines {
            let places = self.line_blocks(&snapshot).into_iter().map(|lines| {
                let end = snapshot.line_end(*lines.end()).unwrap_or_else(|| snapshot.length());
                snapshot.line_start(*lines.start()).unwrap_or_default()..end
            });
            places.collect()
        } else {
            self.selections.all().filter(|selection| !selection.is_empty() || self.has_box()).map(|selection| selection.range()).collect()
        };
        let (syntax, semantic) = (self.followers.classifications.clone(), self.followers.semantic_classifications.clone());
        ColoredCopy { snapshot, syntax, semantic, ranges, are_whole_lines }
    }

    /// Copies as [`Self::copy`] does and deletes what was copied.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn cut(&mut self) -> Result<CopiedText, EditorError> {
        let copied = self.copy();
        if copied.is_whole_line {
            self.delete_line_blocks("Cut")?;
        } else {
            self.edit_carets(EditRecord::step("Cut"), |_, _, selection| CaretEdit::replace(selection.range(), String::new()))?;
        }
        Ok(copied)
    }

    /// Pastes `copied`: as many lines as there are carets go one to each caret; a whole line, with nothing selected,
    /// goes above each caret's line; anything else replaces every selection. Line breaks become this document's
    /// (EDITOR-071, EDITOR-101).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn paste(&mut self, copied: &CopiedText) -> Result<(), EditorError> {
        let record = EditRecord::step("Paste");
        let text = self.line_ending.apply_to(&copied.text);
        let lines: Vec<&str> = text.split(self.line_ending.as_str()).collect();
        let carets = self.selections.count();
        if carets > 1 && !copied.is_whole_line && lines.len() == carets {
            return self.type_at_carets(record, |index| lines.get(index).map_or_else(String::new, |line| (*line).to_owned()));
        }
        if !copied.is_whole_line || self.selections.all().any(|selection| !selection.is_empty()) {
            return self.type_at_carets(record, |_| text.clone());
        }
        self.edit_carets(record, |_, snapshot, selection| {
            let line_start = snapshot.line_start(snapshot.line_of(selection.head)).unwrap_or_default();
            let caret = text.len().saturating_add(selection.head.get().saturating_sub(line_start.get()));
            CaretEdit { range: line_start..line_start, text: text.clone(), anchor: caret, head: caret, virtual_space: VirtualSpace::default() }
        })
    }

    /// Moves the lines each selection touches, or each caret's line, one line up past the line above, as Alt+Up does.
    /// A collapsed region above is passed as one line. Returns whether anything moved (EDITOR-105).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn move_lines_up(&mut self) -> Result<bool, EditorError> {
        let snapshot = self.buffer.snapshot();
        let swaps: Vec<LineSwap> = self
            .line_blocks(&snapshot)
            .into_iter()
            .filter_map(|block| {
                let above = self.unit_above(&snapshot, *block.start())?;
                Some(LineSwap { upper: above, lower: block, moves_lower: true })
            })
            .collect();
        self.swap_lines(&snapshot, &swaps, "Move Selected Lines Up")
    }

    /// Moves the lines each selection touches, or each caret's line, one line down past the line below, as Alt+Down
    /// does. A collapsed region below is passed as one line. Returns whether anything moved (EDITOR-105).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn move_lines_down(&mut self) -> Result<bool, EditorError> {
        let snapshot = self.buffer.snapshot();
        let swaps: Vec<LineSwap> = self
            .line_blocks(&snapshot)
            .into_iter()
            .filter_map(|block| {
                let below = self.unit_below(&snapshot, *block.end())?;
                Some(LineSwap { upper: block, lower: below, moves_lower: false })
            })
            .collect();
        self.swap_lines(&snapshot, &swaps, "Move Selected Lines Down")
    }

    /// Swaps each caret's line with the line below, the caret moving with its line, as Shift+Alt+T does. Returns whether
    /// anything moved (EDITOR-111).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn transpose_lines(&mut self) -> Result<bool, EditorError> {
        let snapshot = self.buffer.snapshot();
        let lines: BTreeSet<LineIndex> = self.selections.all().map(|selection| snapshot.line_of(selection.head)).collect();
        let swaps: Vec<LineSwap> =
            lines.into_iter().filter_map(|line| Some(LineSwap { upper: line..=line, lower: self.unit_below(&snapshot, line)?, moves_lower: false })).collect();
        self.swap_lines(&snapshot, &swaps, "Line Transpose")
    }

    /// Duplicates each caret's line below it, or each selection right after it, leaving the clipboard alone; the caret
    /// moves into the copy, and a copied selection is selected (EDITOR-106).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn duplicate(&mut self) -> Result<(), EditorError> {
        self.edit_carets(EditRecord::step("Duplicate"), |model, snapshot, selection| {
            if !selection.is_empty() {
                let copied = snapshot.text_in(selection.range()).map_or_else(|_| String::new(), Cow::into_owned);
                let length = copied.len();
                return CaretEdit { range: selection.end()..selection.end(), text: copied, anchor: 0, head: length, virtual_space: VirtualSpace::default() };
            }
            let line = snapshot.line_of(selection.head);
            let (start, end) = (snapshot.line_start(line).unwrap_or_default(), snapshot.line_end(line).unwrap_or_default());
            let line_text = snapshot.text_in(start..end).map_or_else(|_| String::new(), Cow::into_owned);
            let caret = model.line_ending.as_str().len().saturating_add(selection.head.get().saturating_sub(start.get()));
            CaretEdit {
                range: end..end,
                text: format!("{}{line_text}", model.line_ending.as_str()),
                anchor: caret,
                head: caret,
                virtual_space: VirtualSpace::default(),
            }
        })
    }

    /// Inserts an empty line above each caret's line, indented like it, and puts the caret there, as Ctrl+Enter does
    /// (EDITOR-107).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn open_line_above(&mut self) -> Result<(), EditorError> {
        self.edit_carets(EditRecord::step("Line Open Above"), |model, snapshot, selection| {
            let line = snapshot.line_of(selection.head);
            let start = snapshot.line_start(line).unwrap_or_default();
            let indentation = indentation_of(snapshot, line);
            let caret = indentation.len();
            CaretEdit {
                range: start..start,
                text: format!("{indentation}{}", model.line_ending.as_str()),
                anchor: caret,
                head: caret,
                virtual_space: VirtualSpace::default(),
            }
        })
    }

    /// Inserts an empty line below each caret's line, indented like it, and puts the caret there, as Ctrl+Shift+Enter
    /// does (EDITOR-107).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn open_line_below(&mut self) -> Result<(), EditorError> {
        self.edit_carets(EditRecord::step("Line Open Below"), |model, snapshot, selection| {
            let line = snapshot.line_of(selection.head);
            let end = snapshot.line_end(line).unwrap_or_default();
            let text = format!("{}{}", model.line_ending.as_str(), indentation_of(snapshot, line));
            let caret = text.len();
            CaretEdit { range: end..end, text, anchor: caret, head: caret, virtual_space: VirtualSpace::default() }
        })
    }

    /// Changes the selected text to upper case, or to lower case, keeping it selected. Returns whether anything was
    /// selected (EDITOR-109).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn change_case(&mut self, case: LetterCase) -> Result<bool, EditorError> {
        if self.selections.all().all(|selection| selection.is_empty()) {
            return Ok(false);
        }
        let name = match case {
            LetterCase::Upper => "Make Uppercase",
            LetterCase::Lower => "Make Lowercase",
        };
        self.edit_carets(EditRecord::step(name), |_, snapshot, selection| {
            let text = snapshot.text_in(selection.range()).map_or_else(|_| String::new(), Cow::into_owned);
            let changed = match case {
                LetterCase::Upper => text.to_uppercase(),
                LetterCase::Lower => text.to_lowercase(),
            };
            CaretEdit::keeping_direction(selection, changed)
        })?;
        Ok(true)
    }

    /// Comments, uncomments or toggles the comments of the lines the selections touch, or the carets' lines, with the
    /// line comment `marker`, placed at the smallest indentation among those lines (EDITOR-110). Returns whether any
    /// line changed.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn comment_lines(&mut self, marker: &str, action: CommentAction) -> Result<bool, EditorError> {
        let snapshot = self.buffer.snapshot();
        let lines: Vec<(LineIndex, String)> = self
            .selected_line_set(&snapshot)
            .into_iter()
            .filter_map(|line| snapshot.line_text(line).map(|text| (line, text.into_owned())))
            .filter(|(_, text)| !text.trim().is_empty())
            .collect();
        let is_commented = |text: &str| text.trim_start().starts_with(marker);
        let (should_comment, name) = match action {
            CommentAction::Comment => (true, "Comment Selection"),
            CommentAction::Uncomment => (false, "Uncomment Selection"),
            CommentAction::Toggle => (lines.iter().any(|(_, text)| !is_commented(text)), "Toggle Line Comment"),
        };
        let tab_size = self.settings.tab_size;
        let column = lines.iter().map(|(line, _)| visual_column(&snapshot, first_non_space(&snapshot, *line), tab_size)).min().unwrap_or(0);
        let edits: Vec<TextEdit> = lines
            .iter()
            .filter_map(|(line, text)| {
                if should_comment {
                    return Some(TextEdit::insert(offset_at_visual_column(&snapshot, *line, column, tab_size), marker.to_owned()));
                }
                let start = first_non_space(&snapshot, *line);
                is_commented(text).then(|| TextEdit::delete(start..ByteOffset::new(start.get().saturating_add(marker.len()))))
            })
            .collect();
        let changed = !edits.is_empty();
        self.apply_line_edits(edits, name)?;
        Ok(changed)
    }

    /// Swaps the word at or before each caret with the next word, the caret ending after them, as Ctrl+Shift+T does.
    /// Returns whether anything was swapped (EDITOR-111).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn transpose_words(&mut self) -> Result<bool, EditorError> {
        let snapshot = self.buffer.snapshot();
        let edits: Vec<CaretEdit> = self
            .selections
            .all()
            .filter_map(|selection| {
                let (first, second) = word_and_next(&snapshot, selection.head)?;
                let text_of = |range: Range<ByteOffset>| snapshot.text_in(range).map_or_else(|_| String::new(), Cow::into_owned);
                let between = text_of(first.end..second.start);
                let text = format!("{}{between}{}", text_of(second.clone()), text_of(first.clone()));
                let caret = text.len();
                Some(CaretEdit { range: first.start..second.end, text, anchor: caret, head: caret, virtual_space: VirtualSpace::default() })
            })
            .collect();
        if edits.is_empty() {
            return Ok(false);
        }
        self.apply_caret_edits(edits, EditRecord::step("Word Transpose"))?;
        Ok(true)
    }

    /// Moves each caret to the other end of its selection, keeping the selection, as Ctrl+K, Ctrl+A does (EDITOR-112).
    pub fn swap_anchor(&mut self) {
        let swapped: Vec<Selection> = self.selections.all().map(|selection| Selection::new(selection.head, selection.anchor)).collect();
        self.replace_selections(Selections::from_selections(swapped, self.selections.primary_index()));
    }

    /// Moves each caret next to the bracket matching the one beside it, also selecting up to it with
    /// [`SelectionMode::Extend`]. Returns whether any caret was beside a matched bracket (EDITOR-113).
    pub fn go_to_brace(&mut self, mode: SelectionMode) -> bool {
        let snapshot = self.buffer.snapshot();
        let mut has_moved = false;
        let moved: Vec<Selection> = self
            .selections
            .all()
            .map(|selection| match matching_bracket(&snapshot, selection.head) {
                Some(target) => {
                    has_moved = true;
                    match mode {
                        SelectionMode::Move => Selection::caret(target),
                        SelectionMode::Extend => Selection::new(selection.anchor, target),
                    }
                }
                None => selection,
            })
            .collect();
        self.replace_selections(Selections::from_selections(moved, self.selections.primary_index()));
        has_moved
    }

    /// Removes the spaces and tabs around each caret, or within each selection, as Ctrl+K, Ctrl+\ does (EDITOR-114).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn delete_horizontal_white_space(&mut self) -> Result<(), EditorError> {
        let is_blank = |character: &char| *character == ' ' || *character == '\t';
        self.edit_carets(EditRecord::step("Delete Horizontal White Space"), |_, snapshot, selection| {
            if !selection.is_empty() {
                let text = snapshot.text_in(selection.range()).map_or_else(|_| String::new(), Cow::into_owned);
                return CaretEdit::keeping_direction(selection, text.chars().filter(|character| !is_blank(character)).collect());
            }
            let before: usize = snapshot.chars_before(selection.head).take_while(is_blank).map(char::len_utf8).sum();
            let after: usize = snapshot.chars_after(selection.head).take_while(is_blank).map(char::len_utf8).sum();
            let range = ByteOffset::new(selection.head.get().saturating_sub(before))..ByteOffset::new(selection.head.get().saturating_add(after));
            CaretEdit::replace(range, String::new())
        })
    }

    /// Grows the primary selection to the next larger unit around it: the word, then the line's text, then each
    /// enclosing region from the innermost out, then the whole text, as Shift+Alt+= does (EDITOR-108). Returns whether
    /// it grew.
    pub fn expand_selection(&mut self) -> bool {
        let snapshot = self.buffer.snapshot();
        let current = self.selection().range();
        let Some(grown) = self.expansion_candidates(&snapshot).into_iter().find(|candidate| contains_strictly(candidate, &current)) else { return false };
        self.select_expanded(grown);
        true
    }

    /// Grows the primary selection straight to the braced block around it, braces included, as Shift+Alt+] does.
    /// Returns whether there was one (EDITOR-108).
    pub fn expand_to_containing_block(&mut self) -> bool {
        let current = self.selection().range();
        let block = self
            .followers
            .outlining
            .regions()
            .reaching(ByteOffset::new(current.start.get().saturating_sub(1))..current.end)
            .filter(|region| region.kind == StructureKind::Block)
            .map(|region| region.open..ByteOffset::new(region.close.get().saturating_add(1)))
            .filter(|range| contains_strictly(range, &current))
            .min_by_key(|range| range.end.get().saturating_sub(range.start.get()));
        let Some(block) = block else { return false };
        self.select_expanded(block);
        true
    }

    /// Steps the selection back to what it was before the last Expand Selection, as Shift+Alt+- does. Returns whether
    /// there was an expansion to undo (EDITOR-108).
    pub fn contract_selection(&mut self) -> bool {
        let Some(previous) = self.expansions.pop() else { return false };
        let rest = mem::take(&mut self.expansions);
        self.set_selections(&previous);
        self.expansions = rest;
        true
    }

    /// Returns whether [`EditorModel::contract_selection`] has an expansion to undo.
    pub const fn can_contract_selection(&self) -> bool {
        !self.expansions.is_empty()
    }

    /// Takes the regions `regions`, found in the text at `version`, moving them to the current version first.
    pub fn set_regions(&mut self, regions: Vec<StructureRegion>, version: TextVersion) {
        let map = |offset: ByteOffset| self.buffer.map_offset(offset, version, Bias::Right);
        let mapped: Vec<StructureRegion> = regions.into_iter().filter_map(|region| region.mapped(|offset| map(offset).ok())).collect();
        self.followers.outlining.set_regions(mapped, &self.buffer.snapshot());
        self.rows_changed();
    }

    /// Takes the regions `regions`, already indexed, as [`Self::set_regions`] takes them. With an index of the current
    /// text, which a background thread built, this reads no text, so it is quick however many regions there are.
    pub fn set_region_index(&mut self, regions: RegionIndex) {
        if regions.version() == self.buffer.version() {
            self.followers.outlining.set_region_index(regions, &self.buffer.snapshot());
            self.rows_changed();
        } else {
            self.set_regions(regions.iter().collect(), regions.version());
        }
    }

    /// Collapses what is collapsed in `regions`, the regions of a text that this one takes the place of, such as the text of a file in place of the text of
    /// the document that had it open: a region is collapsed when this text has it at the same place, and all others are expanded. While the regions of this
    /// text are not found yet, the collapsed ones stand in for them, so that the same rows show at once, and the regions that are found later are collapsed
    /// where these are ([`Self::set_region_index`]). A caret or an end of a selection in text that this hides goes to the start of the collapsed line
    /// (EDITOR-095). This reads the text around the collapsed regions only, so it costs what they cost, however long the text is.
    pub fn collapse_as_in(&mut self, regions: &RegionIndex) {
        self.followers.outlining.collapse_as_in(regions, &self.buffer.snapshot());
        self.rows_changed();
        self.keep_selections_visible();
    }

    /// Takes the hints `hints` of the declarations found in an earlier text or this one, moving them to the current version first. Declarations that had one
    /// keep their count (REFHINT-013).
    pub fn set_reference_hints(&mut self, mut hints: ReferenceHints) {
        hints.map_forward(&self.buffer, hints.version());
        self.followers.outlining.set_reference_hints(hints, &self.buffer.snapshot());
        self.rows_changed();
    }

    /// Notes that the declaration with the name at `name`, an offset in the text at a version, was counted in the state `counted_at` of the code. The hint
    /// shows `count` from now on, or what it showed before when that is `None`. A declaration that is gone changes nothing.
    pub fn set_reference_count(&mut self, name: (ByteOffset, TextVersion), count: Option<ReferenceCount>, counted_at: u64) {
        if let Ok(now) = self.buffer.map_offset(name.0, name.1, Bias::Right) {
            self.followers.outlining.set_reference_count(now, count, counted_at);
            self.note_finding();
        }
    }

    /// Notes that the declaration with the name at `name` is used `count` times, which a list of all its uses has shown. A hint that said that there are more
    /// than were counted shows this number until the next count (REFHINT-055); any other one stays as it is.
    pub fn complete_reference_count(&mut self, name: ByteOffset, count: u32) {
        if self.followers.outlining.complete_reference_count(name, count) {
            self.note_finding();
        }
    }

    /// Notes that the callers of the declaration with the name at `name`, an offset in the text at a version, were looked for in the state `found_at` of the
    /// code. The hint has `callers` from now on, or those it had before when that is `None` (REFHINT-034). A declaration that is gone changes nothing.
    pub fn set_hint_callers(&mut self, name: (ByteOffset, TextVersion), callers: Option<Arc<[CallingMethod]>>, found_at: u64) {
        if let Ok(now) = self.buffer.map_offset(name.0, name.1, Bias::Right) {
            self.followers.outlining.set_hint_callers(now, callers, found_at);
            self.note_finding();
        }
    }

    /// Returns the gap between the rows: the line it stands below and how many heights of a row it takes.
    pub fn row_gap(&self) -> Option<(LineIndex, usize)> {
        self.followers.outlining.gap(&self.buffer.snapshot())
    }

    /// Puts a gap of some heights of a row below a line, in place of the one that was there, or takes the gap away with `None`. The rows below it move down
    /// by its height, and it stays below its line when text is edited (PEEK-004).
    pub fn set_row_gap(&mut self, gap: Option<(LineIndex, usize)>) {
        self.followers.outlining.set_gap(gap, &self.buffer.snapshot());
        self.rows_changed();
    }

    /// Shows the rows without the gap, which keeps its line and its height until [`Self::show_row_gap`] brings it back. This is for the pane of a split editor
    /// that does not have what is in the gap, and costs the same for a text of any length (PEEK-021).
    pub fn hide_row_gap(&mut self) {
        self.followers.outlining.set_gap_hidden(true, &self.buffer.snapshot());
    }

    /// Shows the rows with the gap again that [`Self::hide_row_gap`] has hidden.
    pub fn show_row_gap(&mut self) {
        self.followers.outlining.set_gap_hidden(false, &self.buffer.snapshot());
    }

    /// Returns the room above lines that a feature has put there.
    pub fn row_rooms(&self) -> &RowRooms {
        self.followers.outlining.display_map().rooms()
    }

    /// Puts `rooms` above the lines, in place of those that were there. They stay above their lines when text is edited, until the feature gives them anew
    /// (MERGEEDITOR-026, MERGEEDITOR-054).
    pub fn set_row_rooms(&mut self, rooms: RowRooms) {
        if *self.row_rooms() != rooms {
            self.followers.outlining.set_rooms(rooms, &self.buffer.snapshot());
            self.rows_changed();
        }
    }

    /// Places the rows beside those of a text that this one is compared with, or by themselves again with `None`. All lines show then, but
    /// for those that a summary folds. The rows follow each edit until the texts are compared anew (COMPARE-050).
    pub fn set_compared_rows(&mut self, compared: Option<ComparedRows>) {
        self.followers.outlining.set_compared_rows(compared, &self.buffer.snapshot());
        self.rows_changed();
    }

    /// Shows the lines that the summary of a comparison folds around `line`. Returns whether it was one of them (COMPARE-055).
    pub fn show_folded_lines(&mut self, line: LineIndex) -> bool {
        let was_folded = self.followers.outlining.show_folded_lines(line, &self.buffer.snapshot());
        if was_folded {
            self.rows_changed();
        }
        was_folded
    }

    /// Shows the hints above declarations, which a new editor does not.
    pub fn show_reference_hints(&mut self) {
        self.followers.outlining.show_reference_hints(&self.buffer.snapshot());
        self.rows_changed();
    }

    /// Hides the hints above declarations. They are kept up to date all the same.
    pub fn hide_reference_hints(&mut self) {
        self.followers.outlining.hide_reference_hints(&self.buffer.snapshot());
        self.rows_changed();
    }

    /// Takes the classification update `update`, worked out for the text at `version`, moving it to the current
    /// version first when the text changed since (AGENTS.md rule 25).
    pub fn apply_classification_update(&mut self, update: ClassificationUpdate, version: TextVersion) {
        let snapshot = self.buffer.snapshot();
        if let Some(update) = moved_to_current(Cow::Owned(update), version, &self.buffer) {
            self.followers.classifications.apply_moved_update(&update, version, &snapshot);
        }
        self.note_classified(version);
        self.note_finding();
    }

    /// Returns how the text changed since `classified`, the version that was classified last, for an update that is only about that, or `None` when the whole
    /// text has to be classified. That is so after the document took over classifications that were not up to date when they were left or copied: an update
    /// that starts from `classified` would not be about what they lack.
    pub fn change_to_classify(&self, classified: TextVersion) -> Option<TextChange> {
        if self.whole_to_classify_since.is_some() {
            return None;
        }
        self.buffer.changed_since(classified).ok().flatten()
    }

    /// Returns the classifications, for working an update of very much text into them on a background thread. [`Self::apply_classification_update`] does it at
    /// once, which takes longer the more text the update is about.
    pub fn classification_to_update(&self) -> ClassificationToUpdate {
        ClassificationToUpdate::new(self.followers.classifications.clone(), self.buffer.clone())
    }

    /// Returns the classifications for finding the brackets of very long lines on a background thread, with [`ClassificationToUpdate::find_brackets`], or
    /// `None` when there are none to find (BRACKET-031).
    pub fn brackets_to_find(&self) -> Option<ClassificationToUpdate> {
        self.followers.classifications.has_brackets_to_find(&self.buffer.snapshot()).then(|| self.classification_to_update())
    }

    /// Takes `updated` over and returns the classifications from before, for dropping them on a background thread, or returns `None` and takes nothing when the
    /// text was edited since [`Self::classification_to_update`].
    pub fn put_classification(&mut self, updated: UpdatedClassification) -> Option<ClassificationMap> {
        if updated.version != self.buffer.version() {
            return None;
        }
        self.note_classified(updated.classified_version);
        self.note_finding();
        Some(mem::replace(&mut self.followers.classifications, updated.map))
    }

    /// Returns the classifications of the current text, which the editor colors it by.
    pub const fn classifications(&self) -> &ClassificationMap {
        &self.followers.classifications
    }

    /// Returns the brackets of the current text and which of them belong together, as the classifications have them (BRACKET-004).
    pub fn brackets(&self) -> Brackets<'_> {
        Brackets::new(&self.followers.classifications, self.buffer.snapshot())
    }

    /// Takes the semantic pass's classification update `update`, worked out for the text at `version`, moving it to the
    /// current version first when the text changed since (AGENTS.md rule 25). Its spans color over the syntax pass's. Lines
    /// that an update for a newer version was about stay as they are.
    pub fn apply_semantic_update(&mut self, update: ClassificationUpdate, version: TextVersion) {
        let snapshot = self.buffer.snapshot();
        if let Some(moved) = moved_by_meaning(update, version, &self.buffer) {
            self.followers.semantic_classifications.apply_moved_update(&moved, version, &snapshot);
            self.note_finding();
        }
    }

    /// Returns the semantic pass's classifications of the current text. They move along with edits, and a name that is
    /// edited keeps its own as a whole, until the next semantic update. Those that an edit made a comment, a string or
    /// something else of are still among them; [`Self::colored_spans_on_line`] leaves them out (SYNTAX-004).
    pub const fn semantic_classifications(&self) -> &ClassificationMap {
        &self.followers.semantic_classifications
    }

    /// Returns the spans `line` is colored by, in order and not overlapping, with offsets counted from the line's
    /// start: the semantic pass's spans, except where an edit has made something else than a name since, and the syntax
    /// pass's spans, or their parts, that these leave free.
    pub fn colored_spans_on_line(&self, line: LineIndex) -> Vec<ClassifiedSpan> {
        self.followers.classifications.colored_with(&self.followers.semantic_classifications, line)
    }

    /// Takes `pieces`, the unnecessary code found in the text at `version`, in the place of all that was known, moving them to the current version first when
    /// the text changed since (SYNTAX-088). Pieces from before the last ones change nothing.
    pub fn set_unnecessary_code(&mut self, pieces: Vec<UnnecessaryCode>, version: TextVersion) {
        self.followers.unnecessary_code.replace(pieces, version, &self.buffer);
        self.note_finding();
    }

    /// Returns the unnecessary code of the current text, in the order of the text; of two pieces that begin at the same place the longer one is first. The
    /// pieces move along with edits, and one that an edit touches is gone until it is found again.
    pub fn unnecessary_code(&self) -> &[UnnecessaryCode] {
        self.followers.unnecessary_code.pieces()
    }

    /// Takes `found`, the diagnostics of the text at `version`, in the place of all that were known, moving them to the current version first when the text
    /// changed since (DIAG-021). Diagnostics from before the last ones change nothing.
    pub fn set_diagnostics(&mut self, found: DocumentDiagnostics, version: TextVersion) {
        self.followers.diagnostics.replace(found, version, &self.buffer);
        self.note_finding();
    }

    /// Returns the diagnostics of the current text, in [`rustide_language::Diagnostic::order`], or `None` before they were first given. They move along with
    /// edits, and one is gone when nothing is left of its text (DIAG-020).
    pub fn diagnostics(&self) -> Option<&DocumentDiagnostics> {
        self.followers.diagnostics.found()
    }

    /// Returns what [`Self::diagnostics`] does, to be kept without copying it.
    pub fn shared_diagnostics(&self) -> Option<Arc<DocumentDiagnostics>> {
        self.followers.diagnostics.shared()
    }

    /// Returns where `offset`, a position in the text at `version`, is now: a position inside text replaced since
    /// moves to the replaced text's start, and one where text was inserted keeps to `bias`'s side (AGENTS.md rule 25).
    ///
    /// # Errors
    ///
    /// Returns an [`EditorError`] when `version` is newer than the current text.
    pub fn map_offset(&self, offset: ByteOffset, version: TextVersion, bias: Bias) -> Result<ByteOffset, EditorError> {
        Ok(self.buffer.map_offset(offset, version, bias)?)
    }

    /// Replaces the text as `edits` say, together as one undoable step, as committing a completion does, and leaves one
    /// caret: at `caret` in the new text, or after the last edit's text when `caret` is `None` or not a position of the
    /// new text.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when a range is inverted, outside the text or inside a character, or when
    /// the edits overlap or are out of order; the text is then unchanged.
    pub fn replace_text(&mut self, edits: Vec<TextEdit>, caret: Option<ByteOffset>) -> Result<(), EditorError> {
        let (mut removed_before, mut inserted_before) = (0_usize, 0_usize);
        let mut after_last_edit = self.selection().head;
        for edit in &edits {
            let start = edit.range.start.get().saturating_sub(removed_before).saturating_add(inserted_before);
            after_last_edit = ByteOffset::new(start.saturating_add(edit.text.len()));
            removed_before = removed_before.saturating_add(edit.range.end.get().saturating_sub(edit.range.start.get()));
            inserted_before = inserted_before.saturating_add(edit.text.len());
        }
        self.apply_edits(edits, EditRecord::step(COMPLETION_STEP), |buffer| {
            let snapshot = buffer.snapshot();
            let is_position = |offset: ByteOffset| snapshot.text_in(offset..offset).is_ok();
            let head = caret.filter(|offset| is_position(*offset)).unwrap_or(after_last_edit);
            Selections::new(Selection::new(head, head))
        })
    }

    /// Writes the blanks between the end of the line and each caret that is past it, as typing a letter there does (EDITOR-131), as the first part of the step
    /// that a completion makes. Returns whether there were any; there are none while something is selected.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn write_blanks_before_carets(&mut self) -> Result<bool, EditorError> {
        let is_past_end = |caret: &Caret| caret.start_virtual_columns() > 0;
        if !self.selections.carets().iter().any(is_past_end) || self.selections.all().any(|selection| !selection.is_empty()) {
            return Ok(false);
        }
        self.type_at_carets(EditRecord::step(COMPLETION_STEP), |_| String::new())?;
        Ok(true)
    }

    /// Replaces the text as `edits` say, together as one undoable step, as [`Self::replace_text`] does, and keeps every caret and selection: `place` says for
    /// each end of them where it goes in the new text. An end for which that is no position goes to the end of the text, and a caret past the end of a line
    /// that no edit is at stays as far past it. When `continues_step`, the step before this one, which [`Self::write_blanks_before_carets`] made, and this
    /// one are one.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when a range is inverted, outside the text or inside a character, or when the edits overlap or are out of order;
    /// the text is then unchanged.
    pub fn replace_text_around_carets(
        &mut self,
        edits: Vec<TextEdit>,
        continues_step: bool,
        place: impl Fn(ByteOffset) -> ByteOffset,
    ) -> Result<(), EditorError> {
        let is_edited = |offset: ByteOffset| {
            let first = edits.partition_point(|edit| edit.range.end < offset);
            edits.get(first).is_some_and(|edit| edit.range.start <= offset)
        };
        let carets: Vec<Caret> = self
            .selections
            .carets()
            .iter()
            .map(|caret| {
                let is_at_edit = is_edited(caret.selection.anchor) || is_edited(caret.selection.head);
                Caret {
                    selection: Selection::new(place(caret.selection.anchor), place(caret.selection.head)),
                    goal_column: None,
                    virtual_space: if is_at_edit { VirtualSpace::default() } else { caret.virtual_space },
                    padding: if is_at_edit { Padding::Spaces } else { caret.padding },
                }
            })
            .collect();
        let primary = self.selections.primary_index();
        let record = if continues_step { EditRecord::rest_of(COMPLETION_STEP) } else { EditRecord::step(COMPLETION_STEP) };
        self.apply_edits(edits, record, |buffer| {
            let snapshot = buffer.snapshot();
            let at_position = |offset: ByteOffset| if snapshot.text_in(offset..offset).is_ok() { offset } else { snapshot.length() };
            let placed = |caret: Caret| Caret { selection: Selection::new(at_position(caret.selection.anchor), at_position(caret.selection.head)), ..caret };
            Selections::from_carets(carets.into_iter().map(placed).collect(), primary)
        })
    }

    /// Changes the text as `edits` say, together as one undoable step called `name`, as a feature does that replaces text in many places. The carets and
    /// selections stay at their text: an end right before text that is replaced stays before the new text, and one inside of it goes behind that. Collapsed
    /// regions stay collapsed. Returns which step it is, or `None` when the text was that already and there is none (UNDOREDO-016).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when a range is inverted, outside the text or inside a character, or when the edits overlap or are out of order;
    /// the text is then unchanged.
    pub fn change_text(&mut self, edits: Vec<TextEdit>, name: &'static str) -> Result<Option<StepId>, EditorError> {
        let change = self.text_to_change().change(edits)?;
        self.put_change(change, name)
    }

    /// Changes the text as `edits` say without a step to undo, for a model that shows the text of another and follows what is edited there: its text is
    /// never edited by itself, so nothing is recorded, and following costs no memory however long it goes on. The carets, the selections and the collapsed
    /// regions stay as [`Self::change_text`] leaves them. The model must hold no steps, because they would not fit the text any more.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when a range is inverted, outside the text or inside a character, or when the edits overlap or are out of order;
    /// the text is then unchanged.
    pub fn follow_edits(&mut self, edits: Vec<TextEdit>) -> Result<(), EditorError> {
        let change = self.text_to_change().change(edits)?;
        self.follow_change(change).map(drop)
    }

    /// Takes `change` over without a step to undo, as [`Self::follow_edits`] does, in a time that does not grow with the number of its edits. Returns what is
    /// left of it and of the text before, whose freeing takes long when there were many edits, for dropping it on a background thread.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::ChangeOutdated`] when the document does not take it any more ([`Self::takes`]); nothing changes then.
    pub fn follow_change(&mut self, change: PreparedChange) -> Result<LeftBehind, EditorError> {
        if !self.takes(&change) {
            return Err(EditorError::ChangeOutdated);
        }
        if change.edits.is_empty() || !change.changes_text {
            return Ok(LeftBehind(None));
        }
        let left = self.take_over(change, |made, _, offset| place_beside(made, offset))?;
        Ok(LeftBehind(Some(Box::new(left))))
    }

    /// Returns the text with everything that follows it, for working out a change of many places on a background thread. This is quick for a text of any
    /// length, and the document can be edited while the change is worked out.
    pub fn text_to_change(&self) -> TextToChange {
        TextToChange::new(self.buffer.snapshot(), self.followers.clone(), (self.revision, self.findings))
    }

    /// Returns whether `change` still fits: the text was not edited since it was worked out, and no region was collapsed or expanded.
    pub const fn takes(&self, change: &PreparedChange) -> bool {
        change.before().version().get() == self.buffer.version().get() && change.revision == self.revision
    }

    /// Returns whether `change` fits and knows all that was found out about the text, such as its colors and its errors. One that waited for long may fit
    /// ([`Self::takes`]) and yet lead back to what was known when it was worked out.
    pub const fn is_newest(&self, change: &PreparedChange) -> bool {
        self.takes(change) && change.findings == self.findings
    }

    /// Takes `change` over as one undoable step called `name`, as [`Self::change_text`] does, in a time that does not grow with the number of its edits.
    /// Returns which step it is, or `None` when the text was that already and there is none (UNDOREDO-016).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::ChangeOutdated`] when the document does not take it any more ([`Self::takes`]); nothing changes then.
    pub fn put_change(&mut self, change: PreparedChange, name: &'static str) -> Result<Option<StepId>, EditorError> {
        self.put_step(change, name, |edits, _, offset| place_beside(edits, offset))
    }

    /// Takes `change`, which formats code and so changes nothing but white space, over as one undoable step called `name`. Every caret stays before the same
    /// character, also when white space comes right there, and a selection keeps the code that it had (FORMAT-002). A single caret on an empty line stands at
    /// the indentation that the line needs then, also when nothing had to change (FORMAT-013). Returns which step it is, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::ChangeOutdated`] when the document does not take it any more ([`Self::takes`]); nothing changes then.
    pub fn put_formatting(&mut self, change: PreparedChange, name: &'static str) -> Result<Option<StepId>, EditorError> {
        let step = self.put_step(change, name, place_after_formatting)?;
        self.place_caret_at_indentation();
        Ok(step)
    }

    /// Takes `change` over as [`Self::put_change`] does, for one that takes white space at the ends of lines away and leaves the lines of the carets as they
    /// are up to these: a caret that stands past the end of its line stays there too (CONVENTION-042).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::ChangeOutdated`] when the document does not take it any more ([`Self::takes`]); nothing changes then.
    pub fn put_tidying(&mut self, change: PreparedChange, name: &'static str) -> Result<Option<StepId>, EditorError> {
        let before = self.selections.carets().to_vec();
        let step = self.put_change(change, name)?;
        let after = self.selections.carets();
        if step.is_some() && after.len() == before.len() {
            let carets = before.into_iter().zip(after).map(|(kept, moved)| Caret { selection: moved.selection, ..kept }).collect();
            self.selections = Selections::from_carets(carets, self.selections.primary_index());
        }
        Ok(step)
    }

    /// Takes the text of the file on the disk over, which `change` makes of this one, with `line_ending` for new lines, as one undoable step called `name`. The
    /// document counts as saved then (OUTSIDE-013, OUTSIDE-014). When the step before this one did the same, both are one step. Ends of selections stay at
    /// their text, and those inside of replaced text at their line and column (OUTSIDE-011, OUTSIDE-012). Returns which step it is, or `None` when the text
    /// was that already and there is none.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::ChangeOutdated`] when the document does not take the change any more ([`Self::takes`]); nothing changes then.
    pub fn put_loaded_text(&mut self, change: PreparedChange, line_ending: LineEnding, name: &'static str) -> Result<Option<StepId>, EditorError> {
        if !self.takes(&change) {
            return Err(EditorError::ChangeOutdated);
        }
        self.line_ending = line_ending;
        if change.edits.is_empty() || !change.changes_text {
            self.history.mark_saved();
            return Ok(None);
        }
        let before = self.buffer.snapshot();
        let (step, other_side) = self.take_over(change, |edits, _, offset| place_after_loading(edits, offset, &before))?;
        let is_new_step = self.history.record_loading(step, name)?;
        if let Some(kept) = other_side.filter(|_| is_new_step) {
            self.history.keep_other_side(HistoryDirection::Undo, kept);
        }
        self.history.mark_saved();
        Ok(self.history.newest())
    }

    /// Sets the line ending that new lines get from now on, such as when the step is undone that brought another one.
    pub const fn set_line_ending(&mut self, line_ending: LineEnding) {
        self.line_ending = line_ending;
    }

    /// Takes `change` back, which was made in the file before it was opened, and records it as the step called `name` that Redo makes next. The document counts
    /// as changed then, since its file still has the change. Returns which step it is, or `None` when there are steps to undo, because these could not be
    /// undone any more; the text is then unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the change does not fit the text; the text is then unchanged.
    pub fn take_back_change(&mut self, change: &ReversibleEdits, name: &'static str) -> Result<Option<StepId>, EditorError> {
        if self.history.can_undo() {
            return Ok(None);
        }
        let back = self.text_to_change().change(change.inverse().to_vec())?;
        self.inserted_pairs.clear();
        let (UndoStep { edits, inverse, before, after }, other_side) = self.take_over(back, |_, _, _| EndPlace::Beside(Bias::Left))?;
        let id = self.history.record_undone(UndoStep { edits: inverse, inverse: edits, before: after, after: before }, name);
        if let Some(kept) = other_side {
            self.history.keep_other_side(HistoryDirection::Redo, kept);
        }
        Ok(Some(id))
    }

    /// Takes the steps whose freeing takes long and that cannot be made again, for dropping them on a background thread.
    pub fn take_discarded_steps(&mut self) -> Option<DiscardedSteps> {
        let entries = self.history.take_discarded();
        (!entries.is_empty()).then(|| DiscardedSteps(entries))
    }

    /// Returns how the current text differs from the text at `version`, or `None` when it does not.
    ///
    /// # Errors
    ///
    /// Returns an [`EditorError`] when `version` is newer than the current text.
    pub fn changed_since(&self, version: TextVersion) -> Result<Option<TextChange>, EditorError> {
        Ok(self.buffer.changed_since(version)?)
    }

    /// Returns how the current text differs from the text at `version`, every place by itself, or `None` when it does not. No text is read for it.
    ///
    /// # Errors
    ///
    /// Returns an [`EditorError`] when `version` is newer than the current text.
    pub fn changed_places_since(&self, version: TextVersion) -> Result<Option<ChangedPlaces>, EditorError> {
        Ok(self.buffer.changed_places_since(version)?)
    }

    /// Returns the edits that make the text at `version` into the current text, every place that changed since by itself, for an editor that shows this
    /// text and follows it at the cost of its edits. Their ranges are in the text at `version`, in order; there are none when the text is the same.
    ///
    /// # Errors
    ///
    /// Returns an [`EditorError`] when `version` is newer than the current text.
    pub fn edits_since(&self, version: TextVersion) -> Result<Vec<TextEdit>, EditorError> {
        Ok(self.buffer.edits_since(version)?)
    }

    /// Collapses or expands the region whose glyph is on `line`, as clicking the glyph does. Returns whether there is one.
    pub fn toggle_outlining_at_line(&mut self, line: LineIndex) -> bool {
        let toggled = self.followers.outlining.toggle_at_header(line, &self.buffer.snapshot());
        self.rows_changed();
        self.keep_selections_visible();
        toggled
    }

    /// Collapses or expands the innermost region around the primary caret. Returns whether there is one.
    pub fn toggle_outlining_expansion(&mut self) -> bool {
        let toggled = self.followers.outlining.toggle_innermost(self.caret_line(), &self.buffer.snapshot());
        self.rows_changed();
        self.keep_selections_visible();
        toggled
    }

    /// Expands every region when any is collapsed, and otherwise collapses them all (EDITOR-074).
    pub fn toggle_all_outlining(&mut self) {
        self.followers.outlining.toggle_all(&self.buffer.snapshot());
        self.rows_changed();
        self.keep_selections_visible();
    }

    /// Turns outlining off: every region expands and the glyphs go until outlining is turned on again.
    pub fn stop_outlining(&mut self) {
        self.followers.outlining.expand_all(&self.buffer.snapshot());
        self.rows_changed();
        self.settings.should_show_outlining = false;
    }

    /// Turns outlining back on.
    pub const fn start_outlining(&mut self) {
        self.settings.should_show_outlining = true;
    }

    /// Shows the lines that join the beginning and the end of a block (EDITOR-020).
    pub const fn show_structure_guides(&mut self) {
        self.settings.should_show_structure_guides = true;
    }

    /// Hides the lines that join the beginning and the end of a block.
    pub const fn hide_structure_guides(&mut self) {
        self.settings.should_show_structure_guides = false;
    }

    /// Sets what an opening character does when it is typed over a selection (EDITOR-124).
    pub const fn set_typing_over_selection(&mut self, typing_over_selection: TypingOverSelection) {
        self.typing_over_selection = typing_over_selection;
    }

    /// Goes through the next `count` steps of the history in `direction`, and returns the last of them. What has another side to take over goes there, and the
    /// steps between change the text together.
    fn go_through_history(&mut self, direction: HistoryDirection, count: usize) -> Result<Option<UndoEntry>, EditorError> {
        let mut last = None;
        let mut left = count;
        while left > 0 {
            let small_count = self.history.count_without_other_side(direction, left);
            let taken = small_count.max(1);
            if small_count > 0 {
                let edits = match direction {
                    HistoryDirection::Undo => compose_edits(self.history.undoing(small_count)),
                    HistoryDirection::Redo => compose_edits(self.history.redoing(small_count)),
                }?;
                self.apply_to_buffer(&edits)?;
            } else {
                self.go_to_other_side(direction)?;
            }
            last = match direction {
                HistoryDirection::Undo => self.history.take_undos(taken),
                HistoryDirection::Redo => self.history.take_redos(taken),
            };
            left = left.saturating_sub(taken);
        }
        Ok(last)
    }

    /// Goes to the other side of the next step in `direction`, and leaves this side in its place. Collapsed regions stay collapsed, except those that the step
    /// reaches into.
    fn go_to_other_side(&mut self, direction: HistoryDirection) -> Result<(), EditorError> {
        let Some(other_side) = self.history.other_side_mut(direction) else { return Ok(()) };
        let version = self.buffer.version();
        let edited = other_side.edited.clone().reversed(version);
        self.buffer.put(&edited)?;
        if let Some(navigation) = self.navigation.as_mut() {
            navigation.map_forward(&self.buffer, version);
        }
        mem::swap(&mut self.followers, &mut other_side.followers);
        self.whole_to_classify_since = (!self.followers.is_classified).then(|| self.buffer.version());
        self.followers.collapse_as_in(&other_side.followers, (&edited, version), &self.buffer);
        other_side.edited = edited;
        self.follow_column_layout();
        Ok(())
    }

    /// Takes `change` over as one undoable step called `name`, with every end of a selection where `place_of` says ([`Self::take_over`]). Returns which step it
    /// is, or `None` when the text was that already.
    fn put_step(
        &mut self,
        change: PreparedChange,
        name: &'static str,
        place_of: impl Fn(&[TextEdit], Selection, ByteOffset) -> EndPlace,
    ) -> Result<Option<StepId>, EditorError> {
        if !self.takes(&change) {
            return Err(EditorError::ChangeOutdated);
        }
        if change.edits.is_empty() || !change.changes_text {
            return Ok(None);
        }
        let (step, other_side) = self.take_over(change, place_of)?;
        self.history.name_next(name);
        self.history.record(step, EditKind::Other);
        if let Some(kept) = other_side {
            self.history.keep_other_side(HistoryDirection::Undo, kept);
        }
        Ok(self.history.newest())
    }

    /// Makes the text of `change` the text, with every end of a selection where `place_of` says for the edits, the selection and that end. Returns the step
    /// that this was, and the side that was left when the edits are so many that it is worth keeping.
    fn take_over(
        &mut self,
        change: PreparedChange,
        place_of: impl Fn(&[TextEdit], Selection, ByteOffset) -> EndPlace,
    ) -> Result<(UndoStep, Option<OtherSide>), EditorError> {
        let PreparedChange { edits, inverse, edited, followers, was_classified, .. } = change;
        let before_change = self.buffer.snapshot();
        let version = before_change.version();
        let text = self.buffer.put(&edited)?;
        if let Some(navigation) = self.navigation.as_mut() {
            navigation.map_forward(&self.buffer, version);
        }
        let left_followers = mem::replace(&mut self.followers, followers);
        if !was_classified {
            self.whole_to_classify_since = Some(self.buffer.version());
        }
        // The change was worked out for its text alone, which does not know the text that was compared unless that is the one before the change.
        if !self.followers.outlining.has_compared_rows() {
            self.followers.outlining.take_compared_rows(&left_followers.outlining, &self.buffer);
        }
        let ranges: Vec<_> = edited.new_ranges().collect();
        self.followers.outlining.take_rooms(&left_followers.outlining, &ranges, &text);
        // The change may have been worked out while the other pane was shown.
        self.followers.outlining.set_gap_hidden(left_followers.outlining.is_gap_hidden(), &text);
        self.move_inserted_pairs(&edits, version);
        let before = self.selections.without_goals();
        let place = |selection: Selection, offset: ByteOffset| match place_of(&edits, selection, offset) {
            EndPlace::Beside(bias) => self.buffer.map_offset(offset, version, bias).unwrap_or(offset),
            EndPlace::SameLineAndColumn => text.offset_of(before_change.position_of(offset)),
        };
        let moved = self.selections.all().map(|selection| Selection::new(place(selection, selection.anchor), place(selection, selection.head)));
        self.replace_selections(Selections::from_selections(moved, self.selections.primary_index()));
        let other_side = (edits.len() >= EDITS_OF_A_LARGE_CHANGE).then_some(OtherSide { edited, followers: left_followers });
        Ok((UndoStep { edits, inverse, before, after: self.selections.without_goals() }, other_side))
    }

    /// Moves the pairs typing inserted along with `edits`, which changed the text at `version`, and forgets those of which an edit removed a character.
    fn move_inserted_pairs(&mut self, edits: &[TextEdit], version: TextVersion) {
        let buffer = &self.buffer;
        let moved = |offset: ByteOffset| {
            let next = edits.partition_point(|edit| edit.range.end <= offset);
            let is_removed = edits.get(next).is_some_and(|edit| edit.range.start <= offset);
            // Text inserted right at a character goes before it.
            if is_removed { None } else { buffer.map_offset(offset, version, Bias::Right).ok() }
        };
        self.inserted_pairs.retain_mut(|inserted| match (moved(inserted.open), moved(inserted.close)) {
            (Some(open), Some(close)) => {
                (inserted.open, inserted.close) = (open, close);
                true
            }
            (None, _) | (_, None) => false,
        });
    }

    /// Takes note that an update of the classifications was worked in, which was worked out for the text at `version`.
    fn note_classified(&mut self, version: TextVersion) {
        self.followers.is_classified = version == self.buffer.version();
        if self.whole_to_classify_since.is_some_and(|since| version >= since) {
            self.whole_to_classify_since = None;
        }
    }

    /// Takes note that something was found out about the text.
    const fn note_finding(&mut self) {
        self.findings = self.findings.saturating_add(1);
    }

    /// Takes note that other regions or rows show than before.
    fn rows_changed(&mut self) {
        self.followers.follow_rows();
        self.revision = self.revision.saturating_add(1);
    }

    /// Replaces the selections, ending any typing run, column selection or expansion under way.
    fn replace_selections(&mut self, selections: Selections) {
        self.selections = selections;
        self.column_selection = None;
        self.has_rectangle = false;
        self.expansions.clear();
        self.history.break_merging();
        self.forget_pairs_left();
    }

    /// Selects what steps that were undone or redone leave selected, and forgets the pairs typing inserted. Returns whether
    /// there were such steps.
    fn restore_selections(&mut self, selections: Option<Selections>) -> bool {
        let Some(selections) = selections else { return false };
        self.inserted_pairs.clear();
        self.replace_selections(selections);
        true
    }

    /// Puts a single caret placed on a line that is empty, or holds white space shorter than the indentation it needs,
    /// at that indentation (EDITOR-130).
    fn place_caret_at_indentation(&mut self) {
        let (true, Some(caret)) = (self.selections.is_single(), self.selections.carets().first().copied()) else { return };
        let placed = self.caret_at_indentation(&self.buffer.snapshot(), caret);
        if placed != caret {
            self.selections = Selections::from_carets(vec![placed], 0);
        }
    }

    /// Returns `caret`, an empty selection on a line that is empty or holds white space shorter than the indentation it
    /// needs, standing at that indentation past the line's end; any other caret as it is (EDITOR-130).
    fn caret_at_indentation(&self, snapshot: &TextSnapshot, caret: Caret) -> Caret {
        let line = snapshot.line_of(caret.selection.head);
        let Some(line_end) = snapshot.line_end(line).filter(|end| caret.selection.is_empty() && first_non_space(snapshot, line) == *end) else {
            return caret;
        };
        let columns = self.needed_indentation(snapshot, line).saturating_sub(visual_column(snapshot, line_end, self.settings.tab_size));
        if columns == 0 {
            return caret;
        }
        let virtual_space = VirtualSpace { anchor: columns, head: columns };
        Caret { selection: Selection::caret(line_end), goal_column: caret.goal_column, virtual_space, padding: Padding::Indentation }
    }

    /// Returns the display columns `line` needs before its text: the indentation provider's answer, or "Block"
    /// indenting without one (EDITOR-129).
    fn needed_indentation(&self, snapshot: &TextSnapshot, line: LineIndex) -> usize {
        self.indentation_provider
            .as_ref()
            .map_or_else(|| block_indentation(snapshot, line, &self.settings), |provider| provider.indentation(snapshot, line, &self.settings))
    }

    /// Returns indentation `columns` display columns wide, in the file's kind: spaces, or tabs and then spaces
    /// (EDITOR-067, EDITOR-131).
    fn indentation_text(&self, columns: usize) -> String {
        match self.settings.indentation {
            Indentation::Spaces => " ".repeat(columns),
            Indentation::Tabs => {
                let tab_size = self.settings.tab_size.max(1);
                format!("{}{}", "\t".repeat(columns / tab_size), " ".repeat(columns % tab_size))
            }
        }
    }

    /// Ends Enter's line break once [`Self::insert_newline`] broke the lines: writes the indentation of each new line
    /// that holds the text moved there, and puts each caret on an empty new line at its indentation, as one undo step
    /// with the breaks (EDITOR-066, EDITOR-130).
    fn indent_new_lines(&mut self) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let mut insertions: Vec<TextEdit> = Vec::new();
        let mut carets: Vec<Caret> = Vec::with_capacity(self.selections.count());
        for caret in self.selections.carets() {
            let head = caret.selection.head;
            let line = snapshot.line_of(head);
            if snapshot.line_end(line).is_some_and(|end| end > head) {
                let indentation = self.indentation_text(self.needed_indentation(&snapshot, line));
                if !indentation.is_empty() {
                    insertions.push(TextEdit::insert(head, indentation));
                }
                carets.push(Caret { virtual_space: VirtualSpace::default(), padding: Padding::Spaces, ..*caret });
            } else {
                carets.push(self.caret_at_indentation(&snapshot, *caret));
            }
        }
        let placed: Vec<Caret> = carets
            .into_iter()
            .map(|caret| {
                let head = caret.selection.head;
                let shift: usize = insertions.iter().filter(|insertion| insertion.range.start <= head).map(|insertion| insertion.text.len()).sum();
                let moved = ByteOffset::new(head.get().saturating_add(shift));
                Caret { selection: Selection::caret(moved), ..caret }
            })
            .collect();
        let after = Selections::from_carets(placed, self.selections.primary_index());
        self.apply_edits(insertions, EditRecord::rest_of("New Line"), |_| after)
    }

    /// Ends Enter between braces once [`Self::insert_newline`] moved each `}` that `opens_block` marks, by caret, to the
    /// line below its `{`: opens an empty line between the braces and, in the own-line style, moves a `{` that follows
    /// other text to a line of its own, indented like the line it was on, without the white space before it. Each
    /// marked caret goes to its empty line, at the indentation the line needs. It is an undo step of its own, after the
    /// line break's (EDITOR-127, EDITOR-128).
    fn open_blocks(&mut self, opens_block: &[bool]) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let line_ending = self.line_ending.as_str();
        let mut edits: Vec<TextEdit> = Vec::new();
        let mut empty_lines: Vec<Option<ByteOffset>> = Vec::with_capacity(self.selections.count());
        for (index, caret) in self.selections.carets().iter().enumerate() {
            let closing_line = snapshot.line_of(caret.selection.head);
            let brace_line = closing_line.get().checked_sub(1).map(LineIndex::new);
            let (true, Some(closing_start), Some(brace_line)) =
                (opens_block.get(index).copied().unwrap_or(false), snapshot.line_start(closing_line), brace_line)
            else {
                empty_lines.push(None);
                continue;
            };
            if self.opening_brace_style == OpeningBraceStyle::OwnLine
                && let Some(edit) = self.brace_to_own_line(&snapshot, brace_line)
            {
                edits.push(edit);
            }
            edits.push(TextEdit::insert(closing_start, line_ending.to_owned()));
            empty_lines.push(Some(closing_start));
        }
        edits.sort_by_key(|edit| edit.range.start);
        let moved = |offset: ByteOffset| moved_before_insertions(offset, &edits);
        let placed: Vec<Caret> = self
            .selections
            .carets()
            .iter()
            .zip(&empty_lines)
            .map(|(caret, empty_line)| {
                empty_line.map_or_else(
                    || Caret { selection: Selection::new(moved(caret.selection.anchor), moved(caret.selection.head)), ..*caret },
                    |start| Caret {
                        selection: Selection::caret(moved(start)),
                        goal_column: None,
                        virtual_space: VirtualSpace::default(),
                        padding: Padding::Spaces,
                    },
                )
            })
            .collect();
        let primary = self.selections.primary_index();
        self.apply_edits(edits, EditRecord::step("Brace Layout"), |_| Selections::from_carets(placed, primary))?;
        let laid_out = self.buffer.snapshot();
        let indented: Vec<Caret> = self
            .selections
            .carets()
            .iter()
            .zip(&empty_lines)
            .map(|(caret, empty_line)| if empty_line.is_some() { self.caret_at_indentation(&laid_out, *caret) } else { *caret })
            .collect();
        self.apply_edits(Vec::new(), EditRecord::rest_of("Brace Layout"), |_| Selections::from_carets(indented, primary))
    }

    /// Returns the edit that moves the `{` ending `line` to a line of its own, indented like `line`, removing the white
    /// space before it; `None` when `line` does not end with `{` or nothing but white space precedes it (EDITOR-127).
    fn brace_to_own_line(&self, snapshot: &TextSnapshot, line: LineIndex) -> Option<TextEdit> {
        let line_end = snapshot.line_end(line)?;
        let brace = ByteOffset::new(line_end.get().checked_sub('{'.len_utf8())?);
        if snapshot.character_after(brace) != Some('{') || first_non_space(snapshot, line) >= brace {
            return None;
        }
        let blank: usize = snapshot.chars_before(brace).take_while(|character| *character == ' ' || *character == '\t').map(char::len_utf8).sum();
        let indentation = self.indentation_text(line_indentation(snapshot, line, &self.settings));
        Some(TextEdit::new(ByteOffset::new(brace.get().saturating_sub(blank))..brace, format!("{}{indentation}", self.line_ending.as_str())))
    }

    /// Returns `caret` moved by `movement` in `snapshot`, its selection moved or extended by `mode`.
    fn moved_caret(&self, caret: Caret, movement: Movement, mode: SelectionMode, snapshot: &TextSnapshot) -> Caret {
        let selection = caret.selection;
        if mode == SelectionMode::Move && !selection.is_empty() && matches!(movement, Movement::Left | Movement::Right) {
            let edge = if movement == Movement::Left { selection.start() } else { selection.end() };
            return Caret { selection: Selection::caret(edge), goal_column: None, virtual_space: VirtualSpace::default(), padding: Padding::Spaces };
        }
        let (mut target, goal_column) = self.target_of(caret, movement, snapshot);
        if let Some(hidden) = self.followers.outlining.collapsed_range_containing(target, snapshot) {
            target = if target > selection.head { hidden.end } else { hidden.start };
        }
        if let Some(folded) = self.followers.outlining.folded_range_containing(target, snapshot) {
            // The caret stands at the start of the row for folded lines, and goes through them in one step (COMPARE-055).
            let goes_on = matches!(movement, Movement::Right | Movement::WordRight) && target > folded.start;
            target = if goes_on || target == snapshot.length() { folded.end } else { folded.start };
        }
        let moved = match mode {
            SelectionMode::Move => Selection::caret(target),
            SelectionMode::Extend => Selection::new(selection.anchor, target),
        };
        Caret { selection: moved, goal_column, virtual_space: VirtualSpace::default(), padding: Padding::Spaces }
    }

    /// Returns where `movement` takes `caret`, and the goal column to keep for vertical moves.
    fn target_of(&self, caret: Caret, movement: Movement, snapshot: &TextSnapshot) -> (ByteOffset, Option<usize>) {
        let head = caret.selection.head;
        let line = snapshot.line_of(head);
        match movement {
            Movement::Left => (previous_boundary(snapshot, head), None),
            Movement::Right => (next_boundary(snapshot, head), None),
            Movement::WordLeft => (word_left(snapshot, head), None),
            Movement::WordRight => (word_right(snapshot, head), None),
            Movement::LineStart => {
                let start = snapshot.line_start(line).unwrap_or_default().get();
                let home = snapshot.line_text(line).map_or(0, |text| home_offset(text.chars(), head.get().saturating_sub(start)));
                (ByteOffset::new(start.saturating_add(home)), None)
            }
            Movement::LineEnd => (snapshot.line_end(line).unwrap_or(head), None),
            Movement::DocumentStart => (ByteOffset::default(), None),
            Movement::DocumentEnd => (snapshot.length(), None),
            Movement::Up => self.vertical_target(caret, snapshot, -1),
            Movement::Down => self.vertical_target(caret, snapshot, 1),
            Movement::Row(row) => {
                let goal = caret.goal_column.unwrap_or_else(|| self.visual_column(head));
                let row_line = self.followers.outlining.display_map().line_of_row(row);
                (self.offset_at_visual_column(row_line, goal), Some(goal))
            }
            Movement::PageUp(rows) => self.vertical_target(caret, snapshot, -isize::try_from(rows).unwrap_or(isize::MAX)),
            Movement::PageDown(rows) => self.vertical_target(caret, snapshot, isize::try_from(rows).unwrap_or(isize::MAX)),
        }
    }

    /// Returns the offset `rows` rows below `caret` (above when negative), at its goal column.
    fn vertical_target(&self, caret: Caret, snapshot: &TextSnapshot, rows: isize) -> (ByteOffset, Option<usize>) {
        let display = self.followers.outlining.display_map();
        let past_line_end = if caret.padding == Padding::Indentation { caret.virtual_space.head } else { 0 };
        let goal = caret.goal_column.unwrap_or_else(|| self.visual_column(caret.selection.head).saturating_add(past_line_end));
        let row = display.row_of_line(snapshot.line_of(caret.selection.head)).get();
        let target = row.saturating_add_signed(rows).min(display.row_count().saturating_sub(1));
        let line = display.line_of_row(DisplayRow::new(target));
        (self.offset_at_visual_column(line, goal), Some(goal))
    }

    /// Selects the rectangle from `anchor` to `head` with one caret per line.
    fn select_column(&mut self, anchor: (LineIndex, usize), head: (LineIndex, ColumnEdge)) {
        let snapshot = self.buffer.snapshot();
        let (first, last) = (anchor.0.min(head.0), anchor.0.max(head.0));
        let carets = (first.get()..=last.get()).map(LineIndex::new).map(|line| {
            let end = snapshot.line_end(line).unwrap_or_default();
            let end_column = self.visual_column(end);
            let head_column = match head.1 {
                ColumnEdge::At(column) => column,
                ColumnEdge::LineEnd => end_column,
            };
            let selection = Selection::new(self.offset_at_visual_column(line, anchor.1), self.offset_at_visual_column(line, head_column));
            let virtual_space = VirtualSpace { anchor: anchor.1.saturating_sub(end_column), head: head_column.saturating_sub(end_column) };
            Caret { selection, goal_column: None, virtual_space, padding: Padding::Spaces }
        });
        let primary = head.0.get().saturating_sub(first.get());
        self.selections = Selections::from_carets(carets.collect(), primary);
        self.has_rectangle = true;
        self.history.break_merging();
        self.expansions.clear();
        self.forget_pairs_left();
    }

    /// Selects `range` as Expand Selection does, remembering the selections before for Contract Selection.
    fn select_expanded(&mut self, range: Range<ByteOffset>) {
        let mut previous = mem::take(&mut self.expansions);
        previous.push(self.selections.without_goals());
        self.set_selection(Selection::new(range.start, range.end));
        self.expansions = previous;
    }

    /// Returns the primary selection's text, or, when nothing is selected, selects the word at the caret and returns
    /// `None`.
    fn needle_or_select_word(&mut self) -> Option<String> {
        let primary = self.selection();
        if primary.is_empty() {
            self.select_word_at_primary();
            return None;
        }
        self.buffer.snapshot().text_in(primary.range()).ok().map(Cow::into_owned)
    }

    /// Selects the word at the primary caret, keeping the other carets.
    fn select_word_at_primary(&mut self) {
        let snapshot = self.buffer.snapshot();
        let (start, end) = word_around(&snapshot, self.selection().head);
        let mut carets: Vec<Selection> = self.selections.all().collect();
        if let Some(slot) = carets.get_mut(self.selections.primary_index()) {
            *slot = Selection::new(start, end);
        }
        self.replace_selections(Selections::from_selections(carets, self.selections.primary_index()));
    }

    /// Returns the ranges Expand Selection grows through, from the smallest: the word at the caret, the line's text,
    /// each region from the innermost, and the whole text.
    fn expansion_candidates(&self, snapshot: &TextSnapshot) -> Vec<Range<ByteOffset>> {
        let head = self.selection().head;
        let line = snapshot.line_of(head);
        let (word_start, word_end) = word_around(snapshot, head);
        let mut candidates = vec![word_start..word_end, first_non_space(snapshot, line)..snapshot.line_end(line).unwrap_or(head)];
        let current = self.selection().range();
        let around = snapshot.line_start(snapshot.line_of(current.start)).unwrap_or_default()..current.end;
        let mut regions: Vec<Range<ByteOffset>> = self
            .followers
            .outlining
            .regions()
            .reaching(around)
            .map(|region| region.start..snapshot.line_end(region.close_line(snapshot)).unwrap_or(region.close))
            .collect();
        regions.sort_by_key(|range| range.end.get().saturating_sub(range.start.get()));
        candidates.extend(regions);
        candidates.push(ByteOffset::default()..snapshot.length());
        candidates
    }

    /// Returns the lines the selections touch, or the carets' lines, as blocks of consecutive lines in text order.
    fn line_blocks(&self, snapshot: &TextSnapshot) -> Vec<RangeInclusive<LineIndex>> {
        let mut blocks: Vec<RangeInclusive<LineIndex>> = Vec::new();
        for lines in self.selections.all().map(|selection| selected_lines(snapshot, selection)) {
            match blocks.last_mut() {
                Some(last) if lines.start().get() <= last.end().get().saturating_add(1) => *last = *last.start()..=(*last.end()).max(*lines.end()),
                Some(_) | None => blocks.push(lines),
            }
        }
        blocks
    }

    /// Deletes the lines of [`Self::line_blocks`] with their line breaks, as one undoable step called `name`.
    fn delete_line_blocks(&mut self, name: &'static str) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let edits: Vec<CaretEdit> =
            self.line_blocks(&snapshot).into_iter().map(|lines| CaretEdit::replace(lines_range(&snapshot, &lines), String::new())).collect();
        self.apply_caret_edits(edits, EditRecord::step(name))
    }

    /// Returns every line the selections touch, or the carets' lines, in text order.
    fn selected_line_set(&self, snapshot: &TextSnapshot) -> BTreeSet<LineIndex> {
        self.line_blocks(snapshot).into_iter().flat_map(|lines| (lines.start().get()..=lines.end().get()).map(LineIndex::new)).collect()
    }

    /// Returns the text of `lines` with their line breaks, the last line given one when it ends the text.
    fn whole_lines_text(&self, snapshot: &TextSnapshot, lines: &RangeInclusive<LineIndex>) -> String {
        let start = snapshot.line_start(*lines.start()).unwrap_or_default();
        let next = snapshot.line_start(LineIndex::new(lines.end().get().saturating_add(1)));
        let mut text = snapshot.text_in(start..next.unwrap_or_else(|| snapshot.length())).map_or_else(|_| String::new(), Cow::into_owned);
        if next.is_none() {
            text.push_str(self.line_ending.as_str());
        }
        text
    }

    /// Returns the lines just above `line` that move as one: the line above, or the whole collapsed region it belongs
    /// to; `None` at the first line.
    fn unit_above(&self, snapshot: &TextSnapshot, line: LineIndex) -> Option<RangeInclusive<LineIndex>> {
        let above = LineIndex::new(line.get().checked_sub(1)?);
        let collapsed = self.followers.outlining.collapsed_regions_hiding(above, snapshot).map(|region| region.header_line(snapshot)).min();
        Some(collapsed.unwrap_or(above)..=above)
    }

    /// Returns the lines just below `line` that move as one: the line below, or the whole collapsed region whose
    /// header it is; `None` at the last line.
    fn unit_below(&self, snapshot: &TextSnapshot, line: LineIndex) -> Option<RangeInclusive<LineIndex>> {
        let below = LineIndex::new(line.get().saturating_add(1));
        snapshot.line_start(below)?;
        let collapsed = self.followers.outlining.region_at_header(below, snapshot).filter(|region| self.followers.outlining.is_collapsed(region));
        Some(collapsed.map_or(below..=below, |region| below..=region.close_line(snapshot)))
    }

    /// Swaps the line ranges of `swaps` as one undoable step called `name`, moving each selection along with its text.
    fn swap_lines(&mut self, snapshot: &TextSnapshot, swaps: &[LineSwap], name: &'static str) -> Result<bool, EditorError> {
        if swaps.is_empty() {
            return Ok(false);
        }
        let break_text = self.line_ending.as_str();
        let mut edits = Vec::with_capacity(swaps.len());
        let mut placements = Vec::with_capacity(swaps.len());
        for swap in swaps {
            let upper = lines_text_range(snapshot, &swap.upper);
            let lower = lines_text_range(snapshot, &swap.lower);
            let after_lower = snapshot.line_start(LineIndex::new(swap.lower.end().get().saturating_add(1))).unwrap_or(lower.end);
            let upper_text = snapshot.text_in(upper.clone()).map_or_else(|_| String::new(), Cow::into_owned);
            let lower_text = snapshot.text_in(lower.clone()).map_or_else(|_| String::new(), Cow::into_owned);
            edits.push(TextEdit::new(upper.start..lower.end, format!("{lower_text}{break_text}{upper_text}")));
            placements.push(SwapPlacement {
                upper,
                lower,
                after_lower,
                moves_lower: swap.moves_lower,
                new_start: 0,
                upper_shift: lower_text.len().saturating_add(break_text.len()),
            });
        }
        let mut delta = 0_isize;
        for (placement, edit) in placements.iter_mut().zip(&edits) {
            placement.new_start = edit.range.start.get().saturating_add_signed(delta);
            let removed = isize::try_from(edit.range.end.get().saturating_sub(edit.range.start.get())).unwrap_or(0);
            delta = delta.saturating_add(isize::try_from(edit.text.len()).unwrap_or(0)).saturating_sub(removed);
        }
        let selections: Vec<Selection> = self.selections.all().collect();
        let (primary, version) = (self.selections.primary_index(), self.buffer.version());
        self.apply_edits(edits, EditRecord::step(name), |buffer| {
            let place = |offset: ByteOffset| {
                placements
                    .iter()
                    .find_map(|placement| placement.place(offset))
                    .unwrap_or_else(|| buffer.map_offset(offset, version, Bias::Right).unwrap_or(offset))
            };
            Selections::from_selections(selections.iter().map(|selection| Selection::new(place(selection.anchor), place(selection.head))), primary)
        })?;
        Ok(true)
    }

    /// Returns one level of indentation.
    fn indent_unit(&self) -> String {
        match self.settings.indentation {
            Indentation::Tabs => "\t".to_owned(),
            Indentation::Spaces => " ".repeat(self.settings.indent_size.max(1)),
        }
    }

    /// Deletes as Backspace (`is_backward`) or Delete does, with `range_of` giving the text an empty selection
    /// deletes. A caret past its line's end deletes no text: Backspace moves it a column left and Delete leaves it,
    /// and a selection wholly past the line's end shrinks to its start (EDITOR-116).
    fn delete_past_line_ends(&mut self, is_backward: bool, range_of: impl Fn(&TextSnapshot, ByteOffset) -> Range<ByteOffset>) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let edits: Vec<CaretEdit> = self
            .selections
            .carets()
            .iter()
            .map(|caret| {
                let (selection, space) = (caret.selection, caret.virtual_space);
                if caret.is_virtual_only() {
                    CaretEdit::stay_past_line_end(selection.head, caret.start_virtual_columns())
                } else if selection.is_empty() && caret.padding == Padding::Indentation {
                    // EDITOR-132: Backspace drops the indentation; Delete joins the next line, as at any line's end.
                    if is_backward {
                        CaretEdit::stay_past_line_end(selection.head, 0)
                    } else {
                        CaretEdit::replace(range_of(&snapshot, selection.head), String::new())
                    }
                } else if selection.is_empty() && space.head > 0 {
                    let columns = if is_backward { space.head.saturating_sub(1) } else { space.head };
                    CaretEdit::stay_past_line_end(selection.head, columns)
                } else {
                    let range = if selection.is_empty() { range_of(&snapshot, selection.head) } else { selection.range() };
                    CaretEdit::replace(range, String::new())
                }
            })
            .collect();
        self.apply_caret_edits(edits, EditRecord::step("Delete"))
    }

    /// Deletes each selection, or the part of a word `range_of` gives for each empty one, leaving the carets at their
    /// starts.
    fn delete_word_at_carets(&mut self, range_of: impl Fn(&TextSnapshot, ByteOffset, &ClassificationMap) -> Range<ByteOffset>) -> Result<(), EditorError> {
        self.edit_carets(EditRecord::step("Delete Word"), |model, snapshot, selection| {
            let range = if selection.is_empty() { range_of(snapshot, selection.head, &model.followers.classifications) } else { selection.range() };
            CaretEdit::replace(range, String::new())
        })
    }

    /// Makes the edit `edit_of` gives for each selection, all as one undoable step recorded as `record` says.
    fn edit_carets(&mut self, record: EditRecord, edit_of: impl Fn(&Self, &TextSnapshot, Selection) -> CaretEdit) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let edits: Vec<CaretEdit> = self.selections.all().map(|selection| edit_of(self, &snapshot, selection)).collect();
        self.apply_caret_edits(edits, record)
    }

    /// Replaces each selection with the text `text_of` gives for its index, as typing does: a caret standing past its
    /// line's end first fills the line up to it (EDITOR-116, EDITOR-131).
    fn type_at_carets(&mut self, record: EditRecord, text_of: impl Fn(usize) -> String) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let edits: Vec<CaretEdit> = self
            .selections
            .carets()
            .iter()
            .enumerate()
            .map(|(index, caret)| {
                let text = text_of(index);
                let length = text.len();
                self.typing_edit(&snapshot, caret, &text, length)
            })
            .collect();
        self.apply_caret_edits(edits, record)
    }

    /// Types `character` at each caret as [`Self::type_at_carets`] does, with the language's pairs: an opening character
    /// gets its closer at an empty selection and is put with its closer around a non-empty one, and the closer of a pair
    /// typing inserted is stepped over (EDITOR-124, EDITOR-125). An opening character that gets its closer is an undo
    /// step of its own, followed by the closer's; a wrapped selection is one (EDITOR-128). The pairs inserted are
    /// remembered. While overwriting, no opening character gets a closer (OVERWRITE-013).
    fn type_with_pairs(&mut self, character: char) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        let length = character.len_utf8();
        let typed = character.to_string();
        let pair = self.bracket_pairs.iter().copied().find(|pair| pair.open == character);
        let (mut opened, mut wrapped): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
        let mut edits: Vec<CaretEdit> = Vec::with_capacity(self.selections.count());
        for (index, caret) in self.selections.carets().iter().enumerate() {
            let selection = caret.selection;
            if selection.is_empty() && self.inserted_pairs.iter().any(|inserted| inserted.close == selection.head && inserted.pair.close == character) {
                edits.push(CaretEdit {
                    range: selection.head..selection.head,
                    text: String::new(),
                    anchor: length,
                    head: length,
                    virtual_space: VirtualSpace::default(),
                });
                continue;
            }
            match pair {
                Some(_)
                    if self.typing_over_selection == TypingOverSelection::Surrounds
                        && !selection.is_empty()
                        && wraps_selection(&snapshot, selection, &self.followers.classifications) =>
                {
                    wrapped.push(index);
                    edits.push(CaretEdit::opening(selection, typed.clone()));
                }
                Some(pair)
                    if selection.is_empty()
                        && self.typing_mode == TypingMode::Inserting
                        && inserts_closer(pair, &snapshot, selection.head, &self.followers.classifications) =>
                {
                    opened.push(index);
                    edits.push(self.typing_edit(&snapshot, caret, &typed, length));
                }
                Some(_) | None => {
                    let mut edit = self.typing_edit(&snapshot, caret, &typed, length);
                    edit.range.end = self.overwritten_by_typing(selection).map_or(edit.range.end, |overwritten| overwritten.end);
                    edits.push(edit);
                }
            }
        }
        let record = match (opened.is_empty(), wrapped.is_empty()) {
            (true, true) => EditRecord::TYPING,
            (true, false) => EditRecord::step("Surround Selection"),
            (false, _) => EditRecord::step("Typing"),
        };
        self.apply_caret_edits(edits, record)?;
        let Some(pair) = pair else { return Ok(()) };
        self.insert_closers(&wrapped, pair.close, |selection| selection.end(), EditRecord::rest_of(record.name))?;
        self.insert_closers(&opened, pair.close, |selection| selection.head, EditRecord::step("Closing Character"))?;
        let carets: Vec<Selection> = self.selections.all().collect();
        for index in opened {
            if let Some(selection) = carets.get(index) {
                let close = selection.head;
                self.inserted_pairs.push(InsertedPair { open: ByteOffset::new(close.get().saturating_sub(length)), close, pair });
            }
        }
        Ok(())
    }

    /// Inserts `close` where `place` puts it in the selection of each caret `carets` lists, by index in text order, as
    /// one undoable step recorded as `record` says. Every selection stays on the same text; a selection end where a closer goes stays
    /// before it.
    fn insert_closers(&mut self, carets: &[usize], close: char, place: fn(Selection) -> ByteOffset, record: EditRecord) -> Result<(), EditorError> {
        if carets.is_empty() {
            return Ok(());
        }
        let text = close.to_string();
        let mut listed = carets.iter().copied().peekable();
        let mut edits: Vec<TextEdit> = Vec::with_capacity(carets.len());
        let mut moved: Vec<Caret> = Vec::with_capacity(self.selections.count());
        let mut shift = 0_usize;
        for (index, caret) in self.selections.carets().iter().enumerate() {
            let shifted = |offset: ByteOffset| ByteOffset::new(offset.get().saturating_add(shift));
            moved.push(Caret { selection: Selection::new(shifted(caret.selection.anchor), shifted(caret.selection.head)), ..*caret });
            if listed.next_if_eq(&index).is_some() {
                edits.push(TextEdit::insert(place(caret.selection), text.clone()));
                shift = shift.saturating_add(text.len());
            }
        }
        let after = Selections::from_carets(moved, self.selections.primary_index());
        self.apply_edits(edits, record, |_| after)
    }

    /// Returns the edit that types `text` at `caret`, leaving the caret `head` bytes into it. A caret standing past its
    /// line's end first fills the line up to it: a column caret with spaces after the line's end (EDITOR-116), a caret
    /// at the indentation of an empty line with the line's whole indentation, in the file's kind, in place of the white
    /// space the line holds (EDITOR-131).
    fn typing_edit(&self, snapshot: &TextSnapshot, caret: &Caret, text: &str, head: usize) -> CaretEdit {
        let (range, fill) = self.place_to_type(snapshot, caret);
        let head = fill.len().saturating_add(head);
        CaretEdit { range, text: format!("{fill}{text}"), anchor: head, head, virtual_space: VirtualSpace::default() }
    }

    /// Returns what a text that is typed at `caret` replaces, and what goes before it to fill the line up to the caret.
    pub(crate) fn place_to_type(&self, snapshot: &TextSnapshot, caret: &Caret) -> (Range<ByteOffset>, String) {
        match caret.padding {
            Padding::Indentation if caret.selection.is_empty() => {
                let line = snapshot.line_of(caret.selection.head);
                let columns = line_indentation(snapshot, line, &self.settings).saturating_add(caret.virtual_space.head);
                (snapshot.line_start(line).unwrap_or_default()..caret.selection.head, self.indentation_text(columns))
            }
            Padding::Indentation | Padding::Spaces => (caret.selection.range(), " ".repeat(caret.start_virtual_columns())),
        }
    }

    /// Applies `edits`, one per caret in text order, as one undoable step recorded as `record` says; each
    /// caret ends where its edit says. Edits that would overlap are cut back to start where the previous one ends.
    fn apply_caret_edits(&mut self, mut edits: Vec<CaretEdit>, record: EditRecord) -> Result<(), EditorError> {
        edits.sort_by_key(|edit| edit.range.start);
        let mut previous_end = ByteOffset::default();
        for edit in &mut edits {
            let start = edit.range.start.max(previous_end);
            edit.range = start..edit.range.end.max(start);
            previous_end = edit.range.end;
        }
        let (mut removed_before, mut inserted_before) = (0_usize, 0_usize);
        let mut carets = Vec::with_capacity(edits.len());
        let mut text_edits = Vec::with_capacity(edits.len());
        for edit in edits {
            let new_start = edit.range.start.get().saturating_sub(removed_before).saturating_add(inserted_before);
            let selection = Selection::new(ByteOffset::new(new_start.saturating_add(edit.anchor)), ByteOffset::new(new_start.saturating_add(edit.head)));
            carets.push(Caret { selection, goal_column: None, virtual_space: edit.virtual_space, padding: Padding::Spaces });
            removed_before = removed_before.saturating_add(edit.range.end.get().saturating_sub(edit.range.start.get()));
            inserted_before = inserted_before.saturating_add(edit.text.len());
            if !edit.range.is_empty() || !edit.text.is_empty() {
                text_edits.push(TextEdit::new(edit.range, edit.text));
            }
        }
        let after = Selections::from_carets(carets, self.selections.primary_index());
        if text_edits.is_empty() {
            self.replace_selections(after);
            return Ok(());
        }
        self.apply_edits(text_edits, record, |_| after)
    }

    /// Applies `edits` as one undoable step called `name`, keeping every selection on the same text: an end at a line start stays at it.
    fn apply_line_edits(&mut self, edits: Vec<TextEdit>, name: &'static str) -> Result<(), EditorError> {
        let snapshot = self.buffer.snapshot();
        self.apply_edits_around_carets(edits, EditRecord::step(name), |offset| snapshot.line_start(snapshot.line_of(offset)) == Some(offset))
    }

    /// Applies `edits` as one undoable step recorded as `record` says, keeping every selection on the same text. An end for which `stays_before` holds stays
    /// before what is put in there, and every other one goes behind it.
    fn apply_edits_around_carets(&mut self, edits: Vec<TextEdit>, record: EditRecord, stays_before: impl Fn(ByteOffset) -> bool) -> Result<(), EditorError> {
        if edits.is_empty() {
            return Ok(());
        }
        let before: Vec<Selection> = self.selections.all().collect();
        let primary = self.selections.primary_index();
        let version = self.buffer.version();
        let biased: Vec<(Selection, Bias, Bias)> = before
            .iter()
            .map(|selection| {
                let bias = |offset: ByteOffset| if stays_before(offset) { Bias::Left } else { Bias::Right };
                (*selection, bias(selection.anchor), bias(selection.head))
            })
            .collect();
        self.apply_edits(edits, record, |buffer| {
            let map = |offset: ByteOffset, bias: Bias| buffer.map_offset(offset, version, bias).unwrap_or(offset);
            Selections::from_selections(
                biased.iter().map(|(selection, anchor, head)| Selection::new(map(selection.anchor, *anchor), map(selection.head, *head))),
                primary,
            )
        })
    }

    /// Applies `edits` as one undoable step recorded as `record` says, then selects what `selections_after` gives for the new text.
    pub(crate) fn apply_edits(
        &mut self,
        edits: Vec<TextEdit>,
        record: EditRecord,
        selections_after: impl FnOnce(&TextBuffer) -> Selections,
    ) -> Result<(), EditorError> {
        let (inverse, changes_text) = inverse_of(&edits, &self.buffer.snapshot())?;
        if !changes_text {
            // The text is what it was, so there is no step to undo (UNDOREDO-016).
            let after = selections_after(&self.buffer);
            self.replace_selections(after);
            return Ok(());
        }
        let version = self.buffer.version();
        self.apply_to_buffer(&edits)?;
        let before = self.selections.without_goals();
        let after = selections_after(&self.buffer);
        self.selections = after.clone();
        self.column_selection = None;
        self.expansions.clear();
        self.move_inserted_pairs(&edits, version);
        self.forget_pairs_left();
        self.history.name_next(record.name);
        self.history.record(UndoStep { edits, inverse, before, after: after.without_goals() }, record.kind);
        Ok(())
    }

    /// Forgets the pairs typing inserted that no caret is between any more, or whose characters were changed
    /// (EDITOR-125).
    fn forget_pairs_left(&mut self) {
        if self.inserted_pairs.is_empty() {
            return;
        }
        let snapshot = self.buffer.snapshot();
        let selections = &self.selections;
        self.inserted_pairs.retain(|inserted| {
            let is_intact =
                snapshot.character_after(inserted.open) == Some(inserted.pair.open) && snapshot.character_after(inserted.close) == Some(inserted.pair.close);
            is_intact
                && selections
                    .overlapping(inserted.open..inserted.close)
                    .any(|(selection, _)| selection.is_empty() && inserted.open < selection.head && selection.head <= inserted.close)
        });
    }

    /// Applies `edits` to the buffer and moves what follows the text along. Collapsed regions that they change expand.
    fn apply_to_buffer(&mut self, edits: &[TextEdit]) -> Result<(), EditorError> {
        if edits.is_empty() {
            return Ok(());
        }
        let version = self.buffer.version();
        let edited = EditedText::new(&self.buffer.snapshot(), edits)?;
        self.buffer.put(&edited)?;
        if let Some(navigation) = self.navigation.as_mut() {
            navigation.map_forward(&self.buffer, version);
        }
        self.followers.follow(edits, &edited, &self.buffer, RegionReach::Expands);
        Ok(())
    }

    /// When a collapse hid an end of a selection, clears that selection and puts its caret at the start of the
    /// collapsed region's visible line (EDITOR-095).
    fn keep_selections_visible(&mut self) {
        let snapshot = self.buffer.snapshot();
        let visible: Vec<Selection> = self
            .selections
            .all()
            .map(|selection| {
                let hidden =
                    [selection.head, selection.anchor].into_iter().find_map(|offset| self.followers.outlining.collapsed_range_containing(offset, &snapshot));
                hidden.map_or(selection, |range| Selection::caret(snapshot.line_start(snapshot.line_of(range.start)).unwrap_or(range.start)))
            })
            .collect();
        if visible.iter().copied().ne(self.selections.all()) {
            self.replace_selections(Selections::from_selections(visible, self.selections.primary_index()));
        }
    }
}

/// Steps that cannot be made again, which are only there to be dropped ([`EditorModel::take_discarded_steps`]).
#[derive(Debug)]
pub struct DiscardedSteps(#[expect(dead_code, reason = "Dropping it is all that it is for.")] Vec<UndoEntry>);

/// What a change that was followed leaves, which is only there to be dropped ([`EditorModel::follow_change`]).
#[derive(Debug)]
pub struct LeftBehind(#[expect(dead_code, reason = "Dropping it is all that it is for.")] Option<Box<(UndoStep, Option<OtherSide>)>>);

/// Returns `caret`, of a column of carets, moved one column by Left or Right through the space past its line's end,
/// collapsing its selection; `None` for other movements and for carets that leave or never reach that space
/// (EDITOR-116).
fn step_past_line_end(caret: Caret, movement: Movement, snapshot: &TextSnapshot) -> Option<Caret> {
    let (selection, space) = (caret.selection, caret.virtual_space);
    let at_line_end = snapshot.line_end(snapshot.line_of(selection.head)) == Some(selection.head);
    let columns = match movement {
        Movement::Right if at_line_end && selection.is_empty() => space.head.saturating_add(1),
        Movement::Left if space.head > 0 && selection.is_empty() => space.head.saturating_sub(1),
        Movement::Up
        | Movement::Down
        | Movement::Left
        | Movement::Right
        | Movement::WordLeft
        | Movement::WordRight
        | Movement::LineStart
        | Movement::LineEnd
        | Movement::PageUp(_)
        | Movement::PageDown(_)
        | Movement::DocumentStart
        | Movement::DocumentEnd
        | Movement::Row(_) => return None,
    };
    let virtual_space = VirtualSpace { anchor: columns, head: columns };
    Some(Caret { selection: Selection::caret(selection.head), goal_column: None, virtual_space, padding: Padding::Spaces })
}

/// Which case Make Uppercase and Make Lowercase change the selected text to (EDITOR-109).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LetterCase {
    /// Capital letters.
    Upper,
    /// Small letters.
    Lower,
}

/// What a comment command does to the lines (EDITOR-110).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommentAction {
    /// Puts a comment marker on every line.
    Comment,
    /// Removes one comment marker from every line that has one.
    Uncomment,
    /// Comments the lines when any of them is not commented, and uncomments them otherwise.
    Toggle,
}

/// The edit made at one caret: the range replaced, the new text, and where the caret's selection ends, counted from
/// the start of the new text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CaretEdit {
    /// The text replaced.
    range: Range<ByteOffset>,
    /// The new text.
    text: String,
    /// Where the selection's anchor ends, in bytes from the start of the new text.
    anchor: usize,
    /// Where the caret ends, in bytes from the start of the new text.
    head: usize,
    /// How far the selection's ends stand past their line's end afterwards.
    virtual_space: VirtualSpace,
}

impl CaretEdit {
    /// Replaces `range` with `text`, leaving the caret after it.
    fn replace(range: Range<ByteOffset>, text: String) -> Self {
        let length = text.len();
        Self { range, text, anchor: length, head: length, virtual_space: VirtualSpace::default() }
    }

    /// Changes no text but leaves the caret at `offset`, `columns` past its line's end.
    fn stay_past_line_end(offset: ByteOffset, columns: usize) -> Self {
        Self { range: offset..offset, text: String::new(), anchor: 0, head: 0, virtual_space: VirtualSpace { anchor: columns, head: columns } }
    }

    /// Inserts `text` before `selection`, keeping the selection, in its direction, on the text it held.
    fn opening(selection: Selection, text: String) -> Self {
        let into = |offset: ByteOffset| text.len().saturating_add(offset.get().saturating_sub(selection.start().get()));
        let (anchor, head) = (into(selection.anchor), into(selection.head));
        Self { range: selection.start()..selection.start(), text, anchor, head, virtual_space: VirtualSpace::default() }
    }

    /// Replaces `selection` with `text`, selecting the new text in the selection's direction.
    fn keeping_direction(selection: Selection, text: String) -> Self {
        let length = text.len();
        let (anchor, head) = if selection.head < selection.anchor { (length, 0) } else { (0, length) };
        Self { range: selection.range(), text, anchor, head, virtual_space: VirtualSpace::default() }
    }
}

/// Two neighboring blocks of lines to swap, and which of them carries the selections.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LineSwap {
    /// The upper block.
    upper: RangeInclusive<LineIndex>,
    /// The lower block.
    lower: RangeInclusive<LineIndex>,
    /// Whether the lower block is the one moving (up); otherwise the upper one moves down.
    moves_lower: bool,
}

/// Where the text of one line swap goes, to move the selections in it along.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SwapPlacement {
    /// The upper block's text, without its last line break.
    upper: Range<ByteOffset>,
    /// The lower block's text, without its last line break.
    lower: Range<ByteOffset>,
    /// The start of the line after the lower block.
    after_lower: ByteOffset,
    /// Whether the lower block is the one moving (up).
    moves_lower: bool,
    /// Where the swapped text starts in the new text.
    new_start: usize,
    /// How far into the swapped text the upper block now starts.
    upper_shift: usize,
}

impl SwapPlacement {
    /// Returns where `offset` goes when it lies in one of the swapped blocks: a selection end just past the moving
    /// block, at the next line's start, goes along with it.
    fn place(&self, offset: ByteOffset) -> Option<ByteOffset> {
        let upper_end = if self.moves_lower { self.upper.end } else { self.lower.start };
        let lower_end = if self.moves_lower { self.after_lower } else { self.lower.end };
        let in_upper = self.upper.start <= offset && offset <= upper_end;
        let in_lower = self.lower.start <= offset && offset <= lower_end;
        let upper_place =
            || ByteOffset::new(self.new_start.saturating_add(self.upper_shift).saturating_add(offset.get().saturating_sub(self.upper.start.get())));
        let lower_place = || ByteOffset::new(self.new_start.saturating_add(offset.get().saturating_sub(self.lower.start.get())));
        match (self.moves_lower, in_upper, in_lower) {
            (true, _, true) | (false, false, true) => Some(lower_place()),
            (false, true, _) | (true, true, false) => Some(upper_place()),
            (_, false, false) => None,
        }
    }
}

/// A rectangle of column carets under way: where it started and where its moving corner is (EDITOR-103).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ColumnSelection {
    /// The line and visual column where it started.
    anchor: (LineIndex, usize),
    /// The line and column of its moving corner.
    head: (LineIndex, ColumnEdge),
    /// How many columns the characters took when these columns were counted.
    layout: ColumnLayout,
}

impl ColumnSelection {
    /// Returns the rectangle with both corners at the same characters when these take as many columns as `layout` says (INVISCHAR-040). A corner past the end
    /// of its line stays as far from that.
    fn laid_out(self, snapshot: &TextSnapshot, layout: ColumnLayout) -> Self {
        if self.layout == layout {
            return self;
        }
        let laid_out = |line: LineIndex, column: usize| {
            let end = snapshot.line_end(line).unwrap_or_else(|| snapshot.length());
            let past_end = column.saturating_sub(visual_column(snapshot, end, self.layout));
            visual_column(snapshot, offset_at_visual_column(snapshot, line, column, self.layout), layout).saturating_add(past_end)
        };
        let edge = match self.head.1 {
            ColumnEdge::At(column) => ColumnEdge::At(laid_out(self.head.0, column)),
            ColumnEdge::LineEnd => ColumnEdge::LineEnd,
        };
        Self { anchor: (self.anchor.0, laid_out(self.anchor.0, self.anchor.1)), head: (self.head.0, edge), layout }
    }

    /// Returns the moving corner moved by `movement`, with its line laid out as `layout` says.
    fn moved_head(self, movement: Movement, snapshot: &TextSnapshot, layout: LineLayout<'_>) -> (LineIndex, ColumnEdge) {
        let (line, edge) = self.head;
        let column = match edge {
            ColumnEdge::At(column) => column,
            ColumnEdge::LineEnd => snapshot.line_end(line).map_or(0, |end| visual_column(snapshot, end, layout)),
        };
        let at_column = |offset: ByteOffset| ColumnEdge::At(visual_column(snapshot, offset, layout));
        let offset = offset_at_visual_column(snapshot, line, column, layout);
        let last_line = LineIndex::new(snapshot.line_count().saturating_sub(1));
        match movement {
            Movement::Up | Movement::PageUp(_) => (LineIndex::new(line.get().saturating_sub(1)), edge),
            Movement::Down | Movement::PageDown(_) => (LineIndex::new(line.get().saturating_add(1)).min(last_line), edge),
            Movement::Left => (line, ColumnEdge::At(column.saturating_sub(1))),
            Movement::Right => (line, ColumnEdge::At(column.saturating_add(1))),
            Movement::WordLeft => (line, at_column(word_left(snapshot, offset))),
            Movement::WordRight => (line, at_column(word_right(snapshot, offset))),
            Movement::LineStart => (line, ColumnEdge::At(0)),
            Movement::LineEnd => (line, ColumnEdge::LineEnd),
            Movement::DocumentStart | Movement::DocumentEnd | Movement::Row(_) => self.head,
        }
    }
}

/// Where a column caret sits on its line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColumnEdge {
    /// At a visual column, or the line's end when the line is shorter.
    At(usize),
    /// At the end of each line.
    LineEnd,
}

/// Returns the lines `selection` touches; a selection ending at a line's start leaves that line out.
fn selected_lines(snapshot: &TextSnapshot, selection: Selection) -> RangeInclusive<LineIndex> {
    let start = snapshot.line_of(selection.start());
    let mut end = snapshot.line_of(selection.end());
    if end > start && snapshot.line_start(end) == Some(selection.end()) {
        end = LineIndex::new(end.get().saturating_sub(1));
    }
    start..=end
}

/// Returns the range deleting `lines` takes: the lines and the line break after them, or the break before them when
/// they end the text.
fn lines_range(snapshot: &TextSnapshot, lines: &RangeInclusive<LineIndex>) -> Range<ByteOffset> {
    let start = snapshot.line_start(*lines.start()).unwrap_or_default();
    match snapshot.line_start(LineIndex::new(lines.end().get().saturating_add(1))) {
        Some(next) => start..next,
        None => lines.start().get().checked_sub(1).and_then(|previous| snapshot.line_end(LineIndex::new(previous))).unwrap_or(start)..snapshot.length(),
    }
}

/// Returns the range of the text of `lines`, from the first line's start to the last line's end, without the last
/// line's break.
fn lines_text_range(snapshot: &TextSnapshot, lines: &RangeInclusive<LineIndex>) -> Range<ByteOffset> {
    snapshot.line_start(*lines.start()).unwrap_or_default()..snapshot.line_end(*lines.end()).unwrap_or_default()
}

/// Returns the leading spaces and tabs of `line`.
fn indentation_of(snapshot: &TextSnapshot, line: LineIndex) -> String {
    let start = snapshot.line_start(line).unwrap_or_default();
    snapshot.text_in(start..first_non_space(snapshot, line)).map_or_else(|_| String::new(), Cow::into_owned)
}

/// Returns where `offset` is after `edits`, ordered ranges of the text before them: text inserted right at `offset`
/// goes after it, and an offset inside replaced text goes to the start of the replacement.
fn moved_before_insertions(offset: ByteOffset, edits: &[TextEdit]) -> ByteOffset {
    let mut position = offset.get();
    for edit in edits.iter().take_while(|edit| edit.range.start < offset) {
        let (start, end) = (edit.range.start.get(), edit.range.end.get());
        if offset.get() < end {
            return ByteOffset::new(position.saturating_sub(offset.get().saturating_sub(start)));
        }
        position = position.saturating_add(edit.text.len()).saturating_sub(end.saturating_sub(start));
    }
    ByteOffset::new(position)
}

/// Returns whether `outer` holds `inner` and is larger.
fn contains_strictly(outer: &Range<ByteOffset>, inner: &Range<ByteOffset>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end && outer != inner
}

/// Where an end of a selection goes when the text under it changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EndPlace {
    /// It stays at its text, and where that changes, on this side of the new one.
    Beside(Bias),
    /// It has the same line and column, or the nearest there are.
    SameLineAndColumn,
}

/// Returns where an end of a selection at `offset` goes when `edits` change the text in many places: it stays at its text, before the new text of an edit
/// that begins right there and behind that of any other.
fn place_beside(edits: &[TextEdit], offset: ByteOffset) -> EndPlace {
    let begins_at_edit = edits.binary_search_by_key(&offset, |edit| edit.range.start).is_ok();
    EndPlace::Beside(if begins_at_edit { Bias::Left } else { Bias::Right })
}

/// Returns where the end of `selection` at `offset` goes when `edits` format the code around it (FORMAT-002): behind white space that is put in right there, so
/// that it stays before the same character, except for the later end of a selection, and before white space that is replaced from there on.
fn place_after_formatting(edits: &[TextEdit], selection: Selection, offset: ByteOffset) -> EndPlace {
    let beginning = edits.partition_point(|edit| edit.range.start < offset);
    let replaces_from_here = edits.get(beginning).is_some_and(|edit| edit.range.start == offset && !edit.range.is_empty());
    let ends_selection = !selection.is_empty() && offset == selection.end();
    EndPlace::Beside(if replaces_from_here || ends_selection { Bias::Left } else { Bias::Right })
}

/// Returns where an end of a selection at `offset` of the text `before` goes when `edits` put the text of the disk in place (OUTSIDE-011, OUTSIDE-012).
fn place_after_loading(edits: &[TextEdit], offset: ByteOffset, before: &TextSnapshot) -> EndPlace {
    let next = edits.partition_point(|edit| edit.range.end < offset);
    let Some(edit) = edits.get(next).filter(|edit| edit.range.start <= offset) else { return EndPlace::Beside(Bias::Right) };
    let is_at_start_of_line = || offset != before.length() && before.position_of(offset).offset_in_line == ByteOffset::default();
    if edit.range.start < offset && offset < edit.range.end {
        EndPlace::SameLineAndColumn
    } else if edit.range.start < offset || (edit.range.is_empty() && is_at_start_of_line()) {
        EndPlace::Beside(Bias::Right)
    } else {
        EndPlace::Beside(Bias::Left)
    }
}

/// Returns the spaces and tabs around `caret` when they are all there is between a `{` and a `}`, or `None` when it is not between braces like this.
fn blanks_between_braces(snapshot: &TextSnapshot, caret: ByteOffset) -> Option<Range<ByteOffset>> {
    let (before, opening) = leading_blanks(snapshot.chars_before(caret));
    let (behind, closing) = leading_blanks(snapshot.chars_after(caret));
    let blanks = ByteOffset::new(caret.get().saturating_sub(before))..ByteOffset::new(caret.get().saturating_add(behind));
    (opening == Some('{') && closing == Some('}')).then_some(blanks)
}

/// Returns how many bytes of spaces and tabs `characters` begins with, and the character that follows them.
fn leading_blanks(characters: impl Iterator<Item = char>) -> (usize, Option<char>) {
    let mut length = 0_usize;
    for character in characters {
        if !matches!(character, ' ' | '\t') {
            return (length, Some(character));
        }
        length = length.saturating_add(character.len_utf8());
    }
    (length, None)
}

#[cfg(test)]
#[path = "../tests/unit/editor_model.rs"]
mod tests;
