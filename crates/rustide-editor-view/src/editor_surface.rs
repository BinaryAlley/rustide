//! The editor as a [`TextSurface`]: what features such as Quick Find read, mark and show in it.

use std::{ops::Range, sync::Arc};

use gpui::{Context, Entity, Window};
use rustide_editor::{EditorModel, Selection, StructureProvider, TextMarks, ZoomLevel};
use rustide_text::{Bias, ByteOffset, LineIndex, TextSnapshot, TextVersion};
use rustide_user_interface::{CornerBox, HintedDeclaration, MarkNote, MarkWords, ScrollPlace, TextMarkKind, TextSurface, TextSurfaceFocus, TypingReceiver};

use crate::{
    EditorView,
    editor_navigation::{NavigationReport, expand_regions_hiding},
    editor_view::PlaceToShow,
};

impl EditorView {
    /// Gives the focus to what was to get it with the next drawing, which is this one.
    pub(crate) fn take_wanted_focus(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let target = match self.wanted_focus.take() {
            Some(TextSurfaceFocus::Text) => Some(self.focus_handle.clone()),
            Some(TextSurfaceFocus::CornerBox) => self.corner.corner_box().map(|corner_box| corner_box.focus_handle.clone()),
            None => None,
        };
        if let Some(handle) = target {
            // What is around the editor was drawn without it already, and is drawn again afterwards.
            window.defer(context, move |deferred_window, app| deferred_window.focus(&handle, app));
        }
    }

    /// Scrolls to show `range`, at once or as soon as that is possible.
    fn show_text(&mut self, range: Range<ByteOffset>) {
        if let Some(version) = self.model().map(EditorModel::version) {
            self.show_place(PlaceToShow::Range(range, version));
        }
    }
}

impl TextSurface for EditorView {
    fn text_snapshot(&self) -> Option<TextSnapshot> {
        self.model().map(EditorModel::snapshot)
    }

    fn map_offset(&self, offset: ByteOffset, version: TextVersion, bias: Bias) -> Option<ByteOffset> {
        self.model()?.map_offset(offset, version, bias).ok()
    }

    fn selected_range(&self) -> Option<Range<ByteOffset>> {
        Some(self.model()?.selection().range())
    }

    fn caret(&self) -> Option<ByteOffset> {
        Some(self.model()?.selection().head)
    }

    fn selected_rectangle(&self) -> Option<Vec<Range<ByteOffset>>> {
        self.model()?.selected_rectangle()
    }

    fn caret_count(&self) -> usize {
        self.model().map_or(1, |model| model.selections().all().count())
    }

    fn click_count(&self) -> u64 {
        self.click_count
    }

    fn structure_provider(&self) -> Option<Arc<dyn StructureProvider>> {
        self.structure_provider.clone()
    }

    fn visible_range(&self) -> Option<Range<ByteOffset>> {
        let model = self.model()?;
        (self.geometry.is_some() && self.text_bounds.get().is_some()).then(|| self.lines_in_view(model, &model.snapshot()))
    }

    fn zoom(&self) -> ZoomLevel {
        self.model().map_or_default(EditorModel::zoom)
    }

    fn select_range(&mut self, range: Range<ByteOffset>, context: &mut Context<'_, Self>) {
        let Ok(model) = self.model_mut() else { return };
        for end in [range.start, range.end] {
            expand_regions_hiding(model, end);
        }
        model.set_selection(Selection::new(range.start, range.end));
        self.show_text(range);
        self.follow_highlights(context);
        self.follow_navigation(NavigationReport::MovementsAndEdits, context);
        self.restart_caret_blink(context);
        context.notify();
    }

    fn show_range(&mut self, range: Range<ByteOffset>, context: &mut Context<'_, Self>) {
        self.show_text(range);
        context.notify();
    }

    fn scroll_place(&self) -> ScrollPlace {
        ScrollPlace::new(self.scroll_top, self.scroll_left)
    }

    fn scroll_to_place(&mut self, place: ScrollPlace, context: &mut Context<'_, Self>) {
        self.scroll_to(place.rows(), place.columns());
        context.notify();
    }

    fn set_marks(&mut self, kind: &'static TextMarkKind, marks: Option<TextMarks>, context: &mut Context<'_, Self>) {
        self.marks.set(kind, marks);
        self.follow_selected_text(context);
        context.notify();
    }

    fn set_mark_words(&mut self, kind: &'static TextMarkKind, words: Option<MarkWords>, context: &mut Context<'_, Self>) {
        self.marks.set_words(kind, words);
        context.notify();
    }

    fn set_mark_note(&mut self, kind: &'static TextMarkKind, note: Option<MarkNote>, context: &mut Context<'_, Self>) {
        self.marks.set_note(kind, note);
        context.notify();
    }

    fn set_searched_area(&mut self, area: Option<TextMarks>, context: &mut Context<'_, Self>) {
        self.marks.set_area(area);
        context.notify();
    }

    fn set_corner_box(&mut self, corner_box: Option<CornerBox>, context: &mut Context<'_, Self>) {
        self.corner.set(corner_box);
        context.notify();
    }

    fn set_typing_receiver(&mut self, receiver: Option<Entity<TypingReceiver>>, context: &mut Context<'_, Self>) {
        self.typing_receiver = receiver;
        context.notify();
    }

    fn hinted_declaration(&self, line: Option<LineIndex>) -> Result<HintedDeclaration, String> {
        self.member_with_hint(line)
    }

    fn open_hint_box(&mut self, line: LineIndex, part: &'static str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.want_hint_box(line, part, context)
    }

    fn focus(&mut self, target: TextSurfaceFocus, context: &mut Context<'_, Self>) {
        self.wanted_focus = Some(target);
        context.notify();
    }
}
