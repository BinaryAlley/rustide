//! The [`MenuSide`] type.

use std::{fmt, rc::Rc};

use gpui::{AnyElement, App, Pixels, Size, Window};

/// What stands beside the selected row of a menu over a text, such as what the row would change (QUICKACT-010). The owner of the menu gives it with
/// [`crate::MenuPopup::set_side`], and it goes when another row is selected.
#[derive(Clone)]
pub struct MenuSide {
    /// Draws it.
    render: Rc<RenderSide>,
    /// Opens its link, if it has one.
    open_link: Option<Rc<OpenLink>>,
}

/// What draws the box beside a menu: no larger than the size that it is called with, and with its link marked when the keys are there.
type RenderSide = dyn Fn(Size<Pixels>, bool, &mut Window, &mut App) -> AnyElement;

/// What is called when the link is chosen with the keys.
type OpenLink = dyn Fn(&mut App);

impl MenuSide {
    /// Creates a box that `render` draws. It gets the largest size that the box may have, and whether the keys are at its link.
    pub fn new(render: impl Fn(Size<Pixels>, bool, &mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Self { render: Rc::new(render), open_link: None }
    }

    /// Returns the box as one with a link, to which Right goes (QUICKACT-009). Enter calls `open_link` then.
    #[must_use]
    pub fn with_link(mut self, open_link: impl Fn(&mut App) + 'static) -> Self {
        self.open_link = Some(Rc::new(open_link));
        self
    }

    /// Returns whether it has a link.
    pub(crate) const fn has_link(&self) -> bool {
        self.open_link.is_some()
    }

    /// Opens the link.
    pub(crate) fn open_link(&self, app: &mut App) {
        if let Some(open_link) = &self.open_link {
            open_link(app);
        }
    }

    /// Returns the box, at most as large as `largest`, whose link is marked when `is_at_link`.
    pub(crate) fn render(&self, largest: Size<Pixels>, is_at_link: bool, window: &mut Window, app: &mut App) -> AnyElement {
        (self.render)(largest, is_at_link, window, app)
    }
}

impl fmt::Debug for MenuSide {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("MenuSide").field("has_link", &self.has_link()).finish_non_exhaustive()
    }
}
