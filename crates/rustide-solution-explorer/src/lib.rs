//! The Solution Explorer tool window: the open solution as a tree, with its toolbar, search box and context menus.

mod context_menu;
mod explorer_commands;
mod node_icon;
mod selection_saving;
mod solution_explorer;
mod visible_rows;

pub use solution_explorer::{SOLUTION_EXPLORER_WINDOW, SolutionExplorer};
