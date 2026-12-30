//! The [`KeptScrollBar`] type.

use gpui::{App, ElementId, IntoElement, Pixels, RenderOnce, ScrollHandle, SharedString, Window};

use crate::{ActiveTheme, ListScrollBar, Scrolled as _};

/// The vertical scroll bar of a list of rows of one height that gpui scrolls, for a place that draws it only while the rows do not all fit.
///
/// It keeps what is held of it by itself, so that the view of the list needs no [`ListScrollBar`]. It fills the right edge of the element around it.
#[derive(Debug, IntoElement)]
pub struct KeptScrollBar {
    /// What tests call it.
    name: SharedString,
    /// How far the list is scrolled.
    scroll: ScrollHandle,
    /// The height of a row.
    row_height: Pixels,
}

impl KeptScrollBar {
    /// Creates the scroll bar called `name` of the list that `scroll` scrolls, whose rows are `row_height` high.
    pub fn new(name: impl Into<SharedString>, scroll: &ScrollHandle, row_height: Pixels) -> Self {
        Self { name: name.into(), scroll: scroll.clone(), row_height }
    }
}

impl RenderOnce for KeptScrollBar {
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        let Self { name, scroll, row_height } = self;
        let kept = window.use_keyed_state(ElementId::Name(name.clone()), app, |_, _| KeptBar(ListScrollBar::default()));
        kept.update(app, |state, context| {
            let theme = ActiveTheme::of(context);
            state.0.render(&scroll.with_rows_of(row_height), name, |held: &mut KeptBar| &mut held.0, &theme, context)
        })
    }
}

/// The scroll bar as it is kept from one frame to the next.
struct KeptBar(ListScrollBar);
