//! The text of a reference hint as a button: where it is, how it looks under the pointer, and what a press on it does (REFHINT-006).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, Font, Hitbox, HitboxBehavior, InteractiveElement as _, IntoElement as _, MouseMoveEvent, ParentElement as _,
    Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled as _, TextRun, Window, black, div, fill, point, px, size,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_editor::{ReferenceHint, ZoomLevel};
use rustide_language::ReferenceCount;
use rustide_text::LineIndex;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, CommandDispatcher, HintPart, TooltipView, to_color};

use crate::{
    EditorView,
    editor_geometry::to_float,
    editor_painter::EditorPaint,
    hint_box_frame::HintPlace,
    hint_layout::{HintLayout, HintTarget},
    reference_list::{SHOW_REFERENCES, SHOW_REFERENCES_KEY},
};

/// How thick the line below the text under the pointer is.
const UNDERLINE: f32 = 1.0;

/// Returns the font of the hints with its size at `zoom`.
pub(crate) fn hint_font(theme: &Theme, zoom: ZoomLevel) -> (Font, Pixels) {
    (gpui::font(theme.fonts.user_interface_family), px(theme.fonts.reference_hint_size.get() * zoom.factor()))
}

/// Returns how wide and high the glyphs in the line of a hint are at `zoom` (REFHINT-070).
pub(crate) fn hint_glyph(theme: &Theme, zoom: ZoomLevel) -> f32 {
    theme.metrics.reference_hint_glyph_size.get() * zoom.factor()
}

/// Returns how wide `text` is as a hint in `font`.
pub(crate) fn hint_width(text: &str, font: &(Font, Pixels), window: &Window) -> Pixels {
    let run = TextRun { len: text.len(), font: font.0.clone(), color: black(), background_color: None, underline: None, strikethrough: None };
    window.text_system().shape_line(SharedString::from(text.to_owned()), font.1, &[run], None).width
}

/// The places of the hints in the text of a pane, for the pointer.
pub(crate) struct HintHitboxes {
    /// The whole lines of the hints, which are no text to place the caret in.
    lines: Vec<Hitbox>,
    /// The texts of the hints that open a list.
    buttons: Vec<Hitbox>,
}

impl HintHitboxes {
    /// Creates those of the hints that `paint` paints in `text_part`, the part of the window with the text. `left` is the left edge of the whole text area.
    pub(crate) fn new(paint: &EditorPaint, left: Pixels, text_part: Bounds<Pixels>, window: &mut Window) -> Self {
        let height = px(paint.geometry.hint_height);
        let mut places = Self { lines: Vec::new(), buttons: Vec::new() };
        for hint in &paint.frame.hints {
            let top = text_part.top() + px(hint.top);
            let line = Bounds::new(point(text_part.left(), top), size(text_part.size.width, height));
            places.lines.push(window.insert_hitbox(line.intersect(&text_part), HitboxBehavior::Normal));
            for (target, place) in hint.layout(paint, window).buttons {
                if target != HintTarget::Count || hint.listed.is_some() {
                    let button = Bounds::new(point(left + px(hint.left + place.start), top), size(px(place.end - place.start), height));
                    places.buttons.push(window.insert_hitbox(button.intersect(&text_part), HitboxBehavior::Normal));
                }
            }
        }
        places
    }

    /// Gives the pointer its shape over the hints, underlines the button under it, and draws the text of `paint` again when it comes to a button or leaves one.
    pub(crate) fn paint(self, paint: &Rc<EditorPaint>, window: &mut Window) {
        for line in &self.lines {
            window.set_cursor_style(CursorStyle::Arrow, line);
        }
        for button in &self.buttons {
            window.set_cursor_style(CursorStyle::PointingHand, button);
        }
        let hovered = self.hovered(window);
        if let Some(button) = hovered.and_then(|index| self.buttons.get(index)) {
            let line = Bounds::new(point(button.bounds.left(), button.bounds.bottom() - px(UNDERLINE)), size(button.bounds.size.width, px(UNDERLINE)));
            window.paint_quad(fill(line, to_color(paint.colors.reference_hint_text)));
        }
        let view = paint.view.clone();
        window.on_mouse_event(move |_: &MouseMoveEvent, phase, event_window, app| {
            if phase.bubble() && self.hovered(event_window) != hovered {
                view.update(app, |_, context| context.notify());
            }
        });
    }

    /// Returns the position among the buttons of the one that the pointer is on.
    fn hovered(&self, window: &Window) -> Option<usize> {
        self.buttons.iter().position(|button| button.is_hovered(window))
    }
}

/// Returns `elements`, which stand at places from the left edge of the text on, cut off where the text of `paint` is, or `None` when there are none.
pub(crate) fn over_text(elements: Vec<AnyElement>, paint: &EditorPaint) -> Option<AnyElement> {
    let area = div().absolute().left(px(paint.geometry.text_left)).right(px(paint.scroll_bar.0)).top_0().bottom_0().overflow_hidden();
    (!elements.is_empty()).then(|| area.children(elements).into_any_element())
}

