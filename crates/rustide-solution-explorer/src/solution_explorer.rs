//! The [`SolutionExplorer`] type.

use std::{
    cell::OnceCell,
    iter, mem,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ModifiersChangedEvent, MouseButton,
    ParentElement as _, Pixels, Point, Render, SharedString, Styled as _, Subscription, Task, Window, div, px,
};
use rustide_commands::{AgentPermission, Command, CommandArguments, CommandError, CommandId, CommandOutcome, MenuCommandRow, MenuItem};
use rustide_platform::is_same_path;
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, DockSide, DockingService, ExitWork, FileAccess, FolderProgram, GroupPlace, ListSelection, MANAGE_PACKAGES, MenuGroup,
    MenuPopup, MenuPopupEvent, NavigationService, OPEN_FILE, OptionsEntry, OptionsItem, OptionsPage, OptionsSetting, PathDialog, ProjectUsedLast,
    QuestionService, REOPEN_DOCUMENTS, RegistrationError, RememberedWindow, RenamedFiles, SelectedKind, SelectionChange, Setting, SettingsRegistry,
    SolutionEvent, SolutionExplorerProviders, SolutionService, StartupMark, StatePart, StateRegistry, ToolWindowEntry, ToolWindowId, ToolWindowNavigation,
    ToolWindowSaving, ToolbarButton, ToolbarItem, ToolbarOverflow, TreeDragEvent, TreeMenuNode, TreeRow, TreeStatus, TreeView, TreeViewEvent,
    drop_in_background, menu_rows_state, moving_line, outside_text, overflowing_toolbar, register_column_commands, register_exit_work, register_menu_group,
    register_options_page, register_remembered_window, register_tool_window, show_in_preview, tool_window, toolbar_state,
};
use rustide_workspace::{LoadedProject, NodeId, NodeKey, NodeKind, ProjectState, SolutionNode, SolutionTree};
use serde_json::{Value, json};

use crate::{
    clipboard_view::ClipboardView,
    context_menu::context_menu,
    deletion_question::DELETE_ITEMS,
    expansion::Expansion,
    explorer_commands::{
        ADD_EXISTING_PROJECT, ADD_NEW_FOLDER, ADD_NEW_ITEM, ADD_NEW_PROJECT, ADD_PROJECT_REFERENCE, ADD_PROJECT_TO_SOLUTION, BACK, CANCEL_CUT, CANCEL_NEW_ITEM,
        CANCEL_REFERENCES, CANCEL_RENAME, CLEAR_SEARCH, CLOSE_SEARCH_OPTIONS, CLOSE_TOOLBAR_OVERFLOW, COLLAPSE_ALL, COLLAPSE_ALL_DESCENDANTS, COLLAPSE_NODE,
        COMPARE_FILES, COMPARE_SELECTED, COMPARE_WITH, CONFIGURE_STARTUP_PROJECTS, CONFIRM_NEW_ITEM, CONFIRM_REFERENCES, CONFIRM_RENAME, COPY, COPY_FULL_PATH,
        CREATE_PROJECT_IN_SOLUTION, CUT, DELETE, EDIT_PROJECT_FILE, EXCLUDE_FROM_PROJECT, EXPAND_ALL_DESCENDANTS, EXPAND_NODE, FILE_NESTING, FILE_NESTING_LIST,
        FORWARD, HOME, INCLUDE_IN_PROJECT, KEY_CONTEXT, MANAGE_PROJECT_PACKAGES, OPEN, OPEN_FOLDER, OPEN_IN_TERMINAL, PENDING_CHANGES_FILTER,
        PREVIEW_SELECTED_ITEMS, PROPERTIES, REFRESH, REMOVE, RENAME, RENAME_IN_SOLUTION, SEARCH, SEARCH_FOR, SEARCH_OPTIONS, SEARCH_REFERENCES,
        SEARCH_WITHIN_EXTERNAL_ITEMS, SELECT_ALL, SELECT_FILE_NESTING_SET, SELECT_NODE, SELECT_NODES, SELECT_REFERENCE, SELECT_STARTUP_ITEM,
        SET_AS_STARTUP_PROJECT, SET_NEW_ITEM_NAME, SET_RENAME_TEXT, SHOW_ALL_FILES, STOP_FILE_OPERATION, SWITCH_VIEWS, SYNC_WITH_ACTIVE_DOCUMENT,
        TOGGLE_REFERENCE, TOOLBAR_OVERFLOW, build_solution_placeholder, configure_startup_projects_placeholder, explorer_commands, properties_placeholder,
        restore_packages_placeholder,
    },
    explorer_search::{ExplorerSearch, SEARCHES_EXTERNAL_ITEMS},
    explorer_tree::{ExplorerTree, RowDetails},
    file_nesting_list::FileNestingList,
    file_operations::FileOperations,
    filtered_tree::FilteredTree,
    forwarded_commands::register_forwarded,
    item_adding::NewSelection,
    item_copying::CutItems,
    item_dragging::ItemDragging,
    item_pasting::{limit_bringing, register_bringing},
    item_transferring::{limit_transferring, register_transferring},
    loading_commands::register_loading,
    membership::register_membership,
    membership_work::Membership,
    menu_facts::MenuFacts,
    name_field::{NameField, name_field_handler},
    new_item_form::NewItemForm,
    opening_folders::open_folders,
    project_references::{SAVE_PROJECT_FILE, SelectedReference, needs_of_removing, remove_node},
    reference_column::{COLUMNS_SETTING, arranged_columns},
    reference_form::ReferenceForm,
    reference_rows::ReferenceRows,
    remembered_tree::RememberedTree,
    replace_question::REPLACE_FILES,
    search_history::SearchHistoryDirection,
    selecting::{compare_selected, open_files},
    selection_saving::SelectionSaving,
    several_nodes::SeveralNodes,
    showing_all_files::all_files_handler,
    shown_tree::ShownTree,
    tree_changes::TreeChanges,
    tree_following::TreeFollowing,
    tree_returning::TreeReturning,
    typed_word::TypedWord,
    visible_rows::VisibleRows,
};

/// Whether Enter and a double click on a project open its project file, instead of expanding or collapsing the project (SETREE-034).
const OPENS_PROJECT_FILES: Setting<bool> = Setting {
    name: "solution-explorer.open-project-files-with-enter-or-double-click",
    default: true,
    description: "Whether Enter and a double click on a project in the Solution Explorer open its project file. Otherwise they expand or collapse the project.",
};

/// Whether a file that is selected shows in the preview tab (SETOOL-014).
const PREVIEWS_SELECTED_FILES: Setting<bool> = Setting {
    name: "solution-explorer.preview-selected-files",
    default: true,
    description: "Whether selecting a file in the Solution Explorer shows it in the preview tab. It counts only while document-well.open-new-files-as-preview is on.",
};

/// Whether the tree is as it was when the solution was closed (SOLSTATE-040, SOLSTATE-050, OPTPROJ-001).
const RESTORES_TREE: Setting<bool> = Setting {
    name: "solution-explorer.restore-expanded-nodes",
    default: true,
    description: "Whether opening a solution also expands and selects the nodes in the Solution Explorer that were expanded and selected when it was closed, and scrolls to the same place. They are remembered either way.",
};

/// How long Rustide waits for the file that is being written when it exits (EXITING-011).
const EXIT_PATIENCE: Duration = Duration::from_secs(10);

/// The Solution Explorer: toolbar, search box and the open solution's tree (SETREE-004), or the results of a search in its place.
#[derive(Debug)]
pub struct SolutionExplorer {
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The whole tree of the open solution, if any, also while the results of a search are shown instead.
    pub(crate) full_tree: Option<ExplorerTree>,
    /// The rows of the latest snapshot of the solution, while they are built in the background (SETREE-044).
    pub(crate) following: Option<TreeFollowing>,
    /// What the tree has yet to get back of what it showed when the solution was closed, while the solution loads (SOLSTATE-040).
    pub(crate) returning: Option<TreeReturning>,
    /// What the tree gets back once there is one.
    pub(crate) awaited_place: Option<RememberedTree>,
    /// The search box and what it found.
    pub(crate) search: ExplorerSearch,
    /// What saving the selected node, or the one selected last, saves; `None` while no node of the tree is selected.
    pub(crate) selection_saving: Option<SelectionSaving>,
    /// What several selected nodes have in common, once something asked for it since the tree or the selection changed last.
    pub(crate) several_nodes: OnceCell<SeveralNodes>,
    /// The providers of statuses, changed files and Git menu rows (GITLINK-001).
    providers: Entity<SolutionExplorerProviders>,
    /// Whether the pending changes filter is on (GITLINK-024).
    pub(crate) is_pending_changes_filter_on: bool,
    /// The tree the pending changes filter shows, also kept while the filter is off and updated as the providers change.
    pub(crate) filtered_tree: Option<ExplorerTree>,
    /// The changed file nodes of the tree shown and the nodes above them, or `None` while no provider has a state to show.
    changes: Option<TreeChanges>,
    /// What the providers said last, so that a notification that says the same changes nothing.
    last_sources: Option<SourcesSignature>,
    /// The number of the latest changes worked out, so that an older result is dropped.
    changes_generation: u64,
    /// Works out the changed nodes and the filtered tree.
    changes_task: Option<Task<()>>,
    /// The tree control.
    pub(crate) tree_view: Entity<TreeView>,
    /// Works out the tree with a node and everything below it expanded, while that takes (SETREE-036).
    pub(crate) expanding: Option<Task<()>>,
    /// The word typed last in the tree (SETREE-037).
    pub(crate) typed_word: Option<TypedWord>,
    /// The open context menu and the subscription to its events.
    context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Whether the open context menu is that of several selected nodes, so that it acts on what is selected (SECTX-028).
    is_menu_of_several: bool,
    /// A context menu asked for by a right-click, opened at the next render, where a window is at hand: the node, which may have another row by then, and the
    /// pointer's position.
    pending_context_menu: Option<(NodeKey, Point<Pixels>)>,
    /// What does not fit into the toolbar, and the bar with it (SETOOL-022).
    toolbar_overflow: Entity<ToolbarOverflow>,
    /// The drop-down of the File Nesting button.
    pub(crate) file_nesting_list: FileNestingList,
    /// Whether the nesting of files changed while the selected node had a row, so that it is to have one in the new tree too (SENEST-005).
    pub(crate) is_selection_to_be_shown: bool,
    /// The dialog for a new item, while it is open.
    pub(crate) new_item: Option<NewItemForm>,
    /// The dialog for references to projects, while it is open (REFS-001).
    pub(crate) references: Option<ReferenceForm>,
    /// Which row of that dialog is selected.
    pub(crate) reference_selection: ListSelection<ReferenceRows>,
    /// What is known about the selected node when that is a reference to a project.
    pub(crate) selected_reference: Option<SelectedReference>,
    /// The operations on files.
    pub(crate) operations: FileOperations,
    /// What was cut last, until it is pasted or something else is on the clipboard (FILEOP-121).
    pub(crate) cut: Option<CutItems>,
    /// The files on the clipboard, as far as they were seen.
    pub(crate) clipboard_view: ClipboardView,
    /// What is dragged over the tree (FILEOP-150).
    pub(crate) dragging: ItemDragging,
    /// The item that was added last, until the tree has it and it is selected.
    pub(crate) new_selection: Option<NewSelection>,
    /// The field for the name of a file or folder, while one is edited (FILEOP-070).
    pub(crate) name_field: Option<NameField>,
    /// The focus handle of the field that was closed since the explorer was drawn last; the tree gets the focus from it.
    pub(crate) closed_name_field: Option<FocusHandle>,
    /// The focus handle of the tree, which the search box's is inside.
    pub(crate) focus_handle: FocusHandle,
    /// The subscriptions to the solution and the tree control.
    _subscriptions: Vec<Subscription>,
}

