//! The Solution Explorer's commands (SETOOL-002 to SETOOL-020, SECTX-006 and the menus of SECTX-010 to SECTX-044).

use rustide_commands::{AgentAccess, Command, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use rustide_user_interface::{DELETE_FILES, OPEN_SOLUTIONS, PUSH, READ_THE_CLIPBOARD, RENAME_AND_MOVE_FILES, RESTORE_PACKAGES, RUN_PROGRAMS};

use crate::{forwarded_commands::forwarded_commands, membership_work::Membership, opening_folders::folder_commands};

/// Toolbar: Back, to the place before the current one in the search history (SETOOL-018).
pub(crate) const BACK: CommandId = CommandId::new("solution-explorer.back");
/// Toolbar: Forward, to the place after the current one in the search history (SETOOL-018).
pub(crate) const FORWARD: CommandId = CommandId::new("solution-explorer.forward");
/// Toolbar: Home, to the full tree (SETOOL-018).
pub(crate) const HOME: CommandId = CommandId::new("solution-explorer.home");
/// Toolbar: Switch Views.
pub(crate) const SWITCH_VIEWS: CommandId = CommandId::new("solution-explorer.switch-views");
/// Toolbar: Pending Changes Filter.
pub(crate) const PENDING_CHANGES_FILTER: CommandId = CommandId::new("solution-explorer.pending-changes-filter");
/// Toolbar: Sync with Active Document.
pub(crate) const SYNC_WITH_ACTIVE_DOCUMENT: CommandId = CommandId::new("solution-explorer.sync-with-active-document");
/// Toolbar: Collapse All.
pub(crate) const COLLAPSE_ALL: CommandId = CommandId::new("solution-explorer.collapse-all");
/// Toolbar: Show All Files.
pub(crate) const SHOW_ALL_FILES: CommandId = CommandId::new("solution-explorer.show-all-files");
/// Toolbar: Refresh, for a project of the older format (SETOOL-006).
pub(crate) const REFRESH: CommandId = CommandId::new("solution-explorer.refresh");
/// Toolbar: File Nesting, which switches nesting off and on (SETOOL-009).
pub(crate) const FILE_NESTING: CommandId = CommandId::new("solution-explorer.file-nesting");
/// The arrow of File Nesting: opens the list of its settings (SENEST-006).
pub(crate) const FILE_NESTING_LIST: CommandId = CommandId::new("solution-explorer.file-nesting-list");
/// Closes the list of File Nesting.
pub(crate) const CLOSE_FILE_NESTING_LIST: CommandId = CommandId::new("solution-explorer.close-file-nesting-list");
/// The list of File Nesting: chooses a set of rules (SENEST-005).
pub(crate) const SELECT_FILE_NESTING_SET: CommandId = CommandId::new("solution-explorer.select-file-nesting-set");
/// The list of File Nesting: Add Custom Settings (SENEST-006).
pub(crate) const ADD_CUSTOM_FILE_NESTING: CommandId = CommandId::new("solution-explorer.add-custom-file-nesting");
/// The mark at the right end of the toolbar: opens the bar with the buttons that do not fit (SETOOL-022).
pub(crate) const TOOLBAR_OVERFLOW: CommandId = CommandId::new("solution-explorer.toolbar-overflow");
/// Closes that bar.
pub(crate) const CLOSE_TOOLBAR_OVERFLOW: CommandId = CommandId::new("solution-explorer.close-toolbar-overflow");
/// Toolbar and context menus: Properties, which opens the page of a project (PROJPROP-001). The feature with these pages brings it; while there is none,
/// [`properties_placeholder`] stands for it.
pub(crate) const PROPERTIES: CommandId = CommandId::new("solution-explorer.properties");
/// Toolbar: Preview Selected Items.
pub(crate) const PREVIEW_SELECTED_ITEMS: CommandId = CommandId::new("solution-explorer.preview-selected-items");
/// Ctrl+;: focuses the search box (SESEARCH-020).
pub(crate) const SEARCH: CommandId = CommandId::new("solution-explorer.search");
/// Searches for a given text at once (SESEARCH-080).
pub(crate) const SEARCH_FOR: CommandId = CommandId::new("solution-explorer.search-for");
/// The search box's cross and Esc: clears the search (SESEARCH-060).
pub(crate) const CLEAR_SEARCH: CommandId = CommandId::new("solution-explorer.clear-search");
/// The search box's triangle: opens the option list, or closes it when it is open (SESEARCH-011, SESEARCH-016).
pub(crate) const SEARCH_OPTIONS: CommandId = CommandId::new("solution-explorer.search-options");
/// Closes the option list of the search box (SESEARCH-016).
pub(crate) const CLOSE_SEARCH_OPTIONS: CommandId = CommandId::new("solution-explorer.close-search-options");
/// The search box's first option (SESEARCH-070).
pub(crate) const SEARCH_WITHIN_FILE_CONTENTS: CommandId = CommandId::new("solution-explorer.search-within-file-contents");
/// The search box's second option (SESEARCH-071).
pub(crate) const SEARCH_WITHIN_EXTERNAL_ITEMS: CommandId = CommandId::new("solution-explorer.search-within-external-items");
/// Context menus: Collapse All Descendants.
pub(crate) const COLLAPSE_ALL_DESCENDANTS: CommandId = CommandId::new("solution-explorer.collapse-all-descendants");
/// Context menus: Copy Full Path.
pub(crate) const COPY_FULL_PATH: CommandId = CommandId::new("solution-explorer.copy-full-path");
/// Clicking a row: selects a node.
pub(crate) const SELECT_NODE: CommandId = CommandId::new("solution-explorer.select-node");
/// Shows the folder of a node in the file manager (SECTX-047).
pub(crate) const OPEN_FOLDER: CommandId = CommandId::new("solution-explorer.open-folder-in-file-explorer");
/// Opens a terminal in the folder of a node (SECTX-047).
pub(crate) const OPEN_IN_TERMINAL: CommandId = CommandId::new("solution-explorer.open-in-terminal");
/// Selects several nodes and no others (FILEOP-210).
pub(crate) const SELECT_NODES: CommandId = CommandId::new("solution-explorer.select-nodes");
/// Ctrl+A in the tree, and Edit > Select All: selects every row (FILEOP-140).
pub(crate) const SELECT_ALL: CommandId = CommandId::new("solution-explorer.select-all");
/// The menu of two files: compares them with each other (SECTX-023).
pub(crate) const COMPARE_SELECTED: CommandId = CommandId::new("solution-explorer.compare-selected");
/// Context menus, double-click and Enter on a file: opens it in its editor.
pub(crate) const OPEN: CommandId = CommandId::new("solution-explorer.open");
/// The context menu of a project, and with the setting on double-click and Enter: opens the project file as text (SECTX-012, SETREE-034).
pub(crate) const EDIT_PROJECT_FILE: CommandId = CommandId::new("solution-explorer.edit-project-file");
/// Clicking a collapsed row's chevron: expands a node.
pub(crate) const EXPAND_NODE: CommandId = CommandId::new("solution-explorer.expand-node");
/// Numpad `*`: expands a node with everything below it (SETREE-036).
pub(crate) const EXPAND_ALL_DESCENDANTS: CommandId = CommandId::new("solution-explorer.expand-all-descendants");
/// Clicking an expanded row's chevron: collapses a node.
pub(crate) const COLLAPSE_NODE: CommandId = CommandId::new("solution-explorer.collapse-node");
/// Context menus and Ctrl+Shift+A: opens the dialog for a new item, or adds what it is given (FILEOP-020).
pub(crate) const ADD_NEW_ITEM: CommandId = CommandId::new("solution-explorer.add-new-item");
/// The dialog's box: what was typed in it (FILEOP-024).
pub(crate) const SET_NEW_ITEM_NAME: CommandId = CommandId::new("solution-explorer.set-new-item-name");
/// The dialog's Add button (FILEOP-025).
pub(crate) const CONFIRM_NEW_ITEM: CommandId = CommandId::new("solution-explorer.confirm-new-item");
/// The dialog's Cancel button, Esc and closing its window.
pub(crate) const CANCEL_NEW_ITEM: CommandId = CommandId::new("solution-explorer.cancel-new-item");
/// The dialog's button for the window with all templates (FILEOP-028).
pub(crate) const SHOW_ALL_TEMPLATES: CommandId = CommandId::new("solution-explorer.show-all-templates");
/// Context menus: adds a folder (FILEOP-030).
pub(crate) const ADD_NEW_FOLDER: CommandId = CommandId::new("solution-explorer.add-new-folder");
/// Esc in the tree, and Cancel in the dialog, while files are added: stops after the current item (FILEOP-004, FILEOP-213).
pub(crate) const STOP_FILE_OPERATION: CommandId = CommandId::new("solution-explorer.stop-file-operation");

/// Context menus and Project > Add Project Reference...: opens the dialog for references, or adds those that it is given (REFS-001, REFS-051).
pub(crate) const ADD_PROJECT_REFERENCE: CommandId = CommandId::new("solution-explorer.add-project-reference");
/// A click on a row of the dialog for references.
pub(crate) const SELECT_REFERENCE: CommandId = CommandId::new("solution-explorer.select-reference");
/// A click on a check box of the dialog for references, and Space (REFS-004).
pub(crate) const TOGGLE_REFERENCE: CommandId = CommandId::new("solution-explorer.toggle-reference");
/// The search box of the dialog for references (REFS-005).
pub(crate) const SEARCH_REFERENCES: CommandId = CommandId::new("solution-explorer.search-references");
/// OK in the dialog for references (REFS-006).
pub(crate) const CONFIRM_REFERENCES: CommandId = CommandId::new("solution-explorer.confirm-references");
/// Cancel in the dialog for references, Esc and closing its window (REFS-006).
pub(crate) const CANCEL_REFERENCES: CommandId = CommandId::new("solution-explorer.cancel-references");
/// Del and Remove on a reference to a project (REFS-020), on a package (REFS-023) and on files that a project only links to (FILEOP-170).
pub(crate) const REMOVE: CommandId = CommandId::new("solution-explorer.remove");
/// Puts files and folders on the clipboard, to be moved (FILEOP-120).
pub(crate) const CUT: CommandId = CommandId::new("solution-explorer.cut");
/// Puts files and folders on the clipboard, to be copied (FILEOP-120).
pub(crate) const COPY: CommandId = CommandId::new("solution-explorer.copy");
/// Brings the files and folders on the clipboard into a project (FILEOP-122).
pub(crate) const PASTE: CommandId = CommandId::new("solution-explorer.paste");
/// Add > Existing Item...: copies files into a project (FILEOP-035).
pub(crate) const ADD_EXISTING_ITEM: CommandId = CommandId::new("solution-explorer.add-existing-item");
/// Add > Existing Item as Link...: has a project link to files (FILEOP-036).
pub(crate) const ADD_EXISTING_ITEM_AS_LINK: CommandId = CommandId::new("solution-explorer.add-existing-item-as-link");
/// Moves files and folders to a project or folder, as a drop does (FILEOP-152, FILEOP-210).
pub(crate) const MOVE_TO: CommandId = CommandId::new("solution-explorer.move-to");
/// Copies files and folders to a project or folder, as a drop does.
pub(crate) const COPY_TO: CommandId = CommandId::new("solution-explorer.copy-to");
/// Has a project link to files, as a drop does.
pub(crate) const LINK_TO: CommandId = CommandId::new("solution-explorer.link-to");
/// Takes back Cut and empties the clipboard, as Esc in the tree does (FILEOP-121).
pub(crate) const CANCEL_CUT: CommandId = CommandId::new("solution-explorer.cancel-cut");
/// Context menus and F2: gives a file or folder another name (FILEOP-070, FILEOP-210).
pub(crate) const RENAME: CommandId = CommandId::new("solution-explorer.rename");
/// Context menus and F2 on what the solution file names: the solution, its folders and their files, and projects (FILEOP-082).
pub(crate) const RENAME_IN_SOLUTION: CommandId = CommandId::new("solution-explorer.rename-in-solution");
/// The field for the name of a file or folder: what was typed in it (FILEOP-210).
pub(crate) const SET_RENAME_TEXT: CommandId = CommandId::new("solution-explorer.set-rename-text");
/// Enter in that field, and leaving it (FILEOP-072).
pub(crate) const CONFIRM_RENAME: CommandId = CommandId::new("solution-explorer.confirm-rename");
/// Esc in that field (FILEOP-072).
pub(crate) const CANCEL_RENAME: CommandId = CommandId::new("solution-explorer.cancel-rename");
/// Context menus: takes files and folders out of their project, and leaves them on the disk (FILEOP-220).
pub(crate) const EXCLUDE_FROM_PROJECT: CommandId = CommandId::new("solution-explorer.exclude-from-project");
/// Context menus of what a project does not include: brings it in (FILEOP-221).
pub(crate) const INCLUDE_IN_PROJECT: CommandId = CommandId::new("solution-explorer.include-in-project");
/// Context menus and Del: deletes files and folders (FILEOP-050, FILEOP-210).
pub(crate) const DELETE: CommandId = CommandId::new("solution-explorer.delete");

/// The key context of the Solution Explorer.
pub(crate) const KEY_CONTEXT: &str = "SolutionExplorer";

/// Where the shortcuts of commands that act on the selected node work: while the Solution Explorer holds the focus, but not in
/// its search box, where the same keys work on the text (SESEARCH-053).
const TREE_CONTEXT: &str = "SolutionExplorer && !TextField";

/// Builds the solution (BUILD-005). The build feature brings it; while there is none, the solution's context menu shows its [`build_solution_placeholder`].
pub(crate) const BUILD_SOLUTION: CommandId = CommandId::new("build.build-solution");
/// A project's context menu: Set as Startup Project, which chooses the project as the startup item does (STARTBAR-013).
pub(crate) const SET_AS_STARTUP_PROJECT: CommandId = CommandId::new("solution-explorer.set-as-startup-project");
/// Opens the page that says what is started (REFS-040). The feature that starts programs brings it; while there is none,
/// [`configure_startup_projects_placeholder`] stands for it.
pub(crate) const CONFIGURE_STARTUP_PROJECTS: CommandId = CommandId::new("solution-explorer.configure-startup-projects");
/// A project's context menu and that of its dependencies: Manage NuGet Packages... (NUGET-001). It runs [`rustide_user_interface::MANAGE_PACKAGES`] with the
/// project of its node.
pub(crate) const MANAGE_PROJECT_PACKAGES: CommandId = CommandId::new("solution-explorer.manage-packages");
/// A file's context menu: Compare With..., which asks for the other file (COMPARE-066).
pub(crate) const COMPARE_WITH: CommandId = CommandId::new("solution-explorer.compare-with");
/// Compares two files. The feature that shows comparisons brings it; [`COMPARE_WITH`] runs it with the chosen file and the file of its node.
pub(crate) const COMPARE_FILES: CommandId = CommandId::new("comparison.compare-files");
/// Chooses the startup project (STARTBAR-044). The feature that starts projects brings it; [`SET_AS_STARTUP_PROJECT`] runs it with the project of its node.
pub(crate) const SELECT_STARTUP_ITEM: CommandId = CommandId::new("debug.select-startup-item");
/// The menus of the solution and of a solution folder: Add > New Project (NEWPROJ-002).
pub(crate) const ADD_NEW_PROJECT: CommandId = CommandId::new("solution-explorer.add-new-project");
/// Creates a project in the solution. The feature that does it brings it; [`ADD_NEW_PROJECT`] runs it with the solution folder of its node.
pub(crate) const CREATE_PROJECT_IN_SOLUTION: CommandId = CommandId::new("file.add-new-project");
/// The menus of the solution and of a solution folder: Add > Existing Project (NEWPROJ-050).
pub(crate) const ADD_EXISTING_PROJECT: CommandId = CommandId::new("solution-explorer.add-existing-project");
/// Adds a project to the solution. The feature that does it brings it; [`ADD_EXISTING_PROJECT`] runs it with the solution folder of its node.
pub(crate) const ADD_PROJECT_TO_SOLUTION: CommandId = CommandId::new("file.add-existing-project");

/// The input of the commands that act on one node.
const NODE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "node",
    description: "The key of the node, as the state solution-explorer.tree lists it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of the commands that act on the selected node unless told otherwise.
pub(crate) const OPTIONAL_NODE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "node",
    description: "The key of the node, as the state solution-explorer.tree lists it; the selected node when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of the commands that act on one or several nodes.
pub(crate) const OPTIONAL_NODES_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "node",
        description: "The key of one node, as the state solution-explorer.tree lists it; the selected nodes when both this and nodes are left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "nodes",
        description: "Instead of node, the keys of several nodes with semicolons between them; one with a semicolon in it stands in double quotes.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of the command that selects a node, alone or with others.
const SELECT_NODE_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "node",
        description: "The key of the node, as the state solution-explorer.tree lists it.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "selection",
        description: "only selects the node alone, which is meant when this is left out; toggle adds it to the selected ones or takes it away, as with Ctrl; range selects all rows from the one selected before up to it, as with Shift; place only has the keys go on from it.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of the command that selects several nodes.
const SELECT_NODES_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "nodes",
    description: "The keys of the nodes, as the state solution-explorer.tree lists them, with semicolons between them; one with a semicolon in it stands in double quotes. None selects nothing.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The node that the commands that add something add to.
const ADD_TO_PARAMETER: CommandParameter = CommandParameter {
    name: "node",
    description: "The key of the project or folder to add to, as the state solution-explorer.tree lists it; for a file, the folder it is in. When left out, the folder of the active document while a document has the focus, or else the selected node.",
    kind: ParameterKind::Text,
    is_required: false,
};

/// The input of the commands that add existing files.
const ADD_EXISTING_ITEM_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "node",
        description: "The key of the project or folder to add to, as the state solution-explorer.tree lists it; for a file, the folder it is in. The selected node when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "paths",
        description: "The full paths of the files, with semicolons between them; one with a semicolon in it stands in double quotes. When left out, a dialog asks the user for them, which an agent cannot open.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of the commands that bring files and folders to a project or folder without the clipboard.
const TRANSFER_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "target",
        description: "The key of the project or folder to bring them to, as the state solution-explorer.tree lists it; for a file, the folder it is in.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "node",
        description: "The key of one file or folder, as the state solution-explorer.tree lists it; the selected ones when this, nodes and paths are left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "nodes",
        description: "Instead of node, the keys of several files and folders with semicolons between them; one with a semicolon in it stands in double quotes.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "paths",
        description: "Instead of node and nodes, the full paths of files and folders on the disk with semicolons between them; one with a semicolon in it stands in double quotes.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of the command that adds files.
const ADD_NEW_ITEM_PARAMETERS: &[CommandParameter] = &[
    ADD_TO_PARAMETER,
    CommandParameter {
        name: "name",
        description: "The name of the file, with folders before it if they are to be made too, such as Data/Order.cs. A name that ends with / makes only folders, and commas separate several names. When left out, the dialog opens.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of the command that adds a folder.
const ADD_NEW_FOLDER_PARAMETERS: &[CommandParameter] = &[
    ADD_TO_PARAMETER,
    CommandParameter {
        name: "name",
        description: "The name of the folder; NewFolder1 or the next number that is free when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of the command that renames.
const RENAME_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "node",
        description: "The key of the file or folder, as the state solution-explorer.tree lists it; the selected node when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "name",
        description: "The new name, with the extension of a file. Files that nest under the file and begin with its name follow. When left out, the name is edited in the tree.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of the command that types in the field for a name.
const RENAME_TEXT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "text",
    description: "The text for the field, in place of what is there: the new name, with the extension of a file.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of the command that types in the dialog for a new item.
const NEW_ITEM_NAME_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "name",
    description: "The text for the box, in place of what is there, written as for solution-explorer.add-new-item.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of the command that stops an operation on files.
const STOP_FILE_OPERATION_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "number",
    description: "The number of the operation, as the state solution-explorer.file-operations lists it; the one that runs when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of the command that adds references to projects.
const ADD_PROJECT_REFERENCE_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "node",
        description: "The key of the project that gets the references, or of a node inside it, as the state solution-explorer.tree lists it; the selected node when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "projects",
        description: "The projects to reference: their names, or the full paths of their project files, separated by semicolons. When left out, the dialog opens.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of the command that selects a row of the dialog for references.
const SELECT_REFERENCE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "project",
    description: "The full path of the project file, as the state solution-explorer.references lists it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of the command that turns a check of the dialog for references over.
const TOGGLE_REFERENCE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "project",
    description: "The full path of the project file, as the state solution-explorer.references lists it; the selected row when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of the command that searches in the dialog for references.
const SEARCH_REFERENCES_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "text",
    description: "The text to look for in the names of the projects. Empty text shows all of them.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of the command that searches.
const SEARCH_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "text",
    description: "The text to search for, as a user would type it in the search box. Empty text clears the search.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of the command that chooses a set of nesting rules.
const FILE_NESTING_SET_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "set",
    description: "The set of rules by which files nest: default for those of each kind of project, or web for those of web projects in every project.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The commands whose shortcuts act on the selected node, so they work only while the Solution Explorer's tree holds the
/// focus. The others' shortcuts work everywhere.
const FOCUSED_SHORTCUTS: [&str; 12] = [
    "solution-explorer.select-all",
    "solution-explorer.navigate-to-project",
    "solution-explorer.collapse-all-descendants",
    "solution-explorer.cut",
    "solution-explorer.copy",
    "solution-explorer.paste",
    "solution-explorer.remove",
    "solution-explorer.delete",
    "solution-explorer.rename",
    "solution-explorer.rename-in-solution",
    "solution-explorer.properties",
    "solution-explorer.open",
];

/// Every command of the Solution Explorer that does nothing yet: identifier, label, shortcut text and icon.
const NOT_IMPLEMENTED: [(&str, &str, Option<&str>, Option<&str>); 43] = [
    ("solution-explorer.view-in-object-browser", "View in Object Browser", None, None),
    ("solution-explorer.switch-views", "Switch Views", None, Some("switch-views")),
    ("solution-explorer.sync-with-active-document", "Sync with Active Document", Some("Ctrl+[, S"), Some("sync-with-active-document")),
    ("solution-explorer.refresh", "Refresh", None, Some("refresh")),
    ("solution-explorer.add-custom-file-nesting", "Add Custom Settings...", None, Some("plus")),
    ("solution-explorer.search-within-file-contents", "Search within file contents", None, None),
    ("solution-explorer.batch-build", "Batch Build...", None, None),
    ("solution-explorer.debug-tests", "Debug Tests", None, Some("debug-tests")),
    ("solution-explorer.new-view", "New Solution Explorer View", None, Some("new-view")),
    ("solution-explorer.project-dependencies", "Project Dependencies...", None, None),
    ("solution-explorer.project-build-order", "Project Build Order...", None, None),
    ("solution-explorer.sync-namespaces", "Sync Namespaces", None, None),
    ("solution-explorer.save-as-solution-filter", "Save As Solution Filter", None, None),
    ("solution-explorer.hide-unloaded-projects", "Hide Unloaded Projects", None, None),
    ("solution-explorer.scope-to-this", "Scope to This", None, None),
    ("solution-explorer.rename-in-solution", "Rename", Some("F2"), Some("rename")),
    ("solution-explorer.reload-project", "Reload Project", None, None),
    ("solution-explorer.unload-project", "Unload Project", None, None),
    ("solution-explorer.hide-folder", "Hide Folder", None, None),
    ("solution-explorer.unhide-folders", "Unhide Folders", None, Some("unhide")),
    ("solution-explorer.publish", "Publish...", None, Some("publish")),
    ("solution-explorer.manage-user-secrets", "Manage User Secrets", None, None),
    ("solution-explorer.remove-unused-references", "Remove Unused References...", None, None),
    ("solution-explorer.load-direct-dependencies", "Load Direct Dependencies", None, None),
    ("solution-explorer.load-entire-dependency-tree", "Load Entire Dependency Tree", None, None),
    ("solution-explorer.load-all-projects", "Load All Projects", None, None),
    ("solution-explorer.unload-projects-in-solution-folder", "Unload Projects in Solution Folder", None, None),
    ("solution-explorer.reload-project-with-dependencies", "Reload Project with Dependencies", None, None),
    ("solution-explorer.resolve-errors", "Resolve Errors", None, None),
    ("solution-explorer.add-project-file-nesting", "Add Project Settings", None, Some("plus")),
    ("solution-explorer.add-solution-file-nesting", "Add Solution Settings", None, Some("plus")),
    ("solution-explorer.add-shared-project-reference", "Shared Project Reference...", None, None),
    ("solution-explorer.add-com-reference", "COM Reference...", None, None),
    ("solution-explorer.add-solution-folder", "New Solution Folder", None, Some("new-folder")),
    ("solution-explorer.add-class", "Class...", Some("Shift+Alt+C"), None),
    ("solution-explorer.add-editor-config", "New EditorConfig", None, None),
    ("solution-explorer.add-existing-web-site", "Existing Web Site...", None, None),
    ("solution-explorer.add-service-reference", "Service Reference...", None, None),
    ("solution-explorer.show-all-templates", "Show All Templates", None, None),
    ("solution-explorer.view-in-browser", "View in Browser", None, Some("browser-window")),
    ("solution-explorer.browse-with", "Browse With...", None, None),
    ("solution-explorer.open-with", "Open With...", None, None),
    ("solution-explorer.open-containing-folder", "Open Containing Folder", None, None),
];

/// The commands whose rows have a shorter label in the Add submenu, where "Add" stands before them already: identifier and the label everywhere else
/// (FILEOP-200).
const LONG_LABELS: [(&str, &str); 2] =
    [("solution-explorer.add-shared-project-reference", "Add Shared Project Reference..."), ("solution-explorer.add-com-reference", "Add COM Reference...")];

/// What agents need for OK in the dialog for references (REFS-051).
const CONFIRM_NEEDS: &str = "It needs Delete Files when a reference was unchecked, and nothing otherwise.";

/// What agents need for Remove (REFS-023, REFS-051).
const REMOVE_NEEDS: &str = "It needs what packages.uninstall needs for a package, and Delete Files for everything else.";

/// The identifier returned for a suffix that names no command; tests check that every menu resolves.
const UNKNOWN: CommandId = CommandId::new("solution-explorer.unknown");

/// What the commands need that add items: the project is evaluated again after them (MCPOPTIONS-061).
const ADDS_ITEMS: AgentAccess = AgentAccess::DependsOnState {
    explanation: "It needs the permission Open Solutions for a file that the build reads, and once an agent has changed what the project is made from.",
};

/// Returns the identifier of the Solution Explorer command `solution-explorer.<suffix>`.
pub(crate) fn command_id(suffix: &str) -> CommandId {
    let known = [
        COLLAPSE_ALL,
        COLLAPSE_ALL_DESCENDANTS,
        COPY_FULL_PATH,
        OPEN_FOLDER,
        OPEN_IN_TERMINAL,
        PENDING_CHANGES_FILTER,
        OPEN,
        EDIT_PROJECT_FILE,
        COMPARE_WITH,
        COMPARE_SELECTED,
        SELECT_NODE,
        EXPAND_NODE,
        COLLAPSE_NODE,
        MOVE_TO,
        COPY_TO,
        LINK_TO,
        ADD_NEW_ITEM,
        ADD_NEW_FOLDER,
        SET_AS_STARTUP_PROJECT,
        CONFIGURE_STARTUP_PROJECTS,
        MANAGE_PROJECT_PACKAGES,
        ADD_PROJECT_REFERENCE,
        SELECT_REFERENCE,
        TOGGLE_REFERENCE,
        SEARCH_REFERENCES,
        CONFIRM_REFERENCES,
        CANCEL_REFERENCES,
        REMOVE,
        DELETE,
        CUT,
        COPY,
        PASTE,
        ADD_EXISTING_ITEM,
        ADD_EXISTING_ITEM_AS_LINK,
        CANCEL_CUT,
        RENAME,
        SET_RENAME_TEXT,
        CONFIRM_RENAME,
        CANCEL_RENAME,
        ADD_NEW_PROJECT,
        ADD_EXISTING_PROJECT,
        PROPERTIES,
    ]
    .into_iter()
    .chain(forwarded_commands().map(|command| command.id))
    .chain(NOT_IMPLEMENTED.iter().map(|(id, ..)| CommandId::new(id)));
    known.into_iter().find(|id| id.as_str().strip_prefix("solution-explorer.") == Some(suffix)).unwrap_or(UNKNOWN)
}

/// Returns every command of the Solution Explorer: those that work, then those that do nothing yet.
pub(crate) fn explorer_commands() -> Vec<Command> {
    let mut commands = vec![
        Command::new(COLLAPSE_ALL, "Collapse All").with_icon("collapse-all"),
        Command::new(SHOW_ALL_FILES, "Show All Files").with_icon("show-all-files").with_parameters(OPTIONAL_NODE_PARAMETERS),
        Command::new(FILE_NESTING, "File Nesting").with_icon("file-nesting"),
        Command::new(FILE_NESTING_LIST, "File Nesting Settings"),
        Command::new(CLOSE_FILE_NESTING_LIST, "Close File Nesting Settings"),
        Command::new(SELECT_FILE_NESTING_SET, "Select File Nesting Settings").with_parameters(FILE_NESTING_SET_PARAMETERS),
        Command::new(TOOLBAR_OVERFLOW, "More Solution Explorer Buttons"),
        Command::new(CLOSE_TOOLBAR_OVERFLOW, "Close More Solution Explorer Buttons"),
        Command::new(PENDING_CHANGES_FILTER, "Pending Changes Filter").with_shortcut("Ctrl+[, P").with_icon("pending-changes-filter"),
        Command::new(PREVIEW_SELECTED_ITEMS, "Preview Selected Items").with_icon("preview-selected-items"),
        Command::new(COLLAPSE_ALL_DESCENDANTS, "Collapse All Descendants")
            .with_shortcut("Ctrl+Left Arrow")
            .with_icon("collapse")
            .with_parameters(OPTIONAL_NODE_PARAMETERS),
        Command::new(COPY_FULL_PATH, "Copy Full Path").with_icon("copy").with_parameters(OPTIONAL_NODES_PARAMETERS),
        Command::new(OPEN, "Open").with_icon("go-to").with_parameters(OPTIONAL_NODES_PARAMETERS),
        Command::new(EDIT_PROJECT_FILE, "Edit Project File").with_icon("go-to").with_parameters(OPTIONAL_NODE_PARAMETERS),
        Command::new(SET_AS_STARTUP_PROJECT, "Set as Startup Project").with_parameters(OPTIONAL_NODE_PARAMETERS),
        Command::new(MANAGE_PROJECT_PACKAGES, "Manage NuGet Packages...").with_icon("packages").with_parameters(OPTIONAL_NODE_PARAMETERS),
        Command::new(COMPARE_WITH, "Compare With...").with_parameters(OPTIONAL_NODE_PARAMETERS).with_agent_access(AgentAccess::UserOnly {
            reason: "Only the user can run this command, because it asks for a file with the system's file picker.",
        }),
        Command::new(COMPARE_SELECTED, "Compare Selected").with_parameters(OPTIONAL_NODES_PARAMETERS),
        Command::new(SELECT_NODE, "Select Node").with_parameters(SELECT_NODE_PARAMETERS),
        Command::new(SELECT_NODES, "Select Nodes").with_parameters(SELECT_NODES_PARAMETERS),
        Command::new(SELECT_ALL, "Select All").with_shortcut("Ctrl+A"),
        Command::new(EXPAND_NODE, "Expand Node").with_parameters(NODE_PARAMETERS),
        Command::new(COLLAPSE_NODE, "Collapse Node").with_parameters(NODE_PARAMETERS),
        Command::new(EXPAND_ALL_DESCENDANTS, "Expand All Descendants").with_parameters(OPTIONAL_NODE_PARAMETERS),
        Command::new(SEARCH, "Search Solution Explorer").with_shortcut("Ctrl+;").with_icon("search"),
        Command::new(SEARCH_FOR, "Search for Text").with_parameters(SEARCH_PARAMETERS),
        Command::new(CLEAR_SEARCH, "Clear Search"),
        Command::new(SEARCH_OPTIONS, "Search Options"),
        Command::new(CLOSE_SEARCH_OPTIONS, "Close Search Options"),
        Command::new(SEARCH_WITHIN_EXTERNAL_ITEMS, "Search within external items"),
        Command::new(BACK, "Back").with_icon("navigate-backward"),
        Command::new(FORWARD, "Forward").with_icon("navigate-forward"),
        Command::new(HOME, "Home").with_icon("home"),
    ];
    commands.extend(commands_of_parts());
    for (id, label, shortcut, icon) in NOT_IMPLEMENTED {
        let mut command = Command::new(CommandId::new(id), label).with_agent_access(agent_access(id)).not_implemented();
        if let Some(shortcut) = shortcut {
            command = command.with_shortcut(shortcut);
        }
        if let Some(icon) = icon {
            command = command.with_icon(icon);
        }
        if let Some((_, long_label)) = LONG_LABELS.iter().find(|(long_id, _)| *long_id == id) {
            command = command.with_long_label(long_label);
        }
        commands.push(command);
    }
    commands
        .into_iter()
        .map(|command| if FOCUSED_SHORTCUTS.contains(&command.id.as_str()) { command.with_shortcut_context(TREE_CONTEXT) } else { command })
        .collect()
}

/// Returns the commands that belong together with others.
fn commands_of_parts() -> Vec<Command> {
    let mut commands = Vec::new();
    commands.extend(folder_commands());
    commands.extend(renaming_commands());
    commands.extend(copying_commands());
    commands.extend(transferring_commands());
    commands.extend(membership_commands());
    commands.extend(item_commands());
    commands.extend(project_commands());
    commands.extend(reference_commands());
    commands.extend(forwarded_commands());
    commands
}

/// Returns the commands that rename a file or folder, at once or through the field in the tree (FILEOP-210).
fn renaming_commands() -> [Command; 4] {
    let renames = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RENAME_AND_MOVE_FILES)]);
    [
        Command::new(RENAME, "Rename").with_shortcut("F2").with_icon("rename").with_parameters(RENAME_PARAMETERS).with_agent_access(renames),
        Command::new(SET_RENAME_TEXT, "Set New Name").with_parameters(RENAME_TEXT_PARAMETERS),
        Command::new(CONFIRM_RENAME, "Confirm Rename").with_agent_access(renames),
        Command::new(CANCEL_RENAME, "Cancel Rename"),
    ]
}

/// Returns the commands that put files and folders on the clipboard (FILEOP-120), the one that takes Cut back (FILEOP-121), and those that bring files into a
/// project (FILEOP-035, FILEOP-036, FILEOP-122).
fn copying_commands() -> [Command; 6] {
    let pastes = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RENAME_AND_MOVE_FILES), PermissionNeed::Always(&READ_THE_CLIPBOARD)]);
    [
        Command::new(PASTE, "Paste").with_shortcut("Ctrl+V").with_icon("paste").with_parameters(OPTIONAL_NODE_PARAMETERS).with_agent_access(pastes),
        Command::new(ADD_EXISTING_ITEM, "Existing Item...")
            .with_long_label("Add Existing Item...")
            .with_shortcut("Shift+Alt+A")
            .with_icon("existing-item")
            .with_parameters(ADD_EXISTING_ITEM_PARAMETERS)
            .with_agent_access(ADDS_ITEMS),
        Command::new(ADD_EXISTING_ITEM_AS_LINK, "Existing Item as Link...")
            .with_long_label("Add Existing Item as Link...")
            .with_icon("existing-item-as-link")
            .with_parameters(ADD_EXISTING_ITEM_PARAMETERS)
            .with_agent_access(ADDS_ITEMS),
        Command::new(CUT, "Cut").with_shortcut("Ctrl+X").with_icon("cut").with_parameters(OPTIONAL_NODES_PARAMETERS),
        Command::new(COPY, "Copy").with_shortcut("Ctrl+C").with_icon("copy").with_parameters(OPTIONAL_NODES_PARAMETERS),
        Command::new(CANCEL_CUT, "Cancel Cut"),
    ]
}

