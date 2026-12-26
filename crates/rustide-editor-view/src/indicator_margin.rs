//! The margin left of the line numbers as the pointer meets it: what a feature has registered as [`IndicatorMargin`] (BREAKPOINT-001, BREAKPOINT-010,
//! BREAKPOINT-015, BREAKPOINT-020).

use std::{path::Path, rc::Rc};

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled, Window, div, px,
};
use rustide_text::ComparedSide;
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{IndicatorMargin, icon_of_size};

use crate::{EditorView, editor_painter::EditorPaint};

impl EditorView {
    /// Returns an invisible element over the margin of each row in `paint`, which takes the pointer there. There are none in a file whose language does not say
    /// where a program can pause, and none while no feature has registered the margin.
    pub(crate) fn render_indicator_margin(&self, paint: &EditorPaint, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> Vec<AnyElement> {
        // The earlier text of a comparison has other lines than the file, whose places a feature would take them for.
        if self.compared_side() == Some(ComparedSide::Left) {
            return Vec::new();
        }
        let Some(margin) = IndicatorMargin::of(context) else { return Vec::new() };
        let is_shown = paint.geometry.has_indicator_margin() && self.structure_provider.as_ref().is_some_and(|provider| provider.knows_pause_places());
        if !is_shown {
            return Vec::new();
        }
        let path: Rc<Path> = Rc::from(self.file_path());
        let with_box = (margin.lines_with_box)(&path, context);
        let geometry = &paint.geometry;
        let side = theme.metrics.icon_size.get() * geometry.scale;
        let mut cells = Vec::with_capacity(paint.frame.rows.len());
        for row in paint.frame.rows.iter().filter(|row| !row.is_folded) {
            let Ok(line) = u32::try_from(row.number) else { continue };
            if line == 0 {
                continue;
            }
            let selector = format!("editor-indicator-margin-{line}");
            let group = SharedString::from(selector.clone());
            let cell = div()
                .id(("editor-indicator-margin", row.number))
                .debug_selector(move || selector)
                .group(group.clone())
                .absolute()
                .left(px(0.0))
                .top(px(row.top))
                .w(px(geometry.indicator_right))
                .h(px(geometry.line_height))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, context.listener(Self::pressed_in_margin(&margin, &path, line)))
                .on_mouse_down(MouseButton::Right, context.listener(Self::pressed_for_margin_menu(&margin, &path, line)));
            let cell = if with_box.contains(&line) {
                let (opened, shown_path) = (Rc::clone(&margin), Rc::clone(&path));
                cell.hoverable_tooltip(move |_, app| (opened.open_box)(&shown_path, line, app))
            } else {
                let pointed = icon_of_size(margin.pointed_icon, LogicalPixels::new(side), window);
                cell.child(div().invisible().group_hover(group, Styled::visible).child(pointed))
            };
            cells.push(cell.into_any_element());
        }
        cells
    }

    /// Returns what a press of the left button beside `line` does: it gives the editor the keyboard, and `margin` does the rest once this editor can be
    /// changed.
    fn pressed_in_margin(
        margin: &Rc<IndicatorMargin>,
        path: &Rc<Path>,
        line: u32,
    ) -> impl Fn(&mut Self, &MouseDownEvent, &mut Window, &mut Context<'_, Self>) + 'static {
        let (margin, path) = (Rc::clone(margin), Rc::clone(path));
        move |view, _, window, context| {
            context.stop_propagation();
            window.focus(&view.focus_handle, context);
            view.take_keyboard(context);
            let (pressed, pressed_path) = (Rc::clone(&margin), Rc::clone(&path));
            context.defer(move |app| (pressed.press)(&pressed_path, line, app));
        }
    }

    /// Returns what a press of the right button beside `line` does: it opens the menu that `margin` has there, if it has one.
    fn pressed_for_margin_menu(
        margin: &Rc<IndicatorMargin>,
        path: &Rc<Path>,
        line: u32,
    ) -> impl Fn(&mut Self, &MouseDownEvent, &mut Window, &mut Context<'_, Self>) + 'static {
        let (margin, path) = (Rc::clone(margin), Rc::clone(path));
        move |view, event, window, context| {
            context.stop_propagation();
            window.focus(&view.focus_handle, context);
            view.take_keyboard(context);
            let items = (margin.menu)(&path, line, context);
            if !items.is_empty() {
                Self::defer_open_context_menu(move |_| items, event.position, window, context);
            }
        }
    }
}
