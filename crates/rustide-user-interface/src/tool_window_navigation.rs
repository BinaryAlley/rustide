//! The [`ToolWindowNavigation`] type.

use std::{fmt, rc::Rc};

use gpui::App;

/// Returns the key of the item selected in a tool window.
pub type SelectedItemReader = Rc<dyn Fn(&App) -> Option<String>>;

/// Selects the item with a key in a tool window again, or returns why it cannot.
pub type ItemSelector = Rc<dyn Fn(&str, &mut App) -> Result<(), String>>;

/// How a tool window takes part in the navigation history (NAVHIST-024): reading the item selected in it, and
/// selecting an item again. A tool window registered with it ([`crate::RegisteredToolWindow::with_navigation`]) is
/// recorded as a place when it is activated, with its selected item, and going back to that place activates it and
/// selects the item again. The items are the tool window's own keys, such as Solution Explorer node keys; the history
/// only stores them.
#[derive(Clone)]
pub struct ToolWindowNavigation {
    /// Returns the key of the item selected in the tool window, or `None` when nothing is selected.
    pub selected_item: SelectedItemReader,
    /// Selects the item with a key again, or returns why it cannot, such as when the item no longer exists.
    pub select_item: ItemSelector,
}

impl fmt::Debug for ToolWindowNavigation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ToolWindowNavigation").finish_non_exhaustive()
    }
}