/// Returns the commands that do what a drop does (FILEOP-152, FILEOP-210).
fn transferring_commands() -> [Command; 3] {
    let moves = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RENAME_AND_MOVE_FILES)]);
    [
        Command::new(MOVE_TO, "Move To").with_parameters(TRANSFER_PARAMETERS).with_agent_access(moves),
        Command::new(COPY_TO, "Copy To").with_parameters(TRANSFER_PARAMETERS).with_agent_access(ADDS_ITEMS),
        Command::new(LINK_TO, "Link To").with_parameters(TRANSFER_PARAMETERS).with_agent_access(ADDS_ITEMS),
    ]
}

/// Returns the commands that take files and folders out of their project and bring them in again (FILEOP-096, FILEOP-210).
fn membership_commands() -> [Command; 2] {
    let changes = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RENAME_AND_MOVE_FILES)]);
    [(EXCLUDE_FROM_PROJECT, Membership::Excluded), (INCLUDE_IN_PROJECT, Membership::Included)]
        .map(|(id, membership)| Command::new(id, membership.label()).with_parameters(OPTIONAL_NODES_PARAMETERS).with_agent_access(changes))
}

/// Returns the commands that add files and folders to a project, and the one that stops the work on files.
fn item_commands() -> [Command; 6] {
    [
        Command::new(ADD_NEW_ITEM, "New Item...")
            .with_long_label("Add New Item...")
            .with_shortcut("Ctrl+Shift+A")
            .with_more_shortcuts(&["Shift+F2"])
            .with_icon("new-item")
            .with_agent_access(ADDS_ITEMS)
            .with_parameters(ADD_NEW_ITEM_PARAMETERS),
        Command::new(ADD_NEW_FOLDER, "New Folder").with_agent_access(ADDS_ITEMS).with_icon("new-folder").with_parameters(ADD_NEW_FOLDER_PARAMETERS),
        Command::new(SET_NEW_ITEM_NAME, "Set New Item Name").with_parameters(NEW_ITEM_NAME_PARAMETERS),
        Command::new(CONFIRM_NEW_ITEM, "Add New Item").with_agent_access(ADDS_ITEMS),
        Command::new(CANCEL_NEW_ITEM, "Cancel New Item"),
        Command::new(STOP_FILE_OPERATION, "Stop File Operation").with_parameters(STOP_FILE_OPERATION_PARAMETERS),
    ]
}

