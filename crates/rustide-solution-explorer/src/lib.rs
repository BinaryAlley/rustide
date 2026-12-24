//! The Solution Explorer tool window: the open solution as a tree, with its toolbar, search box and context menus.

mod context_menu;
mod descendant_expansion;
mod expansion;
mod explorer_commands;
mod explorer_search;
mod explorer_tree;
mod file_nesting_list;
mod file_operations;
mod filtered_tree;
mod item_adding;
mod item_creation;
mod menu_facts;
mod new_item_dialog;
mod new_item_form;
mod new_item_place;
mod node_icon;
mod open_children;
mod project_references;
mod reference_change;
mod reference_choosing;
mod reference_column;
mod reference_dialog;
mod reference_facts;
mod reference_form;
mod reference_rows;
mod search_box;
mod search_history;
mod selection_saving;
mod shown_tree;
mod solution_explorer;
mod tree_changes;
mod tree_keys;
mod tree_paths;
mod typed_word;
mod visible_rows;

pub use solution_explorer::{SOLUTION_EXPLORER_WINDOW, SolutionExplorer};