impl EditorView {
    /// Opens the list of the hint or the box of the part at `position`, if there is one that is a button, by the command for it (AGENTS.md rule 22). It runs
    /// after the current update.
    pub(crate) fn press_hint(&self, position: Point<Pixels>, window: &Window, context: &mut Context<'_, Self>) {
        let Some((line, command)) = self.hint_button_at(position, window, context) else { return };
        // As for an inheritance icon, a path names only the editor of a document.
        let named = CommandArguments::default().with("line", line.get().saturating_add(1).to_string());
        let named = if self.embedding.is_inside() { named } else { named.with("path", self.file_path().to_string_lossy().into_owned()) };
        context.defer(move |app| {
            let outcome = CommandDispatcher::run(command, &named, app);
            tracing::debug!(?outcome, "a reference hint was pressed");
        });
    }

    /// Returns whether the number of a hint is at `position` that says that nothing uses the declaration. A press there is one beside it (REFHINT-006).
    pub(crate) fn is_on_unused_hint(&self, position: Point<Pixels>, window: &Window, app: &App) -> bool {
        self.hint_target_at(position, window, app)
            .is_some_and(|(hint, target, _)| target == HintTarget::Count && hint.count.is_some() && !hint.has_references())
    }

    /// Returns what a person reads when the pointer rests on the number of a hint, over the text canvas and cut off where the text is (REFHINT-063).
    pub(crate) fn render_hint_tooltips(paint: &EditorPaint, window: &Window) -> Option<AnyElement> {
        let geometry = &paint.geometry;
        let buttons: Vec<AnyElement> = paint
            .frame
            .hints
            .iter()
            .enumerate()
            .filter_map(|(index, hint)| {
                let tooltip = hint_tooltip(hint.listed?);
                let place = hint.layout(paint, window).place_of(HintTarget::Count)?;
                let element = div()
                    .id(("editor-reference-hint", index))
                    .debug_selector(move || format!("editor-reference-hint-{index}"))
                    .absolute()
                    .left(px(hint.left + place.start - geometry.text_left))
                    .top(px(hint.top))
                    .w(px(place.end - place.start))
                    .h(px(geometry.hint_height))
                    .tooltip(TooltipView::builder(tooltip));
                Some(element.into_any_element())
            })
            .collect();
        over_text(buttons, paint)
    }

    /// Returns the line of the hint at `position` with the command of the button there. The number is none while there are no references to list.
    fn hint_button_at(&self, position: Point<Pixels>, window: &Window, app: &App) -> Option<(LineIndex, CommandId)> {
        let (hint, target, parts) = self.hint_target_at(position, window, app)?;
        let command = match target {
            HintTarget::Count => hint.has_references().then_some(SHOW_REFERENCES),
            HintTarget::Part(id) => parts.iter().find(|part| part.id == id).map(|part| part.command),
        };
        Some((hint.line, command?))
    }

    /// Returns the hint at `position` with what of its line is there, and the parts that features have for it.
    fn hint_target_at(&self, position: Point<Pixels>, window: &Window, app: &App) -> Option<(&ReferenceHint, HintTarget, Vec<HintPart>)> {
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let display = model.outlining().display_map();
        let place = geometry.place_at(display, f32::from(position.y - bounds.origin.y), self.scroll_top);
        let line = display.line_of_row(place.row);
        let hint = model.outlining().reference_hints().at_line(line).filter(|_| place.is_in_hint)?;
        let left = geometry.x_of_column(to_float(model.visual_column(hint.declaration.start)), self.scroll_left);
        let (parts, theme) = (self.parts_of_hint(model, hint, app), ActiveTheme::of(app));
        let layout = HintLayout::new(&hint.text(), &parts, &hint_font(&theme, model.zoom()), hint_glyph(&theme, model.zoom()), window);
        let target = layout.target_at(f32::from(position.x - bounds.origin.x) - left)?;
        Some((hint, target, parts))
    }

    /// Returns where in the window `target` of the line of `hint` is, or `None` before the text was drawn and when the line does not have it.
    pub(crate) fn hint_place(&self, hint: &ReferenceHint, target: HintTarget, window: &Window, app: &App) -> Option<HintPlace> {
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let (display, theme) = (model.outlining().display_map(), ActiveTheme::of(app));
        let parts = self.parts_of_hint(model, hint, app);
        let layout = HintLayout::new(&hint.text(), &parts, &hint_font(&theme, model.zoom()), hint_glyph(&theme, model.zoom()), window);
        let place = layout.place_of(target).or_else(|| layout.place_of(HintTarget::Count))?;
        let left = geometry.x_of_column(to_float(model.visual_column(hint.declaration.start)), self.scroll_left);
        let top = geometry.y_of_shown_row(display, display.row_of_line(hint.line), self.scroll_top) - geometry.hint_height;
        let origin = bounds.origin + point(px(left + place.start), px(top));
        let middle = origin.x + px((place.end - place.start) / 2.0);
        Some(HintPlace { left: origin.x, middle, top: origin.y, bottom: origin.y + px(geometry.hint_height) })
    }
}

/// Returns what the tooltip of a hint with `count` says: how many references there are, and the key that lists them (REFHINT-063).
fn hint_tooltip(count: ReferenceCount) -> String {
    match count {
        ReferenceCount { count, has_more: true } => format!("Used in more than {count} places. {SHOW_REFERENCES_KEY} lists them."),
        ReferenceCount { count: 1, has_more: false } => format!("Used in 1 place. {SHOW_REFERENCES_KEY} lists it."),
        ReferenceCount { count, has_more: false } => format!("Used in {count} places. {SHOW_REFERENCES_KEY} lists them."),
    }
}

#[cfg(test)]
#[path = "../tests/unit/reference_hint_button.rs"]
mod tests;