impl SolutionExplorer {
    /// Creates the Solution Explorer showing `solution`, and registers its commands.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when one of its commands is already registered.
    pub fn create(solution: &Entity<SolutionService>, app: &mut App) -> Result<Entity<Self>, CommandError> {
        Self::register_settings(app);
        let providers = SolutionExplorerProviders::global(app);
        let explorer = app.new(|context: &mut Context<'_, Self>| {
            let focus_handle = context.focus_handle();
            let tree_view =
                context.new(|_| TreeView::new().with_side_scrolling().with_several_selected().with_row_dragging().with_focus_handle(focus_handle.clone()));
            let subscriptions = Self::subscribe(solution, &tree_view, &providers, context);
            Self {
                solution: solution.clone(),
                full_tree: None,
                following: None,
                returning: None,
                awaited_place: None,
                search: ExplorerSearch::new(context),
                selection_saving: None,
                several_nodes: OnceCell::new(),
                providers: providers.clone(),
                is_pending_changes_filter_on: false,
                filtered_tree: None,
                changes: None,
                last_sources: None,
                changes_generation: 0,
                changes_task: None,
                tree_view,
                expanding: None,
                typed_word: None,
                context_menu: None,
                is_menu_of_several: false,
                pending_context_menu: None,
                toolbar_overflow: ToolbarOverflow::create(TOOLBAR_OVERFLOW, CLOSE_TOOLBAR_OVERFLOW, context),
                file_nesting_list: FileNestingList::default(),
                is_selection_to_be_shown: false,
                new_item: None,
                references: None,
                reference_selection: ListSelection::default(),
                selected_reference: None,
                operations: FileOperations::default(),
                cut: None,
                clipboard_view: ClipboardView::new(context),
                dragging: ItemDragging::default(),
                new_selection: None,
                name_field: None,
                closed_name_field: None,
                focus_handle,
                _subscriptions: subscriptions,
            }
        });
        let current_tree = solution.read(app).tree();
        explorer.update(app, |this, context| this.show_tree(current_tree, context));
        explorer_commands().into_iter().try_for_each(|command| register_command(command, &explorer, app))?;
        Self::register_references(&explorer, app)?;
        Self::register_placeholders(app)?;
        Self::limit_commands(&explorer, app);
        Self::register_tree_state(&explorer, app);
        Self::register_file_states(&explorer, app);
        Self::register_exit(&explorer, app);
        Self::follow_renames(&explorer, app);
        Self::follow_startup_mark(&explorer, app);
        Self::register_place(&explorer, app);
        Ok(explorer)
    }

    /// Follows `solution`, `providers`, and what the user does in `tree_view`.
    fn subscribe(
        solution: &Entity<SolutionService>,
        tree_view: &Entity<TreeView>,
        providers: &Entity<SolutionExplorerProviders>,
        context: &mut Context<'_, Self>,
    ) -> Vec<Subscription> {
        vec![
            context.observe(solution, |this, changed_solution, context| {
                this.show_tree(changed_solution.read(context).tree(), context);
                this.go_on_returning(context);
                this.follow_references(context);
            }),
            context.subscribe(solution, |this, _, event: &SolutionEvent, context| this.follow_added_project(event, context)),
            context.subscribe(tree_view, |this, _, event: &TreeViewEvent, context| this.handle_tree_event(*event, context)),
            context.subscribe(tree_view, |this, _, event: &TreeDragEvent, context| this.handle_tree_drag(event, context)),
            context.observe(providers, |this, _, context| this.refresh_sources(context)),
        ]
    }

    /// Registers what stands for the commands of other features in the menus until those bring them (BUILD-005, RESTORE-022, REFS-040, PROJPROP-001).
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when one of them is already registered.
    fn register_placeholders(app: &mut App) -> Result<(), CommandError> {
        for placeholder in [build_solution_placeholder(), restore_packages_placeholder(), configure_startup_projects_placeholder(), properties_placeholder()] {
            CommandDispatcher::register_placeholder(app, placeholder)?;
        }
        Ok(())
    }

    /// Draws the rows anew when something else is started, which is bold (REFS-030, REFS-045).
    fn follow_startup_mark(explorer: &Entity<Self>, app: &mut App) {
        explorer.update(app, |_, context| {
            context
                .observe_global::<StartupMark>(|this, observer_context| {
                    this.refresh_rows(observer_context);
                    observer_context.notify();
                })
                .detach();
        });
    }

    /// Tells the explorer about files and folders that are renamed anywhere in Rustide, so that they stay selected and expanded (RENAME-037, FILEOP-080).
    fn follow_renames(explorer: &Entity<Self>, app: &mut App) {
        let renamed = explorer.downgrade();
        RenamedFiles::follow(app, move |old, new, follower_app| {
            if let Some(follower) = renamed.upgrade() {
                follower.update(follower_app, |this, context| {
                    this.note_renamed(old, new);
                    this.follow_renamed_cut(old, context);
                });
            }
        });
    }

    /// Lets what the tree shows come back with the solution (SOLSTATE-040).
    fn register_place(explorer: &Entity<Self>, app: &mut App) {
        let (shown, returning) = (explorer.clone(), explorer.clone());
        let window = RememberedWindow {
            name: "solution-explorer",
            setting: Some(&RESTORES_TREE),
            place: Rc::new(move |place_app| shown.read(place_app).place(place_app)),
            put_back: Rc::new(move |place, return_app| returning.update(return_app, |this, context| this.put_back(place, context))),
        };
        if let Err(error) = register_remembered_window(app, explorer, window) {
            tracing::warn!(%error, "what the Solution Explorer shows does not come back with a solution");
        }
    }

    /// Registers the state of the tree with the toolbar and the search box.
    fn register_tree_state(explorer: &Entity<Self>, app: &mut App) {
        let shown = explorer.clone();
        if let Err(id) = StateRegistry::register_long(
            app,
            "solution-explorer.tree",
            "The Solution Explorer: its toolbar buttons, which of them do not fit and whether the bar with those is open, its search box, the index topRow of the first of its rows that is in view, its visible rows from firstRow on out of rowCount with whether each is selected and whether its project does not include it, or that it is withheld because it lies outside of the folders of the one who asks, the node selected last, the row that the keys go on from, the name being edited with its node, text and the message why it cannot be used, the context menu of what is selected, whether nodes are still being expanded, what a person drags over the tree with the target and what a drop does there, or null, and whether the rows of a changed solution are still being worked out.",
            Rc::new(move |reader_app: &App, part: StatePart| shown.read(reader_app).state(part, reader_app)),
        ) {
            tracing::warn!(id, "the Solution Explorer's state is already registered");
        }
    }

    /// Registers what belongs to references between projects beside their commands: the columns of the dialog, its question, its state, and the rows of the
    /// menu Project (REFS-013, REFS-014, REFS-030, REFS-051).
    fn register_references(explorer: &Entity<Self>, app: &mut App) -> Result<(), CommandError> {
        register_column_commands(app, arranged_columns(), |_| {})?;
        let needing = explorer.clone();
        let needs = move |_: &CommandArguments, needs_app: &App| -> Result<Vec<&'static AgentPermission>, &'static str> {
            Ok(needing.read(needs_app).needs_of_confirming())
        };
        CommandDispatcher::set_agent_needs(app, CONFIRM_REFERENCES, Rc::new(needs));
        let removing = explorer.clone();
        let needs_of_removal = move |arguments: &CommandArguments, needs_app: &App| needs_of_removing(removing.read(needs_app), arguments, needs_app);
        CommandDispatcher::set_agent_needs(app, REMOVE, Rc::new(needs_of_removal));
        if let Err(name) = SettingsRegistry::register(app, &COLUMNS_SETTING) {
            tracing::warn!(name, "the setting for the columns of the dialog for references is already registered");
        }
        for kind in [SAVE_PROJECT_FILE, DELETE_ITEMS, REPLACE_FILES] {
            if let Err(error) = QuestionService::register(app, kind) {
                tracing::warn!(%error, "nobody can be asked about unsaved edits of a project file or about a deletion");
            }
        }
        let items = [ADD_PROJECT_REFERENCE, SET_AS_STARTUP_PROJECT, CONFIGURE_STARTUP_PROJECTS, MANAGE_PROJECT_PACKAGES].map(MenuItem::Command).to_vec();
        let group = MenuGroup { id: "solution-explorer.references", menu: &["Project"], place: GroupPlace::new(100), items };
        if let Err(error) = register_menu_group(app, group) {
            tracing::warn!(%error, "the menu Project has no rows for references");
        }
        let shown = explorer.clone();
        if let Err(id) = StateRegistry::register_long(
            app,
            "solution-explorer.references",
            "The dialog for references to projects, or null while it is closed: the project, the text searched for, or withheld with the reason why it is not told, the other projects from firstRow on out of rowCount with their name, path, check and why it cannot be turned over, the selected one, the message, the columns, and whether OK is enabled.",
            Rc::new(move |reader_app: &App, part: StatePart| shown.read(reader_app).references_state(part, reader_app)),
        ) {
            tracing::warn!(id, "the state of the dialog for references is already registered");
        }
        Ok(())
    }

    /// Registers the settings that the explorer follows.
    fn register_settings(app: &mut App) {
        for setting in [&SEARCHES_EXTERNAL_ITEMS, &OPENS_PROJECT_FILES, &PREVIEWS_SELECTED_FILES, &RESTORES_TREE] {
            if let Err(name) = SettingsRegistry::register(app, setting) {
                tracing::warn!(name, "the Solution Explorer's setting is already registered");
            }
        }
    }

    /// Registers what is finished before Rustide ends: the item that an operation on files is making.
    fn register_exit(explorer: &Entity<Self>, app: &mut App) {
        let exiting = explorer.clone();
        let finish = Rc::new(move |finish_app: &mut App| exiting.update(finish_app, Self::finish_operations));
        if let Err(error) = register_exit_work(app, ExitWork { name: "Solution Explorer", limit: EXIT_PATIENCE, finish }) {
            tracing::warn!(%error, "Rustide does not wait for operations on files when it exits");
        }
    }

    /// Registers the states of the dialog for a new item and of the operations on files (FILEOP-213, FILEOP-214).
    fn register_file_states(explorer: &Entity<Self>, app: &mut App) {
        let (form_explorer, operations_explorer) = (explorer.clone(), explorer.clone());
        let registered = [
            StateRegistry::register(
                app,
                "solution-explorer.new-item",
                "The dialog Add New Item, or null while it is closed: the folder that the item goes to, the name typed, the message why it cannot be used, and whether Add is enabled.",
                Rc::new(move |reader_app| {
                    let form = form_explorer.read(reader_app).new_item.as_ref();
                    form.map_or(Value::Null, |open| open.to_json_for(&FileAccess::now(reader_app)))
                }),
            ),
            StateRegistry::register(
                app,
                "solution-explorer.file-operations",
                "The last operations that made, copied, cut, pasted, added, renamed or deleted files and folders, took links out of projects, excluded items from projects or included them, or changed references, oldest first: each with its number, kind, target, how many items are done out of the total, and its result: running, succeeded, stopped, or failed with each item that failed and the reason. When references were changed and the packages could not be restored after it, restoreRefusal says why.",
                Rc::new(move |reader_app| operations_explorer.read(reader_app).operations.to_json_for(&FileAccess::now(reader_app))),
            ),
        ];
        for id in registered.into_iter().filter_map(Result::err) {
            tracing::warn!(id, "a state of the Solution Explorer is already registered");
        }
    }

    /// Says when Back, Forward and Home can run and have something to do (SETOOL-017, SETOOL-020), when something can be added or renamed (FILEOP-004,
    /// FILEOP-011), and when a startup project can be chosen (STARTBAR-013), a project added (NEWPROJ-065, NEWPROJ-066) or the nesting of files changed
    /// (SENEST-005).
    fn limit_commands(explorer: &Entity<Self>, app: &mut App) {
        for (id, direction) in [(BACK, SearchHistoryDirection::Back), (FORWARD, SearchHistoryDirection::Forward)] {
            let enabled = explorer.clone();
            CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| enabled.read(enabled_app).search.history().neighbor(direction).is_some()));
        }
        let checked = explorer.clone();
        CommandDispatcher::set_run_check(app, HOME, Rc::new(move |checked_app| checked.read(checked_app).check_can_go_home(checked_app)));
        limit_bringing(explorer, app);
        limit_transferring(explorer, app);
        for id in [RENAME, DELETE, CUT, COPY, EXCLUDE_FROM_PROJECT, INCLUDE_IN_PROJECT] {
            let changing = explorer.clone();
            CommandDispatcher::set_run_check(app, id, Rc::new(move |asked_app| changing.read(asked_app).check_can_operate(asked_app)));
        }
        Self::limit_adding(explorer, app);
        let enablements: [(CommandId, ExplorerEnablement); 29] = [
            // Without the feature that starts projects there is nothing that a startup project could be chosen for.
            (SET_AS_STARTUP_PROJECT, |_this, enabled_app| CommandDispatcher::is_implemented(enabled_app, SELECT_STARTUP_ITEM)),
            // The same holds for the feature with the NuGet windows.
            (MANAGE_PROJECT_PACKAGES, |this, enabled_app| {
                CommandDispatcher::is_implemented(enabled_app, MANAGE_PACKAGES) && this.project_file_of(None, enabled_app).is_ok()
            }),
            // The same holds for the feature that shows comparisons.
            (COMPARE_WITH, |_this, enabled_app| CommandDispatcher::is_implemented(enabled_app, COMPARE_FILES)),
            (COMPARE_SELECTED, |_this, enabled_app| CommandDispatcher::is_implemented(enabled_app, COMPARE_FILES)),
            (SELECT_ALL, |this, _enabled_app| this.full_tree.is_some()),
            (ADD_NEW_PROJECT, |this, enabled_app| this.can_add_project_here(CREATE_PROJECT_IN_SOLUTION, enabled_app)),
            (ADD_EXISTING_PROJECT, |this, enabled_app| this.can_add_project_here(ADD_PROJECT_TO_SOLUTION, enabled_app)),
            (ADD_NEW_ITEM, Self::can_add_item_here),
            (ADD_NEW_FOLDER, Self::can_add_folder_here),
            (CONFIRM_NEW_ITEM, |this, enabled_app| this.check_can_confirm(enabled_app).is_ok()),
            (PENDING_CHANGES_FILTER, |this, _enabled_app| this.full_tree.is_some()),
            (ADD_PROJECT_REFERENCE, Self::can_add_references_here),
            (CONFIRM_REFERENCES, |this, enabled_app| this.check_can_confirm_references(enabled_app).is_ok()),
            (REMOVE, Self::can_remove),
            // Both have the shortcut F2, and each is for what the other one does not rename.
            (RENAME, Self::can_rename_here),
            (RENAME_IN_SOLUTION, |this, _enabled_app| this.is_part_of_solution_selected()),
            (SET_RENAME_TEXT, |this, _enabled_app| this.is_editing_name()),
            (CONFIRM_RENAME, |this, _enabled_app| this.is_editing_name()),
            (CANCEL_RENAME, |this, _enabled_app| this.is_editing_name()),
            // Both have the shortcut Del, and what can be done with a reference or a link is to remove it.
            (DELETE, Self::can_delete_here),
            (EXCLUDE_FROM_PROJECT, |this, enabled_app| this.can_change_membership_here(Membership::Excluded, enabled_app)),
            (INCLUDE_IN_PROJECT, |this, enabled_app| this.can_change_membership_here(Membership::Included, enabled_app)),
            (CUT, Self::can_copy_here),
            (COPY, Self::can_copy_here),
            (CANCEL_CUT, |this, _enabled_app| this.has_cut()),
            (SHOW_ALL_FILES, Self::can_toggle_all_files),
            (FILE_NESTING, |this, _enabled_app| this.full_tree.is_some()),
            (FILE_NESTING_LIST, |this, _enabled_app| this.full_tree.is_some()),
            (SELECT_FILE_NESTING_SET, Self::can_choose_file_nesting_set),
        ];
        for (id, is_enabled) in enablements {
            let enabled = explorer.clone();
            CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| is_enabled(enabled.read(enabled_app), enabled_app)));
        }
    }

    /// Says when something can be added to what is selected, and what an agent needs for it (FILEOP-004, FILEOP-210).
    fn limit_adding(explorer: &Entity<Self>, app: &mut App) {
        let checks: [(CommandId, ExplorerCheck); 5] = [
            (ADD_NEW_ITEM, Self::check_can_add_item),
            (ADD_NEW_FOLDER, Self::check_can_operate),
            (CONFIRM_NEW_ITEM, Self::check_can_confirm),
            (ADD_PROJECT_REFERENCE, Self::check_can_add_references),
            (CONFIRM_REFERENCES, Self::check_can_confirm_references),
        ];
        for (id, check) in checks {
            let asked = explorer.clone();
            CommandDispatcher::set_run_check(app, id, Rc::new(move |asked_app| check(asked.read(asked_app), asked_app)));
            let adding = explorer.clone();
            let needs = Rc::new(move |arguments: &CommandArguments, needs_app: &App| Ok(adding.read(needs_app).needs_to_add(id, arguments, needs_app)));
            CommandDispatcher::set_agent_needs(app, id, needs);
        }
    }

    /// Returns whether the command `adding` of another feature can add a project to the selected node now.
    fn can_add_project_here(&self, adding: CommandId, app: &App) -> bool {
        CommandDispatcher::is_implemented(app, adding) && CommandDispatcher::is_enabled(app, adding) && self.solution_folder_of(None).is_ok()
    }

    /// Returns the tree that the view without a search starts from: the filtered tree while the pending changes filter is on, otherwise the full tree.
    pub(crate) fn base_tree(&self) -> Option<&ExplorerTree> {
        if self.is_pending_changes_filter_on { self.filtered_tree.as_ref() } else { self.full_tree.as_ref() }
    }

    /// Returns the tree that the view without a search starts from, to change what is selected or expanded in it.
    pub(crate) fn base_tree_mut(&mut self) -> Option<&mut ExplorerTree> {
        if self.is_pending_changes_filter_on { self.filtered_tree.as_mut() } else { self.full_tree.as_mut() }
    }

    /// Returns the tree shown: the results of a search, or else the tree beneath them, if a solution is open.
    pub(crate) fn shown_tree(&self) -> Option<&ExplorerTree> {
        self.search.results().or_else(|| self.base_tree())
    }

    /// Has the file or folder that was renamed from `old` to `new`, and everything below it, stay selected and expanded once the trees have the new names
    /// (RENAME-037, FILEOP-080).
    fn note_renamed(&mut self, old: &Path, new: &Path) {
        for tree in self.full_tree.iter_mut().chain(&mut self.filtered_tree).chain(self.search.results_mut()) {
            tree.note_renamed(old, new);
        }
    }

    /// Returns the tree shown, to change what is selected or expanded in it.
    pub(crate) fn shown_tree_mut(&mut self) -> Result<&mut ExplorerTree, String> {
        if self.search.results().is_some() {
            return self.search.results_mut().ok_or_else(no_solution);
        }
        self.base_tree_mut().ok_or_else(no_solution)
    }

    /// Shows the tree snapshot `tree`, keeping the expansion and selection of nodes that are still there. The results of a search follow it, and end with the
    /// solution (SESEARCH-056, SESEARCH-058).
    fn show_tree(&mut self, tree: Option<Arc<SolutionTree>>, context: &mut Context<'_, Self>) {
        // What the search says of the solution depends on whether it is still loading, which may be all that changed.
        context.notify();
        match (tree, &mut self.full_tree) {
            (None, None) => {}
            (None, full_tree) => {
                let closed = full_tree.take();
                self.following = None;
                self.returning = None;
                self.awaited_place = None;
                let filtered = self.filtered_tree.take();
                self.changes = None;
                self.last_sources = None;
                self.changes_task = None;
                self.changes_generation = self.changes_generation.saturating_add(1);
                if let Some(filtered) = filtered {
                    drop_in_background(filtered, context);
                }
                self.abandon_adding(context);
                self.file_nesting_list.set_open(false);
                self.is_selection_to_be_shown = false;
                self.clear_search(context);
                self.search.forget_history();
                self.follow_selection(context);
                self.refresh_rows(context);
                drop_in_background(closed, context);
            }
            (Some(tree), None) => {
                let filtered = self.is_pending_changes_filter_on.then(|| Arc::clone(&tree));
                self.full_tree = Some(ExplorerTree::full(tree));
                if let Some(solution) = filtered {
                    self.filtered_tree = Some(empty_filtered_tree(solution));
                }
                self.refresh_rows(context);
                self.select_new_item(context);
                self.refresh_sources(context);
                if let Some(place) = self.awaited_place.take() {
                    self.put_back(place, context);
                }
            }
            (Some(tree), Some(_)) => self.follow_tree(tree, context),
        }
    }

    /// Expands the file that the selected one came to nest under when the nesting of files changed, if that hides a row that was there before (SENEST-005).
    /// Until the tree shown is one with the new nesting, that waits.
    fn show_selection_after_nesting(&mut self) {
        if !self.is_selection_to_be_shown {
            return;
        }
        let Some(current) = self.full_tree.as_ref().map(|full_tree| Arc::clone(full_tree.solution_tree())) else { return };
        let Ok(tree) = self.shown_tree_mut() else { return };
        if let Some(node_id) = tree.selected().filter(|_| Arc::ptr_eq(tree.solution_tree(), &current)) {
            tree.select(node_id);
            self.is_selection_to_be_shown = false;
        }
    }

    /// Reads what the providers say changed in the tree, and works out the changed nodes and the pending changes filter from it in the background
    /// (GITLINK-021, GITLINK-024).
    pub(crate) fn refresh_sources(&mut self, context: &mut Context<'_, Self>) {
        let Some(tree) = self.full_tree.as_ref().map(ExplorerTree::solution_tree).cloned() else {
            self.changes_generation = self.changes_generation.saturating_add(1);
            self.changes_task = None;
            self.changes = None;
            self.last_sources = None;
            self.filtered_tree = None;
            self.refresh_rows(context);
            return;
        };
        let registered = self.providers.read(context).all().to_vec();
        let mut providers = Vec::with_capacity(registered.len());
        for provider in &registered {
            let paths = (provider.changed_files)(context);
            providers.push((provider.id, paths));
        }
        if self.last_sources.as_ref().is_some_and(|last| last.is_same(&tree, &providers)) {
            return;
        }
        let changed: Vec<Arc<[PathBuf]>> = providers.iter().filter_map(|(_, paths)| paths.clone()).collect();
        self.last_sources = Some(SourcesSignature { tree: Arc::clone(&tree), providers });
        let is_ready = !changed.is_empty();
        self.changes_generation = self.changes_generation.saturating_add(1);
        let generation = self.changes_generation;
        if !is_ready {
            self.changes_task = None;
            self.changes = None;
            if self.is_pending_changes_filter_on {
                self.show_filtered_rows(empty_filtered_rows(tree), context);
            }
            self.refresh_rows(context);
            context.notify();
            return;
        }
        if self.is_pending_changes_filter_on && self.filtered_tree.is_none() {
            self.filtered_tree = Some(empty_filtered_tree(Arc::clone(&tree)));
        }
        let include_filtered = self.is_pending_changes_filter_on;
        let computing = context.background_spawn(async move { compute_changes(tree, &changed, include_filtered) });
        self.changes_task = Some(context.spawn(async move |explorer, task_context| {
            let computed = computing.await;
            if explorer.update(task_context, |this, update_context| this.finish_changes(generation, computed, update_context)).is_err() {
                tracing::debug!("the Solution Explorer was gone before the changed files were ready");
            }
        }));
    }

    /// Takes over what the background work worked out for the changed files, unless a newer one was asked for or the solution changed meanwhile. The
    /// pending changes filter keeps what the user expanded or collapsed as its rows are worked out again (GITLINK-024, GITBASE-015).
    fn finish_changes(&mut self, generation: u64, computed: ComputedChanges, context: &mut Context<'_, Self>) {
        if generation != self.changes_generation {
            drop_in_background(computed, context);
            return;
        }
        let Some(tree) = self.full_tree.as_ref().map(ExplorerTree::solution_tree).cloned() else {
            drop_in_background(computed, context);
            return;
        };
        if !computed.changes.is_for(&tree) {
            drop_in_background(computed, context);
            return;
        }
        let ComputedChanges { changes, rows } = computed;
        if let Some(replaced) = self.changes.replace(changes) {
            drop_in_background(replaced, context);
        }
        if self.is_pending_changes_filter_on {
            if let Some(rows) = rows {
                self.show_filtered_rows(rows, context);
            }
        } else if let Some(rows) = rows {
            drop_in_background(rows, context);
        }
        self.refresh_rows(context);
        context.notify();
    }

    /// Shows `rows`, which were built with every node expanded, in the pending changes filter, keeping what is expanded and selected there, or selecting what
    /// is beside a selected node that they no longer have (OUTSIDE-062, OUTSIDE-064). The search in the filter follows.
    fn show_filtered_rows(&mut self, rows: VisibleRows, context: &mut Context<'_, Self>) {
        match self.filtered_tree.as_mut() {
            Some(filtered) => {
                let replaced = filtered.replace_rows(rows, &Expansion::all());
                filtered.select_beside_gone(&replaced);
                drop_in_background(replaced, context);
            }
            None => self.filtered_tree = Some(ExplorerTree::results(rows)),
        }
        self.refresh_search_for_base(context);
        self.follow_selection(context);
    }

    /// Turns the pending changes filter on or off (GITLINK-024, SETOOL-011). Its rows are worked out in the background only while it is on.
    pub(crate) fn toggle_pending_changes_filter(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.full_tree.is_none() {
            return Err(no_solution());
        }
        let selected = self.shown_tree().and_then(ExplorerTree::selected_key).cloned();
        self.is_pending_changes_filter_on = !self.is_pending_changes_filter_on;
        if self.is_pending_changes_filter_on {
            if self.filtered_tree.is_none()
                && let Some(tree) = self.full_tree.as_ref()
            {
                self.filtered_tree = Some(empty_filtered_tree(Arc::clone(tree.solution_tree())));
            }
            if let Some(tree) = self.filtered_tree.as_mut() {
                tree.clear_selected();
                if let Some(key) = selected.as_ref()
                    && let Some(node_id) = tree.find(key)
                {
                    tree.select(node_id);
                }
            }
            self.last_sources = None;
            self.follow_selection(context);
            self.refresh_rows(context);
            self.refresh_sources(context);
            context.notify();
            return Ok(());
        }
        if let Some(replaced) = self.filtered_tree.take() {
            drop_in_background(replaced, context);
        }
        if let Some(tree) = self.full_tree.as_mut()
            && let Some(key) = selected.as_ref()
            && let Some(node_id) = tree.find(key)
        {
            tree.select(node_id);
        }
        self.refresh_search_for_base(context);
        self.follow_selection(context);
        self.refresh_rows(context);
        context.notify();
        Ok(())
    }

    /// Returns the status glyph of the node `node`: the first provider's status for its path, for a file, a folder (the padlock while known and unchanged), a
    /// project (judged by its own file) and the solution (judged by its own file), and none for virtual or non-file nodes, for a project that is not loaded
    /// (SETREE-042) and while no provider has a state (GITLINK-020, GITLINK-021, GITLINK-022).
    fn node_status(&self, node: &SolutionNode, app: &App) -> Option<TreeStatus> {
        match node.kind() {
            NodeKind::File(_) | NodeKind::Solution | NodeKind::Project(_) | NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder => {
                let path = node.path()?;
                self.providers.read(app).all().iter().find_map(|provider| (provider.file_status)(path, app))
            }
            NodeKind::SolutionFolder
            | NodeKind::FailedProject
            | NodeKind::UnloadedProject
            | NodeKind::UnloadedProjectText
            | NodeKind::Dependencies
            | NodeKind::DependencyGroup(_)
            | NodeKind::Dependency(_) => None,
        }
    }

    /// Returns the rows at `range` of the tree shown, with their status glyphs and tooltips, and in bold where Start starts them (GITLINK-022, REFS-030,
    /// SETREE-042).
    fn tree_rows(&self, range: Range<usize>, app: &App) -> Vec<TreeRow> {
        self.shown_tree().map_or_default(|shown| shown.tree_rows(range, |node| self.row_details(shown, node, app)))
    }

    /// Returns what the row of `node` in `tree` shows that the node does not know: its status glyph, whether it is bold because Start starts it (REFS-030,
    /// REFS-045), and its tooltip.
    fn row_details(&self, tree: &ExplorerTree, node: &SolutionNode, app: &App) -> RowDetails {
        RowDetails {
            status: self.node_status(node, app),
            is_bold: is_started(node, StartupMark::now(app)),
            is_cut: self.is_cut(node.key()) && node.path().is_some_and(|path| FileAccess::now(app).check(path, None).is_ok()),
            tooltip: self.failure_reason(tree, node, app),
            is_withheld: self.is_withheld(node, app),
        }
    }

    /// Returns why the project above `node` in `tree` could not be loaded, when `node` is the row below such a project (SETREE-042). The tool that failed
    /// wrote the reason.
    fn failure_reason(&self, tree: &ExplorerTree, node: &SolutionNode, app: &App) -> Option<SharedString> {
        if node.kind() != NodeKind::UnloadedProjectText {
            return None;
        }
        let project = tree.node(node.parent()?)?.path()?;
        match self.solution.read(app).session()?.project_state(project)? {
            ProjectState::Failed { message } => outside_text(message),
            ProjectState::Loading | ProjectState::Loaded(_) | ProjectState::Outdated { .. } | ProjectState::Unloaded => None,
        }
    }

    /// Returns the context menu of the node `node_id` of `tree`, with the "Git" submenu filled by what the providers give it (GITLINK-025), or that of all
    /// selected nodes when it is one of several.
    fn context_menu_for(&self, tree: &ExplorerTree, node_id: NodeId, app: &App) -> Vec<MenuItem> {
        if let Some(items) = self.menu_of_several_with(node_id, app) {
            return items;
        }
        let (Some(node), Some(session)) = (tree.node(node_id), self.solution.read(app).session()) else { return Vec::new() };
        let Some(facts) = MenuFacts::of_node(tree, session, node_id, |is_wanted| self.is_any_copied(app, is_wanted)) else { return Vec::new() };
        let items = context_menu(facts);
        if !items.iter().any(|item| matches!(item, MenuItem::Submenu { label: "Git", .. })) {
            return items;
        }
        let menu_node = TreeMenuNode { kind: node.kind(), path: node.path().map(PathBuf::as_path) };
        let registry = self.providers.read(app);
        let (mut git_rows, mut has_provider) = (Vec::new(), false);
        for provider in registry.all() {
            has_provider = true;
            let rows = (provider.context_menu_rows)(menu_node, app);
            if rows.is_empty() {
                continue;
            }
            if !git_rows.is_empty() {
                git_rows.push(MenuItem::Separator);
            }
            git_rows.extend(rows);
        }
        if !has_provider {
            // Nothing gives the submenu rows, so it stays marked as not implemented (NOTDONE-007).
            return items;
        }
        let mut pending = Some(git_rows);
        items
            .into_iter()
            .map(|item| match item {
                MenuItem::Submenu { label: "Git", .. } => MenuItem::submenu_of_feature("Git", pending.take().unwrap_or_default()),
                other @ (MenuItem::Command(_)
                | MenuItem::DisabledCommand(_)
                | MenuItem::CommandRow(_)
                | MenuItem::Submenu { .. }
                | MenuItem::EmptySubmenu { .. }
                | MenuItem::Separator) => other,
            })
            .collect()
    }

    /// Works out what saving the selected node saves, and tells the shell that it changed (FILECMD-037). It has a row again if a change of the nesting of files
    /// took that away.
    pub(crate) fn follow_selection(&mut self, context: &mut Context<'_, Self>) {
        self.show_selection_after_nesting();
        self.several_nodes.take();
        self.selection_saving =
            self.shown_tree().and_then(|tree| tree.last_selected().and_then(|node_id| SelectionSaving::new(Arc::clone(tree.solution_tree()), node_id)));
        self.follow_selected_reference(context);
        context.notify();
    }

    /// Tells the tree control how many rows there are, which one is selected, where to get those it draws and which has the field for a name.
    pub(crate) fn refresh_rows(&mut self, context: &mut Context<'_, Self>) {
        self.several_nodes.take();
        let row_count = self.shown_tree().map_or(0, |tree| tree.rows().row_count());
        let selected = self.shown_tree().and_then(ExplorerTree::selected_row);
        let explorer = context.entity().downgrade();
        self.tree_view.update(context, |tree_view, tree_context| {
            let build_rows = move |range: Range<usize>, app: &App| explorer.upgrade().map_or_default(|shown| shown.read(app).tree_rows(range, app));
            tree_view.set_row_source(row_count, build_rows, selected, tree_context);
        });
        self.follow_name_field(context);
        self.read_open_folders(context);
    }

    /// Reacts to a click in the tree control by running the command a user's click stands for (AGENTS.md rule 22).
    fn handle_tree_event(&mut self, event: TreeViewEvent, context: &mut Context<'_, Self>) {
        let index = match event {
            TreeViewEvent::Selected(index)
            | TreeViewEvent::Toggled(index)
            | TreeViewEvent::Activated(index)
            | TreeViewEvent::SelectionChanged { index, .. }
            | TreeViewEvent::ContextMenuRequested { index, .. } => index,
            TreeViewEvent::ButtonPressed { .. } | TreeViewEvent::HeadingClicked(_) | TreeViewEvent::CheckClicked(_) => return,
        };
        let Some((tree, node_id)) = self.shown_tree().and_then(|tree| tree.node_at(index).map(|node_id| (tree, node_id))) else { return };
        let toggle = if tree.is_expanded(node_id) { COLLAPSE_NODE } else { EXPAND_NODE };
        let is_one_of_several = tree.is_several_selected() && tree.is_selected(node_id);
        let commands = match event {
            TreeViewEvent::Selected(_) => vec![SELECT_NODE],
            TreeViewEvent::SelectionChanged { change, .. } => {
                self.run_with_selection(node_id, change, context);
                return;
            }
            TreeViewEvent::Activated(_) => iter::once(SELECT_NODE).chain(activation_of(tree, node_id, context)).collect(),
            TreeViewEvent::Toggled(_) => vec![SELECT_NODE, toggle],
            TreeViewEvent::ContextMenuRequested { position, .. } => {
                self.pending_context_menu = tree.node(node_id).map(|node| (node.key().clone(), position));
                context.notify();
                // The menu of several rows leaves them selected (SECTX-028).
                if is_one_of_several { Vec::new() } else { vec![SELECT_NODE] }
            }
            TreeViewEvent::ButtonPressed { .. } | TreeViewEvent::HeadingClicked(_) | TreeViewEvent::CheckClicked(_) => return,
        };
        self.run_on_node(commands, node_id, context);
    }

    /// Selects the node `node_id` in the way `change` says, by command.
    fn run_with_selection(&self, node_id: NodeId, change: SelectionChange, context: &mut Context<'_, Self>) {
        let Some(key) = self.shown_tree().and_then(|tree| tree.node(node_id)).map(|node| node.key().clone()) else { return };
        let arguments = CommandArguments::default().with("node", key.as_str()).with("selection", change.name());
        context.defer(move |app| {
            let outcome = CommandDispatcher::run(SELECT_NODE, &arguments, app);
            tracing::debug!(?outcome, "tree");
        });
    }

    /// Does what Enter does in the tree to the selected node, the same as a double click on it (SETREE-033). Several nodes are opened when all of them are
    /// files, and otherwise nothing happens (FILEOP-141).
    pub(crate) fn activate_selected(&self, context: &mut Context<'_, Self>) {
        if self.shown_tree().is_some_and(ExplorerTree::is_several_selected) {
            if self.kind_selected(context) == SelectedKind::File {
                context.defer(|app| {
                    let outcome = CommandDispatcher::run(OPEN, &CommandArguments::default(), app);
                    tracing::debug!(?outcome, "tree");
                });
            }
            return;
        }
        let Some((tree, node_id)) = self.shown_tree().and_then(|tree| tree.selected().map(|node_id| (tree, node_id))) else { return };
        if let Some(command) = activation_of(tree, node_id, context) {
            self.run_on_node(vec![command], node_id, context);
        }
    }

    /// Runs `commands` on the node `node_id` of the tree shown. They run after the current update, because their handlers update the explorer themselves.
    pub(crate) fn run_on_node(&self, commands: Vec<CommandId>, node_id: NodeId, context: &mut Context<'_, Self>) {
        let Some(key) = self.shown_tree().and_then(|tree| tree.node(node_id)).map(|node| node.key().clone()) else { return };
        let arguments = CommandArguments::default().with("node", key.as_str());
        context.defer(move |app| {
            for command in commands {
                let outcome = CommandDispatcher::run(command, &arguments, app);
                tracing::debug!(%command, ?outcome, "tree");
            }
        });
    }

    /// Returns whether the context menu of a node is open, also while the command chosen from it starts.
    pub(crate) const fn is_context_menu_open(&self) -> bool {
        self.context_menu.is_some()
    }

    /// Returns the node of the tree shown whose key is `key`, or why there is none (SESEARCH-082).
    pub(crate) fn find_node(&self, key: &str) -> Result<NodeId, String> {
        let tree = self.shown_tree().ok_or_else(no_solution)?;
        let place = if tree.searched().is_some() { " among the search results" } else { "" };
        tree.find(&NodeKey::from(key)).ok_or_else(|| format!("no node{place} has the key {key}"))
    }

    /// Selects the node whose key is `key`, expanding its ancestors so that it is visible. An item that was added and is not in the tree yet does not take the
    /// selection away later.
    pub(crate) fn select_node(&mut self, key: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let node_id = self.find_node(key)?;
        self.shown_tree_mut()?.select(node_id);
        self.show_selection(context);
        self.scroll_to_keyboard_row(context);
        Ok(())
    }

    /// Closes the context menu when it is that of several selected nodes, since other ones are selected now.
    pub(crate) fn close_menu_of_several(&mut self, context: &mut Context<'_, Self>) {
        if mem::take(&mut self.is_menu_of_several) && self.context_menu.take().is_some() {
            self.tree_view.update(context, |tree_view, tree_context| tree_view.set_context_row(None, tree_context));
            context.notify();
        }
    }

    /// Expands the node whose key is `key` when `is_expanded`, or collapses it otherwise. The solution is always expanded (SETREE-011). Collapsing gives up
    /// what is being expanded in the background (SETREE-036).
    fn set_node_expanded(&mut self, key: &str, is_expanded: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        let node_id = self.find_node(key)?;
        let tree = self.shown_tree_mut()?;
        if !tree.has_children(node_id) {
            return Err(format!("the node {key} has no children"));
        }
        if !is_expanded && node_id == tree.solution_tree().root() {
            return Err("the solution is always expanded".to_owned());
        }
        tree.set_expanded(node_id, is_expanded);
        self.leave_place_to_user();
        if !is_expanded {
            self.expanding = None;
            self.keep_shown_selected(context);
        }
        self.refresh_rows(context);
        context.notify();
        Ok(())
    }

    /// Takes the nodes out of a selection of several that have no row any more, since something above them was collapsed (FILEOP-140).
    fn keep_shown_selected(&mut self, context: &mut Context<'_, Self>) {
        let Ok(tree) = self.shown_tree_mut() else { return };
        if tree.is_several_selected() {
            tree.keep_shown_selected();
            self.follow_selection(context);
        }
    }

    /// Returns the explorer's state: its toolbar buttons, its search, the visible rows of `part`, the selected node and that node's context menu. The work for
    /// it depends on the number of those rows only (LONGSTATE-030).
    fn state(&self, part: StatePart, app: &App) -> Value {
        let tree = self.shown_tree();
        let selected = tree.and_then(|shown| shown.last_selected().map(|node_id| (shown, node_id)));
        let rows = tree.map_or_default(|shown| shown.rows_state(part, |node| self.row_details(shown, node, app)));
        json!({
            "toolbar": toolbar_state(&self.toolbar_items(app), app),
            "toolbarOverflow": self.toolbar_overflow.read(app).state(),
            "search": self.search_state(app),
            "rows": rows,
            "topRow": self.tree_view.read(app).first_row_in_view(app),
            "firstRow": part.start(),
            "rowCount": tree.map_or(0, |shown| shown.rows().row_count()),
            "selectedNode": selected.and_then(|(shown, node_id)| shown.node(node_id)).filter(|node| !self.is_withheld(node, app)).map(|node| node.key().as_str()),
            "selectedRow": tree.and_then(ExplorerTree::keyboard_row),
            "editedName": self.edited_name_state(app),
            "contextMenu": selected.map(|(shown, node_id)| menu_rows_state(&self.context_menu_for(shown, node_id, app), app)),
            "isContextMenuOpen": self.context_menu.is_some(),
            "isExpandingDescendants": self.expanding.is_some(),
            "isFollowingSolution": self.following.is_some(),
            "drag": self.drag_state(),
        })
    }

    /// Opens the context menu of the node whose key is `key` at `position` in the window (SECTX-001). Its rows act on that node, whatever is selected by the
    /// time one is chosen (SECTX-028).
    fn open_context_menu(&mut self, key: &NodeKey, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some((tree, node_id)) = self.shown_tree().and_then(|tree| tree.find(key).map(|node_id| (tree, node_id))) else { return };
        let Some(index) = tree.rows().row_of(node_id) else { return };
        let is_of_several = tree.is_several_selected() && tree.is_selected(node_id);
        let items = self.context_menu_for(tree, node_id, context);
        // The rows for several nodes act on what is selected, which would be long to name in each of them.
        let items = if is_of_several { items } else { acting_on_node(items, key, context) };
        if items.is_empty() {
            return;
        }
        let popup = context.new(|popup_context| MenuPopup::new(items, position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, context| match event {
            MenuPopupEvent::Dismissed => {
                this.context_menu = None;
                this.is_menu_of_several = false;
                this.tree_view.update(context, |tree_view, tree_context| tree_view.set_context_row(None, tree_context));
                context.notify();
            }
        });
        self.context_menu = Some((popup, subscription));
        self.is_menu_of_several = is_of_several;
        self.tree_view.update(context, |tree_view, tree_context| tree_view.set_context_row(Some(index), tree_context));
        context.notify();
    }

    /// Collapses every node of the tree shown except the root. When that hides the selected node, the nearest one above it that is shown is selected
    /// (SETOOL-007, SESEARCH-051).
    fn collapse_all(&mut self, context: &mut Context<'_, Self>) {
        if let Ok(tree) = self.shown_tree_mut() {
            tree.collapse_all();
            tree.select_shown();
        }
        self.leave_place_to_user();
        self.expanding = None;
        self.follow_selection(context);
        self.refresh_rows(context);
    }

    /// Returns the node whose key is `key`, or the selected one when `key` is `None`, or why there is none.
    pub(crate) fn node_or_selected(&self, key: Option<&str>) -> Result<NodeId, String> {
        let tree = self.shown_tree().ok_or_else(no_solution)?;
        key.map_or_else(|| tree.only_selected(), |key| self.find_node(key))
    }

    /// Collapses the node whose key is `key`, or the selected one, and every node below it (SECTX-003). A node that has none fails, as its menu may have no
    /// row for this (SECTX-025).
    fn collapse_descendants(&mut self, key: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let node_id = self.node_or_selected(key)?;
        let tree = self.shown_tree_mut()?;
        if !tree.has_children(node_id) {
            return Err(format!("{} has nothing below it", tree.node(node_id).map_or_default(SolutionNode::text)));
        }
        tree.collapse_descendants(node_id);
        self.leave_place_to_user();
        self.expanding = None;
        self.keep_shown_selected(context);
        self.refresh_rows(context);
        context.notify();
        Ok(())
    }

    /// Returns the path of the node whose key is `key`, or of the selected node when `key` is `None`, or why there is none: no such node, or one that stands
    /// for something else than `wanted`.
    fn path_to_open(&self, key: Option<&str>, wanted: OpenedNode) -> Result<PathBuf, String> {
        let node_id = self.node_or_selected(key)?;
        let node = self.shown_tree().and_then(|tree| tree.node(node_id)).ok_or_else(no_selection)?;
        match (node.kind(), node.path(), wanted) {
            (NodeKind::File(_), Some(path), OpenedNode::File)
            | (NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject, Some(path), OpenedNode::Project) => Ok(path.clone()),
            (_, _, OpenedNode::File) => Err(format!("{} is not a file", node.text())),
            (_, _, OpenedNode::Project) => Err(format!("{} is not a project", node.text())),
        }
    }

    /// Returns the file of the project that the node whose key is `key`, or the selected one, stands for, or why it is no project.
    pub(crate) fn project_at(&self, key: Option<&str>) -> Result<PathBuf, String> {
        self.path_to_open(key, OpenedNode::Project)
    }

    /// Returns the solution folder that the node with the key `key`, or else the selected one, stands for: the names from the top with `/` between them, or
    /// `None` for the solution itself (NEWPROJ-065).
    ///
    /// # Errors
    ///
    /// Returns that the node is neither the solution nor a solution folder.
    fn solution_folder_of(&self, key: Option<&str>) -> Result<Option<String>, String> {
        let shown = self.shown_tree().ok_or_else(no_solution)?;
        let node_id = match key {
            Some(key) => self.find_node(key)?,
            None => shown.only_selected()?,
        };
        let tree = shown.solution_tree();
        let node = tree.node(node_id).ok_or_else(no_selection)?;
        if node.kind() == NodeKind::Solution {
            return Ok(None);
        }
        if node.kind() != NodeKind::SolutionFolder {
            return Err(format!("{} is not a solution folder, so no project can be added to it", node.text()));
        }
        let above = iter::successors(Some(node), |below| tree.node(below.parent()?)).take_while(|above| above.kind() == NodeKind::SolutionFolder);
        let mut names: Vec<&str> = above.map(SolutionNode::text).collect();
        names.reverse();
        Ok(Some(names.join("/")))
    }

    /// Returns the toolbar's buttons and separators, in the order they are drawn: the buttons of the search history from the first search on, in one group with
    /// Switch Views, then the others. Some depend on the selected node, and without a solution there is only Properties (SETOOL-002, SETOOL-006, SETOOL-015,
    /// SETOOL-016, GITLINK-024).
    fn toolbar_items(&self, app: &App) -> Vec<ToolbarItem> {
        let plain_button = |command, icon, tooltip: &'static str| ToolbarItem::Button(toolbar_button(command, icon, tooltip));
        let properties = plain_button(PROPERTIES, "wrench", "Properties (Alt+Enter)");
        if self.full_tree.is_none() {
            return vec![properties];
        }
        let mut items = Vec::new();
        if self.search.history().has_searches() {
            let buttons = [
                toolbar_button(BACK, "navigate-backward", "Back to the previous view").with_disabled_icon("navigate-backward-disabled"),
                toolbar_button(FORWARD, "navigate-forward", "Forward to the next view").with_disabled_icon("navigate-forward-disabled"),
                toolbar_button(HOME, "home", "Show the whole solution"),
            ];
            items.extend(buttons.map(|button| ToolbarItem::Button(button.keeping_focus())));
        }
        let pending_changes_filter = toolbar_button(PENDING_CHANGES_FILTER, "pending-changes-filter", "Pending Changes Filter (Ctrl+[, P)")
            .with_drop_down()
            .checked(self.is_pending_changes_filter_on);
        let preview_selected_items = toolbar_button(PREVIEW_SELECTED_ITEMS, "preview-selected-items", "Preview Selected Items")
            .checked(SettingsRegistry::get(app, &PREVIEWS_SELECTED_FILES));
        items.extend([
            plain_button(SWITCH_VIEWS, "switch-views", "Switch between the solution and the other available views"),
            ToolbarItem::Separator,
            ToolbarItem::Button(pending_changes_filter),
            plain_button(SYNC_WITH_ACTIVE_DOCUMENT, "sync-with-active-document", "Sync with Active Document (Ctrl+[, S)"),
        ]);
        items.extend(self.can_refresh_selected(app).then(|| plain_button(REFRESH, "refresh", "Refresh")));
        items.push(plain_button(COLLAPSE_ALL, "collapse-all", "Collapse All"));
        items.extend(self.can_show_all_files(app).then(|| ToolbarItem::Button(self.show_all_files_button(app))));
        items.extend([
            ToolbarItem::Separator,
            ToolbarItem::Button(self.file_nesting_button(app)),
            ToolbarItem::Separator,
            properties,
            ToolbarItem::Button(preview_selected_items),
        ]);
        items
    }

    /// Returns whether Show All Files has something to do: nothing is selected, or the solution, or a loaded project or something in one (SETOOL-002,
    /// SETOOL-023).
    fn can_show_all_files(&self, app: &App) -> bool {
        if let Some(several) = self.several_nodes(app) {
            return several.common().are_in_loaded_projects;
        }
        let Some((tree, node)) = self.selected_node() else { return true };
        // In an unloaded project the button is there and disabled (SETOOL-027).
        let has_button = |above: &SolutionNode| above.kind() == NodeKind::UnloadedProject || self.loaded_project(above, app).is_some();
        node.kind() == NodeKind::Solution || iter::successors(Some(node), |below| tree.node(below.parent()?)).any(has_button)
    }

    /// Returns whether the selected node can be read again: it is a loaded project of the older format (SETOOL-006). The tree does not show the references of
    /// such a project.
    fn can_refresh_selected(&self, app: &App) -> bool {
        self.selected_node().and_then(|(_, node)| self.loaded_project(node, app)).is_some_and(|project| !project.is_sdk_style)
    }

    /// Returns the tree shown and the node selected in it.
    fn selected_node(&self) -> Option<(&ExplorerTree, &SolutionNode)> {
        let tree = self.shown_tree()?;
        tree.selected().and_then(|node_id| tree.node(node_id)).map(|node| (tree, node))
    }

    /// Returns the project that `node` stands for, if it is one that is loaded.
    pub(crate) fn loaded_project<'app>(&self, node: &SolutionNode, app: &'app App) -> Option<&'app LoadedProject> {
        if !matches!(node.kind(), NodeKind::Project(_)) {
            return None;
        }
        self.solution.read(app).session()?.project_state(node.path()?)?.last_evaluated().map(Arc::as_ref)
    }
}

