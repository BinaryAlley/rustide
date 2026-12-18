//! The Solution Explorer tool window: the open solution as a tree, with its toolbar, search box and context menus.

mod context_menu;
mod expansion;
mod explorer_commands;
mod explorer_search;
mod explorer_tree;
mod node_icon;
mod open_children;
mod search_box;
mod search_history;
mod selection_saving;
mod shown_tree;
mod solution_explorer;
mod visible_rows;

pub use solution_explorer::{SOLUTION_EXPLORER_WINDOW, SolutionExplorer};
