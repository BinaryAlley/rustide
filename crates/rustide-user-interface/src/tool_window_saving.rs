//! The [`ToolWindowSaving`] and [`SelectedItems`] types.

use std::{fmt, path::Path, rc::Rc};

use gpui::{App, SharedString};

/// Returns what is selected in a tool window.
pub type SelectedItemsReader = Rc<dyn Fn(&App) -> SelectedItems>;

/// Returns whether saving what is selected in a tool window saves the file at a path.
pub type FileCoverage = Rc<dyn Fn(&Path, &App) -> bool>;

/// Returns whether what is selected in a tool window could ever be saved.
pub type SavableCheck = Rc<dyn Fn(&App) -> bool>;

/// How Save Selected Items saves what is selected in a tool window (FILECMD-020, FILECMD-022).
///
/// This is the saving extension point. Its contract:
///
/// - A tool window whose items stand for files is registered with it ([`crate::RegisteredToolWindow::with_saving`]). While the user works in that tool window,
///   Save Selected Items applies to its selection instead of the active document. A tool window registered without it leaves the command to the active
///   document.
/// - The feature only says what is selected and which files that stands for. The shell names the command after it, enables the command while one of those files
///   is open with unsaved changes, and saves each of them once, through its document.
/// - The tool window's view notifies when its selection changes, or when the files the selection stands for do; the shell then reads both again. It also reads
///   them whenever the toolbar or a menu is drawn.
/// - Both functions therefore answer from memory: they neither walk everything the tool window holds nor wait for anything. `saves_file` is asked only about
///   open documents with unsaved changes.
/// - An item that can never be saved, such as a folder, stands for no file. A tool window that has such items also says whether one is selected
///   ([`crate::RegisteredToolWindow::with_savable_check`]), so that the command does not name it (FILECMD-025).
#[derive(Clone)]
pub struct ToolWindowSaving {
    /// Returns what is selected in the tool window.
    pub selected_items: SelectedItemsReader,
    /// Returns whether saving what is selected saves the file at a path: the file is a selected item, or belongs to one,
    /// such as a file of a selected project.
    pub saves_file: FileCoverage,
}

impl fmt::Debug for ToolWindowSaving {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ToolWindowSaving").finish_non_exhaustive()
    }
}

/// What is selected in a tool window, as far as Save Selected Items names it (FILECMD-025).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectedItems {
    /// No item is selected.
    Nothing,
    /// One item is selected.
    One {
        /// The item's name as the command shows it after "Save ": the name of the file that gets written, such as
        /// `Shop.csproj` for a project.
        name: SharedString,
    },
    /// Several items are selected.
    Several,
}
