//! The [`SurfaceCorner`] type.

use std::{cell::Cell, rc::Rc};

use gpui::{AnyElement, App, Bounds, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, SharedString, Styled as _, div, px};

use crate::{CornerBox, CoveredCorner};

/// The upper right corner of a [`crate::TextSurface`], with the box that a feature puts there (QUICKFIND-001). The surface draws it beside its text and not in
/// it, so that nothing cuts the box off and keys pressed in it are not for the text.
#[derive(Debug, Default)]
pub struct SurfaceCorner {
    /// The box, if there is one.
    corner_box: Option<CornerBox>,
    /// Where it was drawn last; set while drawing.
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl SurfaceCorner {
    /// Puts `corner_box` into the corner, or takes the one there away.
    pub fn set(&mut self, corner_box: Option<CornerBox>) {
        self.corner_box = corner_box;
        // The frame that is shown still writes into the place it was made with.
        self.bounds = Rc::default();
    }

    /// Returns the box.
    pub const fn corner_box(&self) -> Option<&CornerBox> {
        self.corner_box.as_ref()
    }

    /// Returns whether there is a box that was not drawn yet, so that nobody knows what it covers.
    pub fn is_waiting(&self) -> bool {
        self.corner_box.is_some() && self.bounds.get().is_none()
    }

    /// Returns the words that keys pressed in the text are bound by: `own`, and that of the box while there is one.
    pub fn key_context(&self, own: &'static str) -> SharedString {
        self.corner_box.as_ref().map_or_else(|| SharedString::new_static(own), |corner_box| format!("{own} {}", corner_box.key_context).into())
    }

    /// Returns what the box covers of the text area at `area`, whose first column begins `text_left` right of its left side, and whose cells have the size
    /// `cell_width` and `row_height`. It is `None` without a box that was drawn.
    pub fn covered(&self, area: Bounds<Pixels>, text_left: f32, (cell_width, row_height): (f32, f32)) -> Option<CoveredCorner> {
        let covered = self.bounds.get()?;
        Some(CoveredCorner {
            rows: f32::from(covered.bottom() - area.top()) / row_height,
            free_columns: (f32::from(covered.left() - area.left()) - text_left) / cell_width,
        })
    }

    /// Returns the box in the corner of the room that the text has, which is all but `right` at its right edge. Once the box was drawn for the first time,
    /// `show` is called, after the drawing, to show a place that waits for that because the box could cover it.
    pub fn render(&self, right: f32, show: impl Fn(&mut App) + 'static) -> Option<AnyElement> {
        let corner_box = self.corner_box.as_ref()?;
        let recorded = Rc::clone(&self.bounds);
        let show: Rc<dyn Fn(&mut App)> = Rc::new(show);
        let room = div().absolute().top_0().left_0().bottom_0().right(px(right)).flex().justify_end().items_start();
        let drawn = room.child(div().max_w_full().occlude().child(corner_box.view.clone())).on_children_prepainted(move |children, window, app| {
            if recorded.replace(children.first().copied()).is_none() {
                let show_place = Rc::clone(&show);
                window.defer(app, move |_, deferred_app| show_place(deferred_app));
            }
        });
        Some(drawn.into_any_element())
    }
}
