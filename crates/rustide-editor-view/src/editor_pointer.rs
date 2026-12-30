//! The editor's mouse handling: placing the caret, selecting by dragging, clicking outlining glyphs, the scroll bars
//! and the wheel (EDITOR-014, EDITOR-040, EDITOR-044, EDITOR-059 to EDITOR-062, EDITOR-096, EDITOR-104, EDITOR-137, EDITOR-138).

use gpui::{App, Axis, Bounds, Context, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, Window, point, px};
use rustide_commands::CommandArguments;
use rustide_editor::{EditorModel, Selection, ZoomLevel};
use rustide_text::{ByteOffset, LineIndex};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, ScrollDirection, ScrollTrack};

use crate::{
    EditorView, TextInTabLook,
    editor_commands::{CaretAction, EditAction, EditorAction, OutliningAction, ViewAction},
    editor_geometry::{EditorArea, columns_for_thumb, horizontal_thumb, scroll_for_thumb, to_count, to_float, vertical_thumb},
    editor_navigation::NavigationReport,
    editor_view::{PointerDrag, report},
    followed_settings::EditorSwitch,
    held_track::HeldTrack,
    horizontal_scroll_bar::HeldThumb,
    peek_definition::PEEK_DEFINITION,
    symbol_navigation::GO_TO_DEFINITION,
};

/// How many rows of pixel scrolling, as touchpads send, make one notch of Ctrl+wheel zoom.
const PIXEL_ROWS_PER_NOTCH: f32 = 3.0;

impl EditorView {
    /// Handles a press of the left button.
    pub(crate) fn pointer_down(&mut self, event: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        window.focus(&self.focus_handle, context);
        self.take_keyboard(context);
        let (Some(geometry), Some(bounds)) = (self.geometry, self.text_bounds.get()) else { return };
        let local_x = f32::from(event.position.x - bounds.origin.x);
        if local_x >= f32::from(bounds.size.width) {
            if self.look_in_tab.as_ref().is_none_or(TextInTabLook::draws_scroll_bar) {
                self.scroll_bar_down(event.position, context);
            }
            context.notify();
            return;
        }
        if self.is_on_hint(event.position) && !self.is_on_unused_hint(event.position, window, context) {
            self.press_hint(event.position, window, context);
            return;
        }
        let Some(line) = self.line_at(event.position) else { return };
        if self.model().is_some_and(|model| model.outlining().display_map().folded_at(line).is_some()) {
            if let Err(message) = self.open_row_of_folded_lines(line, context) {
                report(context, message);
            }
            return;
        }
        let result = match geometry.area_at(local_x) {
            EditorArea::InheritanceMargin => Ok(()),
            EditorArea::Outlining => self.click_outlining(line, context),
            EditorArea::SelectionMargin | EditorArea::Numbers => {
                self.drag = Some(PointerDrag::Lines(line));
                self.select_lines(line, line, context)
            }
            EditorArea::Text => {
                if self.press_selected_text(event, context) {
                    Ok(())
                } else if Self::is_go_to_definition_click(event.modifiers, context) && self.language_document().is_some() {
                    self.click_to_definition(event.position, context)
                } else {
                    self.click_count = self.click_count.saturating_add(1);
                    self.click_text(event, context)
                }
            }
        };
        if let Err(message) = result {
            report(context, message);
        }
    }

    /// Clicks the text at `position` with the modifier key that goes to a definition (GODEF-007): places the caret there, as every click does, and runs
    /// Go To Definition for the user, or Peek Definition while the click peeks (PEEK-014), as the key of the command does (AGENTS.md rule 22).
    pub(crate) fn click_to_definition(&mut self, position: Point<Pixels>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(offset) = self.offset_at(position) else { return Ok(()) };
        self.set_selection(Selection::caret(offset), context)?;
        let command = if Self::peeks_on_click(context) { PEEK_DEFINITION } else { GO_TO_DEFINITION };
        // A path names the editor of a document. An editor inside another one has the keyboard since this press, which is where the command looks without a
        // path.
        let arguments = if self.embedding.is_inside() {
            CommandArguments::default()
        } else {
            CommandArguments::default().with("path", self.file_path().to_string_lossy().into_owned())
        };
        // The command updates this editor, which is already being updated while its mouse listener runs, so it runs right after.
        context.defer(move |app| {
            let outcome = CommandDispatcher::run(command, &arguments, app);
            tracing::debug!(%command, ?outcome, "a name was clicked with the modifier key that goes to its definition");
        });
        Ok(())
    }

