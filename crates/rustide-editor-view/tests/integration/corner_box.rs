//! Integration tests for the box over the corner of the text while its size is not known or the editor is narrow (QUICKFIND-007, QUICKFIND-054).

use std::slice;

use gpui::{
    AnyView, App, AppContext as _, Context, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px, size,
};
use rustide_user_interface::{CornerBox, TextSurfaceHandle};

use crate::text_surface_shell::{LOWER, SurfaceShell, line_range, lower_fill, lower_scroll_bar, offsets};

/// The debug selector of [`WideBox`].
const WIDE_BOX: &str = "wide-box";

/// A box that is wider than narrow editors, and no wider than the text area.
struct WideBox {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Render for WideBox {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().w(px(900.0)).max_w_full().h(px(70.0)).track_focus(&self.focus_handle).debug_selector(|| WIDE_BOX.to_owned()).child("Box")
    }
}

/// Puts a [`WideBox`] over the text of `surface`.
fn put_wide_box(surface: &TextSurfaceHandle, app: &mut App) {
    let focus_handle = app.focus_handle();
    let view = app.new(|_| WideBox { focus_handle: focus_handle.clone() });
    surface.set_corner_box(Some(CornerBox { view: AnyView::from(view), focus_handle, key_context: "WideBox" }), app);
}

/// Covers QUICKFIND-007: a feature that opens its box and shows a place at once does not know yet that the box lies over the place.
#[test]
fn show_range_when_the_box_was_not_drawn_yet_should_move_the_place_out_from_under_it_once_it_is() {
    // Arrange
    let text = format!("{}\n", "x".repeat(400)).repeat(300);
    let mut shell = SurfaceShell::new("Wide.txt", &text).expect("the document opens");
    let first_line = line_range(&text, 150).start;
    shell.update(|surface, app| surface.show_range(offsets(first_line..first_line + 1), app));
    let line = usize::try_from(shell.lines_in_view().0).expect("the text has few lines");
    let place = line_range(&text, line + 1).start + 120;
    shell.mark(&LOWER, slice::from_ref(&(place..place + 1)));

    // Act
    shell.update(|surface, app| {
        put_wide_box(surface, app);
        surface.show_range(offsets(place..place + 1), app);
    });

    // Assert
    let scale_factor = shell.window.update(|window, _| window.scale_factor());
    let covered = shell.window.debug_bounds(WIDE_BOX).expect("the box is drawn").scale(scale_factor);
    let painted = shell.painted(lower_fill);
    assert_eq!(painted.len(), 1, "the place is in view");
    assert!(painted.iter().all(|quad| !quad.bounds.intersects(&covered)), "{:?} is under the box at {covered:?}", painted.first().map(|quad| quad.bounds));
}

/// Covers QUICKFIND-054: the box is never wider than the text area, also when that becomes narrower.
#[test]
fn set_corner_box_when_the_editor_is_narrower_than_the_box_should_give_it_the_room_there_is() {
    // Arrange
    let mut shell = SurfaceShell::new("Short.txt", "one two").expect("the document opens");
    shell.mark(&LOWER, slice::from_ref(&(0..3)));
    shell.update(put_wide_box);
    let wide = shell.window.debug_bounds(WIDE_BOX).expect("the box is drawn");

    // Act
    shell.window.simulate_resize(size(px(600.0), px(700.0)));
    shell.draw();

    // Assert
    let narrow = shell.window.debug_bounds(WIDE_BOX).expect("the box is drawn");
    let scale_factor = shell.window.update(|window, _| window.scale_factor());
    let bar = shell.painted(lower_scroll_bar).first().map(|quad| quad.bounds.left());
    assert!(narrow.size.width < wide.size.width && narrow.left() >= px(0.0), "{wide:?}, {narrow:?}");
    assert!(bar.is_some_and(|left| narrow.right().scale(scale_factor) <= left), "{narrow:?} is over the scroll bar at {bar:?}");
}
