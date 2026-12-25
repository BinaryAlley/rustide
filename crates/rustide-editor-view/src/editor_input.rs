//! The editor's platform text input: typing, and text an input method composes (EDITOR-064).

use std::{borrow::Cow, ops::Range};

use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window, point, px, size};
use rustide_commands::CommandArguments;
use rustide_editor::{EditorModel, Selection, Selections, visual_column};
use rustide_text::ByteOffset;

use crate::{
    EditorView,
    editor_commands::{CaretAction, EditorAction},
    editor_geometry::to_float,
    editor_view::report,
};

impl EditorView {
    /// Types `text` over the UTF-16 range `range`, or over the composed text or the selection when there is no
    /// range. When `should_mark` is set, the typed text stays marked as composing.
    fn type_text(&mut self, range: Option<Range<usize>>, text: &str, should_mark: bool, context: &mut Context<'_, Self>) {
        let Some(snapshot) = self.model().map(EditorModel::snapshot) else { return };
        let composed = self.marked.clone().filter(|_| range.is_none());
        let typed = match &composed {
            Some(several) if !several.is_single() => self.replace_composed(several, text, should_mark, context),
            Some(_) | None => {
                let replaced = range.map(|units| snapshot.offset_of_utf16(units.start)..snapshot.offset_of_utf16(units.end)).or_else(|| {
                    let only = composed?.primary().range();
                    Some(if should_mark { only } else { self.replaced_by_finished_text(only, text) })
                });
                self.type_over(replaced, text, should_mark, context)
            }
        };
        match typed {
            Ok(()) => self.marked = self.model().filter(|_| should_mark && !text.is_empty()).map(|model| before_carets(model, text)),
            Err(message) => report(context, message),
        }
    }

    /// Types `text` over `replaced`, or over what is selected when there is nothing to replace.
    ///
    /// # Errors
    ///
    /// Returns why the text could not be typed.
    fn type_over(&mut self, replaced: Option<Range<ByteOffset>>, text: &str, is_composing: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        if let Some(replaced) = replaced {
            let arguments = CommandArguments::default().with("anchor", replaced.start.get().to_string()).with("head", replaced.end.get().to_string());
            self.run_action(EditorAction::Caret(CaretAction::SetSelection), &arguments, context)?;
        }
        self.type_from_platform(text, is_composing, context)
    }
}

impl EntityInputHandler for EditorView {
    fn text_for_range(&mut self, range: Range<usize>, adjusted: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<'_, Self>) -> Option<String> {
        let snapshot = self.model()?.snapshot();
        let start = snapshot.offset_of_utf16(range.start);
        let end = snapshot.offset_of_utf16(range.end).max(start);
        *adjusted = Some(snapshot.utf16_of(start)..snapshot.utf16_of(end));
        snapshot.text_in(start..end).ok().map(Cow::into_owned)
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<'_, Self>) -> Option<UTF16Selection> {
        let model = self.model()?;
        let snapshot = model.snapshot();
        let selection = model.selection();
        Some(UTF16Selection { range: snapshot.utf16_of(selection.start())..snapshot.utf16_of(selection.end()), reversed: selection.head < selection.anchor })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<'_, Self>) -> Option<Range<usize>> {
        let snapshot = self.model()?.snapshot();
        let marked = self.marked.as_ref()?.primary().range();
        Some(snapshot.utf16_of(marked.start)..snapshot.utf16_of(marked.end))
    }

    fn unmark_text(&mut self, _: &mut Window, context: &mut Context<'_, Self>) {
        self.marked = None;
        // The edits of a committed item may wait for this (COMPLETION-185).
        context.notify();
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _: &mut Window, context: &mut Context<'_, Self>) {
        self.type_text(range, text, false, context);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        _: &mut Window,
        context: &mut Context<'_, Self>,
    ) {
        self.type_text(range, new_text, true, context);
        if let (Some(marked), Some(selected), Some(snapshot)) = (self.marked.clone(), new_selected_range, self.model().map(EditorModel::snapshot)) {
            let (start, end) = (marked.primary().start(), marked.primary().end());
            let base = snapshot.utf16_of(start);
            let place_in_text = |units: usize| snapshot.offset_of_utf16(base.saturating_add(units)).min(end).get().saturating_sub(start.get());
            let (anchor, head) = (place_in_text(selected.start), place_in_text(selected.end));
            // Every caret has the same text, so what is selected of it is at the same places.
            let selections = marked.all().map(|composed| {
                let at = |place: usize| ByteOffset::new(composed.start().get().saturating_add(place));
                Selection::new(at(anchor), at(head))
            });
            let selections = Selections::from_selections(selections, marked.primary_index());
            if let Ok(model) = self.model_mut() {
                model.set_selections(&selections);
            }
        }
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<Bounds<Pixels>> {
        let (model, geometry) = (self.model()?, self.geometry?);
        let snapshot = model.snapshot();
        let offset = snapshot.offset_of_utf16(range_utf16.start);
        let row = model.outlining().display_map().row_of_line(snapshot.line_of(offset));
        let left = geometry.x_of_column(to_float(visual_column(&snapshot, offset, model.settings().column_layout())), self.scroll_left);
        let top = self.y_of_row(&geometry, row);
        Some(Bounds::new(
            point(element_bounds.origin.x + px(left), element_bounds.origin.y + px(top)),
            size(px(geometry.character_width), px(geometry.line_height)),
        ))
    }

    fn character_index_for_point(&mut self, position: Point<Pixels>, _: &mut Window, _: &mut Context<'_, Self>) -> Option<usize> {
        let offset = self.offset_at(position)?;
        Some(self.model()?.snapshot().utf16_of(offset))
    }
}

/// Returns where `text` is that was just typed at every caret of `model`: directly before each. What typing puts in besides, such as the indentation of an
/// empty line, comes before it (EDITOR-131).
fn before_carets(model: &EditorModel, text: &str) -> Selections {
    let length = model.line_ending().apply_to(text).len();
    let typed = model.selections().all().map(|selection| {
        let end = selection.start();
        Selection::new(ByteOffset::new(end.get().saturating_sub(length)), end)
    });
    Selections::from_selections(typed, model.selections().primary_index())
}
