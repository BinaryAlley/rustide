//! Drawing the box for the new name (RENAME-005 to RENAME-008, THEMEDARK-600).

use gpui::{
    AnyElement, AvailableSpace, Bounds, Context, Div, InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _, Pixels, Size,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, deferred, div, point, prelude::FluentBuilder as _, px, transparent_black,
};
use rustide_theme::Theme;
use rustide_user_interface::{icon_of_size, outlined_check_box, to_color, to_pixels};

use crate::{
    EditorView,
    completion_popup::POPUP_PRIORITY,
    editor_geometry::to_float,
    rename::NOT_A_VALID_NAME,
    rename_box::{NameVerdict, RenameBox},
    rename_options::{RenameControl, RenameOption},
};

impl EditorView {
    /// Returns the box of the open rename, below the line of the name and inside the text area, or `None` without one.
    pub(crate) fn render_rename_box(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Option<AnyElement> {
        let open = self.rename_box.as_ref()?;
        let (name, text_area) = (self.place_of_renamed_word(open)?, self.text_bounds.get()?);
        let gap = to_pixels(theme.metrics.rename_box_line_gap);
        let mut drawn_box = rename_box(open, theme, window, context);
        let placed = canvas(
            move |_, prepaint_window, app| {
                let taken = drawn_box.layout_as_root(Size::new(AvailableSpace::MaxContent, AvailableSpace::MaxContent), prepaint_window, app);
                let left = name.left().min(text_area.right() - taken.width).max(text_area.left());
                let top = (name.bottom() + gap).min(text_area.bottom() - taken.height).max(text_area.top());
                drawn_box.prepaint_at(point(left, top), prepaint_window, app);
                drawn_box
            },
            |_, mut drawn, paint_window, app| drawn.paint(paint_window, app),
        );
        Some(deferred(placed.absolute().size_0()).with_priority(POPUP_PRIORITY).into_any_element())
    }

    /// Returns whether the line of the renamed word shows, at least in part, so that the view need not scroll for the box (RENAME-005).
    pub(crate) fn is_renamed_word_in_view(&self) -> bool {
        let place = self.rename_box.as_ref().and_then(|open| self.place_of_renamed_word(open));
        place.zip(self.text_bounds.get()).is_some_and(|(word, area)| word.bottom() > area.top() && word.top() < area.bottom())
    }

    /// Returns where the word that `open` renames is in the window. In a collapsed region that is on the row that stands for its line.
    fn place_of_renamed_word(&self, open: &RenameBox) -> Option<Bounds<Pixels>> {
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let row = model.outlining().display_map().row_of_line(open.snapshot.line_of(open.word.start));
        let left_of = |offset| {
            let column = to_float(model.visual_column(offset));
            bounds.origin.x + px(geometry.x_of_column(column, self.scroll_left))
        };
        let top = bounds.origin.y + px(self.y_of_row(&geometry, row));
        Some(Bounds::from_corners(point(left_of(open.word.start), top), point(left_of(open.word.end), top + px(geometry.line_height))))
    }
}

/// Returns the box of `open`. It takes the pointer from the text beneath it.
fn rename_box(open: &RenameBox, theme: &Theme, window: &Window, context: &Context<'_, EditorView>) -> AnyElement {
    let (metrics, colors) = (&theme.metrics, &theme.colors);
    let border = to_pixels(metrics.rename_box_border_width);
    let field = div()
        .debug_selector(|| "rename-box-field".to_owned())
        .flex_1()
        .min_w(to_pixels(metrics.rename_box_field_minimum_width))
        .h(to_pixels(metrics.rename_box_field_height))
        .px(to_pixels(metrics.rename_box_field_text_inset))
        .border(border)
        .border_color(to_color(colors.rename_box_field_border))
        .child(open.field.clone());
    div()
        .debug_selector(|| "rename-box".to_owned())
        .occlude()
        .capture_key_down(context.listener(EditorView::press_rename_key))
        .flex()
        .flex_col()
        .px(to_pixels(metrics.rename_box_inset))
        .pt(to_pixels(metrics.rename_box_inset))
        .pb(to_pixels(metrics.rename_box_bottom_inset))
        .bg(to_color(colors.rename_box_fill))
        .border(border)
        .border_color(to_color(colors.rename_box_border))
        .text_color(to_color(colors.text_primary))
        .font_family(theme.fonts.user_interface_family)
        .text_size(to_pixels(theme.fonts.user_interface_size))
        .line_height(to_pixels(metrics.rename_box_row_height))
        .whitespace_nowrap()
        .child(div().flex().child(field).child(arrow(open, theme, window, context)))
        .children(verdict_row(open.verdict(), theme, window))
        .child(row(theme).debug_selector(|| "rename-box-count".to_owned()).child(count_text(open)))
        .children(check_boxes(open, theme, window, context))
        .child(keys_row(open, theme))
        .into_any_element()
}

/// Returns the element of `control` around `inside`, with an outline while it has the keyboard. A click does what it is for, unless it is not `is_enabled`, and
/// leaves the keyboard where it is (RENAME-036).
fn control(
    open: &RenameBox,
    (control, selector, is_enabled): (RenameControl, &'static str, bool),
    inside: Div,
    theme: &Theme,
    window: &Window,
    context: &Context<'_, EditorView>,
) -> Div {
    let focus = open.options.focus_of(control);
    let outline = if focus.is_focused(window) { to_color(theme.colors.focus_outline) } else { transparent_black() };
    // gpui clicks the focused element itself when Space is released, so the click is on the element inside it.
    let pressed = inside
        .id(selector)
        .debug_selector(move || selector.to_owned())
        .border(to_pixels(theme.metrics.rename_box_border_width))
        .border_color(outline)
        .on_mouse_down(MouseButton::Left, |_, pressed_window, _| pressed_window.prevent_default())
        .when(is_enabled, |enabled| {
            enabled.on_click(context.listener(move |this, _, _, click_context| {
                if let Some(clicked) = this.rename_box.as_ref() {
                    clicked.options.press(control, click_context);
                }
            }))
        });
    div().flex_none().track_focus(focus).child(pressed)
}

/// Returns the arrow beside the field, which points to where the check boxes go (RENAME-006, RENAME-007).
fn arrow(open: &RenameBox, theme: &Theme, window: &Window, context: &Context<'_, EditorView>) -> Div {
    let metrics = &theme.metrics;
    let name = if open.options.are_shown() { "chevron-up" } else { "chevron-down" };
    let inside = div()
        .w(to_pixels(metrics.rename_box_arrow_width))
        .h(to_pixels(metrics.rename_box_field_height))
        .flex()
        .items_center()
        .justify_center()
        .child(icon_of_size(name, metrics.icon_size, window));
    control(open, (RenameControl::Arrow, "rename-box-arrow", true), inside, theme, window, context)
}

/// Returns the check boxes, if they are shown (RENAME-008).
fn check_boxes(open: &RenameBox, theme: &Theme, window: &Window, context: &Context<'_, EditorView>) -> Option<Div> {
    let mut rows = open.options.shown().map(|option| check_box(open, option, theme, window, context)).peekable();
    rows.peek()?;
    Some(div().flex_none().mt(to_pixels(theme.metrics.rename_box_check_rows_gap)).flex().flex_col().children(rows))
}

/// Returns the row with the check box of `option`.
fn check_box(open: &RenameBox, option: RenameOption, theme: &Theme, window: &Window, context: &Context<'_, EditorView>) -> Div {
    let (metrics, colors) = (&theme.metrics, &theme.colors);
    let is_enabled = open.options.check_changeable(option).is_ok();
    let (outline, mark, text) = if is_enabled {
        (colors.rename_box_check_box_outline, colors.dialog_check_box_mark, colors.text_primary)
    } else {
        (colors.dialog_check_box_disabled, colors.dialog_check_box_disabled, colors.text_disabled)
    };
    let size = metrics.rename_box_check_box_size;
    let inside = div()
        .h(to_pixels(metrics.rename_box_row_height))
        .ml(-to_pixels(metrics.rename_box_border_width))
        .flex()
        .items_center()
        .gap(to_pixels(metrics.rename_box_check_box_label_gap))
        .text_color(to_color(text))
        .child(outlined_check_box(open.options.is_on(option), option.selector(), (size, size), outline, mark))
        .child(open.options.label(option));
    let drawn = control(open, (RenameControl::Option(option), option.selector(), is_enabled), inside, theme, window, context);
    div().flex_none().h(to_pixels(metrics.rename_box_check_row_height)).flex().items_center().child(drawn)
}

/// Returns the last row, about the keys. It is closer to check boxes than to the number.
fn keys_row(open: &RenameBox, theme: &Theme) -> Div {
    let metrics = &theme.metrics;
    let gap = if open.options.are_shown() { metrics.rename_box_check_rows_keys_gap } else { metrics.rename_box_keys_gap };
    let text = "Enter to rename, Shift+Enter to preview";
    row(theme).debug_selector(|| "rename-box-keys".to_owned()).mt(to_pixels(gap)).justify_center().italic().child(text)
}

/// Returns an empty row of text below the field.
fn row(theme: &Theme) -> Div {
    div().flex_none().h(to_pixels(theme.metrics.rename_box_row_height)).mt(to_pixels(theme.metrics.rename_box_row_gap)).flex().items_center()
}

/// Returns the row that says what is wrong with the name, if something is.
fn verdict_row(verdict: NameVerdict, theme: &Theme, window: &Window) -> Option<Div> {
    let (selector, mark, text) = match verdict {
        NameVerdict::Fine => return None,
        NameVerdict::Invalid => ("rename-box-invalid", "error", NOT_A_VALID_NAME),
        NameVerdict::Taken => ("rename-box-taken", "warning", "The name is already used here. Enter renames anyway."),
    };
    let drawn = div().flex_none().mx(to_pixels(theme.metrics.rename_box_mark_gap)).child(icon_of_size(mark, theme.metrics.rename_box_mark_size, window));
    Some(row(theme).debug_selector(move || selector.to_owned()).child(drawn).child(text))
}

/// Returns how much `open` will change, or that this is being found out.
fn count_text(open: &RenameBox) -> String {
    let Some(symbol) = &open.places else { return "Searching for the places...".to_owned() };
    let counted = |count: usize, word: &str| if count == 1 { format!("1 {word}") } else { format!("{count} {word}s") };
    let references = symbol.files.iter().map(|file| file.places.len()).sum();
    format!("Rename will update {} in {}.", counted(references, "reference"), counted(symbol.files.len(), "file"))
}
