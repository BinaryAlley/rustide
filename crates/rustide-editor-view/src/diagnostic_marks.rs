//! The marks of errors, warnings and messages in the vertical scroll bar (DIAG-060).

use std::{cell::RefCell, cmp::Reverse, rc::Rc, sync::Arc};

use gpui::{Bounds, Pixels, Point, Window, fill, point, px, size};
use rustide_editor::{DisplayMap, EditorModel};
use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics};
use rustide_text::{ByteOffset, LineIndex};
use rustide_theme::{ThemeColor, ThemeColors};
use rustide_user_interface::to_color;

use crate::{
    change_tracking::ScrollBarLayout,
    editor_geometry::{mark_top, to_float},
};

/// The mark of a diagnostic in the scroll bar, in pixels from the top of the bar between its arrows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DiagnosticMark {
    /// How bad it is, which decides the color.
    severity: DiagnosticSeverity,
    /// The top edge.
    top: f32,
    /// The height: that of the marks of all its lines together.
    height: f32,
}

/// What the marks were worked out for.
#[derive(Debug)]
struct MarksPlace {
    /// The diagnostics. An edit that moves one of them makes others of them.
    found: Arc<DocumentDiagnostics>,
    /// The lines shown as which rows.
    display: DisplayMap,
    /// The rows, the height of the bar and the height of a mark.
    layout: ScrollBarLayout,
}

/// The marks in one scroll bar as they were worked out last, and what for, so that they are not found again for every frame. Each pane of a split editor has
/// its own, because its scroll bar has its own height.
#[derive(Debug, Default)]
pub(crate) struct DiagnosticMarks(RefCell<Option<(MarksPlace, Rc<[DiagnosticMark]>)>>);

impl DiagnosticMarks {
    /// Returns the marks of the diagnostics of `model` in the order in which they are painted, so that a line with several shows the worst.
    pub(crate) fn of(&self, model: &EditorModel, layout: ScrollBarLayout) -> Rc<[DiagnosticMark]> {
        let Some(found) = model.shared_diagnostics() else { return Rc::from([]) };
        let display = model.outlining().display_map();
        let is_current = |place: &MarksPlace| Arc::ptr_eq(&place.found, &found) && place.layout == layout && place.display == *display;
        if let Some((_, marks)) = self.0.borrow().as_ref().filter(|(place, _)| is_current(place)) {
            return Rc::clone(marks);
        }
        let marks = marks_of(&found.diagnostics, model, layout);
        self.0.replace(Some((MarksPlace { found, display: display.clone(), layout }, Rc::clone(&marks))));
        marks
    }
}

/// Returns the marks of `diagnostics`, those of `model`, the worst last.
fn marks_of(diagnostics: &[Diagnostic], model: &EditorModel, layout: ScrollBarLayout) -> Rc<[DiagnosticMark]> {
    let (snapshot, display) = (model.snapshot(), model.outlining().display_map());
    let top_of = |line: LineIndex| mark_top(to_float(display.row_of_line(line).get()), layout.rows, layout.visible, layout.track, layout.minimum);
    let mut worst_last: Vec<&Diagnostic> = diagnostics.iter().collect();
    worst_last.sort_by_key(|diagnostic| Reverse(diagnostic.severity));
    let marks = worst_last.into_iter().map(|diagnostic| {
        // The line break that a diagnostic may end with is part of the line before it.
        let last = ByteOffset::new(diagnostic.range.end.get().saturating_sub(1)).max(diagnostic.range.start);
        let (top, last_top) = (top_of(snapshot.line_of(diagnostic.range.start)), top_of(snapshot.line_of(last)));
        DiagnosticMark { severity: diagnostic.severity, top, height: last_top - top + layout.minimum }
    });
    marks.collect()
}

/// Paints `marks`, `width` wide, at the right edge of the scroll bar, whose part between the arrows has its top right corner at `corner`.
pub(crate) fn paint_diagnostic_marks(marks: &[DiagnosticMark], corner: Point<Pixels>, width: f32, colors: &ThemeColors, window: &mut Window) {
    for mark in marks {
        let origin = point(corner.x - px(width), corner.y + px(mark.top));
        window.paint_quad(fill(Bounds::new(origin, size(px(width), px(mark.height))), to_color(color_of(mark.severity, colors))));
    }
}

/// Returns the color of the marks of `severity`: that of its lines, but for messages.
const fn color_of(severity: DiagnosticSeverity, colors: &ThemeColors) -> ThemeColor {
    match severity {
        DiagnosticSeverity::Error => colors.error_line,
        DiagnosticSeverity::Warning => colors.warning_line,
        DiagnosticSeverity::Message => colors.scroll_bar_message_mark,
    }
}

#[cfg(test)]
#[path = "../tests/unit/diagnostic_marks.rs"]
mod tests;
