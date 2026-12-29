//! The two editors of a comparison: the left one, which has a text of its own that nobody can change, and the right one, a second view of an open document
//! (COMPARE-036, COMPARE-046 to COMPARE-050).
//!
//! The right one follows the text of the document as an embedded editor does. What changes the text at its carets is done in the document, with these carets in
//! the place of the document's own, so that there is one text with one history. The new text comes back the way it always does.

use std::{
    cell::Cell,
    ops::Range,
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

use gpui::{App, Context, Entity, SharedString, WeakEntity};
use rustide_editor::{ComparedRows, EditorModel, PaneCarets, PreparedChange, RowArrangement, Selections, StepId, TypingMode, ZoomLevel};
use rustide_text::{ComparedSide, LineIndex, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{DocumentVisibility, FileAccess, TextStep};

use crate::{
    EditorView, ReadyText, TextInTabEditing,
    change_tracking::ScrollBarLayout,
    comparison_marks::ComparisonMarks,
    editor_navigation::expand_regions_hiding,
    editor_view::TextSource,
    embedded_editor::Embedding,
    joined_selection::{LeavingCaret, MixedSelection},
};

/// Which side of a comparison has the keyboard, shared by the comparison and its two editors.
pub(crate) type KeyboardSide = Rc<Cell<ComparedSide>>;

/// Why there is no other text beside one that is shown as in a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoneText {
    /// A margin with notes is there instead (GITLINK-041).
    BesideNotes,
    /// It is the text that a file would have after a change (QUICKACT-011).
    AfterChange,
    /// It is a part of a feature's tab, in which it may be changed or not (MERGEEDITOR-012).
    PartOfTab(TextInTabEditing),
}

/// What an editor knows about the comparison that it is in.
pub(crate) struct ComparedRole {
    /// Which of the texts it shows.
    pub(crate) side: ComparedSide,
    /// Whether the text is a version that no document has, such as one from Git, and not that of an open document.
    is_version: bool,
    /// Whether the comparison is between the lines of a document or in a dialog, and not in a tab.
    pub(crate) is_between_lines: bool,
    /// Why there is no other text, or `None` in a comparison of two.
    pub(crate) lone: Option<LoneText>,
    /// How often it was looked up for a command where the path leads, while the text is beside a margin with notes.
    pub(crate) look_count: u64,
    /// The number of the newest of those looks that has ended.
    pub(crate) newest_look: u64,
    /// Which side has the keyboard.
    pub(crate) keyboard: KeyboardSide,
    /// Where the last change left the carets. Typing that goes on there goes on with the step of the document's history.
    last_carets: Option<Selections>,
    /// Where the differences are in the scroll bar.
    pub(crate) marks: ComparisonMarks,
    /// The editor of the other text.
    other: Option<WeakEntity<EditorView>>,
    /// The selection that has lines of both texts, while they are in one editor and there is one.
    mixed: Option<MixedSelection>,
    /// Where the caret goes in the other text, while they are in one editor and the comparison has not brought it there.
    pub(crate) leaving: Option<LeavingCaret>,
}

impl ComparedRole {
    /// Returns the role of the editor on `side`.
    pub(crate) fn new(side: ComparedSide, keyboard: KeyboardSide) -> Self {
        Self {
            side,
            is_version: false,
            is_between_lines: false,
            lone: None,
            look_count: 0,
            newest_look: 0,
            keyboard,
            last_carets: None,
            marks: ComparisonMarks::default(),
            other: None,
            mixed: None,
            leaving: None,
        }
    }

    /// Returns the role of an editor that is alone beside a margin with notes. `keyboard` says that its side has the keyboard, and never changes.
    pub(crate) fn beside_notes(keyboard: KeyboardSide) -> Self {
        Self { lone: Some(LoneText::BesideNotes), ..Self::new(ComparedSide::Left, keyboard) }
    }

    /// Returns the role of an editor that is alone with the text that a file would have after a change. `keyboard` says that its side has the keyboard, and
    /// never changes.
    pub(crate) fn changed_text(keyboard: KeyboardSide) -> Self {
        Self { lone: Some(LoneText::AfterChange), is_between_lines: true, ..Self::new(ComparedSide::Left, keyboard) }
    }

    /// Returns the role of an editor that is a part of a feature's tab. `keyboard` says that its side has the keyboard, and never changes.
    pub(crate) fn part_of_tab(editing: TextInTabEditing, keyboard: KeyboardSide) -> Self {
        Self { lone: Some(LoneText::PartOfTab(editing)), ..Self::new(ComparedSide::Left, keyboard) }
    }

    /// Returns whether the text belongs to a tab of a feature, which holds the editor and says how commands reach it.
    pub(crate) const fn is_held_by_feature(&self) -> bool {
        matches!(self.lone, Some(LoneText::BesideNotes | LoneText::PartOfTab(_)))
    }
}

/// The number of the text that was last loaded as a version in a comparison.
static LAST_VERSION_TEXT: AtomicU64 = AtomicU64::new(0);

/// Returns the version of a text that is loaded now and that no document has. No other such text has it while Rustide runs, so that what was worked out for one
/// is never taken for another that came to the same place (COMPARE-086, COMPARE-101).
pub(crate) fn next_version_text() -> TextVersion {
    TextVersion::new(LAST_VERSION_TEXT.fetch_add(1, Ordering::Relaxed).saturating_add(1))
}

/// What a change in a document takes over from the editor in which the user made it.
struct ForeignCarets {
    /// The carets, for the text that both editors have.
    carets: PaneCarets,
    /// What typing does.
    typing_mode: TypingMode,
    /// Whether the carets have moved since the last change, which ends a run of typing.
    have_moved: bool,
}

impl EditorView {
    /// Opens `text`, a version of the file at `path` that no document has, as the text of a comparison that has `role`.
    pub(crate) fn open_compared_text(path: PathBuf, text: ReadyText, role: ComparedRole, app: &mut App) -> Entity<Self> {
        let embedding = Embedding::compared(ComparedRole { is_version: true, ..role }, FileAccess::now(app));
        Self::open_as(path, embedding, TextSource::Given(text), app)
    }

    /// Opens a second view of `document` as the right text of a comparison. It shows the text as soon as the document has one.
    pub(crate) fn open_compared_document(document: &Entity<Self>, keyboard: KeyboardSide, app: &mut App) -> Entity<Self> {
        let embedding = Embedding::compared(ComparedRole::new(ComparedSide::Right, keyboard), FileAccess::now(app));
        let path = document.read(app).file_path().to_path_buf();
        let followed = document.downgrade();
        let text = document.update(app, |view, _| view.text_to_follow(followed));
        let editor = Self::open_as(path, embedding, text.map_or(TextSource::Awaited, |taken| TextSource::Followed(Box::new(taken))), app);
        Self::register_embedded(&editor, app);
        editor
    }

    /// Returns which text of a comparison this editor shows, if it is in one.
    pub(crate) fn compared_side(&self) -> Option<ComparedSide> {
        self.embedding.compared_role().map(|role| role.side)
    }

    /// Returns whether this editor shows a version in a comparison that no document has. The language service and the features that go by the lines of the
    /// file know nothing of such a text (COMPARE-036).
    pub(crate) fn shows_version(&self) -> bool {
        self.embedding.compared_role().is_some_and(|role| role.is_version)
    }

    /// Returns whether this editor is in a comparison and the other side has the keyboard. Its caret then stays visible, without blinking and without the
    /// frame of its line (COMPARE-046).
    pub(crate) fn rests_in_comparison(&self) -> bool {
        self.embedding.compared_role().is_some_and(|role| role.keyboard.get() != role.side)
    }

    /// Returns the editor over which this one draws its removed lines, while both texts of its comparison are in one editor (COMPARE-053).
    pub(crate) fn drawn_over(&self) -> Option<Entity<Self>> {
        self.joined_with(ComparedSide::Left)
    }

    /// Returns the editor that draws the removed lines over this one, while both texts of its comparison are in one editor.
    pub(crate) fn removed_lines_editor(&self) -> Option<Entity<Self>> {
        self.joined_with(ComparedSide::Right)
    }

    /// Returns the editor of the other text when this one is on `side` and both texts are in one editor.
    fn joined_with(&self, side: ComparedSide) -> Option<Entity<Self>> {
        let role = self.embedding.compared_role().filter(|role| role.side == side)?;
        let rows = self.model()?.outlining().display_map().compared_rows()?;
        if rows.arrangement() == RowArrangement::Joined { role.other.as_ref()?.upgrade() } else { None }
    }

    /// Notes the selection that has lines of both texts, or that there is none.
    pub(crate) fn set_mixed_selection(&mut self, mixed: Option<MixedSelection>) {
        if let Some(role) = self.embedding.compared_role_mut() {
            role.mixed = mixed;
        }
    }

    /// Checks that whoever asks may take the text of this editor out of it. A document that a person has open is no secret from an agent outside the closed
    /// folders (MCPOPTIONS-059), but a version in a comparison is no document: its file has to be one that the agent may use (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets.
    pub(crate) fn check_text_may_be_taken(&self, app: &App) -> Result<(), String> {
        let access = FileAccess::now(app);
        if self.compared_side().is_some() && !self.follows_document() {
            access.check_told_file(self.file_path(), self.destination.as_ref())
        } else {
            access.check_not_closed(self.file_path(), self.destination.as_ref())
        }
    }

    /// Does what [`Self::check_text_may_be_taken`] does for the other text of the comparison, if there is one.
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets.
    pub(crate) fn check_other_text_may_be_taken(&self, app: &App) -> Result<(), String> {
        let other = self.embedding.compared_role().and_then(|role| role.other.as_ref()?.upgrade());
        other.map_or(Ok(()), |editor| editor.read(app).check_text_may_be_taken(app))
    }

    /// Returns the selected text when it has lines of both texts.
    pub(crate) fn mixed_text(&self) -> Option<String> {
        self.embedding.compared_role()?.mixed.as_ref().map(MixedSelection::to_text)
    }

    /// Returns whether the caret of this editor stays visible while the other text of its comparison has the keyboard. Both texts in one editor have one caret.
    pub(crate) fn rests_beside_other_text(&self) -> bool {
        self.rests_in_comparison() && self.drawn_over().is_none() && self.removed_lines_editor().is_none()
    }

    /// Returns whether this editor is a second view of a document, in which what changes the text is done.
    pub(crate) fn changes_document(&self) -> bool {
        self.compared_side() == Some(ComparedSide::Right)
    }

    /// Lets `change` change the document of which this editor is a second view, at the carets of this editor, and takes the text and the carets over. The
    /// document's own carets and what is in view there stay at their text.
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: what `change` says, or the text is not open.
    pub(crate) fn change_document(
        &mut self,
        context: &mut Context<'_, Self>,
        change: impl FnOnce(&mut Self, &mut Context<'_, Self>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.change_document_and_follow(context, None, change)
    }

    /// Does what [`Self::change_document`] says, and follows with `prepared`, which has to be the same change for the text of this editor.
    fn change_document_and_follow(
        &mut self,
        context: &mut Context<'_, Self>,
        prepared: Option<PreparedChange>,
        change: impl FnOnce(&mut Self, &mut Context<'_, Self>) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.embedding.compared_role().is_some_and(|role| role.mixed.is_some()) {
            return Err("The selection has removed lines in it, which cannot be changed. Select lines of the current text only.".to_owned());
        }
        let document =
            self.embedding.followed_editor().ok_or_else(|| "The text at the right cannot be changed now, because its file is not open.".to_owned())?;
        // It may have changed since this editor heard of it last.
        self.follow_source_change(&document, context);
        let have_moved = {
            let selections = self.model_mut()?.selections().clone();
            self.embedding.compared_role().is_none_or(|role| role.last_carets.as_ref() != Some(&selections))
        };
        let model = self.model_mut()?;
        let mut carets = PaneCarets::at_start(model.version());
        model.exchange_carets(&mut carets);
        let mut foreign = ForeignCarets { carets, typing_mode: model.typing_mode(), have_moved };
        let outcome = document.update(context, |view, document_context| view.change_at(&mut foreign, change, document_context));
        self.follow_change_of_source(&document, prepared.filter(|_| outcome.is_ok()), context);
        let changed = self.model_mut()?;
        changed.exchange_carets(&mut foreign.carets.for_same_text(changed.version()));
        changed.set_typing_mode(foreign.typing_mode);
        expand_regions_hiding(changed, changed.selection().head);
        let selections = changed.selections().clone();
        if let Some(role) = self.embedding.compared_role_mut() {
            role.last_carets = Some(selections);
        }
        self.reveal_caret();
        self.restart_caret_blink(context);
        context.notify();
        outcome
    }

    /// Lets `change` change the text that this editor shows at its carets: in the document when this is a second view of one, as [`Self::change_document`]
    /// says, and otherwise here. Returns what `change` returns, whose places hold for this editor's text too.
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: what `change` says, or the text is not open.
    pub(crate) fn change_here<T>(
        &mut self,
        context: &mut Context<'_, Self>,
        change: impl FnOnce(&mut Self, &mut Context<'_, Self>) -> Result<T, String>,
    ) -> Result<T, String> {
        if !self.changes_document() {
            return change(self, context);
        }
        let mut outcome = Err("The text at the right was not changed.".to_owned());
        self.change_document(context, |view, document_context| {
            outcome = Ok(change(view, document_context)?);
            Ok(())
        })?;
        outcome
    }

    /// Puts `change`, which formats the text of this editor, into the document of which this one is a second view, as [`Self::put_formatting`] does.
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the document is closed to whoever wants this, it is not open, or its text has changed since.
    pub(crate) fn put_formatting_in_document(
        &mut self,
        change: PreparedChange,
        name: &'static str,
        is_asked_for: bool,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        if let Some(document) = self.embedding.followed_editor() {
            self.follow_source_change(&document, context);
        }
        if !self.model_mut()?.takes(&change) {
            return Err("The text was edited meanwhile.".to_owned());
        }
        let top_line = self.top_line();
        let keeps_view = is_asked_for || !self.is_caret_row_in_view();
        let edits = change.into_edits();
        self.change_document(context, |view, document_context| {
            let in_document = view.model_mut()?.text_to_change().change(edits).map_err(|error| error.to_string())?;
            view.put_formatting(in_document, name, is_asked_for, document_context)
        })?;
        if keeps_view {
            self.keep_top_line(top_line);
        }
        self.follow_word(context);
        Ok(())
    }

    /// Goes to the place of the step that was undone or redone in `document` last, when that led to the text at `version`, which this second view of the
    /// document has just taken over. Only a view on the screen goes there: that is where somebody wants to see what the step was.
    pub(crate) fn show_place_of_step(&mut self, document: &Entity<Self>, version: TextVersion, app: &App) {
        if !self.changes_document() || self.visibility() != DocumentVisibility::Shown {
            return;
        }
        let Some(selections) = document.read(app).place_of_step.as_ref().filter(|(led_to, _)| *led_to == version).map(|(_, place)| place.clone()) else {
            return;
        };
        if let Ok(model) = self.model_mut() {
            model.set_selections(&selections);
            expand_regions_hiding(model, model.selection().head);
            self.reveal_caret();
        }
    }

    /// Makes `step`, which is for the text of this editor, in the document of which this one is a second view.
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the document is closed to whoever wants this, it is not open, or its text has changed since.
    pub(crate) fn make_step_in_document(&mut self, step: TextStep, context: &mut Context<'_, Self>) -> Result<Option<StepId>, String> {
        if let Some(document) = self.embedding.followed_editor() {
            self.follow_source_change(&document, context);
        }
        if self.model_mut()?.version() != step.version {
            return Err("The text was edited meanwhile.".to_owned());
        }
        let mut made = None;
        self.change_document(context, |view, document_context| {
            let version = view.model_mut()?.version();
            made = view.make_step(TextStep { version, ..step }, document_context)?;
            Ok(())
        })?;
        Ok(made)
    }

    /// Puts `change`, which was worked out for the text of this editor and for the document of which it is a second view, in place as the step called `name`.
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the document is closed to whoever wants this, it is not open, or its text has changed since.
    pub(crate) fn put_in_document(&mut self, change: ChangeInBoth, name: SharedString, context: &mut Context<'_, Self>) -> Result<Option<StepId>, String> {
        let ChangeInBoth { in_document, in_view } = change;
        let mut made = None;
        self.change_document_and_follow(context, Some(in_view), |view, document_context| {
            made = view.make_prepared_step(in_document, name, document_context)?;
            Ok(())
        })?;
        Ok(made)
    }

    /// Lets `change` change this document with `foreign` in the place of its own carets, and puts into `foreign` where that left them.
    ///
    /// # Errors
    ///
    /// Returns what `change` says, or that the text is not open.
    fn change_at(
        &mut self,
        foreign: &mut ForeignCarets,
        change: impl FnOnce(&mut Self, &mut Context<'_, Self>) -> Result<(), String>,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        self.close_completion(context);
        let top_line = self.top_line();
        let scroll_left = self.scroll_left;
        let model = self.model_mut()?;
        let own_mode = model.typing_mode();
        model.set_typing_mode(foreign.typing_mode);
        if foreign.have_moved {
            model.end_typing_run();
        }
        foreign.carets = foreign.carets.clone().for_same_text(model.version());
        model.exchange_carets(&mut foreign.carets);
        let outcome = change(self, context);
        let changed = self.model_mut()?;
        changed.exchange_carets(&mut foreign.carets);
        // A command that switches what typing does switches it for the document.
        let is_switched = changed.typing_mode() != foreign.typing_mode;
        if is_switched {
            foreign.typing_mode = changed.typing_mode();
        } else {
            changed.set_typing_mode(own_mode);
        }
        self.keep_top_line(top_line);
        self.scroll_left = scroll_left;
        outcome
    }

    /// Lets the text have no regions that can be collapsed, when it is one of a comparison (COMPARE-038) and not alone in a
    /// dialog.
    pub(crate) fn stop_outlining_in_comparison(&mut self) {
        if self.compared_side().is_some()
            && !self.embedding.is_after_change()
            && let Ok(model) = self.model_mut()
        {
            model.stop_outlining();
        }
    }

    /// Draws the text at `zoom`, with the line at the top where it was.
    pub(crate) fn take_zoom(&mut self, zoom: ZoomLevel, context: &mut Context<'_, Self>) {
        let Ok(model) = self.model_mut() else { return };
        if model.zoom() != zoom {
            model.set_zoom(zoom);
            self.show_zoom(context);
            context.notify();
        }
    }

    /// Places the rows as `rows` says, for the texts as they are now. The line of the caret stays where it is on the screen when it is in view, and otherwise
    /// the line at the top (COMPARE-015, COMPARE-050).
    pub(crate) fn place_beside(&mut self, rows: ComparedRows, context: &mut Context<'_, Self>) {
        let anchor = self.line_to_keep();
        let has_keyboard = !self.rests_in_comparison();
        let Ok(model) = self.model_mut() else { return };
        let caret_line = model.caret_line();
        let display = model.outlining().display_map();
        let is_caret_seen = display.compared_rows().is_some_and(|known| known.summary().is_some()) && !display.is_hidden(caret_line);
        model.set_compared_rows(Some(rows));
        if is_caret_seen && has_keyboard {
            // A line that is equal now is not taken away from under the caret (COMPARE-055).
            model.show_folded_lines(caret_line);
        }
        if let Some(role) = self.embedding.compared_role_mut() {
            role.marks.clear();
        }
        if let Some((line, below_top)) = anchor.filter(|_| self.scroll_top > 0.0) {
            self.keep_line_at(line, below_top);
        } else {
            self.follow_rows();
        }
        context.notify();
    }

    /// Lets the text have its own rows only, because there is no other text beside it any more (COMPARE-062).
    pub(crate) fn leave_other_text(&mut self, context: &mut Context<'_, Self>) {
        if let Ok(model) = self.model_mut() {
            model.set_compared_rows(None);
        }
        if let Some(role) = self.embedding.compared_role_mut() {
            role.marks.clear();
        }
        self.follow_rows();
        context.notify();
    }

    /// Returns where the differences are in the vertical scroll bar, which shows `visible` rows and whose track is `track` high, and how
    /// thick the border of each is (COMPARE-039).
    pub(crate) fn difference_marks(&self, model: &EditorModel, (visible, track): (usize, f32), theme: &Theme) -> (Rc<[Range<f32>]>, f32) {
        let border = theme.metrics.comparison_scroll_mark_border.get();
        let Some(role) = self.embedding.compared_role() else { return (Rc::from([]), border) };
        let layout = ScrollBarLayout { rows: self.scrolled_height(), visible, track, minimum: theme.metrics.comparison_scroll_mark_height.get() };
        (role.marks.places(model.version(), model.outlining().display_map(), self.hint_height, layout), border)
    }

    /// Shows the lines that the summary of a comparison folds around `line`, when it is one of them, and returns whether it was (COMPARE-055).
    pub(crate) fn open_folded_lines(&mut self, line: LineIndex, context: &mut Context<'_, Self>) -> bool {
        let was_folded = self.model_mut().is_ok_and(|model| model.show_folded_lines(line));
        if was_folded {
            self.reveal_caret();
            self.restart_caret_blink(context);
            context.notify();
        }
        was_folded
    }

    /// Returns the line that stays where it is, and how far below the top of the view its row is.
    pub(crate) fn line_to_keep(&self) -> Option<(LineIndex, f32)> {
        let model = self.model()?;
        let display = model.outlining().display_map();
        let is_caret_kept = !self.rests_in_comparison() && self.is_caret_row_in_view();
        let line = if is_caret_kept { model.caret_line() } else { display.line_of_row(self.row_at_top()) };
        Some((line, self.offset_of_row(display.row_of_line(line)) - self.scroll_top))
    }
}

/// One change, worked out for a document and for the second view of it in a comparison, which each have a model of their own.
#[derive(Debug)]
pub(crate) struct ChangeInBoth {
    /// The change of the document.
    pub(crate) in_document: PreparedChange,
    /// The change of the view.
    pub(crate) in_view: PreparedChange,
}

/// Lets the editors of the two texts of a comparison know each other, so that they can be drawn as one.
pub(crate) fn join_editors(left: &Entity<EditorView>, right: &Entity<EditorView>, app: &mut App) {
    for (editor, other) in [(left, right), (right, left)] {
        let other = other.downgrade();
        editor.update(app, |view, _| {
            if let Some(role) = view.embedding.compared_role_mut() {
                role.other = Some(other);
            }
        });
    }
}
