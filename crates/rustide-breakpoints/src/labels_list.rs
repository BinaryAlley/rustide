//! The [`LabelsList`] type: which row of the list in the dialog Edit breakpoint labels is chosen, where it is scrolled to, and its focus (BREAKPOINT-069).

use gpui::{App, FocusHandle, ScrollStrategy, UniformListScrollHandle, Window};
use rustide_user_interface::ListScrollBar;

/// The list of labels as its window has it. The labels themselves are in the form of the dialog.
#[derive(Debug)]
pub(crate) struct LabelsList {
    /// The focus of the list.
    focus: FocusHandle,
    /// The focus of Add, above the list.
    add_focus: FocusHandle,
    /// The row that Space acts on.
    chosen: usize,
    /// Where the list is scrolled to.
    scroll: UniformListScrollHandle,
    /// The scroll bar of the list.
    bar: ListScrollBar,
}

impl LabelsList {
    /// Creates the list at its beginning.
    pub(crate) fn new(app: &App) -> Self {
        let (scroll, bar) = (UniformListScrollHandle::new(), ListScrollBar::default());
        Self { focus: app.focus_handle(), add_focus: app.focus_handle(), chosen: 0, scroll, bar }
    }

    /// Returns the focus of the list.
    pub(crate) const fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// Returns the focus of Add.
    pub(crate) const fn add_focus(&self) -> &FocusHandle {
        &self.add_focus
    }

    /// Returns whether the list has the focus in `window`.
    pub(crate) fn is_focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    /// Returns the index of the row that Space acts on.
    pub(crate) const fn chosen(&self) -> usize {
        self.chosen
    }

    /// Chooses the row at `index`.
    pub(crate) const fn choose(&mut self, index: usize) {
        self.chosen = index;
    }

    /// Returns where the list is scrolled to, with its scroll bar.
    pub(crate) const fn scrolling(&self) -> (&UniformListScrollHandle, &ListScrollBar) {
        (&self.scroll, &self.bar)
    }

    /// Returns the scroll bar, which changes while its thumb is dragged.
    pub(crate) const fn bar(&mut self) -> &mut ListScrollBar {
        &mut self.bar
    }

    /// Chooses the row of the list of `count` rows that `key` goes to and brings it into view. Returns whether it is a key that goes to a row.
    pub(crate) fn press_key(&mut self, key: &str, count: usize) -> bool {
        let last = count.saturating_sub(1);
        self.chosen = match key {
            "up" => self.chosen.saturating_sub(1),
            "down" => self.chosen.saturating_add(1).min(last),
            "home" => 0,
            "end" => last,
            _ => return false,
        };
        self.scroll.scroll_to_item(self.chosen, ScrollStrategy::Nearest);
        true
    }
}