/// Returns the commands that add a project to the solution (NEWPROJ-002, NEWPROJ-050).
fn project_commands() -> [Command; 2] {
    [
        Command::new(ADD_NEW_PROJECT, "New Project...")
            .with_long_label("Add New Project...")
            .with_icon("new-project")
            .with_parameters(OPTIONAL_NODE_PARAMETERS)
            .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&OPEN_SOLUTIONS)])),
        Command::new(ADD_EXISTING_PROJECT, "Existing Project...")
            .with_long_label("Add Existing Project...")
            .with_parameters(OPTIONAL_NODE_PARAMETERS)
            .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&OPEN_SOLUTIONS)])),
    ]
}

/// Returns the commands for references between projects (REFS-051).
fn reference_commands() -> [Command; 8] {
    [
        Command::new(ADD_PROJECT_REFERENCE, "Project Reference...")
            .with_long_label("Add Project Reference...")
            .with_parameters(ADD_PROJECT_REFERENCE_PARAMETERS),
        Command::new(SELECT_REFERENCE, "Select Reference").with_parameters(SELECT_REFERENCE_PARAMETERS),
        Command::new(TOGGLE_REFERENCE, "Check or Uncheck Reference").with_parameters(TOGGLE_REFERENCE_PARAMETERS),
        Command::new(SEARCH_REFERENCES, "Search References").with_parameters(SEARCH_REFERENCES_PARAMETERS),
        Command::new(CONFIRM_REFERENCES, "Change References").with_agent_access(AgentAccess::DependsOnState { explanation: CONFIRM_NEEDS }),
        Command::new(CANCEL_REFERENCES, "Cancel References"),
        Command::new(REMOVE, "Remove")
            .with_shortcut("Del")
            .with_icon("remove")
            .with_parameters(OPTIONAL_NODES_PARAMETERS)
            .with_agent_access(AgentAccess::DependsOnState { explanation: REMOVE_NEEDS }),
        Command::new(DELETE, "Delete")
            .with_shortcut("Del")
            .with_icon("remove")
            .with_parameters(OPTIONAL_NODES_PARAMETERS)
            .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DELETE_FILES)])),
    ]
}