    /// Handles the pointer moving: extends a drag.
    pub(crate) fn pointer_moved(&mut self, event: &MouseMoveEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        if event.pressed_button.is_none() && matches!(self.drag, Some(PointerDrag::Arrow(_) | PointerDrag::Track(_))) {
            // The button was released where the window did not hear of it.
            self.drag = None;
            context.notify();
        }
        let Some(drag) = self.drag.filter(|_| event.pressed_button.is_some()) else { return };
        self.scroll_while_dragging(event.position);
        self.is_following_pointer = true;
        let result = match drag {
            PointerDrag::Text => self.extend_to(event.position, context),
            PointerDrag::Lines(anchor) => self.line_at(event.position).map_or(Ok(()), |line| self.select_lines(anchor, line, context)),
            PointerDrag::AddedCaret(anchor) => {
                self.offset_at(event.position).map_or(Ok(()), |offset| self.select(CaretAction::SetPrimarySelection, Selection::new(anchor, offset), context))
            }
            PointerDrag::Column(line, column) => self.cell_at(event.position).map_or(Ok(()), |head| self.select_column((line, column), head, context)),
            PointerDrag::Thumb(grab) => {
                self.move_thumb(event.position, grab, context);
                Ok(())
            }
            PointerDrag::HorizontalThumb(held) => {
                self.move_horizontal_thumb(event.position, held);
                Ok(())
            }
            PointerDrag::Arrow(held) => {
                self.follow_held_arrow(event.position, held);
                Ok(())
            }
            PointerDrag::Track(held) => {
                self.follow_held_track(event.position, held);
                Ok(())
            }
        };
        self.is_following_pointer = false;
        if let Err(message) = result {
            report(context, message);
        }
        context.notify();
    }

    /// Handles a release of a button: ends a drag.
    pub(crate) fn pointer_up(&mut self, _: &MouseUpEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        if self.drag.take().is_some() {
            context.notify();
        }
    }

