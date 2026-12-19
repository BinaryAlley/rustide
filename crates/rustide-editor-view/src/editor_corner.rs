//! The [`EditorCorner`] type.

use std::{cell::Cell, rc::Rc};

use gpui::{AnyElement, Bounds, Entity, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, Styled as _, div, px};
use rustide_user_interface::CornerBox;

use crate::{EditorView, editor_geometry::EditorGeometry, view_scroll::CoveredCorner};

/// The upper right corner of the editor, with the box that a feature puts there (QUICKFIND-001).
#[derive(Debug, Default)]
pub(crate) struct EditorCorner {
    /// The box, if there is one.
    corner_box: Option<CornerBox>,
    /// Where it was drawn last; set while drawing.
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl EditorCorner {
    /// Puts `corner_box` into the corner, or takes the one there away.
    pub(crate) fn set(&mut self, corner_box: Option<CornerBox>) {
        self.corner_box = corner_box;
        // The frame that is shown still writes into the place it was made with.
        self.bounds = Rc::default();
    }

    /// Returns the box.
    pub(crate) const fn corner_box(&self) -> Option<&CornerBox> {
        self.corner_box.as_ref()
    }

    /// Returns whether there is a box that was not drawn yet, so that nobody knows what it covers.
    pub(crate) fn is_waiting(&self) -> bool {
        self.corner_box.is_some() && self.bounds.get().is_none()
    }

    /// Returns what the box covers of the text area at `area`, or `None` without one that was drawn.
    pub(crate) fn covered(&self, area: Bounds<Pixels>, geometry: &EditorGeometry) -> Option<CoveredCorner> {
        let covered = self.bounds.get()?;
        Some(CoveredCorner {
            rows: f32::from(covered.bottom() - area.top()) / geometry.line_height,
            free_columns: (f32::from(covered.left() - area.left()) - geometry.text_left) / geometry.character_width,
        })
    }

    /// Returns the box in the corner of the room that the text of `view` has, which is all but `right` at its right edge. Once the box was drawn for the first
    /// time, a place that waits for that is shown.
    pub(crate) fn render(&self, view: Entity<EditorView>, right: f32) -> Option<AnyElement> {
        let corner_box = self.corner_box.as_ref()?;
        let recorded = Rc::clone(&self.bounds);
        let room = div().absolute().top_0().left_0().bottom_0().right(px(right)).flex().justify_end().items_start();
        let drawn = room.child(div().max_w_full().occlude().child(corner_box.view.clone())).on_children_prepainted(move |children, window, app| {
            if recorded.replace(children.first().copied()).is_none() {
                let shown_view = view.clone();
                window.defer(app, move |_, deferred_app| {
                    shown_view.update(deferred_app, |shown, context| {
                        shown.reveal_waiting_place();
                        context.notify();
                    });
                });
            }
        });
        Some(drawn.into_any_element())
    }
}
