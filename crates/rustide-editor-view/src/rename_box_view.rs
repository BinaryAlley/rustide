//! Drawing the box for the new name (RENAME-005, RENAME-006, THEMEDARK-600).

use gpui::{
    AnyElement, AvailableSpace, Bounds, Context, Div, InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _, Pixels, Size, Styled as _,
    Window, canvas, deferred, div, point, px,
};
use rustide_editor::visual_column;
use rustide_theme::Theme;
use rustide_user_interface::{icon_of_size, to_color, to_pixels};

use crate::{
    EditorView,
    completion_popup::POPUP_PRIORITY,
    editor_geometry::to_float,
    rename::NOT_A_VALID_NAME,
    rename_box::{NameVerdict, RenameBox},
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
            let column = to_float(visual_column(&open.snapshot, offset, model.settings().column_layout()));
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
        .min_w(to_pixels(metrics.rename_box_field_minimum_width))
        .h(to_pixels(metrics.rename_box_field_height))
        .px(to_pixels(metrics.rename_box_field_text_inset))
        .border(border)
        .border_color(to_color(colors.rename_box_field_border))
        .child(open.field.clone());
    div()
        .debug_selector(|| "rename-box".to_owned())
        .occlude()
        .capture_key_down(context.listener(|_, event: &KeyDownEvent, _, key_context| {
            // Enter with another key is for the preview, which is not there yet (RENAME-020).
            if event.keystroke.key == "enter" && event.keystroke.modifiers.modified() {
                key_context.stop_propagation();
            }
        }))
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
        .child(field)
        .children(verdict_row(open.verdict(), theme, window))
        .child(row(theme).debug_selector(|| "rename-box-count".to_owned()).child(count_text(open)))
        .child(row(theme).mt(to_pixels(metrics.rename_box_keys_gap)).justify_center().italic().child("Enter to rename"))
        .into_any_element()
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
