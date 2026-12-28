//! The [`MenuSide`] type.

use std::{fmt, rc::Rc};

use gpui::{AnyElement, App, Pixels, Size, Window};

/// What stands beside the selected row of a menu over a text, such as what the row would change (QUICKACT-010). The owner of the menu gives it with
/// [`crate::MenuPopup::set_side`], and it goes when another row is selected.
#[derive(Clone)]
pub struct MenuSide {
    /// Draws it.
    render: Rc<RenderSide>,
    /// What opens each of its links, in the order in which the keys go through them.
    links: Vec<Rc<OpenLink>>,
}

/// What draws the box beside a menu: no larger than the size that it is called with, and with the link marked that the keys are at, by its number from 0.
type RenderSide = dyn Fn(Size<Pixels>, Option<usize>, &mut Window, &mut App) -> AnyElement;

/// What is called when a link is chosen with the keys.
type OpenLink = dyn Fn(&mut App);

impl MenuSide {
    /// Creates a box with at most one link that `render` draws. It gets the largest size that the box may have, and whether the keys are at its link.
    pub fn new(render: impl Fn(Size<Pixels>, bool, &mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Self::of_links(move |largest, link, window, app| render(largest, link.is_some(), window, app))
    }

    /// Creates a box with any number of links that `render` draws. It gets the largest size that the box may have, and the number of the link that the keys
    /// are at, counted from 0 in the order in which [`Self::with_link`] added them.
    pub fn of_links(render: impl Fn(Size<Pixels>, Option<usize>, &mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Self { render: Rc::new(render), links: Vec::new() }
    }

    /// Returns the box with one more link, to which Right goes from the row or from the link before it (QUICKACT-009). Enter calls `open_link` then.
    #[must_use]
    pub fn with_link(mut self, open_link: impl Fn(&mut App) + 'static) -> Self {
        self.links.push(Rc::new(open_link));
        self
    }

    /// Returns the link that Right goes to from `link`, or from the row when that is `None`. The last link stays.
    pub(crate) fn link_after(&self, link: Option<usize>) -> Option<usize> {
        let last = self.links.len().checked_sub(1)?;
        Some(link.map_or(0, |current| current.saturating_add(1)).min(last))
    }

    /// Opens the link number `link`.
    pub(crate) fn open_link(&self, link: usize, app: &mut App) {
        if let Some(open_link) = self.links.get(link) {
            open_link(app);
        }
    }

    /// Returns the box, at most as large as `largest`, whose link number `link` is marked.
    pub(crate) fn render(&self, largest: Size<Pixels>, link: Option<usize>, window: &mut Window, app: &mut App) -> AnyElement {
        (self.render)(largest, link, window, app)
    }
}

impl fmt::Debug for MenuSide {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("MenuSide").field("link_count", &self.links.len()).finish_non_exhaustive()
    }
}