/// What the providers last said, to tell whether a notification says anything new (GITLINK-002, GITLINK-024).
#[derive(Debug)]
struct SourcesSignature {
    /// The tree the answers belong to.
    tree: Arc<SolutionTree>,
    /// The providers' identifiers and changed files, in the order they registered.
    providers: Vec<(&'static str, Option<Arc<[PathBuf]>>)>,
}

impl SourcesSignature {
    /// Returns whether `tree` and what `providers` answer is what was said before. Shared values that are the same count as the same, so nothing is copied
    /// while the state stays the same.
    fn is_same(&self, tree: &Arc<SolutionTree>, providers: &[(&'static str, Option<Arc<[PathBuf]>>)]) -> bool {
        Arc::ptr_eq(&self.tree, tree)
            && self.providers.len() == providers.len()
            && self.providers.iter().zip(providers).all(|((known_id, known_paths), (id, paths))| {
                known_id == id
                    && match (known_paths, paths) {
                        (Some(known), Some(next)) => Arc::ptr_eq(known, next),
                        (None, None) => true,
                        (Some(_), None) | (None, Some(_)) => false,
                    }
            })
    }
}

/// What the background work worked out from the files with changes: the changed nodes and, while the pending changes filter is on, its rows (GITLINK-021,
/// GITLINK-024).
#[derive(Debug)]
struct ComputedChanges {
    /// The changed file nodes and the nodes above them.
    changes: TreeChanges,
    /// The rows of the pending changes filter, while the filter was on when they were asked for.
    rows: Option<VisibleRows>,
}

/// Works out the changed nodes of `tree` for the files with changes `changed_files`, and the filtered rows while `include_filtered` is true. This walks the
/// tree, so it belongs on a background thread.
fn compute_changes(tree: Arc<SolutionTree>, changed_files: &[Arc<[PathBuf]>], include_filtered: bool) -> ComputedChanges {
    let changes = TreeChanges::compute(Arc::clone(&tree), changed_files);
    let rows = include_filtered.then(|| {
        let filtered = Arc::new(FilteredTree::new(tree, Arc::clone(changes.nodes())));
        VisibleRows::new(ShownTree::Filtered(filtered), &Expansion::all())
    });
    ComputedChanges { changes, rows }
}

/// Returns an empty filtered tree over `tree`, which shows no rows until the changed files are worked out.
pub(crate) fn empty_filtered_tree(tree: Arc<SolutionTree>) -> ExplorerTree {
    ExplorerTree::results(empty_filtered_rows(tree))
}

/// Returns the rows of an empty filtered tree over `tree`.
pub(crate) fn empty_filtered_rows(tree: Arc<SolutionTree>) -> VisibleRows {
    VisibleRows::new(ShownTree::Filtered(Arc::new(FilteredTree::new(tree, Arc::default()))), &Expansion::all())
}

/// Returns the menu rows `items` with those whose commands take a node, at any depth, running on the node whose key is `key`.
fn acting_on_node(items: Vec<MenuItem>, key: &NodeKey, app: &App) -> Vec<MenuItem> {
    let takes_node = |id| CommandDispatcher::command(app, id).is_some_and(|command| command.parameters.iter().any(|parameter| parameter.name == "node"));
    items
        .into_iter()
        .map(|item| match item {
            MenuItem::Command(id) if takes_node(id) => MenuItem::CommandRow(MenuCommandRow::new(id).with_argument("node", key.as_str())),
            MenuItem::Submenu { label, items: submenu_items } => MenuItem::Submenu { label, items: acting_on_node(submenu_items, key, app) },
            other @ (MenuItem::Command(_) | MenuItem::DisabledCommand(_) | MenuItem::CommandRow(_) | MenuItem::EmptySubmenu { .. } | MenuItem::Separator) => {
                other
            }
        })
        .collect()
}

/// What a command opens the file of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenedNode {
    /// A file.
    File,
    /// A project, loaded or not: its project file.
    Project,
}

/// Returns the command that Enter and a double click on the node `node_id` of `tree` run (SETREE-033, SETREE-034), or `None` when they do nothing: a file
/// opens, a project that is not known to have failed opens its project file when the setting says so, and any other node with children expands or collapses,
/// but not the solution.
fn activation_of(tree: &ExplorerTree, node_id: NodeId, app: &App) -> Option<CommandId> {
    let kind = tree.node(node_id)?.kind();
    if matches!(kind, NodeKind::File(_)) {
        return Some(OPEN);
    }
    if matches!(kind, NodeKind::Project(_)) && SettingsRegistry::get(app, &OPENS_PROJECT_FILES) {
        return Some(EDIT_PROJECT_FILE);
    }
    if kind == NodeKind::Solution || !tree.has_children(node_id) {
        return None;
    }
    Some(if tree.is_expanded(node_id) { COLLAPSE_NODE } else { EXPAND_NODE })
}

/// Opens the project file of the node that `arguments` name, or of the selected one, in `explorer`, and records the jump from there (NAVHIST-024).
fn open_project_file(explorer: &Entity<SolutionExplorer>, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let path = explorer.read(app).project_at(arguments.get("node"))?;
    NavigationService::record_tool_window_activation(app, SOLUTION_EXPLORER_WINDOW);
    match CommandDispatcher::run(OPEN_FILE, &CommandArguments::default().with("path", path.to_string_lossy()), app) {
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
        CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => Err(message),
        CommandOutcome::Unknown => Err("no editor is installed to open files".to_owned()),
    }
}

/// Tells the other features the project of the node that was selected last in `explorer` (ERRORLIST-019).
fn follow_selected_project(explorer: &Entity<SolutionExplorer>, app: &mut App) {
    let project = explorer.read(app).selection_saving.as_ref().and_then(SelectionSaving::project);
    ProjectUsedLast::select(app, project);
}

/// Shows the selected file of `explorer` in the preview tab while the setting says so (SETOOL-014). Selecting goes on for a file that cannot be shown.
fn preview_selected_file(explorer: &Entity<SolutionExplorer>, app: &mut App) {
    if !SettingsRegistry::get(app, &PREVIEWS_SELECTED_FILES) {
        return;
    }
    let Ok(path) = explorer.read(app).path_to_open(None, OpenedNode::File) else { return };
    // Whoever selects a file works in the tree, and not in the document that shows from now on (NAVHIST-024).
    NavigationService::record_tool_window_activation(app, SOLUTION_EXPLORER_WINDOW);
    if let Err(reason) = show_in_preview(&path, app) {
        tracing::debug!(reason, "the selected file cannot be shown");
    }
}

/// Asks for a file and compares it, as the left one, with the file of the node that `arguments` name, or of the selected one, in `explorer` (COMPARE-066). The
/// status bar says why when they cannot be compared.
fn compare_with(explorer: &Entity<SolutionExplorer>, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let right = explorer.read(app).path_to_open(arguments.get("node"), OpenedNode::File)?;
    // Before the user looks for a file in vain.
    if !CommandDispatcher::is_implemented(app, COMPARE_FILES) {
        return Err("nothing is installed that compares files".to_owned());
    }
    PathDialog::File("Compare").ask(app, move |left, compared_app| {
        let paths = CommandArguments::default().with("leftPath", left.to_string_lossy()).with("rightPath", right.to_string_lossy());
        match CommandDispatcher::run(COMPARE_FILES, &paths, compared_app) {
            CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
            CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => Err(message),
            CommandOutcome::Unknown => Err("nothing is installed that compares files".to_owned()),
        }
    });
    Ok(())
}

/// Chooses the project of the node that `arguments` name, or of the selected one, in `explorer`, as the startup project (STARTBAR-013). The feature that
/// starts projects keeps the choice: this runs its command with the project's file.
fn set_as_startup_project(explorer: &Entity<SolutionExplorer>, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let path = explorer.read(app).path_to_open(arguments.get("node"), OpenedNode::Project)?;
    match CommandDispatcher::run(SELECT_STARTUP_ITEM, &CommandArguments::default().with("project", path.to_string_lossy()), app) {
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
        CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => Err(message),
        CommandOutcome::Unknown => Err("nothing is installed that starts projects".to_owned()),
    }
}

/// Opens the NuGet window of the project that the node of `arguments`, or the selected one, in `explorer` is or is in (NUGET-001). The feature with these
/// windows does it: this runs its command with the project's file.
fn manage_packages(explorer: &Entity<SolutionExplorer>, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let path = explorer.read(app).project_file_of(arguments.get("node"), app)?;
    match CommandDispatcher::run(MANAGE_PACKAGES, &CommandArguments::default().with("project", path.to_string_lossy()), app) {
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
        CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => Err(message),
        CommandOutcome::Unknown => Err("nothing is installed that manages packages".to_owned()),
    }
}

/// Adds a project to the solution or the solution folder of the node that `arguments` name, or of the selected one, in `explorer` (NEWPROJ-002,
/// NEWPROJ-050). The feature that adds projects does it: this runs its command `adding` with the solution folder, and returns the number of the operation that
/// the command started, if any.
fn add_project(explorer: &Entity<SolutionExplorer>, adding: CommandId, arguments: &CommandArguments, app: &mut App) -> Result<Option<u64>, String> {
    let folder = explorer.read(app).solution_folder_of(arguments.get("node"))?;
    let named = folder.map_or_else(CommandArguments::default, |names| CommandArguments::default().with("folder", names));
    match CommandDispatcher::run(adding, &named, app) {
        CommandOutcome::Started { operation } => Ok(Some(operation)),
        CommandOutcome::Completed | CommandOutcome::Asked { .. } => Ok(None),
        CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => Err(message),
        CommandOutcome::Unknown => Err("nothing is installed that adds projects".to_owned()),
    }
}

/// Returns a button of the toolbar with the icon `icon` that runs `command`, with the tooltip `tooltip`, as high as they all are (SETOOL-021).
pub(crate) fn toolbar_button(command: CommandId, icon: &'static str, tooltip: impl Into<SharedString>) -> ToolbarButton {
    ToolbarButton::new(command, icon, tooltip).with_row_height()
}

/// Says whether something can be done in the Solution Explorer now.
type ExplorerEnablement = fn(&SolutionExplorer, &App) -> bool;

/// Says why something cannot be done in the Solution Explorer now, if that is so.
type ExplorerCheck = fn(&SolutionExplorer, &App) -> Result<(), String>;

/// Registers `command`, acting on `explorer`.
fn register_command(command: Command, explorer: &Entity<SolutionExplorer>, app: &mut App) -> Result<(), CommandError> {
    let registered = register_forwarded(&command, explorer, app).or_else(|| register_bringing(&command, explorer, app));
    let registered = registered.or_else(|| register_loading(&command, explorer, app)).or_else(|| register_transferring(&command, explorer, app));
    if let Some(outcome) = registered.or_else(|| register_membership(&command, explorer, app)) {
        return outcome;
    }
    let adding = explorer.clone();
    match command.id {
        ADD_NEW_ITEM => CommandDispatcher::register_maybe_starting(
            app,
            command,
            Rc::new(move |arguments, run_app| adding.update(run_app, |this, context| this.add_new_item(arguments, context))),
        ),
        ADD_NEW_PROJECT | ADD_EXISTING_PROJECT => {
            let added_by = if command.id == ADD_NEW_PROJECT { CREATE_PROJECT_IN_SOLUTION } else { ADD_PROJECT_TO_SOLUTION };
            CommandDispatcher::register_maybe_starting(app, command, Rc::new(move |arguments, run_app| add_project(&adding, added_by, arguments, run_app)))
        }
        ADD_NEW_FOLDER => CommandDispatcher::register_starting(
            app,
            command,
            Rc::new(move |arguments, run_app| adding.update(run_app, |this, context| this.add_new_folder(arguments, context))),
        ),
        RENAME => CommandDispatcher::register_maybe_starting(
            app,
            command,
            Rc::new(move |arguments, run_app| adding.update(run_app, |this, context| this.rename(arguments, context))),
        ),
        DELETE => CommandDispatcher::register_starting(
            app,
            command,
            Rc::new(move |arguments, run_app| adding.update(run_app, |this, context| this.delete(arguments, context))),
        ),
        CUT | COPY => {
            let is_cut = command.id == CUT;
            CommandDispatcher::register_starting(
                app,
                command,
                Rc::new(move |arguments, run_app| adding.update(run_app, |this, context| this.copy_items(arguments, is_cut, context))),
            )
        }

        CONFIRM_RENAME => {
            CommandDispatcher::register_maybe_starting(app, command, Rc::new(move |_, run_app| adding.update(run_app, SolutionExplorer::confirm_rename)))
        }
        ADD_PROJECT_REFERENCE => CommandDispatcher::register_maybe_starting(
            app,
            command,
            Rc::new(move |arguments, run_app| adding.update(run_app, |this, context| this.add_project_reference(arguments, context))),
        ),
        REMOVE => CommandDispatcher::register_maybe_starting(app, command, Rc::new(move |arguments, run_app| remove_node(&adding, arguments, run_app))),
        CONFIRM_REFERENCES => {
            CommandDispatcher::register_maybe_starting(app, command, Rc::new(move |_, run_app| adding.update(run_app, SolutionExplorer::confirm_references)))
        }
        CONFIRM_NEW_ITEM => {
            CommandDispatcher::register_starting(app, command, Rc::new(move |_, run_app| adding.update(run_app, SolutionExplorer::confirm_new_item)))
        }
        id => CommandDispatcher::register(app, command, handler_for(id, explorer)),
    }
}

/// Returns the handler of the Solution Explorer command `id`, acting on `explorer`, or `None` for commands that do
/// nothing yet.
fn handler_for(id: CommandId, explorer: &Entity<SolutionExplorer>) -> Option<CommandHandler> {
    let explorer = explorer.clone();
    let handler: CommandHandler = match id {
        COLLAPSE_ALL => Rc::new(move |_, app| {
            explorer.update(app, SolutionExplorer::collapse_all);
            Ok(())
        }),
        COLLAPSE_ALL_DESCENDANTS => {
            Rc::new(move |arguments, app| explorer.update(app, |this, context| this.collapse_descendants(arguments.get("node"), context)))
        }
        OPEN => Rc::new(move |arguments, app| open_files(&explorer, arguments, app)),
        COMPARE_SELECTED => Rc::new(move |arguments, app| compare_selected(&explorer, arguments, app)),
        OPEN_FOLDER => Rc::new(move |arguments, app| open_folders(&explorer, FolderProgram::FileManager, arguments, app)),
        OPEN_IN_TERMINAL => Rc::new(move |arguments, app| open_folders(&explorer, FolderProgram::Terminal, arguments, app)),
        EDIT_PROJECT_FILE => Rc::new(move |arguments, app| open_project_file(&explorer, arguments, app)),
        MANAGE_PROJECT_PACKAGES => Rc::new(move |arguments, app| manage_packages(&explorer, arguments, app)),
        SET_AS_STARTUP_PROJECT => Rc::new(move |arguments, app| set_as_startup_project(&explorer, arguments, app)),
        COMPARE_WITH => Rc::new(move |arguments, app| compare_with(&explorer, arguments, app)),
        EXPAND_NODE | COLLAPSE_NODE => Rc::new(move |arguments, app| {
            explorer.update(app, |this, context| this.set_node_expanded(arguments.get("node").unwrap_or_default(), id == EXPAND_NODE, context))
        }),
        EXPAND_ALL_DESCENDANTS => Rc::new(move |arguments, app| explorer.update(app, |this, context| this.expand_descendants(arguments.get("node"), context))),
        SEARCH => Rc::new(move |_, app| focus_search_box(&explorer, app)),
        SEARCH_FOR => Rc::new(move |arguments, app| {
            explorer.update(app, |this, context| this.search_for(arguments.get("text").unwrap_or_default(), context));
            Ok(())
        }),
        CLEAR_SEARCH => Rc::new(move |_, app| {
            explorer.update(app, SolutionExplorer::clear_search);
            Ok(())
        }),
        SEARCH_OPTIONS => Rc::new(move |_, app| {
            explorer.update(app, SolutionExplorer::toggle_search_options);
            Ok(())
        }),
        CLOSE_SEARCH_OPTIONS => Rc::new(move |_, app| {
            explorer.update(app, SolutionExplorer::close_search_options);
            Ok(())
        }),
        SEARCH_WITHIN_EXTERNAL_ITEMS => Rc::new(|_, app| {
            let is_on = SettingsRegistry::get(app, &SEARCHES_EXTERNAL_ITEMS);
            SettingsRegistry::set(app, &SEARCHES_EXTERNAL_ITEMS, !is_on);
            Ok(())
        }),
        BACK => Rc::new(move |_, app| explorer.update(app, |this, context| this.go_in_search_history(SearchHistoryDirection::Back, context))),
        FORWARD => Rc::new(move |_, app| explorer.update(app, |this, context| this.go_in_search_history(SearchHistoryDirection::Forward, context))),
        HOME => Rc::new(move |_, app| {
            explorer.update(app, SolutionExplorer::go_home);
            Ok(())
        }),
        SET_NEW_ITEM_NAME => {
            Rc::new(move |arguments, app| explorer.update(app, |this, context| this.set_new_item_name(arguments.get("name").unwrap_or_default(), context)))
        }
        CANCEL_NEW_ITEM => Rc::new(move |_, app| cancel_new_item(&explorer, app)),
        STOP_FILE_OPERATION => Rc::new(move |arguments, app| explorer.read(app).stop_file_operation(arguments.get("number"))),
        TOOLBAR_OVERFLOW => Rc::new(move |_, app| overflow_of(&explorer, app).update(app, ToolbarOverflow::open)),
        CLOSE_TOOLBAR_OVERFLOW => close_overflow(explorer),
        SHOW_ALL_FILES => all_files_handler(explorer),
        _ => return handler_for_selection(id, explorer),
    };
    Some(handler)
}

/// Returns the handler of the command `id` when it is one that selects a node or shows what is selected, acting on `explorer`, or that of another command.
fn handler_for_selection(id: CommandId, explorer: Entity<SolutionExplorer>) -> Option<CommandHandler> {
    let handler: CommandHandler = match id {
        PENDING_CHANGES_FILTER => Rc::new(move |_, app| explorer.update(app, SolutionExplorer::toggle_pending_changes_filter)),
        SELECT_NODE => Rc::new(move |arguments, app| {
            if explorer.update(app, |this, context| this.select_by_command(arguments, context))? {
                follow_selected_project(&explorer, app);
                preview_selected_file(&explorer, app);
            }
            Ok(())
        }),
        SELECT_NODES => Rc::new(move |arguments, app| {
            explorer.update(app, |this, context| this.select_nodes(arguments, context))?;
            follow_selected_project(&explorer, app);
            preview_selected_file(&explorer, app);
            Ok(())
        }),
        SELECT_ALL => Rc::new(move |_, app| {
            explorer.update(app, SolutionExplorer::select_all_nodes)?;
            follow_selected_project(&explorer, app);
            Ok(())
        }),
        COPY_FULL_PATH => Rc::new(move |arguments, app| explorer.update(app, |this, context| this.copy_paths(arguments, context))),
        CANCEL_CUT => Rc::new(move |_, app| explorer.update(app, SolutionExplorer::cancel_cut)),
        PREVIEW_SELECTED_ITEMS => Rc::new(move |_, app| {
            let is_on = SettingsRegistry::get(app, &PREVIEWS_SELECTED_FILES);
            SettingsRegistry::set(app, &PREVIEWS_SELECTED_FILES, !is_on);
            explorer.update(app, |_, context| context.notify());
            preview_selected_file(&explorer, app);
            Ok(())
        }),
        _ => return handler_for_references(id, explorer),
    };
    Some(handler)
}

/// Returns the handler of the command `id` of the dialog for references, acting on `explorer`, or that of another command.
fn handler_for_references(id: CommandId, explorer: Entity<SolutionExplorer>) -> Option<CommandHandler> {
    let handler: CommandHandler = match id {
        SELECT_REFERENCE => Rc::new(move |arguments, app| explorer.update(app, |this, context| this.select_reference(arguments, context))),
        TOGGLE_REFERENCE => Rc::new(move |arguments, app| explorer.update(app, |this, context| this.toggle_reference(arguments, context))),
        SEARCH_REFERENCES => {
            Rc::new(move |arguments, app| explorer.update(app, |this, context| this.search_references(arguments.get("text").unwrap_or_default(), context)))
        }
        CANCEL_REFERENCES => Rc::new(move |_, app| cancel_references(&explorer, app)),
        _ => return name_field_handler(id, explorer),
    };
    Some(handler)
}

/// Closes the dialog for references, after running the command that stops its operation while one runs (REFS-013).
fn cancel_references(explorer: &Entity<SolutionExplorer>, app: &mut App) -> Result<(), String> {
    if explorer.read(app).has_change_to_cancel() {
        let outcome = CommandDispatcher::run(STOP_FILE_OPERATION, &CommandArguments::default(), app);
        tracing::debug!(?outcome, "the dialog for references was cancelled while its operation ran");
    }
    explorer.update(app, SolutionExplorer::cancel_references)
}

/// Returns what does not fit into the toolbar of `explorer`.
fn overflow_of(explorer: &Entity<SolutionExplorer>, app: &App) -> Entity<ToolbarOverflow> {
    explorer.read(app).toolbar_overflow.clone()
}

/// Returns the handler that closes the bar with what does not fit into the toolbar of `explorer`.
fn close_overflow(explorer: Entity<SolutionExplorer>) -> CommandHandler {
    Rc::new(move |_, app| {
        overflow_of(&explorer, app).update(app, ToolbarOverflow::close);
        Ok(())
    })
}

/// Closes the dialog for a new item, after running the command that stops its operation while one runs (FILEOP-213).
fn cancel_new_item(explorer: &Entity<SolutionExplorer>, app: &mut App) -> Result<(), String> {
    if explorer.read(app).has_operation_to_cancel() {
        let outcome = CommandDispatcher::run(STOP_FILE_OPERATION, &CommandArguments::default(), app);
        tracing::debug!(?outcome, "the dialog for a new item was cancelled while its operation ran");
    }
    explorer.update(app, SolutionExplorer::cancel_new_item)
}

/// Shows and activates the Solution Explorer and gives its search box the focus, with all its text selected. Nothing happens when the box has the focus already
/// (SESEARCH-020).
fn focus_search_box(explorer: &Entity<SolutionExplorer>, app: &mut App) -> Result<(), String> {
    if explorer.read(app).search.is_focused {
        return Ok(());
    }
    match CommandDispatcher::run(SHOW_SOLUTION_EXPLORER, &CommandArguments::default(), app) {
        // The explorer also works without a docking service that could show it.
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } | CommandOutcome::Unknown => {}
        CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => return Err(message),
    }
    explorer.update(app, |this, context| {
        this.search.is_focus_requested = true;
        context.notify();
    });
    Ok(())
}

/// Returns why a command that needs a solution failed.
pub(crate) fn no_solution() -> String {
    "no solution is open".to_owned()
}

/// Returns why a command that acts on the selected node failed.
pub(crate) fn no_selection() -> String {
    "no node is selected".to_owned()
}

/// The Solution Explorer's tool window identifier.
pub const SOLUTION_EXPLORER_WINDOW: ToolWindowId = ToolWindowId::new("solution-explorer");

/// View > Solution Explorer (MENUBAR-024, MENUBAR-027): shows the Solution Explorer, also after it was closed.
const SHOW_SOLUTION_EXPLORER: CommandId = CommandId::new("view.solution-explorer");

/// The rows of the Edit menu that act on the selected node while the tool window is in use (MENUBAR-030).
const EDIT_COMMANDS: &[(CommandId, CommandId)] = &[
    (CommandId::new("edit.cut"), CommandId::new("solution-explorer.cut")),
    (CommandId::new("edit.copy"), CommandId::new("solution-explorer.copy")),
    (CommandId::new("edit.paste"), CommandId::new("solution-explorer.paste")),
    (CommandId::new("edit.delete"), CommandId::new("solution-explorer.delete")),
    // A link is only taken out of its project (FILEOP-008).
    (CommandId::new("edit.delete"), CommandId::new("solution-explorer.remove")),
    (CommandId::new("edit.select-all"), SELECT_ALL),
];

/// The same while a project is selected, which is not copied, and is removed from the solution rather than deleted (FILEOP-006, FILEOP-008).
const PROJECT_EDIT_COMMANDS: &[(CommandId, CommandId)] = &[
    (CommandId::new("edit.cut"), CommandId::new("solution-explorer.cut")),
    (CommandId::new("edit.paste"), CommandId::new("solution-explorer.paste")),
    (CommandId::new("edit.delete"), CommandId::new("solution-explorer.remove")),
    (CommandId::new("edit.select-all"), SELECT_ALL),
];

impl SolutionExplorer {
    /// Registers `explorer` as a tool window of `docking`, docked along the right edge at first, with the command
    /// that shows it. It takes part in the navigation history with its selected node (NAVHIST-024), and Save Selected
    /// Items saves what that node stands for while the user works in it (FILECMD-022). The rows of the menus that are about a file or a project go by that node
    /// then (MENUBAR-052), and Cut, Copy, Paste and Delete act on it (MENUBAR-030).
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when the show command is already registered.
    pub fn register_tool_window(explorer: &Entity<Self>, docking: &Entity<DockingService>, app: &mut App) -> Result<(), CommandError> {
        let entry = ToolWindowEntry::new("Solution Explorer", explorer, app);
        let show = Command::new(SHOW_SOLUTION_EXPLORER, "Solution Explorer").with_shortcut("Ctrl+W, S").with_icon("solution");
        let selected_explorer = explorer.clone();
        let selecting_explorer = explorer.clone();
        let navigation = ToolWindowNavigation {
            selected_item: Rc::new(move |reader_app| {
                selected_explorer.read(reader_app).shown_tree().and_then(ExplorerTree::selected_key).map(|key| key.as_str().to_owned())
            }),
            select_item: Rc::new(move |key, select_app| {
                selecting_explorer.update(select_app, |this, context| {
                    this.clear_search_hiding(key, context);
                    this.select_node(key, context)
                })
            }),
        };
        let (named, covering, checked) = (explorer.clone(), explorer.clone(), explorer.clone());
        let saving = ToolWindowSaving {
            selected_items: Rc::new(move |reader_app| named.read(reader_app).items_to_save()),
            saves_file: Rc::new(move |path, reader_app| covering.read(reader_app).saves_file(path, reader_app)),
        };
        let kind_explorer = explorer.clone();
        let selected_kind = move |reader_app: &App| kind_explorer.read(reader_app).kind_selected(reader_app);
        let registered = tool_window(entry, DockSide::Right)
            .with_edit_commands(EDIT_COMMANDS)
            .with_project_edit_commands(PROJECT_EDIT_COMMANDS)
            .with_selected_kind(Rc::new(selected_kind))
            .with_navigation(navigation)
            .with_saving(saving)
            .with_savable_check(Rc::new(move |reader_app| checked.read(reader_app).has_savable_selected(reader_app)));
        register_tool_window(app, docking, SOLUTION_EXPLORER_WINDOW, registered, show)
    }