/// Returns the command that stands for [`BUILD_SOLUTION`] until a feature that builds is registered.
pub(crate) const fn build_solution_placeholder() -> Command {
    Command::new(BUILD_SOLUTION, "Build Solution")
        .with_shortcut("F6")
        .with_icon("build")
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]))
}

/// Returns the command that stands for [`CONFIGURE_STARTUP_PROJECTS`] until a feature that starts programs is registered (REFS-040).
pub(crate) const fn configure_startup_projects_placeholder() -> Command {
    Command::new(CONFIGURE_STARTUP_PROJECTS, "Configure Startup Projects...").with_icon("gear")
}

/// Returns the command that stands for [`PROPERTIES`] until a feature with the properties of projects is registered (PROJPROP-001).
pub(crate) const fn properties_placeholder() -> Command {
    Command::new(PROPERTIES, "Properties").with_shortcut("Alt+Enter").with_icon("wrench")
}

/// Returns the command that stands for [`RESTORE_PACKAGES`] until a feature that restores packages is registered (RESTORE-022).
pub(crate) const fn restore_packages_placeholder() -> Command {
    Command::new(RESTORE_PACKAGES, "Restore NuGet Packages").with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]))
}

/// Returns what agents need for the command `id` (ADR 0006).
fn agent_access(id: &str) -> AgentAccess {
    match id {
        "solution-explorer.batch-build" | "solution-explorer.debug-tests" | "solution-explorer.view-in-browser" => {
            AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)])
        }
        "solution-explorer.publish" => AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&PUSH)]),
        "solution-explorer.rename-in-solution" => AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RENAME_AND_MOVE_FILES)]),

        "solution-explorer.reload-project"
        | "solution-explorer.reload-project-with-dependencies"
        | "solution-explorer.resolve-errors"
        | "solution-explorer.unload-project"
        | "solution-explorer.unload-projects-in-solution-folder"
        | "solution-explorer.load-all-projects"
        | "solution-explorer.load-direct-dependencies"
        | "solution-explorer.load-entire-dependency-tree" => AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
        "solution-explorer.add-com-reference"
        | "solution-explorer.add-existing-project"
        | "solution-explorer.add-custom-file-nesting"
        | "solution-explorer.add-existing-web-site"
        | "solution-explorer.add-project-file-nesting"
        | "solution-explorer.add-project-reference"
        | "solution-explorer.add-service-reference"
        | "solution-explorer.add-shared-project-reference"
        | "solution-explorer.add-solution-file-nesting"
        | "solution-explorer.browse-with"
        | "solution-explorer.configure-external-tools"
        | "solution-explorer.manage-client-side-libraries"
        | "solution-explorer.manage-user-secrets"
        | "solution-explorer.open-containing-folder"
        | "solution-explorer.open-with"
        | "solution-explorer.refresh"
        | "solution-explorer.remove-unused-references"
        | "solution-explorer.save-as-solution-filter"
        | "solution-explorer.sync-namespaces" => AgentAccess::UNDECIDED,
        _ => AgentAccess::Harmless,
    }
}

#[cfg(test)]
#[path = "../tests/unit/explorer_commands.rs"]
mod tests;