    /// Handles the wheel: scrolls, or with Ctrl zooms (EDITOR-040, EDITOR-044).
    pub(crate) fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        let Some(geometry) = self.geometry else { return };
        if event.modifiers.control {
            let notches = match event.delta {
                ScrollDelta::Lines(lines) if lines.y > 0.0 => 1.0,
                ScrollDelta::Lines(lines) if lines.y < 0.0 => -1.0,
                ScrollDelta::Lines(_) => 0.0,
                ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / (geometry.line_height * PIXEL_ROWS_PER_NOTCH),
            };
            self.zoom_by_wheel(notches, context);
            return;
        }
        let (rows, columns) = self.followed_settings.scrolling.distance(event, geometry.line_height, geometry.character_width);
        self.scroll_to(self.scroll_top + rows, self.scroll_left + columns);
        context.notify();
    }

    /// Zooms by `notches` of the wheel, 10 percentage points each, through the command automation runs (EDITOR-044).
    /// Parts of a notch, as touchpads send, add up until they make a whole one.
    fn zoom_by_wheel(&mut self, notches: f32, context: &mut Context<'_, Self>) {
        self.wheel_zoom_notches += notches;
        let whole = self.wheel_zoom_notches.trunc();
        if whole == 0.0 {
            return;
        }
        self.wheel_zoom_notches -= whole;
        let Some(zoom) = self.model().map(EditorModel::zoom) else { return };
        let steps = i16::try_from(to_count(whole.abs())).unwrap_or(i16::MAX);
        let points = steps.saturating_mul(ZoomLevel::WHEEL_STEP);
        let stepped = zoom.stepped(if whole < 0.0 { points.saturating_neg() } else { points });
        let arguments = CommandArguments::default().with("percent", stepped.get().to_string());
        if let Err(message) = self.run_action(EditorAction::View(ViewAction::SetZoom), &arguments, context) {
            report(context, message);
        }
    }

    /// Clicks the row for folded lines, of which `line` is the first: puts the caret there and shows them, as Enter in that row does (COMPARE-055).
    fn open_row_of_folded_lines(&mut self, line: LineIndex, context: &mut Context<'_, Self>) -> Result<(), String> {
        let start = self.model().and_then(|model| model.snapshot().line_start(line)).unwrap_or_default();
        self.set_selection(Selection::caret(start), context)?;
        self.run_action(EditorAction::Edit(EditAction::NewLine), &CommandArguments::default(), context)
    }

    /// Clicks the outlining margin on `line`: collapses or expands the region whose glyph is there, if any.
    fn click_outlining(&mut self, line: LineIndex, context: &mut Context<'_, Self>) -> Result<(), String> {
        let has_glyph =
            self.model().is_some_and(|model| model.settings().should_show_outlining && model.outlining().region_at_header(line, &model.snapshot()).is_some());
        if !has_glyph {
            return Ok(());
        }
        let arguments = CommandArguments::default().with("line", line.get().saturating_add(1).to_string());
        self.run_action(EditorAction::Outlining(OutliningAction::ToggleAtLine), &arguments, context)
    }

    /// Clicks the text: places the caret, extends the selection with Shift, selects a word on a double click and a
    /// line on a triple click. Ctrl+Alt adds a caret (EDITOR-096); Alt or Ctrl+Shift starts a column rectangle, and
    /// Shift+Alt extends the one under way from its anchor (EDITOR-104).
    fn click_text(&mut self, event: &MouseDownEvent, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(offset) = self.offset_at(event.position) else { return Ok(()) };
        let modifiers = event.modifiers;
        if modifiers.alt && modifiers.control {
            self.drag = Some(PointerDrag::AddedCaret(offset));
            return self.select(CaretAction::AddSelection, Selection::caret(offset), context);
        }
        let is_column = (modifiers.alt && !modifiers.control) || (modifiers.control && modifiers.shift && !modifiers.alt);
        if is_column && let Some(cell) = self.cell_at(event.position) {
            let extends = modifiers.shift && modifiers.alt;
            let primary_anchor = self.model().and_then(|model| {
                let (line, column) = self.cell_of(model.selection().anchor)?;
                Some((line, column.saturating_add(model.selections().primary_virtual_space().anchor)))
            });
            let anchor = if extends { primary_anchor.unwrap_or(cell) } else { cell };
            self.drag = Some(PointerDrag::Column(anchor.0, anchor.1));
            return self.select_column(anchor, cell, context);
        }
        self.drag = Some(PointerDrag::Text);
        let anchor = match (event.click_count, event.modifiers.shift) {
            (2, _) => return self.select_word(event.position, offset, context),
            (count, _) if count >= 3 => return self.select_with(context, |model| model.select_line_at(offset)),
            (_, true) => self.model().map_or(offset, |model| model.selection().anchor),
            (_, false) => offset,
        };
        self.set_selection(Selection::new(anchor, offset), context)
    }

    /// Selects the word at `offset`, the place in the text nearest to `position`, or with the setting for it the part of the name whose character is under the
    /// pointer (EDITOR-060).
    fn select_word(&mut self, position: Point<Pixels>, offset: ByteOffset, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.followed_settings.is_on(EditorSwitch::SelectSubwordOnDoubleClick) {
            return self.select_with(context, |model| model.select_word_at(offset));
        }
        // The place nearest to the right half of a character is behind it, which can be in the next part.
        let half_character = px(self.geometry.map_or(0.0, |geometry| geometry.character_width / 2.0));
        let pointed = self.offset_at(point(position.x - half_character, position.y)).unwrap_or(offset);
        self.select_with(context, |model| model.select_word_part_at(pointed))
    }

    /// Extends the selection to the text at `position`.
    fn extend_to(&mut self, position: Point<Pixels>, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.extend_into_other_text(position, context) {
            return Ok(());
        }
        let (Some(offset), Some(anchor)) = (self.offset_at(position), self.model().map(|model| model.selection().anchor)) else { return Ok(()) };
        self.set_selection(Selection::new(anchor, offset), context)
    }

    /// Selects the lines from `anchor` to `line`, whole, with their line breaks (EDITOR-009).
    fn select_lines(&mut self, anchor: LineIndex, line: LineIndex, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(snapshot) = self.model().map(EditorModel::snapshot) else { return Ok(()) };
        let start_of = |target: LineIndex| snapshot.line_start(target).unwrap_or_else(|| snapshot.length());
        let after = |target: LineIndex| snapshot.line_start(LineIndex::new(target.get().saturating_add(1))).unwrap_or_else(|| snapshot.length());
        let selection = if line >= anchor { Selection::new(start_of(anchor), after(line)) } else { Selection::new(after(anchor), start_of(line)) };
        self.set_selection(selection, context)
    }

    /// Selects `selection` through the same action automation runs.
    pub(crate) fn set_selection(&mut self, selection: Selection, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.select(CaretAction::SetSelection, selection, context)
    }

    /// Runs `action`, one of the actions that take an anchor and a head, with `selection`'s.
    fn select(&mut self, action: CaretAction, selection: Selection, context: &mut Context<'_, Self>) -> Result<(), String> {
        let arguments = CommandArguments::default().with("anchor", selection.anchor.get().to_string()).with("head", selection.head.get().to_string());
        self.run_action(EditorAction::Caret(action), &arguments, context)
    }

    /// Selects the column rectangle from `anchor` to `head`, each a line and a visual column, through the same action
    /// automation runs (EDITOR-104).
    fn select_column(&mut self, anchor: (LineIndex, usize), head: (LineIndex, usize), context: &mut Context<'_, Self>) -> Result<(), String> {
        let one_based = |number: usize| number.saturating_add(1).to_string();
        let arguments = CommandArguments::default()
            .with("anchorLine", one_based(anchor.0.get()))
            .with("anchorColumn", one_based(anchor.1))
            .with("headLine", one_based(head.0.get()))
            .with("headColumn", one_based(head.1));
        self.run_action(EditorAction::Caret(CaretAction::ColumnRectangle), &arguments, context)
    }

    /// Selects what `select` picks in the model, such as the word or the line at the pointer.
    fn select_with(&mut self, context: &mut Context<'_, Self>, select: impl FnOnce(&mut EditorModel)) -> Result<(), String> {
        select(self.model_mut()?);
        self.follow_navigation(NavigationReport::MovementsAndEdits, context);
        self.restart_caret_blink(context);
        context.notify();
        Ok(())
    }

    /// Scrolls a row when a drag goes above or below the text area.
    fn scroll_while_dragging(&mut self, position: Point<Pixels>) {
        let Some(bounds) = self.text_bounds.get() else { return };
        if matches!(self.drag, Some(PointerDrag::Thumb(_) | PointerDrag::HorizontalThumb(_) | PointerDrag::Arrow(_) | PointerDrag::Track(_))) {
            return;
        }
        if position.y < bounds.top() {
            self.scroll_to(self.scroll_top - 1.0, self.scroll_left);
        } else if position.y > bounds.bottom() {
            self.scroll_to(self.scroll_top + 1.0, self.scroll_left);
        }
    }

    /// Presses the vertical scroll bar at `position`: grabs the thumb, or pages toward the press. The arrows take the presses beside the track themselves.
    fn scroll_bar_down(&mut self, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        let Some(bounds) = self.text_bounds.get() else { return };
        let rows = self.scrolled_height();
        let track = self.vertical_track(bounds, context);
        let visible = self.page_rows().saturating_add(1);
        let (thumb_top, thumb_height) = vertical_thumb(self.scroll_top, rows, visible, track.length);
        let local_y = f32::from(position.y - bounds.origin.y) - track.start;
        if local_y < 0.0 || local_y >= track.length {
            return;
        }
        if local_y >= thumb_top && local_y <= thumb_top + thumb_height {
            self.drag = Some(PointerDrag::Thumb(local_y - thumb_top));
        } else {
            let direction = if local_y < thumb_top { ScrollDirection::Back } else { ScrollDirection::Onward };
            let start = f32::from(bounds.origin.y) + track.start;
            self.press_scroll_track(HeldTrack { axis: Axis::Vertical, direction, start, length: track.length, pointer: local_y }, context);
        }
    }

    /// Moves the thumb, held `grab` below its top, to follow the pointer at `position`.
    fn move_thumb(&mut self, position: Point<Pixels>, grab: f32, app: &App) {
        let Some(bounds) = self.text_bounds.get() else { return };
        let rows = self.scrolled_height();
        let visible = self.page_rows().saturating_add(1);
        let track = self.vertical_track(bounds, app);
        let thumb_top = f32::from(position.y - bounds.origin.y) - track.start - grab;
        let top = scroll_for_thumb(thumb_top, rows, visible, track.length);
        self.scroll_to(top, self.scroll_left);
    }

    /// Returns the track of the vertical scroll bar beside the text area at `bounds`.
    fn vertical_track(&self, bounds: Bounds<Pixels>, app: &App) -> ScrollTrack {
        self.vertical_arrows(&ActiveTheme::of(app).metrics, app).track(f32::from(bounds.size.height))
    }

    /// Returns how many columns the whole horizontal scroll bar stands for, and how many of them are in view.
    pub(crate) fn scrolled_columns(&self, model: &EditorModel) -> (f32, f32) {
        let shown = to_float(self.shown_columns().unwrap_or(1));
        // One column more than the widest line has, for the caret at its end, so that going there changes nothing.
        let of_text = || to_float(model.widest_columns().saturating_add(1)).max(self.scroll_left + shown);
        (self.held_horizontal_thumb().map_or_else(of_text, |held| held.columns), shown)
    }

    /// Returns the thumb of the horizontal scroll bar while it is dragged in the pane that the editor's own fields are about.
    pub(crate) fn held_horizontal_thumb(&self) -> Option<HeldThumb> {
        let Some(PointerDrag::HorizontalThumb(held)) = self.drag else { return None };
        self.holds_focused_pane().then_some(held)
    }

    /// Presses the track of the horizontal scroll bar, which is at `track_place`, at `position`: grabs the thumb, or pages toward the press (EDITOR-137).
    pub(crate) fn horizontal_scroll_bar_down(
        &mut self,
        position: Point<Pixels>,
        track_place: Bounds<Pixels>,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) {
        window.focus(&self.focus_handle, context);
        self.take_keyboard(context);
        let Some((columns, shown)) = self.model().map(|model| self.scrolled_columns(model)) else { return };
        let track = f32::from(track_place.size.width);
        let (thumb_left, thumb_width) = horizontal_thumb(self.scroll_left, columns, shown, track);
        let local_x = f32::from(position.x - track_place.left());
        if local_x >= thumb_left && local_x <= thumb_left + thumb_width {
            self.drag = Some(PointerDrag::HorizontalThumb(HeldThumb { grab: local_x - thumb_left, columns, track_left: track_place.left(), track }));
        } else {
            let direction = if local_x < thumb_left { ScrollDirection::Back } else { ScrollDirection::Onward };
            let start = f32::from(track_place.left());
            self.press_scroll_track(HeldTrack { axis: Axis::Horizontal, direction, start, length: track, pointer: local_x }, context);
        }
        context.notify();
    }

    /// Moves the thumb of the horizontal scroll bar, which is `held`, to follow the pointer at `position`.
    fn move_horizontal_thumb(&mut self, position: Point<Pixels>, held: HeldThumb) {
        let shown = to_float(self.shown_columns().unwrap_or(1));
        let thumb_left = f32::from(position.x - held.track_left) - held.grab;
        self.scroll_to(self.scroll_top, columns_for_thumb(thumb_left, held.columns, shown, held.track));
    }

    /// Returns whether a reference hint is at `position`, where a press places no caret (REFHINT-006).
    pub(crate) fn is_on_hint(&self, position: Point<Pixels>) -> bool {
        let (Some(model), Some(geometry), Some(bounds)) = (self.model(), self.geometry, self.text_bounds.get()) else { return false };
        geometry.place_at(model.outlining().display_map(), f32::from(position.y - bounds.origin.y), self.scroll_top).is_in_hint
    }
}