    /// Registers the page of the options window with the Solution Explorer's settings (OPTIONS-078, SOLSTATE-050) and the one for the documents that come back
    /// with a solution, after [`Self::create`] and the shell have registered those.
    ///
    /// # Errors
    ///
    /// Returns the error of [`register_options_page`].
    pub fn register_options(app: &mut App) -> Result<(), RegistrationError> {
        let entry = OptionsEntry {
            id: "projects-and-solutions.general",
            name: "General",
            parent: Some("projects-and-solutions"),
            place: Some(GroupPlace::new(100)),
            search_words: &["Solution Explorer"],
        };
        let searches_external_items = OptionsSetting::check_box(&SEARCHES_EXTERNAL_ITEMS, "Search within external items").harmless_for_agents();
        let reopens_documents = OptionsSetting::check_box(&REOPEN_DOCUMENTS, "Reopen documents on solution load").harmless_for_agents();
        let restores_tree =
            OptionsSetting::check_box(&RESTORES_TREE, "Restore Solution Explorer project hierarchy state on solution load").harmless_for_agents();
        let contents = [reopens_documents, restores_tree, searches_external_items].map(OptionsItem::Setting).to_vec();
        register_options_page(app, OptionsPage { entry, contents })
    }
}

impl Focusable for SolutionExplorer {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SolutionExplorer {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some((key, position)) = self.pending_context_menu.take() {
            self.open_context_menu(&key, position, window, context);
        }
        self.show_file_nesting_list(window, context);
        self.follow_search_focus(window, context);
        self.follow_name_focus(window, context);
        let focus_handle = self.focus_handle.clone();
        let progress_line = self
            .operations
            .takes_long()
            .then(|| div().absolute().top_0().left_0().right_0().child(moving_line("solution-explorer-operation-progress", context)));
        let tree = self.render_search_message(context).unwrap_or_else(|| self.tree_view.clone().into_any_element());
        div()
            .id("solution-explorer")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .on_mouse_down(MouseButton::Left, move |_, mouse_window, mouse_app| {
                // The search box takes the focus itself.
                if !mouse_window.default_prevented() {
                    mouse_window.focus(&focus_handle, mouse_app);
                }
            })
            // What the user does here goes first while the tree comes back with the solution (SOLSTATE-041).
            .capture_any_mouse_down(context.listener(|this, _, _, _| this.leave_place_to_user()))
            .capture_key_down(context.listener(|this, _, _, _| this.leave_place_to_user()))
            .on_scroll(context.listener(|this, _, _, _| this.leave_place_to_user()))
            .on_key_down(context.listener(Self::tree_key_down))
            .on_modifiers_changed(context.listener(|this, event: &ModifiersChangedEvent, _, context| {
                this.tree_view.update(context, |tree_view, tree_context| tree_view.change_drag_keys(event.modifiers, tree_context));
            }))
            .child(overflowing_toolbar(self.toolbar_items(context), self.toolbar_overflow.clone()))
            .child(self.render_search_box(window, context))
            .child(div().relative().flex_1().min_h_0().mt(px(2.0)).child(tree).children(progress_line))
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()))
            .children(self.file_nesting_list.popup())
    }
}

/// Returns whether `node` is what `mark` says is started: the solution, or the project with that file, whether it is loaded or not.
fn is_started(node: &SolutionNode, mark: &StartupMark) -> bool {
    match mark {
        StartupMark::Nothing => false,
        StartupMark::Solution => node.kind() == NodeKind::Solution,
        StartupMark::Project(project) => {
            matches!(node.kind(), NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject)
                && node.path().is_some_and(|path| is_same_path(path, project))
        }
    }
}
