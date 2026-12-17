//! The gpui shell: the main window, menus, tool window frames, the tree view and the services features build on.

mod active_theme;
mod asset_folder_source;
mod command_dispatcher;
mod dock_area;
mod dock_guides;
mod dock_layout;
mod dock_node;
mod dock_side;
mod dock_target;
mod docking_commands;
mod docking_service;
mod document_commands;
mod document_editors;
mod document_entry;
mod document_tab;
mod document_view;
mod document_well;
mod document_well_view;
mod dot_grip;
mod error;
mod floating_tool_window;
mod icon;
mod key_bindings;
mod main_window;
mod menu_geometry;
mod menu_popup;
mod menu_strip;
mod middle_ellipsis;
mod pointer_capture;
mod popup_layer;
mod shell_commands;
mod shell_states;
mod solution_service;
mod state_registry;
mod status_message;
mod tab_drag;
mod tab_layout;
mod tab_list_popup;
mod tab_strip_layout;
mod text_measure;
mod theme_conversion;
mod tool_window_entry;
mod tool_window_frame;
mod tool_window_id;
mod toolbar;
mod tooltip_view;
mod tree_row;
mod tree_view;
mod vertical_label;

pub use active_theme::ActiveTheme;
pub use asset_folder_source::AssetFolderSource;
pub use command_dispatcher::{CommandDispatcher, CommandHandler};
pub use dock_area::DockArea;
pub use dock_guides::{DockCross, DockGuide, cross_guides, drop_preview, edge_guides, guide_at};
pub use dock_layout::DockLayout;
pub use dock_node::{DockNode, DockSplit, FloatingBounds, FloatingGroup, GroupId, SplitChild, ToolWindowGroup};
pub use dock_side::{DockSide, SplitAxis};
pub use dock_target::{DockTarget, GroupPosition};
pub use docking_commands::{
    AUTO_HIDE, CLOSE_TOOL_WINDOW, DOCK, DOCK_AS_TABBED_DOCUMENT, DOCK_TOOL_WINDOW, FLOAT, POSITION_MENU, RESET_WINDOW_LAYOUT, RESIZE_PANE, SHOW_TOOL_WINDOW,
    SLIDE_IN, register_docking_commands, register_tool_window, tool_window,
};
pub use docking_service::{DockingEvent, DockingService, RegisteredToolWindow};
pub use document_commands::{
    ACTIVATE_DOCUMENT, CHOOSE_FROM_TAB_LIST, CLOSE_DOCUMENT, CLOSE_TAB_LIST, DISMISS_TAB_OVERFLOW_HINT, MOVE_TAB, NEXT_DOCUMENT, OPEN_FILE, PIN_TAB,
    PREVIOUS_DOCUMENT, SAVE, SAVE_ALL, SET_TAB_LAYOUT, TAB_LIST,
};
pub use document_editors::{DocumentEditorFactory, DocumentOpener, active_document, open_document, register_document_editor};
pub use document_entry::DocumentEntry;
pub use document_view::DocumentView;
pub use document_well::{DocumentWell, DocumentWellEvent};
pub use document_well_view::DocumentWellView;
pub use dot_grip::{DotGripOrientation, dot_grip};
pub use error::{DockingError, DocumentError};
pub use floating_tool_window::FloatingToolWindow;
pub use icon::{file_icon, icon, icon_asset_path};
pub use key_bindings::{RunCommandAction, install_key_bindings};
pub use main_window::MainWindow;
pub use menu_geometry::{MenuGeometry, MenuRowShape};
pub use menu_popup::{MenuPopup, MenuPopupEvent};
pub use menu_strip::{MenuStrip, TopLevelMenu};
pub use shell_commands::{OPEN_PROJECT_SOLUTION, main_menus, register_shell_commands};
pub use shell_states::{menu_rows_state, register_shell_states};
pub use solution_service::SolutionService;
pub use state_registry::{StateReader, StateRegistry};
pub use status_message::StatusMessage;
pub use tab_layout::TabLayout;
pub use theme_conversion::{to_color, to_pixels};
pub use tool_window_entry::ToolWindowEntry;
pub use tool_window_id::ToolWindowId;
pub use toolbar::{ToolbarButton, toolbar_separator};
pub use tooltip_view::TooltipView;
pub use tree_row::{RowExpansion, TreeRow};
pub use tree_view::{TreeView, TreeViewEvent};
