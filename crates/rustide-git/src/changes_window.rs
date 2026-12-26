//! The [`GitChangesWindow`] type and its registration (specs/git/git-changes.md).

use std::{
    array,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use gpui::{
    AnyElement, App, AppContext as _, AsyncApp, ClickEvent, Context, Div, ElementId, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Render, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, canvas, div, point, px, transparent_black,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome, MenuItem};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, CommandHandler, DefaultPlace, DialogKey, DockingService, FileAccess, ListScrollBar, MenuGeometry, MenuPopup,
    MenuPopupEvent, MenuRowShape, OPEN_FILE, OutputService, RegistrationError, SettingsRegistry, StatePart, StateRegistry, TextField, TextFieldEvent,
    TextFieldStyle, ToolWindowEntry, ToolWindowId, ToolbarButton, ToolbarButtonBounds, ToolbarItem, TooltipView, TreeColumn, TreeColumns, TreeRow, TreeView,
    TreeViewEvent, dialog_text_field_style, drop_in_background, icon, icon_of_size, menu_rows_state, move_focus, moving_line, outlined_check_box,
    register_tool_window, shorten_in_middle, show_tool_window, text_width, to_color, to_pixels, tool_window, toolbar_state,
};

use crate::{
    ChangeKind, ChangeSection, ChangedFile, GitService, OngoingOperation, OngoingOperationKind, RepositoryReading, Stash,
    bar_message::BarMessage,
    branch_picker_state::BranchPickerPlace,
    changes_commands::{
        ABORT_OPERATION, ADDITIONAL_OPERATIONS, COLLAPSE_ALL_CHANGES, COMMIT_ALL, COMMIT_AND_PUSH, COMMIT_AND_SYNC, COMMIT_STAGED, COMPARE_WITH_UNMODIFIED,
        CONTINUE_OPERATION, CREATE_REPOSITORY, DROP_ALL_STASHES, DROP_STASH, EXPAND_ALL_CHANGES, FETCH, OPEN_CHANGED_FILE, PULL, PUSH_REMOTE, SELECT_CHANGE,
        SET_CHANGES_FILTER, SKIP_COMMIT, STAGE_ALL, SYNC, TOGGLE_AMEND, TOGGLE_CHANGES_FILTER, TOGGLE_CHANGES_LIST_VIEW, TOGGLE_CHANGES_NODE,
        TOGGLE_CHANGES_SECTION, UNSTAGE_ALL, commit_menu, commit_or_stash_command, placeholder_commands, section_menu, show_command, stash_context_menu,
        toolbar_menu, view_stash_changes_command, window_commands,
    },
    changes_model::{
        ChangeTrees, SectionSort, SortColumn, TREE_SECTIONS, VisibleNode, section_at, section_index, section_name, section_of_name, shown_on_one_line,
    },
    changes_rows::{TreeRowSource, absolute_os_path, context_menu, row_command_path, row_state},
    changes_view::{ChangesView, SelectedRow},
    commit_messages::committed_text,
    git_commands::{CANCEL_OPERATION, CLOSE_MESSAGE, SET_COMMIT_MESSAGE, SHOW_BRANCH_PICKER, VIEW_GIT_REPOSITORY, VIEW_STASH_CHANGES},
    git_service::{OUTPUT_NAME, RunningOperationStatus},
    git_settings::{
        CHANGES_FILTER_SHOWN, CHANGES_LIST_VIEW, OPEN_FILE_AS_DEFAULT_ACTION, SHOW_TOOLBAR_FETCH, SHOW_TOOLBAR_PULL, SHOW_TOOLBAR_PUSH, SHOW_TOOLBAR_SYNC,
    },
    named_places::NamedPlaces,
    operation_command::STASHES_KEY_CONTEXT,
    repository_state::{FileCounts, RepositoryState},
    stash_details::{STASH_DETAILS_WINDOW, register_stash_details_window},
};

/// The tool window's identifier (GITCHANGES-002).
pub const GIT_CHANGES_WINDOW: ToolWindowId = ToolWindowId::new("git-changes");

/// The debug selector of all that the window holds below its title bar.
const CONTENT: &str = "git-changes";

/// The state of the window (GITCHANGES-091).
const WINDOW_STATE: &str = "git.changes";

/// What the window shows when there is no usable repository (GITCHANGES-010).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Notice {
    /// The text.
    text: String,
    /// The link under it.
    link: LinkInfo,
}

/// A link in the window or in its state.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LinkInfo {
    /// The label.
    label: &'static str,
    /// The command it runs, as a static identifier.
    command: &'static str,
    /// Whether the command is implemented.
    is_implemented: bool,
}

impl LinkInfo {
    /// Returns the link to `label`, which runs `command`.
    fn new(label: &'static str, command: &'static str, app: &App) -> Self {
        Self { label, command, is_implemented: CommandDispatcher::is_implemented(app, CommandId::new(command)) }
    }

    /// Returns the link as automation shows it.
    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({ "label": self.label, "command": self.command, "isImplemented": self.is_implemented })
    }
}

/// How far the line along a section header under the pointer reaches beyond the header to the window's borders (GITCHANGES-006).
#[derive(Debug, Clone, Copy)]
struct HoverLineExtension {
    /// How far the line reaches to the left, past the window's side inset.
    left: Pixels,
    /// How far the line reaches to the right, past the window's side inset and the scroll bar.
    right: Pixels,
}

/// One section of the window as its state and its drawing describe it (GITCHANGES-003, GITCHANGES-006).
#[derive(Debug, Clone, PartialEq, Eq)]
struct SectionInfo {
    /// The identifier that states and commands use.
    id: &'static str,
    /// The section that holds a tree, or `None` for Related Items and Stashes.
    section: Option<ChangeSection>,
    /// The name the header shows.
    name: &'static str,
    /// The number of files, when the section has some.
    count: Option<u64>,
    /// The number of files the section shows while the filter leaves some out (GITCHANGES-082).
    shown_count: Option<u64>,
    /// The text of the header, such as "Changes (3 of 119)" while filtered (GITCHANGES-082).
    label: String,
    /// Whether the section is expanded.
    is_expanded: bool,
    /// Whether the section itself is implemented.
    is_implemented: bool,
    /// The line that says why the section has no rows, if it says one.
    text: Option<&'static str>,
    /// The button that stages or unstages all files of the section, if it has files.
    all_button: Option<CommandId>,
    /// The number of rows the tree lists while the section is expanded.
    tree_rows: usize,
    /// Whether the section draws a tree box.
    has_tree: bool,
}

/// What the branch box shows (GITCHANGES-020).
#[derive(Debug, Clone, PartialEq, Eq)]
struct BranchInfo {
    /// The branch's name, or the short id of the commit with `(detached)`.
    text: String,
    /// The whole text, for the tooltip.
    tooltip: String,
    /// Whether the branch picker works.
    is_implemented: bool,
}

/// What the line with the outgoing and incoming commits shows (GITCHANGES-022, GITCONFLICT-002).
#[derive(Debug, Clone, PartialEq, Eq)]
struct CommitsInfo {
    /// The text of the counts, if there are any.
    text: Option<String>,
    /// The tooltip of the counts.
    tooltip: Option<String>,
    /// Whether the line shows a warning glyph.
    has_warning: bool,
    /// Whether an operation in progress takes the place of the counts.
    is_ongoing: bool,
    /// The link to the Git Repository window, or `None` while an operation is in progress.
    link: Option<LinkInfo>,
}

/// What the Commit button shows (GITCHANGES-034, GITCHANGES-035, GITCHANGES-036).
#[derive(Debug, Clone, PartialEq, Eq)]
struct CommitInfo {
    /// The label of the button.
    label: &'static str,
    /// Whether the button is enabled.
    is_enabled: bool,
    /// The tooltip, only while it is disabled because new files would be left out (GITCHANGES-007, GITCHANGES-036).
    tooltip: Option<String>,
    /// Whether something is staged, which chooses the command and the menu's labels.
    has_staged: bool,
}

/// Whether the Amend check box is shown and can be ticked (GITCHANGES-073, GITCHANGES-074).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AmendControl {
    /// Hidden while a merge or the like is in progress.
    Hidden,
    /// Shown, but not usable.
    Disabled,
    /// Shown and usable.
    Enabled,
}

impl AmendControl {
    /// Returns whether the Amend check box is shown.
    const fn is_visible(self) -> bool {
        !matches!(self, Self::Hidden)
    }

    /// Returns whether the Amend check box can be ticked.
    const fn is_enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }
}

/// What the Amend check box shows (GITCHANGES-070, GITCHANGES-071, GITCHANGES-073).
#[derive(Debug, Clone, PartialEq, Eq)]
struct AmendInfo {
    /// Whether it is ticked.
    is_checked: bool,
    /// Whether it is shown and can be ticked.
    control: AmendControl,
    /// Whether its command is implemented.
    is_implemented: bool,
    /// The short id of the commit it amends, while it is ticked.
    commit_id: Option<String>,
}

/// The link that the message bar offers (GITCHANGES-066).
#[derive(Debug, Clone, PartialEq, Eq)]
struct BarActionView {
    /// Its label.
    label: &'static str,
    /// The command it runs.
    command: CommandId,
    /// What the command is run with.
    arguments: CommandArguments,
}

/// What the message bar shows (GITBASE-032 to GITBASE-035).
#[derive(Debug, Clone, PartialEq, Eq)]
struct MessageBarInfo {
    /// The text.
    text: String,
    /// Whether it is about a failure.
    is_warning: bool,
    /// Whether there are details to show.
    has_details: bool,
    /// Whether Cancel is offered.
    can_cancel: bool,
    /// The link the message offers, if any (GITCHANGES-066).
    action: Option<BarActionView>,
    /// The short id of the commit that the message names, shown as a link to it (GITCHANGES-037).
    commit_link: Option<String>,
}

/// What the buttons of the operation in progress show (GITCONFLICT-003, GITCONFLICT-030).
#[derive(Debug, Clone, PartialEq, Eq)]
struct OperationInfo {
    /// The operation in progress, or `None` when there is none.
    kind: Option<OngoingOperationKind>,
    /// Whether Continue can be pressed.
    continue_enabled: bool,
    /// Whether Skip can be pressed.
    skip_enabled: bool,
    /// Whether Abort can be pressed.
    abort_enabled: bool,
}

impl OperationInfo {
    /// Returns whether an operation is in progress.
    fn is_ongoing(&self) -> bool {
        self.kind.is_some()
    }

    /// Returns whether a rebase is in progress, which replaces Commit with Continue and adds Skip.
    fn is_rebase(&self) -> bool {
        self.kind == Some(OngoingOperationKind::Rebase)
    }
}

/// What a button of the operation in progress shows and does.
#[derive(Clone, Copy)]
struct OperationButton<'a> {
    /// The label of the button.
    label: &'static str,
    /// The command that the button runs.
    command: CommandId,
    /// The debug selector of the button.
    selector: &'static str,
    /// The focus handle of the button.
    focus: &'a FocusHandle,
    /// Whether the button can be pressed.
    is_enabled: bool,
}

/// All that one drawing of the window needs from the service, read at one moment.
#[derive(Debug, Clone)]
struct RenderSummary {
    /// The text and the link when there is no usable repository, or `None` while there is one.
    notice: Option<Notice>,
    /// The sections, top to bottom.
    sections: Vec<SectionInfo>,
    /// The branch box.
    branch: BranchInfo,
    /// The line with the commits.
    commits: CommitsInfo,
    /// The message bar, while there is one.
    message_bar: Option<MessageBarInfo>,
    /// Whether the message box is empty.
    is_message_empty: bool,
    /// The gray text of the empty message box (GITCHANGES-030, GITCONFLICT-003).
    message_placeholder: &'static str,
    /// The Commit button.
    commit: CommitInfo,
    /// The buttons of the operation in progress.
    operation: OperationInfo,
    /// The Amend check box.
    amend: AmendInfo,
    /// Whether the progress line is shown.
    progress: bool,
}

/// The kind of the popup that is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PopupKind {
    /// The Commit button's menu.
    Commit,
    /// The "..." menu of a section.
    Section(ChangeSection),
    /// The "..." menu beside the branch box.
    Operations,
    /// The context menu of a row.
    Context,
}

/// A popup that is open.
struct OpenPopup {
    /// What kind it is.
    kind: PopupKind,
    /// The popup.
    popup: Entity<MenuPopup>,
    /// The subscription to its events.
    _subscription: Subscription,
}

/// The row a context menu is open on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ContextRow {
    /// The section of the row.
    section: ChangeSection,
    /// The row among the visible rows of the section's tree.
    row: VisibleNode,
}

/// The Git Changes tool window: the message bar, the branch line, the message box, the Commit button and the sections with their trees
/// (GITCHANGES-003).
struct GitChangesWindow {
    /// The Git service of the open solution.
    service: Entity<GitService>,
    /// The tool windows, which hold the window's title.
    docking: Entity<DockingService>,
    /// The message box (GITCHANGES-030).
    message_field: Entity<TextField>,
    /// The message box's focus handle, into which the window moves the focus when it is shown while the box is enabled (GITCHANGES-002).
    message_focus: FocusHandle,
    /// The focus handle of the window itself, which the window hands out as its own and into which the focus goes while the message
    /// box is disabled.
    window_focus: FocusHandle,
    /// The trees of the sections, by [`TREE_SECTIONS`].
    trees: [Entity<TreeView>; 3],
    /// The filter boxes of the sections, by [`TREE_SECTIONS`] (GITCHANGES-082).
    filter_fields: [Entity<TextField>; 3],
    /// The focus handles of the trees.
    tree_focus: [FocusHandle; 3],
    /// The focus handle of the Commit button.
    commit_focus: FocusHandle,
    /// The focus handle of the Amend check box.
    amend_focus: FocusHandle,
    /// The focus handle of Continue.
    continue_focus: FocusHandle,
    /// The focus handle of Skip.
    skip_focus: FocusHandle,
    /// The focus handle of Abort.
    abort_focus: FocusHandle,
    /// What is expanded and selected (GITCHANGES-006, GITCHANGES-053, GITCHANGES-055).
    view: ChangesView,
    /// The trees of the repository as they were read, before the view, filter and sort of the window were applied (GITCHANGES-081, GITCHANGES-082).
    source_trees: Option<Arc<ChangeTrees>>,
    /// The top folder of the repository whose source trees are held.
    source_top_folder: Option<PathBuf>,
    /// The number of the last tree that was built, so that a tree built after a newer one is dropped (GITCHANGES-082).
    derived_generation: u64,
    /// The text that the message box shows or that the user typed into it last.
    shown_message: String,
    /// The text of the message box when the service last told of a change.
    last_service_message: String,
    /// Whether the message box is enabled.
    is_field_enabled: bool,
    /// The open popup, if one is open.
    popup: Option<OpenPopup>,
    /// Where a context menu that was asked for by the right click or the keyboard opens at the next drawing.
    pending_context_position: Option<Point<Pixels>>,
    /// The row that the open or pending context menu is for.
    context_row: Option<ContextRow>,
    /// How the whole window is scrolled (GITCHANGES-004).
    scroll: ScrollHandle,
    /// The scroll bar of the whole window.
    scroll_bar: ListScrollBar,
    /// The last bounds of the branch box, for its shortened name and its tooltip.
    branch_bounds: ToolbarButtonBounds,
    /// The tree that shows the stashes of the Stashes section (GITSTASH-002).
    stashes_tree: Entity<TreeView>,
    /// The focus handle of the stashes tree.
    stashes_focus: FocusHandle,
    /// The commit of the stash row that is selected, if any (GITSTASH-020).
    selected_stash: Option<String>,
    /// The stash whose context menu is open or waits to open (GITSTASH-020).
    stash_context: Option<String>,
    /// The subscriptions to the service, the message box and the trees.
    _subscriptions: Vec<Subscription>,
}

impl GitChangesWindow {
    /// Creates the window showing the repository of `service`.
    #[expect(clippy::too_many_lines, reason = "the window's fields, trees and subscriptions are wired in one place, which reads best in order")]
    fn new(service: &Entity<GitService>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let message_field = context.new(|field_context| TextField::with_several_lines("", style, field_context));
        let message_focus = message_field.read(context).focus_handle(context);
        let filter_fields = Self::new_filter_fields(context);
        let window_focus = context.focus_handle();
        let (trees, tree_focus) = Self::new_trees(context);
        let commit_focus = context.focus_handle();
        let amend_focus = context.focus_handle();
        let continue_focus = context.focus_handle();
        let skip_focus = context.focus_handle();
        let abort_focus = context.focus_handle();
        let stashes_focus = context.focus_handle();
        let stashes_tree = create_stashes_tree(context, &stashes_focus);
        let mut subscriptions = vec![context.subscribe(&message_field, |this, _, event: &TextFieldEvent, context| this.message_changed(event, context))];
        subscriptions.push(context.observe(service, |this, _, context| this.sync(context)));
        subscriptions.push(context.observe_global::<SettingsRegistry>(Self::settings_changed));
        subscriptions.push(context.subscribe(&stashes_tree, |this, _, event: &TreeViewEvent, context| this.handle_stashes_tree_event(*event, context)));
        for section in TREE_SECTIONS {
            if let Some(tree) = trees.get(section_index(section)) {
                subscriptions.push(context.subscribe(tree, move |this, _, event: &TreeViewEvent, context| this.handle_tree_event(section, *event, context)));
            }
            if let Some(field) = filter_fields.get(section_index(section)) {
                subscriptions.push(context.subscribe(field, move |this, _, event: &TextFieldEvent, context| this.filter_field_event(section, event, context)));
            }
        }
        let mut view = ChangesView::default();
        view.set_is_list(SettingsRegistry::get(context, &CHANGES_LIST_VIEW));
        view.set_filter_shown(SettingsRegistry::get(context, &CHANGES_FILTER_SHOWN));
        Self {
            service: service.clone(),
            docking: docking.clone(),
            message_field,
            message_focus,
            window_focus,
            trees,
            filter_fields,
            tree_focus,
            commit_focus,
            amend_focus,
            continue_focus,
            skip_focus,
            abort_focus,
            view,
            source_trees: None,
            source_top_folder: None,
            derived_generation: 0,
            shown_message: String::new(),
            last_service_message: String::new(),
            is_field_enabled: false,
            popup: None,
            pending_context_position: None,
            context_row: None,
            scroll: ScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
            branch_bounds: Rc::clone(&service.read(context).branch_box_bounds),
            stashes_tree,
            stashes_focus,
            selected_stash: None,
            stash_context: None,
            _subscriptions: subscriptions,
        }
    }

    /// Returns the three trees of the sections and their focus handles (GITCHANGES-020).
    fn new_trees(context: &mut Context<'_, Self>) -> ([Entity<TreeView>; 3], [FocusHandle; 3]) {
        let [unmerged_focus, staged_focus, changes_focus] = [context.focus_handle(), context.focus_handle(), context.focus_handle()];
        let trees = [
            create_tree(context, ChangeSection::Unmerged, &unmerged_focus),
            create_tree(context, ChangeSection::Staged, &staged_focus),
            create_tree(context, ChangeSection::Changes, &changes_focus),
        ];
        (trees, [unmerged_focus, staged_focus, changes_focus])
    }

    /// Returns the three filter boxes, one per section, which keep the focus when clicked (GITCHANGES-082).
    fn new_filter_fields(context: &mut Context<'_, Self>) -> [Entity<TextField>; 3] {
        let filter_style = {
            let theme = ActiveTheme::of(context);
            TextFieldStyle {
                caret: to_color(theme.colors.search_box_caret),
                caret_width: to_pixels(theme.metrics.editor_caret_width),
                selection: to_color(theme.colors.search_box_selection_fill),
            }
        };
        array::from_fn(|_| context.new(|field_context| TextField::new("", filter_style, field_context).keeping_focus()))
    }

    /// Takes over what the service now holds: the title, the trees with their selection, the message box and the field's enablement.
    fn sync(&mut self, context: &mut Context<'_, Self>) {
        let (top_folder, source_trees, message, has_snapshot) = {
            let service = self.service.read(context);
            let state = service.state();
            (
                state.snapshot().map(|snapshot| snapshot.top_folder.clone()),
                state.trees().cloned(),
                service.commit_message().to_owned(),
                state.snapshot().is_some(),
            )
        };
        self.set_title(top_folder.as_deref(), context);
        self.sync_message_field(&message, has_snapshot, context);
        let is_source_changed = self.source_top_folder != top_folder || !same_trees(self.source_trees.as_ref(), source_trees.as_ref());
        if is_source_changed {
            self.source_top_folder = top_folder;
            self.source_trees = source_trees;
            self.rebuild_trees(context);
        }
        let is_selected_there = {
            let service = self.service.read(context);
            self.selected_stash.is_none()
                || service.state().snapshot().is_none_or(|snapshot| snapshot.stashes.iter().any(|stash| Some(&stash.id) == self.selected_stash.as_ref()))
        };
        if !is_selected_there {
            self.selected_stash = None;
        }
        self.sync_stashes_tree(context);
        self.push_view_to_service(context);
        context.notify();
    }

    /// Tells the service which rows are selected and what the filter box holds, for the commands that act on them (GITCHANGES-060, GITCHANGES-090).
    fn push_view_to_service(&self, context: &mut Context<'_, Self>) {
        let selected = self.view.selected_rows();
        let filter = self.view.filter_text().to_owned();
        let selected_stash = self.selected_stash.clone();
        self.service.update(context, move |service, _| {
            service.set_selected_rows(selected);
            service.set_filter_text(&filter);
            service.set_selected_stash(selected_stash);
        });
    }

    /// Gives the stashes tree its rows, built from the stashes of the shown repository, or none while the Stashes section is collapsed
    /// (GITSTASH-001, GITSTASH-002).
    fn sync_stashes_tree(&self, context: &mut Context<'_, Self>) {
        let (stashes, is_expanded, selected) = {
            let service = self.service.read(context);
            let stashes = service.state().snapshot().map_or_else(Vec::new, |snapshot| snapshot.stashes.clone());
            (stashes, self.view.is_stashes_expanded(), self.selected_stash.clone())
        };
        let is_shown = is_expanded && !stashes.is_empty();
        let row_count = if is_shown { stashes.len() } else { 0 };
        let selected_index = selected.and_then(|id| stashes.iter().position(|stash| stash.id == id)).filter(|_| is_shown);
        let shared = Arc::new(stashes);
        let now = now_seconds();
        self.stashes_tree.update(context, |tree, tree_context| {
            tree.set_row_source(row_count, move |range, _| stash_rows(&shared, range, now), selected_index, tree_context);
        });
    }

    /// Reacts to what the pointer and the keys do in the stashes tree (GITSTASH-020, GITSTASH-026).
    fn handle_stashes_tree_event(&mut self, event: TreeViewEvent, context: &mut Context<'_, Self>) {
        match event {
            TreeViewEvent::Selected(index) => self.select_stash(index, context),
            TreeViewEvent::Activated(index) => {
                if let Some(stash) = self.stash_at(index, context) {
                    run_command_later(context, VIEW_STASH_CHANGES, CommandArguments::default().with("stash", stash.id));
                }
            }
            TreeViewEvent::ContextMenuRequested { index, position } => {
                if let Some(stash) = self.stash_at(index, context) {
                    self.select_stash(index, context);
                    self.stash_context = Some(stash.id);
                    self.pending_context_position = Some(position);
                    let tree = self.stashes_tree.clone();
                    tree.update(context, |view, tree_context| view.set_context_row(Some(index), tree_context));
                    context.notify();
                }
            }
            TreeViewEvent::Toggled(_) | TreeViewEvent::ButtonPressed { .. } | TreeViewEvent::HeadingClicked(_) => {}
        }
    }

    /// Returns the stash at the row `index` of the stashes tree, if there is one.
    fn stash_at(&self, index: usize, context: &Context<'_, Self>) -> Option<Stash> {
        let service = self.service.read(context);
        service.state().snapshot()?.stashes.get(index).cloned()
    }

    /// Selects the stash at the row `index` of the stashes tree (GITSTASH-020).
    fn select_stash(&mut self, index: usize, context: &mut Context<'_, Self>) {
        let Some(stash) = self.stash_at(index, context) else { return };
        self.selected_stash = Some(stash.id);
        self.stashes_tree.update(context, |tree, tree_context| tree.set_selected(Some(index), tree_context));
        self.push_view_to_service(context);
        context.notify();
    }

    /// Builds the trees that the sections show from the source trees and the view, list mode, filter and sorting of the window, and hands them to
    /// the view (GITCHANGES-081, GITCHANGES-082). Big trees are built off the user interface thread.
    fn rebuild_trees(&mut self, context: &mut Context<'_, Self>) {
        self.derived_generation = self.derived_generation.wrapping_add(1);
        let generation = self.derived_generation;
        let source = self.source_trees.clone();
        let top_folder = self.source_top_folder.clone();
        if !self.view.is_for_repository(top_folder.as_deref()) {
            self.view.reset_for_repository(top_folder.as_deref());
            self.write_filter_fields("", None, context);
        }
        let layout = self.view.layout().clone();
        let Some(source) = source else {
            let followed = self.view.follow_trees(None, top_folder.as_deref());
            if let Some(replaced) = followed.replaced {
                drop_in_background(replaced, context);
            }
            self.sync_tree_views(context);
            return;
        };
        if !layout.is_list && layout.filter.is_empty() {
            let followed = self.view.follow_trees(Some(&source), top_folder.as_deref());
            if let Some(replaced) = followed.replaced {
                drop_in_background(replaced, context);
            }
            self.sync_tree_views(context);
            return;
        }
        context
            .spawn(async move |window: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let built = task_context.background_spawn(async move { Arc::new(source.derive(&layout)) }).await;
                let _is_updated = window.update(task_context, |this, update_context| {
                    if this.derived_generation != generation {
                        drop_in_background(built, update_context);
                        return;
                    }
                    let followed = this.view.follow_trees(Some(&built), top_folder.as_deref());
                    if let Some(replaced) = followed.replaced {
                        drop_in_background(replaced, update_context);
                    }
                    drop_in_background(built, update_context);
                    this.sync_tree_views(update_context);
                    this.push_view_to_service(update_context);
                    update_context.notify();
                });
            })
            .detach();
    }

    /// Carries out a change of the settings of the sections and buttons, whether the user made it elsewhere or the file was read (ADR 0004).
    fn settings_changed(&mut self, context: &mut Context<'_, Self>) {
        let is_list = SettingsRegistry::get(context, &CHANGES_LIST_VIEW);
        let is_filter_shown = SettingsRegistry::get(context, &CHANGES_FILTER_SHOWN);
        let mut did_change = false;
        if self.view.is_list() != is_list {
            self.view.set_is_list(is_list);
            did_change = true;
        }
        if self.view.is_filter_shown() != is_filter_shown {
            self.view.set_filter_shown(is_filter_shown);
            if !is_filter_shown {
                self.view.set_filter_text(String::new());
                self.write_filter_fields("", None, context);
                self.view.set_filter_focused(None);
            }
            did_change = true;
        }
        if did_change {
            self.rebuild_trees(context);
            self.push_view_to_service(context);
        }
        context.notify();
    }

    /// Replaces the text of the filter boxes by `text`, leaving the box at `except` as it is (GITCHANGES-082).
    fn write_filter_fields(&self, text: &str, except: Option<usize>, context: &mut Context<'_, Self>) {
        for (index, field) in self.filter_fields.iter().enumerate() {
            if Some(index) == except || field.read(context).text() == text {
                continue;
            }
            field.update(context, |field, field_context| field.set_text(text, field_context));
        }
    }

    /// Reacts to what the user does in the filter box of `section`: typing filters the sections and the first Esc empties the box, the second hides it
    /// (GITCHANGES-082).
    fn filter_field_event(&mut self, section: ChangeSection, event: &TextFieldEvent, context: &mut Context<'_, Self>) {
        match event {
            TextFieldEvent::Changed => {
                let text = self.filter_fields.get(section_index(section)).map_or_default(|field| field.read(context).text().to_owned());
                if text == self.view.filter_text() {
                    return;
                }
                self.view.set_filter_focused(Some(section));
                self.view.set_filter_text(text.clone());
                self.write_filter_fields(&text, Some(section_index(section)), context);
                let filter = text;
                self.service.update(context, move |service, _| service.set_filter_text(&filter));
                self.rebuild_trees(context);
                context.notify();
            }
            TextFieldEvent::Cancelled => {
                if self.view.is_filtering() {
                    self.apply_filter_text("", context);
                } else if self.view.is_filter_shown() {
                    self.view.set_filter_shown(false);
                    self.view.set_filter_focused(None);
                    SettingsRegistry::set(context, &CHANGES_FILTER_SHOWN, false);
                    context.notify();
                }
            }
            TextFieldEvent::Submitted(_) => {}
        }
    }

    /// Puts `text` into the filter boxes and filters the sections by it (GITCHANGES-082).
    fn apply_filter_text(&mut self, text: &str, context: &mut Context<'_, Self>) {
        self.view.set_filter_text(text.to_owned());
        self.write_filter_fields(text, None, context);
        let filter = text.to_owned();
        self.service.update(context, move |service, _| service.set_filter_text(&filter));
        self.rebuild_trees(context);
        context.notify();
    }

    /// Ticks or hides the filter box (GITCHANGES-080): when it appears, the box of the section whose menu was used gets the focus; when it goes, the text
    /// goes with it.
    fn toggle_changes_filter(&mut self, context: &mut Context<'_, Self>) {
        if self.view.is_filter_shown() {
            self.view.set_filter_shown(false);
            self.view.set_filter_focused(None);
            SettingsRegistry::set(context, &CHANGES_FILTER_SHOWN, false);
            if self.view.is_filtering() {
                self.apply_filter_text("", context);
            } else {
                context.notify();
            }
        } else {
            self.view.set_filter_shown(true);
            SettingsRegistry::set(context, &CHANGES_FILTER_SHOWN, true);
            let section = self.filter_section_to_focus(context);
            self.view.want_filter_focus(section);
            self.view.set_filter_focused(Some(section));
            context.notify();
        }
    }

    /// Returns the section whose filter box gets the focus when the filter is shown: the one whose menu was used, or the one that had the focus last.
    fn filter_section_to_focus(&mut self, context: &Context<'_, Self>) -> ChangeSection {
        let wanted = self.view.take_menu_section().or_else(|| self.view.last_focused()).or_else(|| self.view.filter_focused());
        let is_present = |section: ChangeSection| -> bool {
            if section == ChangeSection::Changes {
                return true;
            }
            let service = self.service.read(context);
            service.state().snapshot().is_some_and(|snapshot| snapshot.files.iter().any(|file| file.section == section))
        };
        wanted.filter(|section| is_present(*section)).unwrap_or(ChangeSection::Changes)
    }

    /// Shows the files as a list or as trees (GITCHANGES-080, GITCHANGES-081).
    fn toggle_changes_list_view(&mut self, context: &mut Context<'_, Self>) {
        let is_list = !self.view.is_list();
        self.view.set_is_list(is_list);
        SettingsRegistry::set(context, &CHANGES_LIST_VIEW, is_list);
        self.rebuild_trees(context);
        context.notify();
    }

    /// Replaces the text of the filter boxes and shows them when it is not empty (GITCHANGES-082).
    fn set_changes_filter(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let text = arguments.get("text").ok_or_else(|| "The text of the filter is missing.".to_owned())?.to_owned();
        if !self.view.is_filter_shown() && !text.is_empty() {
            self.view.set_filter_shown(true);
            SettingsRegistry::set(context, &CHANGES_FILTER_SHOWN, true);
            let section = self.filter_section_to_focus(context);
            self.view.set_filter_focused(Some(section));
            self.view.want_filter_focus(section);
        }
        self.apply_filter_text(&text, context);
        Ok(())
    }

    /// Makes the title bar name the repository, when there is one (GITCHANGES-001).
    fn set_title(&self, top_folder: Option<&Path>, context: &mut Context<'_, Self>) {
        let title = match top_folder.and_then(Path::file_name) {
            Some(name) => format!("Git Changes - {}", name.to_string_lossy()),
            None => "Git Changes".to_owned(),
        };
        if self.docking.update(context, |docking, docking_context| docking.set_title(GIT_CHANGES_WINDOW, title, docking_context)).is_err() {
            tracing::debug!("the Git Changes window is not registered yet");
        }
    }

    /// Shows in the message box what the service holds, unless the user is ahead of it with typing, and enables the box once the repository was read.
    fn sync_message_field(&mut self, message: &str, is_enabled: bool, context: &mut Context<'_, Self>) {
        let field_text = self.message_field.read(context).text().to_owned();
        if message != self.last_service_message {
            message.clone_into(&mut self.last_service_message);
            if message != field_text {
                message.clone_into(&mut self.shown_message);
                self.message_field.update(context, |field, field_context| field.set_text(message, field_context));
            }
        } else if field_text != self.shown_message {
            self.shown_message = field_text;
        }
        if self.is_field_enabled != is_enabled {
            self.is_field_enabled = is_enabled;
            self.message_field.update(context, |field, field_context| field.set_enabled(is_enabled, field_context));
        }
    }

    /// Tells the trees how many rows they show, which one is selected and where to get the rows that are in view.
    fn sync_tree_views(&self, context: &mut Context<'_, Self>) {
        let source = Rc::new(TreeRowSource::new(&self.view));
        let is_list = self.view.is_list();
        for section in TREE_SECTIONS {
            let index = section_index(section);
            let Some(tree) = self.trees.get(index) else { continue };
            let row_count = self.view.shown_rows(section).len();
            let selected = self.view.selected_row_index(section);
            let build_source = Rc::clone(&source);
            let sort = self.view.sort_of(section);
            let sorting = is_list.then_some((sort.column.name(), sort.is_ascending));
            tree.update(context, |tree, tree_context| {
                tree.set_columns_shown(is_list, tree_context);
                tree.set_sorting(sorting, tree_context);
                tree.set_row_source(row_count, move |range, _| build_source.rows(section, range), selected, tree_context);
            });
        }
    }

    /// Returns the sections of the window, top to bottom (GITCHANGES-003), with `trees` to count what the filters show.
    fn section_list(&self, repository: &RepositoryState, trees: Option<&ChangeTrees>) -> Vec<SectionInfo> {
        if matches!(repository, RepositoryState::Reading) && repository.snapshot().is_none() {
            return vec![
                fixed_section("related-items", "Related Items", false),
                SectionInfo {
                    id: "changes",
                    section: Some(ChangeSection::Changes),
                    name: "Changes",
                    count: None,
                    shown_count: None,
                    label: "Changes".to_owned(),
                    is_expanded: self.view.is_section_expanded(ChangeSection::Changes),
                    is_implemented: true,
                    text: Some("Reading changes..."),
                    all_button: None,
                    tree_rows: 0,
                    has_tree: false,
                },
                self.stashes_section(None),
            ];
        }
        let Some(snapshot) = repository.snapshot() else {
            return Vec::new();
        };
        let counts = repository.counts().unwrap_or(FileCounts { unmerged: 0, staged: 0, changes: 0, changes_to_known_files: 0, changed_files: 0 });
        let mut sections = vec![fixed_section("related-items", "Related Items", false)];
        if counts.unmerged > 0 {
            sections.push(tree_section(
                self,
                trees,
                ChangeSection::Unmerged,
                Some(count_64(counts.unmerged)),
                None,
                self.view.is_section_expanded(ChangeSection::Unmerged),
            ));
        }
        if counts.staged > 0 {
            sections.push(tree_section(
                self,
                trees,
                ChangeSection::Staged,
                Some(count_64(counts.staged)),
                None,
                self.view.is_section_expanded(ChangeSection::Staged),
            ));
        }
        let changes_text = changes_empty_text(counts.changes, counts.staged, counts.unmerged);
        let changes_count = (counts.changes > 0).then(|| count_64(counts.changes));
        sections.push(tree_section(self, trees, ChangeSection::Changes, changes_count, changes_text, self.view.is_section_expanded(ChangeSection::Changes)));
        sections.push(self.stashes_section(Some(&snapshot.stashes)));
        sections
    }

    /// Returns the Stashes section, the last of the window (GITSTASH-001, GITSTASH-003). `stashes` is `None` while the repository is still being read.
    fn stashes_section(&self, stashes: Option<&[Stash]>) -> SectionInfo {
        let count = stashes.map(|stashes| count_64(stashes.len())).filter(|count| *count > 0);
        let label = match count {
            Some(count) => format!("Stashes ({count})"),
            None => "Stashes".to_owned(),
        };
        let text = stashes.filter(|stashes| stashes.is_empty()).map(|_| "There are no stashes.");
        SectionInfo {
            id: "stashes",
            section: None,
            name: "Stashes",
            count,
            shown_count: count,
            label,
            is_expanded: self.view.is_stashes_expanded(),
            is_implemented: true,
            text,
            all_button: None,
            tree_rows: stashes.map_or(0, <[Stash]>::len),
            has_tree: false,
        }
    }

    /// Returns the notice, or `None` when the repository was read.
    fn notice(repository: &RepositoryState, app: &App) -> Option<Notice> {
        let link = |label, command| LinkInfo::new(label, command, app);
        match repository {
            RepositoryState::NoSolution => {
                Some(Notice { text: "Open a solution to see its changes.".to_owned(), link: link("Open a Project or Solution", "file.open-project-solution") })
            }
            RepositoryState::Reading => None,
            RepositoryState::NotRead => Some(Notice { text: "The Git repository has not been read yet.".to_owned(), link: link("Refresh", "git.refresh") }),
            RepositoryState::Read { reading, .. } => match reading {
                RepositoryReading::Ready(_) => None,
                RepositoryReading::NoRepository => Some(Notice {
                    text: "This solution is not in a Git repository.".to_owned(),
                    link: link("Create Git Repository...", CREATE_REPOSITORY.as_str()),
                }),
                RepositoryReading::GitNotFound => Some(Notice {
                    text: "Git was not found on this computer. Install it, then choose Try Again.".to_owned(),
                    link: link("Try Again", "git.refresh"),
                }),
                RepositoryReading::GitTooOld { installed, needed } => Some(Notice {
                    text: format!("Rustide needs Git {needed} or later. This computer has {installed}."),
                    link: link("Try Again", "git.refresh"),
                }),
                RepositoryReading::Unreadable { message } => {
                    Some(Notice { text: format!("The repository could not be read.\n{}", message.as_str()), link: link("Try Again", "git.refresh") })
                }
            },
        }
    }

    /// Returns the branch box as it is now. In a rebase it reads "Detached at" and the commit's short id (GITCONFLICT-003).
    fn branch_info(repository: &RepositoryState, app: &App) -> BranchInfo {
        let text = repository.snapshot().map_or_else(String::new, |snapshot| {
            let is_rebase = snapshot.ongoing_operation.as_ref().is_some_and(|operation| operation.kind == OngoingOperationKind::Rebase);
            if is_rebase {
                return snapshot.commit.as_deref().map_or_else(|| "Detached at".to_owned(), |commit| format!("Detached at {}", short_id(commit)));
            }
            match (&snapshot.branch, &snapshot.commit) {
                (Some(branch), _) => branch.clone(),
                (None, Some(commit)) => format!("{} (detached)", short_id(commit)),
                (None, None) => String::new(),
            }
        });
        BranchInfo { tooltip: text.clone(), text, is_implemented: CommandDispatcher::is_implemented(app, SHOW_BRANCH_PICKER) }
    }

    /// Returns the line with the outgoing and incoming commits, what is in progress, or what runs right now.
    fn commits_info(service: &GitService, repository: &RepositoryState, app: &App) -> CommitsInfo {
        if let Some(running) = service.running_operation() {
            return CommitsInfo { text: Some(running.text()), tooltip: None, has_warning: false, is_ongoing: true, link: None };
        }
        let link = LinkInfo::new("View all commits", VIEW_GIT_REPOSITORY.as_str(), app);
        let Some(snapshot) = repository.snapshot() else {
            return CommitsInfo { text: None, tooltip: None, has_warning: false, is_ongoing: false, link: Some(link) };
        };
        let has_conflicts = repository.counts().is_some_and(|counts| counts.unmerged > 0);
        if let Some(operation) = &snapshot.ongoing_operation {
            return CommitsInfo { text: Some(ongoing_text(operation, has_conflicts)), tooltip: None, has_warning: has_conflicts, is_ongoing: true, link: None };
        }
        if has_conflicts {
            return CommitsInfo {
                text: Some("Conflicts to resolve".to_owned()),
                tooltip: Some("Changes conflict with files in your working folder. Resolve them in Unmerged Changes and stage the files.".to_owned()),
                has_warning: true,
                is_ongoing: true,
                link: None,
            };
        }
        match snapshot.commit_counts {
            Some(counts) => CommitsInfo {
                text: Some(format!("{} / {}", counts.outgoing, counts.incoming)),
                tooltip: Some(format!("{} outgoing / {} incoming commits", counts.outgoing, counts.incoming)),
                has_warning: false,
                is_ongoing: false,
                link: Some(link),
            },
            None => CommitsInfo { text: None, tooltip: None, has_warning: false, is_ongoing: false, link: Some(link) },
        }
    }

    /// Returns the Commit button and its enabled state as they are now. In a rebase it reads "Continue" (GITCONFLICT-003).
    fn commit_info(service: &GitService, repository: &RepositoryState, app: &App) -> CommitInfo {
        let has_staged = repository.should_commit_staged();
        let is_rebase = repository
            .snapshot()
            .and_then(|snapshot| snapshot.ongoing_operation.as_ref())
            .is_some_and(|operation| operation.kind == OngoingOperationKind::Rebase);
        if is_rebase {
            return CommitInfo { label: "Continue", is_enabled: CommandDispatcher::is_enabled(app, CONTINUE_OPERATION), tooltip: None, has_staged };
        }
        let problem = service.commit_problem(app);
        CommitInfo {
            label: if has_staged { "Commit Staged" } else { "Commit All" },
            is_enabled: problem.is_ok(),
            tooltip: service.commit_tooltip(app),
            has_staged,
        }
    }

    /// Returns the buttons of the operation in progress (GITCONFLICT-003, GITCONFLICT-030).
    fn operation_info(repository: &RepositoryState, app: &App) -> OperationInfo {
        let kind = repository.snapshot().and_then(|snapshot| snapshot.ongoing_operation.as_ref().map(|operation| operation.kind));
        let is_ongoing = kind.is_some();
        OperationInfo {
            kind,
            continue_enabled: is_ongoing && CommandDispatcher::is_enabled(app, CONTINUE_OPERATION),
            skip_enabled: is_ongoing && CommandDispatcher::is_enabled(app, SKIP_COMMIT),
            abort_enabled: is_ongoing && CommandDispatcher::is_enabled(app, ABORT_OPERATION),
        }
    }

    /// Returns the message bar as it is now, or `None` when there is none.
    fn message_bar_info(service: &GitService) -> Option<MessageBarInfo> {
        let bar: &BarMessage = service.bar_message()?;
        let running: Option<RunningOperationStatus> = service.running_operation();
        let action = bar.action().map(|action| BarActionView { label: action.label, command: action.command, arguments: action.arguments.clone() });
        Some(MessageBarInfo {
            text: bar.text().to_owned(),
            is_warning: bar.is_warning(),
            has_details: bar.details().is_some(),
            can_cancel: running.is_some_and(|status| status.is_named && status.can_cancel),
            action,
            commit_link: bar.commit_link().map(str::to_owned),
        })
    }

    /// Returns the Amend check box as it is now (GITCHANGES-011, GITCHANGES-070, GITCHANGES-071, GITCHANGES-073).
    fn amend_info(service: &GitService, repository: &RepositoryState, app: &App) -> AmendInfo {
        let control = match repository {
            RepositoryState::Reading => AmendControl::Disabled,
            RepositoryState::NoSolution | RepositoryState::NotRead => AmendControl::Hidden,
            RepositoryState::Read { .. } => match repository.snapshot() {
                Some(snapshot) if snapshot.ongoing_operation.is_none() => {
                    if service.check_toggle_amend().is_ok() {
                        AmendControl::Enabled
                    } else {
                        AmendControl::Disabled
                    }
                }
                Some(_) | None => AmendControl::Hidden,
            },
        };
        AmendInfo {
            is_checked: service.is_amend_checked(),
            control,
            is_implemented: CommandDispatcher::is_implemented(app, TOGGLE_AMEND),
            commit_id: service.amend_commit_id(),
        }
    }

    /// Returns the trees that the sections show, with the view, list mode, filter and sorting that the state reports, for state reads that arrive before the
    /// window has taken over a newly built tree.
    fn display_trees(&self, repository: &RepositoryState) -> Option<Arc<ChangeTrees>> {
        if self.view.is_layout_current()
            && let Some(trees) = self.view.trees()
        {
            return Some(Arc::clone(trees));
        }
        let source = repository.trees()?;
        let layout = self.view.layout();
        if !layout.is_list && layout.filter.is_empty() { Some(Arc::clone(source)) } else { Some(Arc::new(source.derive(layout))) }
    }

    /// Returns the filter as the state `git.changes` shows it, or `null` while it is hidden and empty (GITCHANGES-082).
    fn filter_json(&self) -> serde_json::Value {
        if !self.view.is_filter_shown() && !self.view.is_filtering() {
            return serde_json::Value::Null;
        }
        serde_json::json!({
            "text": self.view.filter_text(),
            "isShown": self.view.is_filter_shown(),
            "isFiltering": self.view.is_filtering(),
            "focusedSection": self.view.filter_focused().map(section_name),
        })
    }

    /// Returns the buttons beside the branch box (GITREMOTE-001, GITREMOTE-002, GITREMOTE-030): the buttons that the settings show, or Cancel while
    /// an operation runs, and "..." after them.
    fn toolbar_buttons(&self, app: &App) -> Vec<ToolbarButton> {
        let service = self.service.read(app);
        let mut buttons = Vec::new();
        if service.running_operation().is_some() {
            buttons.push(ToolbarButton::new(CANCEL_OPERATION, "close", "Cancel").with_text("Cancel"));
        } else {
            if SettingsRegistry::get(app, &SHOW_TOOLBAR_FETCH) {
                buttons.push(ToolbarButton::new(FETCH, "fetch", "Fetch").with_disabled_icon("fetch-disabled"));
            }
            if SettingsRegistry::get(app, &SHOW_TOOLBAR_PULL) {
                buttons.push(ToolbarButton::new(PULL, "pull", "Pull").with_disabled_icon("pull-disabled"));
            }
            if SettingsRegistry::get(app, &SHOW_TOOLBAR_PUSH) {
                buttons.push(ToolbarButton::new(PUSH_REMOTE, "push", "Push").with_disabled_icon("push-disabled"));
            }
            if SettingsRegistry::get(app, &SHOW_TOOLBAR_SYNC) {
                buttons.push(ToolbarButton::new(SYNC, "sync", "Sync (Pull then Push)").with_disabled_icon("sync-disabled"));
            }
        }
        let rows = toolbar_menu(app, service.state().snapshot());
        buttons.push(
            ToolbarButton::new(ADDITIONAL_OPERATIONS, "additional-operations", "Additional operations")
                .with_menu(rows)
                .drop_down_open(self.is_popup(PopupKind::Operations)),
        );
        buttons
    }

    /// Returns whether the open popup is of `kind`.
    fn is_popup(&self, kind: PopupKind) -> bool {
        self.popup.as_ref().is_some_and(|popup| popup.kind == kind)
    }

    /// Returns what one drawing of the window needs, read at one moment.
    fn summary(&self, app: &App) -> RenderSummary {
        let service = self.service.read(app);
        let repository = service.state();
        let notice = Self::notice(repository, app);
        let sections = self.section_list(repository, self.view.trees().map(Arc::as_ref));
        let branch = Self::branch_info(repository, app);
        let commits = Self::commits_info(service, repository, app);
        let message_bar = Self::message_bar_info(service);
        let commit = Self::commit_info(service, repository, app);
        let operation = Self::operation_info(repository, app);
        let progress = service.read_is_long() || service.running_operation().is_some_and(|status| status.is_long);
        let amend = Self::amend_info(service, repository, app);
        let is_message_empty = self.message_field.read(app).text().is_empty();
        let is_rebase =
            repository.snapshot().and_then(|snapshot| snapshot.ongoing_operation.as_ref()).is_some_and(|ongoing| ongoing.kind == OngoingOperationKind::Rebase);
        let message_placeholder = if is_rebase { "Enter a message" } else { "Enter a message <Required>" };
        RenderSummary { notice, sections, branch, commits, message_bar, is_message_empty, message_placeholder, commit, operation, amend, progress }
    }

    /// Returns the state `git.changes` (GITCHANGES-091), with the part `part` of its rows.
    fn state(&self, part: StatePart, app: &App) -> serde_json::Value {
        let service = self.service.read(app);
        let repository = service.state();
        let notice = Self::notice(repository, app);
        let trees = self.display_trees(repository);
        let sections: Vec<SectionInfo> = self.section_list(repository, trees.as_deref());
        let sections_json: Vec<serde_json::Value> = sections.iter().map(|info| self.section_json(info, app)).collect();
        let branch = Self::branch_info(repository, app);
        let commits = Self::commits_info(service, repository, app);
        let commit = Self::commit_info(service, repository, app);
        let operation = Self::operation_info(repository, app);
        let amend = Self::amend_info(service, repository, app);
        let toolbar = toolbar_state(&self.toolbar_buttons(app).into_iter().map(ToolbarItem::Button).collect::<Vec<_>>(), app);
        let commit_tooltip = commit.tooltip.clone();
        let is_rebase =
            repository.snapshot().and_then(|snapshot| snapshot.ongoing_operation.as_ref()).is_some_and(|ongoing| ongoing.kind == OngoingOperationKind::Rebase);
        let operation_buttons = operation_buttons_state(&operation, app);
        let context_menu_rows = self.context_menu_rows_json(repository, app);
        let stashes: &[Stash] = repository.snapshot().map_or(&[], |snapshot| snapshot.stashes.as_slice());
        let (row_count, rows) = self.rows_json(part, trees.as_deref(), stashes);
        serde_json::json!({
            "rows": rows,
            "rowCount": row_count,
            "firstRow": part.start(),
            "message": service.commit_message(),
            "commitButton": {
                "label": commit.label,
                "isEnabled": commit.is_enabled,
                "tooltip": commit_tooltip,
                "menu": menu_rows_state(&commit_menu(commit.has_staged), app),
            },
            "amend": {
                "label": "Amend",
                "isChecked": amend.is_checked,
                "isEnabled": amend.control.is_enabled(),
                "isVisible": amend.control.is_visible(),
                "isImplemented": amend.is_implemented,
                "shortId": amend.commit_id,
            },
            "branchBox": { "text": branch.text, "tooltip": branch.tooltip, "isImplemented": branch.is_implemented },
            "toolbar": toolbar,
            "messagePlaceholder": if is_rebase { "Enter a message" } else { "Enter a message <Required>" },
            "operationButtons": operation_buttons,
            "commitsLine": {
                "text": commits.text,
                "tooltip": commits.tooltip,
                "hasWarning": commits.has_warning,
                "link": commits.link.as_ref().map(LinkInfo::to_json),
            },
            "text": notice.as_ref().map(|notice| notice.text.clone()),
            "link": notice.as_ref().map(|notice| notice.link.to_json()),
            "sections": sections_json,
            "contextMenu": context_menu_rows,
            "isContextMenuOpen": self.context_row.is_some() || self.stash_context.is_some(),
            "filter": self.filter_json(),
            "view": if self.view.is_list() { "list" } else { "tree" },
        })
    }

    /// Returns the context menu of the state, which opens on a stash row while one has its menu open, and otherwise on the row that asked for one.
    fn context_menu_rows_json(&self, repository: &RepositoryState, app: &App) -> serde_json::Value {
        if let Some(stash_id) = &self.stash_context {
            let items = repository
                .snapshot()
                .and_then(|snapshot| snapshot.stashes.iter().find(|stash| stash.id == *stash_id))
                .map_or_else(Vec::new, stash_context_menu);
            return menu_rows_state(&items, app);
        }
        match (&self.context_row, self.view.trees()) {
            (Some(target), Some(menu_trees)) => menu_rows_state(&context_menu(target.section, target.row, menu_trees, repository.snapshot()), app),
            _ => serde_json::Value::Array(Vec::new()),
        }
    }

    /// Returns the rows of the state `git.changes` for `part`, from `trees`, and how many rows there are in full.
    fn rows_json(&self, part: StatePart, trees: Option<&ChangeTrees>, stashes: &[Stash]) -> (usize, Vec<serde_json::Value>) {
        let tree_rows: Vec<Vec<VisibleNode>> =
            match trees {
                Some(trees) => {
                    let is_cached = self.view.is_cache_for(trees);
                    let fallback: [Vec<VisibleNode>; 3] =
                        array::from_fn(|index| if is_cached { Vec::new() } else { self.view.rows_for_read(section_at(index), trees) });
                    TREE_SECTIONS
                        .iter()
                        .map(|section| {
                            if is_cached { self.view.shown_rows(*section).to_vec() } else { fallback.get(section_index(*section)).cloned().unwrap_or_default() }
                        })
                        .collect()
                }
                None => Vec::new(),
            };
        let shown_stashes: &[Stash] = if self.view.is_stashes_expanded() { stashes } else { &[] };
        let row_count: usize = tree_rows.iter().map(Vec::len).sum::<usize>() + shown_stashes.len();
        // How many rows of the part's start are before the section that is looked at.
        let mut left_out = part.start();
        let mut from_start = |length: usize| {
            let first = left_out.min(length);
            left_out = left_out.saturating_sub(length);
            first
        };
        let sections: Vec<(ChangeSection, &[VisibleNode])> = TREE_SECTIONS
            .into_iter()
            .filter_map(|section| tree_rows.get(section_index(section)).map(|rows| (section, rows.get(from_start(rows.len())..).unwrap_or_default())))
            .collect();
        let of_trees = trees
            .into_iter()
            .flat_map(|shown| sections.iter().flat_map(move |(section, rows)| rows.iter().map(move |row| row_state(*section, *row, &self.view, shown))));
        let of_stashes = shown_stashes.iter().skip(from_start(shown_stashes.len())).map(|stash| {
            serde_json::json!({
                "section": "stashes",
                "kind": "stash",
                "name": stash.first_line(),
                "path": stash.id,
                "depth": 0,
                "letter": null,
                "tooltip": stash.tooltip(),
                "conflict": null,
                "isExpanded": false,
                "isSelected": self.selected_stash.as_deref() == Some(stash.id.as_str()),
            })
        });
        (row_count, part.read_items(of_trees.chain(of_stashes)))
    }

    /// Returns the state of `info` as automation shows it.
    fn section_json(&self, info: &SectionInfo, app: &App) -> serde_json::Value {
        let buttons: Vec<serde_json::Value> = if info.section.is_some() {
            let mut buttons = Vec::new();
            if let Some(command) = info.all_button {
                buttons.push(serde_json::json!({
                    "kind": "button",
                    "command": command.as_str(),
                    "tooltip": all_button_tooltip(command, self.view.is_filtering()),
                    "isImplemented": CommandDispatcher::is_implemented(app, command),
                    "isEnabled": CommandDispatcher::is_enabled(app, command),
                }));
            }
            let is_open = info.section.is_some_and(|section| self.is_popup(PopupKind::Section(section)));
            let rows = section_menu(SettingsRegistry::get(app, &OPEN_FILE_AS_DEFAULT_ACTION));
            buttons.push(serde_json::json!({
                "kind": "button",
                "command": "git.section-options",
                "tooltip": "Options",
                "isImplemented": CommandDispatcher::is_menu_implemented(app, &rows),
                "isEnabled": true,
                "dropDown": { "command": "git.section-options", "isOpen": is_open, "rows": menu_rows_state(&rows, app) },
            }));
            buttons
        } else {
            Vec::new()
        };
        serde_json::json!({
            "section": info.id,
            "name": info.name,
            "count": info.count,
            "shownCount": info.shown_count,
            "label": info.label,
            "isExpanded": info.is_expanded,
            "isImplemented": info.is_implemented,
            "buttons": buttons,
            "text": info.text,
        })
    }

    /// Handles a key pressed while something in the window has the focus.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if let Some(key @ (DialogKey::NextControl | DialogKey::PreviousControl)) = DialogKey::of(event) {
            self.move_focus(key == DialogKey::NextControl, window, context);
            context.stop_propagation();
            return;
        }
        if self.stashes_focus.is_focused(window) {
            if self.stashes_tree.update(context, |view, tree_context| view.key_down(event, tree_context)) {
                context.stop_propagation();
                return;
            }
            let modifiers = event.keystroke.modifiers;
            if event.keystroke.key == "delete" && !modifiers.modified() {
                if let Some(stash) = self.selected_stash.clone() {
                    run_command_later(context, DROP_STASH, CommandArguments::default().with("stash", stash));
                }
                context.stop_propagation();
            }
            return;
        }
        let Some(section) = self.focused_tree(window) else { return };
        let tree = self.trees.get(section_index(section)).cloned();
        if let Some(tree) = tree
            && tree.update(context, |view, tree_context| view.key_down(event, tree_context))
        {
            context.stop_propagation();
            return;
        }
        if event.keystroke.key == "delete" && !event.keystroke.modifiers.modified() {
            context.stop_propagation();
        }
    }

    /// Returns the section whose tree has the keyboard focus.
    fn focused_tree(&self, window: &Window) -> Option<ChangeSection> {
        TREE_SECTIONS.into_iter().find(|section| self.tree_focus.get(section_index(*section)).is_some_and(|handle| handle.is_focused(window)))
    }

    /// Moves the focus to the next or previous control of the window, in the order of GITCHANGES-003 (GITCHANGES-053, GITCHANGES-073).
    fn move_focus(&mut self, is_forward: bool, window: &mut Window, context: &mut Context<'_, Self>) {
        let mut targets: Vec<FocusHandle> = Vec::new();
        if self.is_field_enabled {
            targets.push(self.message_focus.clone());
        }
        targets.push(self.commit_focus.clone());
        let (amend_is_visible, operation) = {
            let service = self.service.read(context);
            let state = service.state();
            (Self::amend_info(service, state, context).control.is_visible(), Self::operation_info(state, context))
        };
        if operation.is_ongoing() {
            if operation.is_rebase() {
                targets.push(self.continue_focus.clone());
                targets.push(self.skip_focus.clone());
            }
            targets.push(self.abort_focus.clone());
        } else if amend_is_visible {
            targets.push(self.amend_focus.clone());
        }
        let is_filter_shown = self.view.is_filter_shown();
        let sections: Vec<(ChangeSection, bool, bool)> = {
            let service = self.service.read(context);
            self.section_list(service.state(), self.view.trees().map(Arc::as_ref))
                .into_iter()
                .filter_map(|info| info.section.map(|section| (section, info.is_expanded, info.has_tree)))
                .collect()
        };
        for (section, is_expanded, has_tree) in sections {
            let index = section_index(section);
            if is_filter_shown
                && is_expanded
                && let Some(field) = self.filter_fields.get(index)
            {
                targets.push(field.read(context).focus_handle(context));
            }
            if has_tree && let Some(handle) = self.tree_focus.get(index) {
                targets.push(handle.clone());
            }
        }
        let has_stashes = self.view.is_stashes_expanded() && self.service.read(context).state().snapshot().is_some_and(|snapshot| !snapshot.stashes.is_empty());
        if has_stashes {
            targets.push(self.stashes_focus.clone());
        }
        move_focus(&targets, is_forward, window, context);
        let focused_tree =
            TREE_SECTIONS.into_iter().find(|section| self.tree_focus.get(section_index(*section)).is_some_and(|handle| handle.is_focused(window)));
        if let Some(section) = focused_tree {
            self.view.focus_section(section);
            context.notify();
        }
        let focused_filter = TREE_SECTIONS
            .into_iter()
            .find(|section| self.filter_fields.get(section_index(*section)).is_some_and(|field| field.read(context).focus_handle(context).is_focused(window)));
        if self.view.filter_focused() != focused_filter {
            self.view.set_filter_focused(focused_filter);
            context.notify();
        }
    }

    /// Reacts to a change of the text in the message box by telling the service (GITCHANGES-030, AGENTS.md rule 22).
    fn message_changed(&mut self, event: &TextFieldEvent, context: &mut Context<'_, Self>) {
        if matches!(event, TextFieldEvent::Changed) {
            let text = self.message_field.read(context).text().to_owned();
            self.shown_message.clone_from(&text);
            context.notify();
            let arguments = CommandArguments::default().with("text", text);
            context.defer(move |app| {
                let outcome = CommandDispatcher::run(SET_COMMIT_MESSAGE, &arguments, app);
                tracing::debug!(?outcome, "commit message typed");
            });
        }
    }

    /// Reacts to what the pointer and the keys do in the tree of `section`.
    fn handle_tree_event(&mut self, section: ChangeSection, event: TreeViewEvent, context: &mut Context<'_, Self>) {
        match event {
            TreeViewEvent::Selected(index) => self.dispatch_row_command(section, index, SELECT_CHANGE, true, context),
            TreeViewEvent::Toggled(index) => self.dispatch_row_command(section, index, TOGGLE_CHANGES_NODE, true, context),
            TreeViewEvent::Activated(index) => self.dispatch_activated(section, index, context),
            TreeViewEvent::ButtonPressed { index, command } => self.dispatch_row_button(section, index, command, context),
            TreeViewEvent::ContextMenuRequested { index, position } => self.row_context_requested(section, index, position, context),
            TreeViewEvent::HeadingClicked(id) => self.heading_clicked(section, id, context),
        }
    }

    /// Sorts `section` by the column that the heading `id` names, or turns its order around when it is sorted by it already (GITCHANGES-081).
    fn heading_clicked(&mut self, section: ChangeSection, id: &'static str, context: &mut Context<'_, Self>) {
        let Some(column) = SortColumn::parse(id) else { return };
        let current = self.view.sort_of(section);
        let is_ascending = if current.column == column { !current.is_ascending } else { true };
        self.view.set_sort(section, SectionSort { column, is_ascending });
        self.rebuild_trees(context);
        context.notify();
    }

    /// Returns the command arguments for the row at `index` of `section`'s tree, and whether it is a file.
    fn row_arguments(&self, section: ChangeSection, index: usize) -> Option<(CommandArguments, bool)> {
        let row = self.view.row_at(section, index)?;
        let trees = Arc::clone(self.view.trees()?);
        let path = row_command_path(section, row, &trees);
        let is_file = matches!(row, VisibleNode::Node(node_index) if trees.section(section).node(node_index).is_some_and(|node| !node.is_folder));
        Some((CommandArguments::default().with("section", section_name(section)).with("path", path), is_file))
    }

    /// Runs `command` later on the row at `index` of `section`'s tree.
    fn dispatch_row_command(&self, section: ChangeSection, index: usize, command: CommandId, has_section: bool, context: &mut Context<'_, Self>) {
        let Some((arguments, _)) = self.row_arguments(section, index) else { return };
        let arguments = if has_section { arguments } else { CommandArguments::default().with("path", arguments.get("path").unwrap_or_default().to_owned()) };
        run_command_later(context, command, arguments);
    }

    /// Runs what Enter or a double click does on the row at `index` (GITCHANGES-054).
    fn dispatch_activated(&self, section: ChangeSection, index: usize, context: &mut Context<'_, Self>) {
        let Some((arguments, is_file)) = self.row_arguments(section, index) else { return };
        if is_file {
            let path = arguments.get("path").unwrap_or_default().to_owned();
            let command = self.default_action(section, &path, context);
            // A comparison is a preview anyway (COMPARE-013), and is that of the section (COMPARE-071).
            let wanted = if command == OPEN_CHANGED_FILE { CommandArguments::default().with("path", path).with("preview", "true") } else { arguments };
            run_command_later(context, command, wanted);
        } else {
            run_command_later(context, TOGGLE_CHANGES_NODE, arguments);
        }
    }

    /// Returns what Enter or a double click does with the changed file at `path` in `section`: it is compared with its unmodified version, or opened when
    /// the setting says so and when there is no pair to compare: it is new, in conflict (GITCONFLICT-012), or deleted, which opening says.
    fn default_action(&self, section: ChangeSection, path: &str, app: &App) -> CommandId {
        let state = self.service.read(app).state();
        let place = state.snapshot().and_then(|snapshot| Some((snapshot, snapshot.named_place(path).ok()??)));
        let has_both = place.is_some_and(|(snapshot, named)| {
            snapshot
                .files
                .iter()
                .filter(|file| file.section == section && file.path == named)
                .all(|file| !matches!(file.kind, ChangeKind::Added | ChangeKind::Deleted | ChangeKind::InConflict(_)))
        });
        if has_both && !SettingsRegistry::get(app, &OPEN_FILE_AS_DEFAULT_ACTION) { COMPARE_WITH_UNMODIFIED } else { OPEN_CHANGED_FILE }
    }

    /// Runs the command of a button of the row at `index`, such as Stage or Unstage (GITCHANGES-052).
    fn dispatch_row_button(&self, section: ChangeSection, index: usize, command: CommandId, context: &mut Context<'_, Self>) {
        let Some((arguments, _)) = self.row_arguments(section, index) else { return };
        run_command_later(context, command, CommandArguments::default().with("path", arguments.get("path").unwrap_or_default().to_owned()));
    }

    /// Opens the context menu of the row at `index` of `section`'s tree, or notes where it opens (GITCHANGES-083).
    fn row_context_requested(&mut self, section: ChangeSection, index: usize, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        let Some(row) = self.view.row_at(section, index) else { return };
        self.context_row = Some(ContextRow { section, row });
        self.pending_context_position = Some(position);
        if let Some(tree) = self.trees.get(section_index(section)) {
            let tree = tree.clone();
            tree.update(context, |view, tree_context| view.set_context_row(Some(index), tree_context));
        }
        if let Some((arguments, _)) = self.row_arguments(section, index) {
            run_command_later(context, SELECT_CHANGE, arguments);
        }
        context.notify();
    }

    /// Runs the command `id` with `arguments`, which acts on a row or a section of the window. The row has to be one that whoever runs the command may name
    /// (GITBASE-085).
    fn select_change(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let section = section_argument(arguments)?;
        let text = arguments.get("path").ok_or_else(|| "The path is missing.".to_owned())?;
        let access = FileAccess::now(context);
        let place = {
            let service = self.service.read(context);
            let snapshot = service.state().usable_snapshot()?;
            NamedPlaces::new(snapshot, &access).named(text)?
        };
        self.view.select_path(section, place.as_ref())?;
        self.after_view_changed(context);
        Ok(())
    }

    /// Expands or collapses the folder or repository row that `arguments` names, which whoever runs the command has to be allowed to name (GITBASE-085).
    fn toggle_changes_node(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let section = section_argument(arguments)?;
        let text = arguments.get("path").ok_or_else(|| "The path is missing.".to_owned())?;
        let access = FileAccess::now(context);
        let place = {
            let service = self.service.read(context);
            let snapshot = service.state().usable_snapshot()?;
            NamedPlaces::new(snapshot, &access).named(text)?
        };
        self.view.toggle_node(section, place.as_ref())?;
        self.after_view_changed(context);
        Ok(())
    }

    /// Expands or collapses the section that `arguments` names.
    fn toggle_changes_section(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let name = arguments.get("section").ok_or_else(|| "The section is missing.".to_owned())?;
        if name == "stashes" {
            let is_present = self.service.read(context).state().snapshot().is_some();
            if !is_present {
                return Err("The section stashes has nothing to expand or collapse.".to_owned());
            }
            let _is_expanded = self.view.toggle_stashes();
            self.after_view_changed(context);
            return Ok(());
        }
        let section = section_argument(arguments)?;
        let is_present = {
            let service = self.service.read(context);
            let state = service.state();
            state.usable_snapshot()?;
            section == ChangeSection::Changes || state.trees().is_some_and(|trees| !trees.section(section).is_empty())
        };
        if !is_present {
            return Err(format!("The section {} has nothing to expand or collapse.", section_name(section)));
        }
        let was_toggled = self.view.toggle_section(section, true);
        if !was_toggled {
            return Err(format!("The section {} has nothing to expand or collapse.", section_name(section)));
        }
        self.after_view_changed(context);
        Ok(())
    }

    /// Collapses every folder of the section that `arguments` names.
    fn collapse_all_changes(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let section = section_argument(arguments)?;
        self.view.collapse_all(section)?;
        self.after_view_changed(context);
        Ok(())
    }

    /// Expands every folder of the section that `arguments` names.
    fn expand_all_changes(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let section = section_argument(arguments)?;
        self.view.expand_all(section)?;
        self.after_view_changed(context);
        Ok(())
    }

    /// Opens the changed file that `arguments` names, or the selected one, in the editor (GITCHANGES-054).
    fn open_changed_file(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (top_folder, file) = self.changed_file_for_open(arguments, context)?;
        if file.kind == ChangeKind::Deleted {
            let message = format!("{} is deleted, so it cannot be opened.", file.path.to_shown_text());
            self.service.update(context, |service, service_context| service.show_information(message.clone(), service_context));
            return Err(message);
        }
        let Some(absolute) = absolute_os_path(&top_folder, &file.path) else {
            return Err(format!("{} cannot be opened on this computer.", file.path.to_shown_text()));
        };
        let open_arguments = CommandArguments::default()
            .with("path", absolute.to_string_lossy().into_owned())
            .with("preview", arguments.get("preview").unwrap_or("false").to_owned());
        match CommandDispatcher::run(OPEN_FILE, &open_arguments, context) {
            CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
            CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => Err(message),
            CommandOutcome::Unknown => Err("No editor is installed to open files.".to_owned()),
        }
    }

    /// Returns the top folder and the changed file that `arguments` names, or the selected file of the section that had the focus last.
    fn changed_file_for_open(&self, arguments: &CommandArguments, context: &Context<'_, Self>) -> Result<(PathBuf, ChangedFile), String> {
        let service = self.service.read(context);
        let snapshot = service.state().usable_snapshot()?;
        let (path, section) = if let Some(text) = arguments.get("path") {
            let place = snapshot.named_place(text)?.ok_or_else(|| format!("{text} is not a file."))?;
            (place, None)
        } else {
            let section = self.view.last_focused().ok_or_else(|| "No section has had the focus yet.".to_owned())?;
            match self.view.selected(section) {
                Some(SelectedRow::File(path)) => (path.clone(), Some(section)),
                Some(SelectedRow::Folder(_) | SelectedRow::Repository) | None => return Err("The selected row is not a file.".to_owned()),
            }
        };
        let name = path.to_shown_text();
        let file = snapshot
            .files
            .iter()
            .find(|file| file.path == path && section.is_none_or(|section| file.section == section))
            .or_else(|| snapshot.files.iter().find(|file| file.path == path))
            .cloned()
            .ok_or_else(|| format!("{name} has not changed."))?;
        Ok((snapshot.top_folder.clone(), file))
    }

    /// Tells the service which rows are selected and gives the trees their new rows, after the selection or what is expanded changed.
    fn after_view_changed(&mut self, context: &mut Context<'_, Self>) {
        let selected = self.view.selected_rows();
        self.service.update(context, move |service, _| service.set_selected_rows(selected));
        self.sync_tree_views(context);
        self.sync_stashes_tree(context);
        context.notify();
    }

    /// Opens the popup of `kind` with `items` at `origin` (GITCHANGES-039, GITCHANGES-080, GITREMOTE-020).
    fn open_popup(&mut self, kind: PopupKind, items: Vec<MenuItem>, origin: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        if items.is_empty() {
            return;
        }
        let popup = context.new(|popup_context| MenuPopup::new(items, origin, window, popup_context));
        let subscription = context.subscribe(&popup, move |this, _, event: &MenuPopupEvent, context| match event {
            MenuPopupEvent::Dismissed => this.popup_dismissed(kind, context),
        });
        self.popup = Some(OpenPopup { kind, popup, _subscription: subscription });
        context.notify();
    }

    /// Notes that the popup of `kind` was closed.
    fn popup_dismissed(&mut self, kind: PopupKind, context: &mut Context<'_, Self>) {
        if self.popup.as_ref().is_some_and(|popup| popup.kind == kind) {
            self.popup = None;
        }
        if kind == PopupKind::Context {
            let target = self.context_row.take();
            let was_stash = self.stash_context.take().is_some();
            self.pending_context_position = None;
            if was_stash {
                let tree = self.stashes_tree.clone();
                tree.update(context, |view, tree_context| view.set_context_row(None, tree_context));
            }
            if let Some(target) = target
                && let Some(tree) = self.trees.get(section_index(target.section))
            {
                let tree = tree.clone();
                tree.update(context, |view, tree_context| view.set_context_row(None, tree_context));
            }
        }
        context.notify();
    }

    /// Opens the menu of the Commit button (GITCHANGES-039).
    fn open_commit_menu(&mut self, bounds: &ToolbarButtonBounds, window: &mut Window, context: &mut Context<'_, Self>) {
        let has_staged = self.service.read(context).state().should_commit_staged();
        let origin = bounds.get().map_or_else(|| point(px(0.0), px(0.0)), |bounds| point(bounds.left(), bounds.bottom()));
        self.open_popup(PopupKind::Commit, commit_menu(has_staged), origin, window, context);
    }

    /// Opens the "..." menu of `section` (GITCHANGES-080).
    fn open_section_menu(&mut self, section: ChangeSection, bounds: &ToolbarButtonBounds, window: &mut Window, context: &mut Context<'_, Self>) {
        let theme = ActiveTheme::of(context);
        let border = to_pixels(theme.metrics.git_changes_border);
        let rows = section_menu(SettingsRegistry::get(context, &OPEN_FILE_AS_DEFAULT_ACTION));
        let shapes: Vec<MenuRowShape> =
            rows.iter().map(|item| if matches!(item, MenuItem::Separator) { MenuRowShape::Separator } else { MenuRowShape::Item }).collect();
        let longest_label = rows
            .iter()
            .filter_map(|item| match item {
                MenuItem::Command(id) => Some(CommandDispatcher::label(context, *id)),
                MenuItem::CommandRow(row) => {
                    Some(row.shown_label().map_or_else(|| CommandDispatcher::label(context, row.command), |label| SharedString::from(label.to_owned())))
                }
                MenuItem::DisabledCommand(_) | MenuItem::Submenu { .. } | MenuItem::Separator => None,
            })
            .map(|label| f32::from(text_width(window, &theme, &label)))
            .fold(0.0_f32, f32::max);
        let geometry = MenuGeometry::new(&shapes, longest_label, 0.0, &theme.metrics);
        let margin = theme.metrics.git_changes_side_inset.get();
        let left = (f32::from(window.viewport_size().width) - margin - geometry.width).max(0.0);
        let top = bounds.get().map_or(px(0.0), |bounds| bounds.bottom() + border);
        self.view.set_menu_section(Some(section));
        self.open_popup(PopupKind::Section(section), rows, point(px(left), top), window, context);
    }

    /// Opens the "..." menu beside the branch box (GITREMOTE-020).
    fn open_operations_menu(&mut self, bounds: &ToolbarButtonBounds, window: &mut Window, context: &mut Context<'_, Self>) {
        let origin = bounds.get().map_or_else(|| point(px(0.0), px(0.0)), |bounds| point(bounds.left(), bounds.bottom()));
        let rows = {
            let service = self.service.read(context);
            toolbar_menu(context, service.state().snapshot())
        };
        self.open_popup(PopupKind::Operations, rows, origin, window, context);
    }

    /// Presses the Commit button: commits what its label says, or sends the user to the message box when the message is empty (GITCHANGES-034, GITCHANGES-035).
    /// In a rebase it continues the rebase (GITCONFLICT-003).
    fn press_commit(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let (has_staged, is_rebase) = {
            let service = self.service.read(context);
            let state = service.state();
            (
                state.should_commit_staged(),
                state
                    .snapshot()
                    .and_then(|snapshot| snapshot.ongoing_operation.as_ref())
                    .is_some_and(|operation| operation.kind == OngoingOperationKind::Rebase),
            )
        };
        if is_rebase {
            let outcome = CommandDispatcher::run(CONTINUE_OPERATION, &CommandArguments::default(), context);
            tracing::debug!(?outcome, "Continue pressed");
            return;
        }
        let command = if has_staged { COMMIT_STAGED } else { COMMIT_ALL };
        if !CommandDispatcher::is_enabled(context, command) {
            return;
        }
        let message = self.service.read(context).commit_message().to_owned();
        if committed_text(&message).is_empty() && self.is_field_enabled {
            window.focus(&self.message_focus, context);
        }
        let outcome = CommandDispatcher::run(command, &CommandArguments::default(), context);
        tracing::debug!(%command, ?outcome, "Commit pressed");
    }

    /// Shows everything that Git wrote in the output "Git" and opens the Output window (GITBASE-035).
    fn show_details(app: &mut App) {
        let _is_chosen = OutputService::choose(app, OUTPUT_NAME);
        let outcome = CommandDispatcher::run(CommandId::new("view.output"), &CommandArguments::default(), app);
        tracing::debug!(?outcome, "Git output shown");
    }
}

/// Returns a tree view for the tree of `section`.
fn create_tree(context: &mut Context<'_, GitChangesWindow>, section: ChangeSection, focus: &FocusHandle) -> Entity<TreeView> {
    let name = format!("git-{}", section_name(section));
    let focus = focus.clone();
    context.new(|tree_context| {
        let theme = ActiveTheme::of(tree_context);
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let scroll_bar_name = format!("git-{}-tree-scroll-bar", section_name(section));
        let mut tree = TreeView::new()
            .with_name(name)
            .without_status_slot()
            .with_scroll_bar_name(scroll_bar_name)
            .with_focus_handle(focus)
            .with_row_geometry(metrics.git_changes_tree_row_height, metrics.git_changes_tree_indent)
            .with_row_colors(colors.git_tree_file_text, colors.git_tree_dim_text, colors.git_tree_row_hover_fill)
            .with_columns(TreeColumns {
                first: TreeColumn { id: "name", heading: "Name" },
                second: TreeColumn { id: "path", heading: "Path" },
                first_width: metrics.git_changes_list_path_offset,
            });
        tree.mark_row_under_pointer(tree_context);
        tree
    })
}

/// Returns the tree view that shows the stashes (GITSTASH-002).
fn create_stashes_tree(context: &mut Context<'_, GitChangesWindow>, focus: &FocusHandle) -> Entity<TreeView> {
    let focus = focus.clone();
    context.new(|tree_context| {
        let theme = ActiveTheme::of(tree_context);
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let mut tree = TreeView::new()
            .with_name("git-stashes")
            .without_status_slot()
            .with_scroll_bar_name("git-stashes-tree-scroll-bar")
            .with_focus_handle(focus)
            .with_row_geometry(metrics.git_changes_tree_row_height, metrics.git_changes_tree_indent)
            .with_row_colors(colors.git_tree_file_text, colors.git_tree_dim_text, colors.git_tree_row_hover_fill);
        tree.mark_row_under_pointer(tree_context);
        tree
    })
}

/// Returns the rows of the stashes tree for `range`, with `now` as the present moment (GITSTASH-002).
fn stash_rows(stashes: &[Stash], range: Range<usize>, now: i64) -> Vec<TreeRow> {
    range
        .filter_map(|index| {
            let stash = stashes.get(index)?;
            let message = shown_on_one_line(stash.first_line());
            let detail = shown_on_one_line(&stash.row_detail(now));
            Some(TreeRow::new(0, message, "stash").with_dimmed_suffix(detail).with_tooltip(stash.tooltip()))
        })
        .collect()
}

/// Returns the present moment in seconds since 1 January 1970 UTC.
fn now_seconds() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
}

/// Returns a section without a tree, such as Related Items.
fn fixed_section(id: &'static str, name: &'static str, is_implemented: bool) -> SectionInfo {
    SectionInfo {
        id,
        section: None,
        name,
        count: None,
        shown_count: None,
        label: name.to_owned(),
        is_expanded: false,
        is_implemented,
        text: None,
        all_button: None,
        tree_rows: 0,
        has_tree: false,
    }
}

/// Returns a section that holds a tree, as it is now.
fn tree_section(
    window: &GitChangesWindow,
    trees: Option<&ChangeTrees>,
    section: ChangeSection,
    count: Option<u64>,
    text: Option<&'static str>,
    is_expanded: bool,
) -> SectionInfo {
    let name = section_heading(section);
    let tree_rows = window.view.shown_rows(section).len();
    let all_button = match section {
        ChangeSection::Changes => count.map(|_| STAGE_ALL),
        ChangeSection::Staged => count.map(|_| UNSTAGE_ALL),
        ChangeSection::Unmerged => None,
    };
    let shown_count = trees.map(|trees| count_64(trees.section(section).file_count())).or(count);
    let label = match count {
        Some(total) if window.view.is_filtering() => format!("{name} ({} of {total})", shown_count.unwrap_or(total)),
        Some(total) if total > 0 => format!("{name} ({total})"),
        Some(_) | None => name.to_owned(),
    };
    SectionInfo {
        id: section_name(section),
        section: Some(section),
        name,
        count,
        shown_count,
        label,
        is_expanded,
        is_implemented: true,
        text,
        all_button,
        tree_rows,
        has_tree: is_expanded && tree_rows > 0,
    }
}

/// Returns the name that the header of `section` shows (GITCHANGES-003).
const fn section_heading(section: ChangeSection) -> &'static str {
    match section {
        ChangeSection::Unmerged => "Unmerged Changes",
        ChangeSection::Staged => "Staged Changes",
        ChangeSection::Changes => "Changes",
    }
}

/// Returns the line that says why Changes has no rows, or `None` when it has some (GITCHANGES-011, GITCHANGES-012).
fn changes_empty_text(changes: usize, staged: usize, unmerged: usize) -> Option<&'static str> {
    if changes > 0 || staged > 0 && unmerged > 0 {
        return None;
    }
    if staged > 0 {
        Some("All changes are staged.")
    } else if unmerged == 0 {
        Some("Nothing has changed since the last commit.")
    } else {
        None
    }
}

/// Returns the text of the line that says what is in progress (GITCONFLICT-002).
fn ongoing_text(operation: &OngoingOperation, has_conflicts: bool) -> String {
    let base = match operation.kind {
        OngoingOperationKind::Merge => "Merge in progress".to_owned(),
        OngoingOperationKind::Rebase => match operation.step {
            Some(step) => format!("Rebase in progress ({} of {})", step.number, step.count),
            None => "Rebase in progress".to_owned(),
        },
        OngoingOperationKind::CherryPick => "Cherry-pick in progress".to_owned(),
        OngoingOperationKind::Revert => "Revert in progress".to_owned(),
    };
    if has_conflicts { format!("{base} with conflicts") } else { base }
}

/// Returns the short form of the commit `commit`, of eight characters (GITCHANGES-020).
pub(crate) fn short_id(commit: &str) -> String {
    commit.chars().take(8).collect()
}

/// Returns `count` as a number that states count in.
fn count_64(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// Returns the section that `arguments` names.
fn section_argument(arguments: &CommandArguments) -> Result<ChangeSection, String> {
    section_named(arguments.get("section").ok_or_else(|| "The section is missing.".to_owned())?)
}

/// Returns the section called `name`.
///
/// # Errors
///
/// Returns that there is none.
pub(crate) fn section_named(name: &str) -> Result<ChangeSection, String> {
    section_of_name(name).ok_or_else(|| format!("There is no section {name}."))
}

/// Returns the buttons of the operation in progress as the state `git.changes` shows them (GITCONFLICT-003, GITCONFLICT-030).
fn operation_buttons_state(operation: &OperationInfo, app: &App) -> serde_json::Value {
    if !operation.is_ongoing() {
        return serde_json::Value::Array(Vec::new());
    }
    let button = |command: CommandId, label: &'static str, is_enabled: bool| {
        serde_json::json!({
            "kind": "button",
            "command": command.as_str(),
            "label": label,
            "isEnabled": is_enabled,
            "isImplemented": CommandDispatcher::is_implemented(app, command),
        })
    };
    let mut buttons = Vec::new();
    if operation.is_rebase() {
        buttons.push(button(CONTINUE_OPERATION, "Continue", operation.continue_enabled));
        buttons.push(button(SKIP_COMMIT, "Skip", operation.skip_enabled));
    }
    buttons.push(button(ABORT_OPERATION, "Abort", operation.abort_enabled));
    serde_json::Value::Array(buttons)
}

/// Returns the tooltip of the button that stages or unstages all files (GITCHANGES-007, GITCHANGES-060). With the filter on, it says that only the files
/// shown are covered.
fn all_button_tooltip(command: CommandId, is_filtering: bool) -> &'static str {
    match (matches!(command, STAGE_ALL), is_filtering) {
        (true, true) => "Stage All Shown",
        (true, false) => "Stage All",
        (false, true) => "Unstage All Shown",
        (false, false) => "Unstage All",
    }
}

/// Runs `command` with `arguments` once the current update is over, as a click or a key of the window does.
fn run_command_later(context: &mut Context<'_, GitChangesWindow>, command: CommandId, arguments: CommandArguments) {
    context.defer(move |app| {
        let outcome = CommandDispatcher::run(command, &arguments, app);
        tracing::debug!(%command, ?outcome, "Git Changes window command");
    });
}

impl Focusable for GitChangesWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.window_focus.clone()
    }
}

/// Returns the handler of the window command `id`, acting on `window`.
fn command_handler(id: CommandId, window: &Entity<GitChangesWindow>) -> CommandHandler {
    let entity = window.clone();
    match id {
        SELECT_CHANGE => Rc::new(move |arguments, app| entity.update(app, |this, context| this.select_change(arguments, context))),
        TOGGLE_CHANGES_NODE => Rc::new(move |arguments, app| entity.update(app, |this, context| this.toggle_changes_node(arguments, context))),
        TOGGLE_CHANGES_SECTION => Rc::new(move |arguments, app| entity.update(app, |this, context| this.toggle_changes_section(arguments, context))),
        OPEN_CHANGED_FILE => Rc::new(move |arguments, app| entity.update(app, |this, context| this.open_changed_file(arguments, context))),
        COLLAPSE_ALL_CHANGES => Rc::new(move |arguments, app| entity.update(app, |this, context| this.collapse_all_changes(arguments, context))),
        EXPAND_ALL_CHANGES => Rc::new(move |arguments, app| entity.update(app, |this, context| this.expand_all_changes(arguments, context))),
        TOGGLE_CHANGES_LIST_VIEW => Rc::new(move |_, app| {
            entity.update(app, |this, context| {
                this.toggle_changes_list_view(context);
                Ok(())
            })
        }),
        TOGGLE_CHANGES_FILTER => Rc::new(move |_, app| {
            entity.update(app, |this, context| {
                this.toggle_changes_filter(context);
                Ok(())
            })
        }),
        SET_CHANGES_FILTER => Rc::new(move |arguments, app| entity.update(app, |this, context| this.set_changes_filter(arguments, context))),
        _ => Rc::new(|_, _| Err("The Git Changes window does not know this command.".to_owned())),
    }
}

/// Registers the Git Changes window: the tool window `git-changes`, its commands, the commands of later stages as placeholders, and the long state
/// `git.changes` (GITCHANGES-002, GITCHANGES-090, GITCHANGES-091).
///
/// # Errors
///
/// Returns a [`RegistrationError`] when a command or state with the same identifier is registered already, so also when this is called twice.
pub fn register_git_changes_window(app: &mut App, service: &Entity<GitService>, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    for command in placeholder_commands() {
        CommandDispatcher::register_placeholder(app, command)?;
    }
    set_commit_condition_labels(app, service);
    let window = app.new(|context| GitChangesWindow::new(service, docking, context));
    for command in window_commands() {
        let handler = command_handler(command.id, &window);
        CommandDispatcher::register(app, command, Some(handler))?;
    }
    set_section_menu_labels(app);
    let state_window = window.downgrade();
    StateRegistry::register_long(
        app,
        WINDOW_STATE,
        "The Git Changes window: its rows from firstRow on out of rowCount, the commit message, the Commit button with its label, whether it is enabled and its menu, the Amend check box, the branch box, the toolbar buttons and the menu beside them, the outgoing and incoming commits or what is in progress, each section with its number and buttons, the filter, the view, the context menu, and the text and link when there is no usable repository.",
        Rc::new(move |reader_app, part| state_window.upgrade().map_or_default(|shown| shown.read(reader_app).state(part, reader_app))),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let entry = ToolWindowEntry::new("Git Changes", &window, app);
    let registered = tool_window(entry, DefaultPlace::TabAfter(ToolWindowId::new("solution-explorer")));
    register_tool_window(app, docking, GIT_CHANGES_WINDOW, registered, show_command())?;
    let showing_docking = docking.clone();
    let commit_or_stash: CommandHandler = Rc::new(move |_, show_app| show_tool_window(&showing_docking, GIT_CHANGES_WINDOW, show_app));
    CommandDispatcher::register(app, commit_or_stash_command(), Some(commit_or_stash))?;
    let stash_service = service.downgrade();
    let stash_docking = docking.clone();
    let view_stash: CommandHandler = Rc::new(move |arguments, view_app| {
        let viewed = stash_service.update(view_app, |this, context| this.view_stash_changes(arguments, context)).map_err(|error| error.to_string())?;
        viewed?;
        show_tool_window(&stash_docking, STASH_DETAILS_WINDOW, view_app)
    });
    CommandDispatcher::register(app, view_stash_changes_command(), Some(view_stash))?;
    register_stash_details_window(app, service, docking)?;
    window.update(app, GitChangesWindow::sync);
    Ok(())
}

/// Gives the rows of the section menu their labels, which say what the row does now (GITCHANGES-080). They come from the settings, which the window keeps
/// in step with, so that a label can be read while the window is being updated.
fn set_section_menu_labels(app: &mut App) {
    CommandDispatcher::set_label(
        app,
        TOGGLE_CHANGES_LIST_VIEW,
        Rc::new(|label_app| {
            SharedString::from(if SettingsRegistry::get(label_app, &CHANGES_LIST_VIEW) { "Switch to Tree View" } else { "Switch to List View" })
        }),
    );
    CommandDispatcher::set_label(
        app,
        TOGGLE_CHANGES_FILTER,
        Rc::new(|label_app| SharedString::from(if SettingsRegistry::get(label_app, &CHANGES_FILTER_SHOWN) { "Hide Filter" } else { "Show Filter" })),
    );
}

/// Gives the commands that commit and then push or sync labels that say which commit they make (GITCHANGES-039).
fn set_commit_condition_labels(app: &mut App, service: &Entity<GitService>) {
    for (id, suffix) in [(COMMIT_AND_PUSH, "Push"), (COMMIT_AND_SYNC, "Sync")] {
        let service = service.downgrade();
        CommandDispatcher::set_label(
            app,
            id,
            Rc::new(move |label_app| {
                let has_staged = service.upgrade().is_some_and(|entity| entity.read(label_app).state().should_commit_staged());
                let label = match (has_staged, suffix) {
                    (true, "Push") => "Commit Staged and Push",
                    (false, "Push") => "Commit All and Push",
                    (true, "Sync") => "Commit Staged and Sync",
                    _ => "Commit All and Sync",
                };
                SharedString::from(label)
            }),
        );
    }
}

/// Returns the gray placeholder text of the filter box with the debug selector `selector` (GITCHANGES-082).
fn filter_placeholder(selector: String, theme: &Theme) -> Div {
    let (metrics, colors) = (&theme.metrics, &theme.colors);
    div()
        .debug_selector(move || selector)
        .absolute()
        .left(to_pixels(metrics.git_changes_filter_text_inset))
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .text_color(to_color(colors.git_box_placeholder))
        .child("Type here to filter the list")
}

impl Render for GitChangesWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let wanted_filter_focus = self.view.take_filter_focus();
        if let Some(section) = wanted_filter_focus
            && let Some(field) = self.filter_fields.get(section_index(section))
        {
            let handle = field.read(context).focus_handle(context);
            context.defer_in(window, move |_this, focus_window, focus_context| focus_window.focus(&handle, focus_context));
        }
        self.note_filter_focus(wanted_filter_focus.is_some(), window, context);
        self.open_pending_context_menu(window, context);
        self.keep_focus_on_usable_control(window, context);
        let theme = ActiveTheme::of(context);
        let summary = self.summary(context);
        let progress = summary.progress.then(|| div().absolute().top_0().left_0().right_0().child(moving_line("git-changes-progress", context)));
        let body: AnyElement = match &summary.notice {
            Some(notice) => Self::render_notice(notice, &theme, context).into_any_element(),
            None => self.render_repository(&summary, &theme, window, context).into_any_element(),
        };
        div()
            .id("git-changes-window")
            .debug_selector(|| CONTENT.to_owned())
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .track_focus(&self.window_focus)
            .min_w(to_pixels(theme.metrics.git_changes_minimum_width))
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .on_key_down(context.listener(Self::key_down))
            .children(progress)
            .child(body)
            .children(self.popup.as_ref().map(|popup| popup.popup.clone()))
    }
}

impl GitChangesWindow {
    /// Follows the focus of the filter boxes, so that the state names the section whose box has the keyboard focus (GITCHANGES-082, GITCHANGES-091).
    ///
    /// `is_focus_deferred` says that a filter box is to take the focus after this drawing, which it cannot have yet.
    fn note_filter_focus(&mut self, is_focus_deferred: bool, window: &Window, context: &mut Context<'_, Self>) {
        let focused = TREE_SECTIONS
            .into_iter()
            .find(|section| self.filter_fields.get(section_index(*section)).is_some_and(|field| field.read(context).focus_handle(context).is_focused(window)));
        if self.view.filter_focused() != focused && (focused.is_some() || !is_focus_deferred) {
            self.view.set_filter_focused(focused);
        }
    }

    /// Keeps the focus off the message box while it is disabled, and puts it there when the window is shown while it is enabled
    /// (GITCHANGES-002, TEXTFIELD edge case of a disabled field).
    fn keep_focus_on_usable_control(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        let target = if self.is_field_enabled && self.window_focus.is_focused(window) {
            Some(self.message_focus.clone())
        } else if !self.is_field_enabled && self.message_focus.is_focused(window) {
            Some(self.window_focus.clone())
        } else {
            None
        };
        if let Some(focus) = target {
            context.defer_in(window, move |_, focus_window, focus_context| focus_window.focus(&focus, focus_context));
        }
    }
}

impl GitChangesWindow {
    /// Opens the context menu at the position that the right click or the keyboard noted, during a drawing where the window is at hand.
    fn open_pending_context_menu(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(position) = self.pending_context_position.take() else { return };
        let items = if let Some(stash_id) = &self.stash_context {
            let service = self.service.read(context);
            service
                .state()
                .snapshot()
                .and_then(|snapshot| snapshot.stashes.iter().find(|stash| stash.id == *stash_id))
                .map_or_else(Vec::new, stash_context_menu)
        } else {
            let Some(target) = self.context_row else { return };
            match self.view.trees() {
                Some(trees) => {
                    let service = self.service.read(context);
                    context_menu(target.section, target.row, trees, service.state().snapshot())
                }
                None => Vec::new(),
            }
        };
        self.open_popup(PopupKind::Context, items, position, window, context);
    }

    /// Returns the window with the text and link that it shows without a usable repository (GITCHANGES-010).
    fn render_notice(notice: &Notice, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let command = notice.link.command;
        let link_color = if notice.link.is_implemented { theme.colors.link_text } else { theme.colors.not_implemented_text };
        let link = div()
            .id("git-changes-link")
            .debug_selector(|| "git-changes-link".to_owned())
            .mt(to_pixels(theme.metrics.git_changes_commit_gap))
            .text_color(to_color(link_color))
            .child(notice.link.label)
            .on_click(context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
                let outcome = CommandDispatcher::run(CommandId::new(command), &CommandArguments::default(), click_context);
                tracing::debug!(?outcome, "Git Changes notice link");
            }));
        div()
            .flex()
            .flex_col()
            .items_start()
            .p(to_pixels(theme.metrics.git_changes_side_inset))
            .child(div().debug_selector(|| "git-changes-text".to_owned()).whitespace_normal().child(notice.text.clone()))
            .child(link)
    }

    /// Returns the window with all its controls (GITCHANGES-003).
    fn render_repository(&mut self, summary: &RenderSummary, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Div {
        let is_scrolling = self.scroll_bar.is_needed(&self.scroll);
        let scroll_bar =
            is_scrolling.then(|| self.scroll_bar.render(&self.scroll, "git-changes-scroll-bar", |view: &mut Self| &mut view.scroll_bar, theme, context));
        let right = if is_scrolling { ListScrollBar::WIDTH } else { 0.0 };
        let metrics = &theme.metrics;
        let left_extension = to_pixels(metrics.git_changes_side_inset);
        let hover_line = HoverLineExtension { left: left_extension, right: left_extension + px(right) };
        let inner = div()
            .w_full()
            .min_h_full()
            .flex()
            .flex_col()
            .pl(left_extension)
            .pr(px(metrics.git_changes_side_inset.get() + right))
            .pb(to_pixels(metrics.git_changes_bottom_inset))
            .children(summary.message_bar.as_ref().map(|info| Self::render_message_bar(info, theme, window, context)))
            .child(self.render_branch_row(summary, theme, window, context))
            .child(Self::render_commits_line(&summary.commits, theme, window, context))
            .child(self.render_message_box(summary, theme, window, context))
            .child(self.render_commit_row(summary, theme, window, context))
            .child(self.render_sections(summary, theme, window, context, hover_line));
        let scrolled = div().id("git-changes-scroll").size_full().overflow_y_scroll().track_scroll(&self.scroll).child(inner);
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(scrolled)
            .child(self.scroll_bar.keep_in_step(&self.scroll, is_scrolling, context))
            .children(scroll_bar)
    }

    /// Returns the message bar (GITBASE-034).
    fn render_message_bar(info: &MessageBarInfo, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let pad = to_pixels(metrics.git_changes_message_bar_padding);
        let gap = to_pixels(metrics.git_changes_message_bar_gap);
        let glyph = if info.is_warning { "warning" } else { "message" };
        let mut bar = div()
            .debug_selector(|| "git-message-bar".to_owned())
            .relative()
            .flex_none()
            .w_full()
            .flex()
            .flex_row()
            .items_start()
            .gap(gap)
            .px(pad)
            .py(to_pixels(metrics.git_changes_side_inset))
            .bg(to_color(colors.git_message_bar_fill))
            .text_color(to_color(colors.git_message_bar_text))
            .child(div().flex_none().child(icon(glyph, window)));
        bar = bar.child(Self::message_text(info, theme, context));
        if let Some(action) = &info.action {
            let command = action.command;
            let arguments = action.arguments.clone();
            let click = context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                let outcome = CommandDispatcher::run(command, &arguments, context);
                tracing::debug!(?outcome, "message bar action clicked");
            });
            bar = bar.child(link_element("git-message-bar-action", action.label, theme, click));
        }
        if info.has_details {
            let click = context.listener(|_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| Self::show_details(context));
            bar = bar.child(link_element("git-message-bar-details", "Details", theme, click));
        }
        if info.can_cancel {
            let click = context.listener(|_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                let outcome = CommandDispatcher::run(CANCEL_OPERATION, &CommandArguments::default(), context);
                tracing::debug!(?outcome, "Cancel pressed");
            });
            bar = bar.child(link_element("git-message-bar-cancel", "Cancel", theme, click));
        }
        let close = div().id("git-message-bar-close").debug_selector(|| "git-message-bar-close".to_owned()).flex_none().child(icon("close", window)).on_click(
            context.listener(|_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                let outcome = CommandDispatcher::run(CLOSE_MESSAGE, &CommandArguments::default(), context);
                tracing::debug!(?outcome, "message bar closed");
            }),
        );
        bar.child(close).into_any_element()
    }

    /// Returns the text of the message bar, with the short id of a new commit as a link to that commit (GITCHANGES-037).
    fn message_text(info: &MessageBarInfo, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let colors = &theme.colors;
        let Some(short) = info.commit_link.as_ref().filter(|short| info.text.contains(short.as_str())) else {
            return div().flex_1().min_w_0().whitespace_normal().child(info.text.clone());
        };
        let mut text_element = div().flex_1().min_w_0().whitespace_normal().flex().flex_row().flex_wrap();
        {
            let (before, rest) = info.text.split_once(short.as_str()).unwrap_or((info.text.as_str(), ""));
            let is_implemented = CommandDispatcher::is_implemented(context, CommandId::new(VIEW_GIT_REPOSITORY.as_str()));
            let link_color = if is_implemented { colors.link_text } else { colors.not_implemented_text };
            let commit_id = short.clone();
            let click = context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                context.stop_propagation();
                let arguments = CommandArguments::default().with("commit", commit_id.clone());
                let outcome = CommandDispatcher::run(VIEW_GIT_REPOSITORY, &arguments, context);
                tracing::debug!(?outcome, "the commit in the message bar was clicked");
            });
            let commit_link = div()
                .id("git-message-bar-commit")
                .debug_selector(|| "git-message-bar-commit".to_owned())
                .flex_none()
                .text_color(to_color(link_color))
                .underline()
                .child(short.clone())
                .on_click(click);
            if !before.is_empty() {
                text_element = text_element.child(before.to_owned());
            }
            text_element = text_element.child(commit_link);
            if !rest.is_empty() {
                text_element = text_element.child(rest.to_owned());
            }
        }
        text_element
    }

    /// Returns the branch box and the buttons beside it (GITCHANGES-020, GITREMOTE-001).
    fn render_branch_row(&self, summary: &RenderSummary, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let branch_box = self.render_branch_box(&summary.branch, theme, window, context);
        let toolbar = self.render_branch_toolbar(theme, context);
        div()
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .w_full()
            .mt(to_pixels(metrics.git_changes_top_inset))
            .child(branch_box)
            .child(toolbar)
            .into_any_element()
    }

    /// Returns the branch box with the branch's name and the arrow that opens the branch picker (GITCHANGES-020, GITREMOTE-001).
    fn render_branch_box(&self, branch: &BranchInfo, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Stateful<Div> {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let is_open_here = {
            let service = self.service.read(context);
            service.picker.is_open && service.picker.place == BranchPickerPlace::BranchBox
        };
        let box_fill = if is_open_here { colors.git_branch_box_open_fill } else { colors.git_branch_box_fill };
        let full = branch.text.clone();
        let bounds = Rc::clone(&self.branch_bounds);
        let tip_bounds = Rc::clone(&bounds);
        let width = bounds.get().map(|bounds| {
            let room = bounds.size.width
                - to_pixels(metrics.git_changes_branch_box_arrow_width)
                - to_pixels(metrics.git_changes_branch_box_text_inset)
                - to_pixels(metrics.git_changes_branch_box_text_right_inset);
            shorten_in_middle(&branch.text, f32::from(room.max(px(0.0))), |text| f32::from(text_width(window, theme, text)))
        });
        let shown = width.unwrap_or_else(|| branch.text.clone());
        let picker = SHOW_BRANCH_PICKER;
        div()
            .id("git-branch-box")
            .debug_selector(|| "git-branch-box".to_owned())
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .flex_1()
            .min_w_0()
            .h(to_pixels(metrics.git_changes_branch_box_height))
            .bg(to_color(box_fill))
            .border_1()
            .border_color(to_color(colors.git_branch_box_border))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(to_pixels(metrics.git_changes_branch_box_text_inset))
                    .truncate()
                    .text_color(to_color(colors.git_branch_box_text))
                    .child(shown),
            )
            .child(div().w(to_pixels(metrics.git_changes_border)).h_full().bg(to_color(colors.git_branch_box_border)))
            .child(branch_arrow(branch, theme, window))
            .child(record_bounds(Rc::clone(&bounds)))
            .tooltip(TooltipView::builder_below(move |_| SharedString::from(full.clone()), tip_bounds, false))
            .on_click(context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                let arguments = CommandArguments::default().with("place", "branch-box");
                let outcome = CommandDispatcher::run(picker, &arguments, context);
                tracing::debug!(?outcome, "branch box clicked");
            }))
    }

    /// Returns the buttons beside the branch box (GITREMOTE-001, GITREMOTE-002, GITREMOTE-030).
    fn render_branch_toolbar(&self, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let buttons = self.toolbar_buttons(context);
        let count = buttons.len();
        let elements: Vec<AnyElement> = buttons
            .into_iter()
            .enumerate()
            .map(|(index, button)| {
                if index + 1 == count {
                    let button_bounds = ToolbarButtonBounds::default();
                    let click_bounds = Rc::clone(&button_bounds);
                    div()
                        .id("git-additional-operations-button")
                        .debug_selector(|| "git-additional-operations-button".to_owned())
                        .relative()
                        .flex_none()
                        .on_click(context.listener(move |this: &mut Self, _: &ClickEvent, popup_window: &mut Window, context: &mut Context<'_, Self>| {
                            this.open_operations_menu(&click_bounds, popup_window, context);
                        }))
                        .child(button)
                        .child(record_bounds(button_bounds))
                        .into_any_element()
                } else {
                    button.into_any_element()
                }
            })
            .collect();
        div().flex().flex_row().items_center().flex_none().ml(to_pixels(metrics.git_changes_branch_buttons_gap)).children(elements)
    }

    /// Returns the line with the outgoing and incoming commits (GITCHANGES-022).
    fn render_commits_line(info: &CommitsInfo, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let gap = to_pixels(metrics.git_changes_commits_icon_gap);
        let mut line = div()
            .id("git-commits-line")
            .debug_selector(|| "git-commits-line".to_owned())
            .relative()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(to_pixels(metrics.git_changes_commits_line_height))
            .mt(to_pixels(metrics.git_changes_commits_gap));
        if info.is_ongoing {
            if info.has_warning {
                line = line.child(icon("warning", window)).child(div().w(gap));
            }
            if let Some(text) = &info.text {
                line = line.text_color(to_color(colors.git_commits_text)).child(text.clone());
            }
            if let Some(tooltip) = &info.tooltip {
                line = line.tooltip(TooltipView::builder(tooltip.clone()));
            }
            return line.into_any_element();
        }
        if let Some(text) = &info.text {
            line = line
                .child(icon("outgoing-incoming", window))
                .child(div().w(gap))
                .child(div().text_color(to_color(colors.git_commits_text)).child(text.clone()));
        }
        if let Some(link) = &info.link {
            let command = link.command;
            let link_color = if link.is_implemented { colors.git_commits_link } else { colors.not_implemented_text };
            let anchor = div()
                .id("git-commits-link")
                .debug_selector(|| "git-commits-link".to_owned())
                .ml(gap)
                .text_color(to_color(link_color))
                .underline()
                .child(link.label)
                .on_click(context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                    let outcome = CommandDispatcher::run(CommandId::new(command), &CommandArguments::default(), context);
                    tracing::debug!(?outcome, "View all commits clicked");
                }));
            line = line.child(anchor);
        }
        if let Some(tooltip) = &info.tooltip {
            line = line.tooltip(TooltipView::builder(tooltip.clone()));
        }
        line.into_any_element()
    }

    /// Returns the message box with its strip (GITCHANGES-030).
    fn render_message_box(&self, summary: &RenderSummary, theme: &Theme, _window: &Window, _context: &mut Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let placeholder = summary.is_message_empty.then(|| {
            div()
                .debug_selector(|| "git-message-placeholder".to_owned())
                .absolute()
                .left(to_pixels(metrics.git_changes_message_text_inset_left))
                .top(to_pixels(metrics.git_changes_message_text_inset_top))
                .text_color(to_color(colors.git_box_placeholder))
                .child(summary.message_placeholder)
        });
        let text_area = div()
            .debug_selector(|| "git-message-box".to_owned())
            .relative()
            .flex_none()
            .h(to_pixels(metrics.git_changes_message_text_height))
            .w_full()
            .child(
                div()
                    .size_full()
                    .pl(to_pixels(metrics.git_changes_message_text_inset_left))
                    .pt(to_pixels(metrics.git_changes_message_text_inset_top))
                    .text_color(to_color(colors.git_box_text))
                    .child(self.message_field.clone()),
            )
            .children(placeholder);
        let issue = div()
            .debug_selector(|| "git-issue-reference".to_owned())
            .size(to_pixels(metrics.git_changes_message_issue_size))
            .flex()
            .items_center()
            .justify_center()
            .text_color(to_color(colors.not_implemented_text))
            .child("#");
        let strip = div()
            .flex_none()
            .h(to_pixels(metrics.git_changes_message_strip_height))
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .pr(to_pixels(metrics.git_changes_message_issue_right))
            .child(issue);
        div()
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .w_full()
            .mt(to_pixels(metrics.git_changes_commits_gap))
            .bg(to_color(colors.git_box_fill))
            .border_1()
            .border_color(to_color(colors.git_box_border))
            .child(text_area)
            .child(div().w_full().h(to_pixels(metrics.git_changes_border)).bg(to_color(colors.git_message_box_line)))
            .child(strip)
            .into_any_element()
    }

    /// Returns the Commit button, which is split into the commit action and its menu (GITCHANGES-034).
    fn render_commit_split(&self, commit: &CommitInfo, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let bounds = ToolbarButtonBounds::default();
        let arrow_bounds = Rc::clone(&bounds);
        let border = if commit.is_enabled { colors.git_button_border } else { colors.git_button_disabled_border };
        let fill = if commit.is_enabled { colors.git_button_fill } else { colors.git_button_disabled_fill };
        let label_color = if commit.is_enabled { colors.git_button_text } else { colors.text_disabled };
        let commit_focus = self.commit_focus.clone();
        let main_bounds = ToolbarButtonBounds::default();
        let tooltip_bounds = Rc::clone(&main_bounds);
        let mut main = div()
            .id("git-commit-button")
            .debug_selector(|| "git-commit-button".to_owned())
            .relative()
            .h_full()
            .flex()
            .items_center()
            .px(to_pixels(metrics.git_changes_commit_button_padding))
            .track_focus(&commit_focus)
            .text_color(to_color(label_color))
            .child(commit.label)
            .child(record_bounds(main_bounds))
            .on_click(context.listener(move |this: &mut Self, _: &ClickEvent, press_window: &mut Window, context: &mut Context<'_, Self>| {
                this.press_commit(press_window, context);
            }));
        if let Some(tooltip) = commit.tooltip.clone() {
            main = main.tooltip(TooltipView::builder_below(move |_| SharedString::from(tooltip.clone()), tooltip_bounds, false));
        }
        let arrow = div()
            .id("git-commit-menu-button")
            .debug_selector(|| "git-commit-menu-button".to_owned())
            .w(to_pixels(metrics.git_changes_commit_button_arrow_width))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .child(icon("dropdown-arrow", window))
            .on_click(context.listener(move |this: &mut Self, _: &ClickEvent, menu_window: &mut Window, context: &mut Context<'_, Self>| {
                this.open_commit_menu(&arrow_bounds, menu_window, context);
            }));
        let split = div()
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .h(to_pixels(metrics.git_changes_commit_button_height))
            .bg(to_color(fill))
            .border_1()
            .border_color(to_color(border))
            .child(main)
            .child(div().w(to_pixels(metrics.git_changes_border)).h_full().bg(to_color(border)))
            .child(arrow)
            .child(record_bounds(Rc::clone(&bounds)));
        split.into_any_element()
    }

    /// Returns the Commit button and the Amend check box (GITCHANGES-034, GITCHANGES-070).
    fn render_commit_row(&self, summary: &RenderSummary, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let mut row = div().flex().flex_row().items_center().flex_none().w_full().mt(to_pixels(metrics.git_changes_commit_gap));
        if summary.operation.is_rebase() {
            let button = OperationButton {
                label: "Continue",
                command: CONTINUE_OPERATION,
                selector: "git-continue-button",
                focus: &self.continue_focus,
                is_enabled: summary.operation.continue_enabled,
            };
            row = row.child(Self::render_operation_button(button, theme, window, context));
        } else {
            row = row.child(self.render_commit_split(&summary.commit, theme, window, context)).child(self.render_amend(&summary.amend, theme, context));
        }
        if summary.operation.is_ongoing() {
            if summary.operation.is_rebase() {
                let button = OperationButton {
                    label: "Skip",
                    command: SKIP_COMMIT,
                    selector: "git-skip-button",
                    focus: &self.skip_focus,
                    is_enabled: summary.operation.skip_enabled,
                };
                row = row.child(div().ml(to_pixels(metrics.git_changes_amend_gap)).child(Self::render_operation_button(button, theme, window, context)));
            }
            let button = OperationButton {
                label: "Abort",
                command: ABORT_OPERATION,
                selector: "git-abort-button",
                focus: &self.abort_focus,
                is_enabled: summary.operation.abort_enabled,
            };
            row = row.child(div().ml(to_pixels(metrics.git_changes_amend_gap)).child(Self::render_operation_button(button, theme, window, context)));
        }
        row.into_any_element()
    }

    /// Returns a button of the operation in progress, such as Abort or Continue, as wide and tall as the measurements of GITCONFLICT-003 say.
    fn render_operation_button(button: OperationButton<'_>, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let OperationButton { label, command, selector, focus, is_enabled } = button;
        let is_implemented = CommandDispatcher::is_implemented(context, command);
        let (border, fill, label_color) = if !is_implemented {
            (colors.not_implemented_text, colors.git_button_disabled_fill, colors.not_implemented_text)
        } else if is_enabled {
            (colors.git_button_border, colors.git_button_fill, colors.git_button_text)
        } else {
            (colors.git_button_disabled_border, colors.git_button_disabled_fill, colors.text_disabled)
        };
        let border = if focus.is_focused(window) { colors.focus_outline } else { border };
        div()
            .id(selector)
            .debug_selector(move || selector.to_owned())
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .track_focus(focus)
            .w(to_pixels(metrics.git_operation_button_width))
            .h(to_pixels(metrics.git_operation_button_height))
            .bg(to_color(fill))
            .border_1()
            .border_color(to_color(border))
            .text_color(to_color(label_color))
            .child(label)
            .on_click(context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                if !is_enabled {
                    return;
                }
                let outcome = CommandDispatcher::run(command, &CommandArguments::default(), context);
                tracing::debug!(%command, ?outcome, "operation button clicked");
            }))
            .into_any_element()
    }

    /// Returns the Amend check box and its label, with the short id of the commit it replaces while it is ticked (GITCHANGES-070, GITCHANGES-071,
    /// GITCHANGES-073).
    fn render_amend(&self, amend: &AmendInfo, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        if !amend.control.is_visible() {
            return div().into_any_element();
        }
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let bounds = ToolbarButtonBounds::default();
        let tip_bounds = Rc::clone(&bounds);
        let focus = self.amend_focus.clone();
        let is_enabled = amend.control.is_enabled();
        let (outline, label_color) = if !is_enabled {
            (colors.text_disabled, colors.text_disabled)
        } else if amend.is_implemented {
            (colors.git_amend_box_outline, colors.git_amend_label)
        } else {
            (colors.not_implemented_text, colors.not_implemented_text)
        };
        // The short id is a link to the commit in the Git Repository window once that window's command is there (GITCHANGES-071).
        let short_id = amend.commit_id.clone().filter(|_| amend.is_checked).map(|id| {
            let is_link = is_enabled && CommandDispatcher::is_implemented(context, VIEW_GIT_REPOSITORY);
            let mut element =
                div().id("git-amend-commit").debug_selector(|| "git-amend-commit".to_owned()).ml(to_pixels(metrics.git_changes_amend_commit_gap)).flex_none();
            if is_link {
                let commit_id = id.clone();
                let click = context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                    context.stop_propagation();
                    let arguments = CommandArguments::default().with("commit", commit_id.clone());
                    let outcome = CommandDispatcher::run(VIEW_GIT_REPOSITORY, &arguments, context);
                    tracing::debug!(?outcome, "the commit beside Amend was clicked");
                });
                element = element.text_color(to_color(colors.link_text)).underline().on_click(click);
            } else {
                element = element.text_color(to_color(if is_enabled { colors.not_implemented_text } else { colors.text_disabled }));
            }
            element.child(id)
        });
        div()
            .id("git-amend")
            .debug_selector(|| "git-amend".to_owned())
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .ml(to_pixels(metrics.git_changes_amend_gap))
            .gap(to_pixels(metrics.git_changes_amend_label_gap))
            .track_focus(&focus)
            .on_click(context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                if !is_enabled {
                    return;
                }
                let outcome = CommandDispatcher::run(TOGGLE_AMEND, &CommandArguments::default(), context);
                tracing::debug!(?outcome, "Amend clicked");
            }))
            .child(outlined_check_box(amend.is_checked, "git-amend-box", (metrics.git_changes_amend_box, metrics.git_changes_amend_box), outline, label_color))
            .child(div().text_color(to_color(label_color)).child("Amend"))
            .children(short_id)
            .child(record_bounds(Rc::clone(&bounds)))
            .tooltip(TooltipView::builder_below(move |_| SharedString::from("Amend the latest commit of the branch with this commit."), tip_bounds, false))
            .into_any_element()
    }

    /// Returns the sections that hold trees, the sections above them and the Stashes section with its body when it is expanded
    /// (GITCHANGES-003, GITCHANGES-004, GITSTASH-001).
    fn render_sections(
        &self,
        summary: &RenderSummary,
        theme: &Theme,
        window: &Window,
        context: &mut Context<'_, Self>,
        hover_line: HoverLineExtension,
    ) -> AnyElement {
        let metrics = &theme.metrics;
        let is_filter_shown = self.view.is_filter_shown();
        let min_height = sections_min_height(summary, theme, is_filter_shown);
        let mut sections_column = div().flex().flex_col().min_w_0();
        let mut total_rows: usize = 0;
        for info in summary.sections.iter().filter(|info| info.id != "stashes") {
            sections_column = sections_column.child(Self::render_section_header(info, theme, window, context, hover_line, self.view.is_filtering()));
            if let Some(section) = info.section
                && info.is_expanded
            {
                if is_filter_shown {
                    sections_column = sections_column.child(self.render_filter_box(section, theme, window, context));
                }
                if info.has_tree {
                    total_rows = total_rows.saturating_add(info.tree_rows);
                    sections_column = sections_column.child(self.render_tree_box(info, section, theme, context));
                } else if !self.view.is_filtering()
                    && let Some(text) = info.text
                {
                    sections_column = sections_column.child(Self::render_empty_section(text, theme));
                }
            }
        }
        let sections_area = sections_column.flex_grow(row_grow(total_rows.max(1))).flex_basis(px(0.0)).min_h(px(min_height));
        let mut column = div().flex_1().flex().flex_col().min_w_0().mt(to_pixels(metrics.git_changes_sections_gap)).min_h(px(min_height)).child(sections_area);
        if let Some(stashes) = summary.sections.iter().find(|info| info.id == "stashes") {
            column = column.child(self.render_stashes_section(stashes, theme, window, context, hover_line));
        }
        column.into_any_element()
    }

    /// Returns the Stashes section: its header and, when it is expanded, the link Drop All and the tree of stashes, or the line that says there are none
    /// (GITSTASH-001 to GITSTASH-003).
    fn render_stashes_section(
        &self,
        info: &SectionInfo,
        theme: &Theme,
        window: &Window,
        context: &Context<'_, Self>,
        hover_line: HoverLineExtension,
    ) -> AnyElement {
        let metrics = &theme.metrics;
        let header = Self::render_section_header(info, theme, window, context, hover_line, self.view.is_filtering());
        if !info.is_expanded {
            return div().flex_none().flex().flex_col().w_full().child(header).into_any_element();
        }
        let body = if info.tree_rows == 0 {
            Self::render_empty_section(info.text.unwrap_or("There are no stashes."), theme)
        } else {
            self.render_stashes_body(info, theme, context)
        };
        let min_height = metrics.git_changes_section_header_height.get() + row_grow(2) * metrics.git_changes_tree_row_height.get();
        div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .flex_grow(row_grow(info.tree_rows.saturating_add(1).max(1)))
            .flex_basis(px(0.0))
            .min_h(px(min_height))
            .child(header)
            .child(body)
            .into_any_element()
    }

    /// Returns the Drop All link and the tree of stashes of the expanded Stashes section (GITSTASH-001, GITSTASH-002, GITSTASH-020).
    fn render_stashes_body(&self, info: &SectionInfo, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let drop_all = div()
            .id("git-stashes-drop-all")
            .debug_selector(|| "git-stashes-drop-all".to_owned())
            .flex_none()
            .w_full()
            .h(to_pixels(metrics.git_changes_tree_row_height))
            .flex()
            .flex_row()
            .items_center()
            .pl(to_pixels(metrics.git_changes_tree_indent))
            .text_color(to_color(colors.link_text))
            .underline()
            .child("Drop All")
            .on_click(context.listener(|_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                let outcome = CommandDispatcher::run(DROP_ALL_STASHES, &CommandArguments::default(), context);
                tracing::debug!(?outcome, "Drop All clicked");
            }));
        let min_rows = info.tree_rows.min(metrics.git_changes_min_tree_rows).max(1);
        let min_height = row_grow(min_rows) * metrics.git_changes_tree_row_height.get();
        let focus = self.stashes_focus.clone();
        let tree = self.stashes_tree.clone();
        div()
            .debug_selector(|| "git-stashes-box".to_owned())
            .key_context(STASHES_KEY_CONTEXT)
            .relative()
            .flex_grow(row_grow(info.tree_rows.max(1)))
            .flex_basis(px(0.0))
            .min_h(px(min_height))
            .min_w_0()
            .mt(to_pixels(metrics.git_changes_tree_gap))
            .flex()
            .flex_col()
            .border_1()
            .border_color(to_color(colors.git_box_border))
            .track_focus(&focus)
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |_: &mut Self, _: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>| {
                    window.focus(&focus, context);
                }),
            )
            .child(drop_all)
            .child(div().flex_1().min_h(px(0.0)).flex().flex_col().child(tree))
            .into_any_element()
    }

    /// Returns the filter box of `section`: as wide as its rows, with its placeholder in gray and a magnifier at its right end (GITCHANGES-082).
    fn render_filter_box(&self, section: ChangeSection, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let index = section_index(section);
        let name = section_name(section);
        let selector = format!("git-filter-{name}");
        let focus = self.filter_fields.get(index).cloned().map(|field| field.read(context).focus_handle(context));
        let shows_placeholder = self.view.filter_text().is_empty();
        let placeholder = filter_placeholder(format!("git-filter-{name}-placeholder"), theme);
        let icon_selector = format!("git-filter-{name}-icon");
        let mut box_element = div()
            .id(ElementId::Name(selector.clone().into()))
            .debug_selector(move || selector)
            .relative()
            .flex_none()
            .w_full()
            .h(to_pixels(metrics.git_changes_filter_height))
            .mt(to_pixels(metrics.git_changes_filter_gap))
            .bg(to_color(colors.search_box_fill))
            .border_1()
            .border_color(to_color(colors.search_box_border));
        if let Some(focus) = focus {
            box_element = box_element.on_mouse_down(
                MouseButton::Left,
                context.listener(move |this: &mut Self, _: &MouseDownEvent, click_window: &mut Window, context: &mut Context<'_, Self>| {
                    if !click_window.default_prevented() {
                        click_window.focus(&focus, context);
                        this.view.set_filter_focused(Some(section));
                        context.notify();
                        click_window.prevent_default();
                    }
                }),
            );
        }
        if let Some(field) = self.filter_fields.get(index) {
            box_element = box_element.child(
                div()
                    .size_full()
                    .pl(to_pixels(metrics.git_changes_filter_text_inset))
                    .pr(px(metrics.git_changes_filter_glyph_size.get()
                        + metrics.git_changes_filter_glyph_right.get()
                        + metrics.git_changes_filter_text_glyph_gap.get()))
                    .flex()
                    .items_center()
                    .text_color(to_color(colors.search_box_text))
                    .child(field.clone()),
            );
        }
        let glyph = icon_of_size("search", metrics.git_changes_filter_glyph_size, window).debug_selector(move || icon_selector);
        box_element
            .children(shows_placeholder.then_some(placeholder))
            .child(div().absolute().right(to_pixels(metrics.git_changes_filter_glyph_right)).top_0().bottom_0().flex().items_center().child(glyph))
            .into_any_element()
    }

    /// Returns the header of a section (GITCHANGES-006, GITCHANGES-007).
    fn render_section_header(
        info: &SectionInfo,
        theme: &Theme,
        window: &Window,
        context: &Context<'_, Self>,
        extension: HoverLineExtension,
        is_filtering: bool,
    ) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let group_name = SharedString::from(format!("git-section-header-{}", info.id));
        let hover_line = section_hover_line(group_name.clone(), theme, extension);
        let arrow = if info.is_expanded { "chevron-expanded" } else { "chevron-collapsed" };
        let text_color = if info.is_implemented { colors.git_section_name } else { colors.not_implemented_text };
        let label = info.label.clone();
        let mut title = div()
            .id(ElementId::Name(format!("git-section-{}-title", info.id).into()))
            .debug_selector({
                let id = info.id;
                move || format!("git-section-{id}-title")
            })
            .flex()
            .flex_row()
            .items_center()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(div().w(to_pixels(metrics.git_changes_section_header_chevron)).h_full().flex().items_center().justify_center().child(chevron_with_wash(
                arrow,
                !info.is_implemented,
                theme,
                window,
            )))
            .child(div().pl(to_pixels(metrics.git_changes_section_header_text_gap)).min_w_0().truncate().text_color(to_color(text_color)).child(label));
        let toggled_id = if !info.is_implemented {
            None
        } else if let Some(section) = info.section {
            Some(section_name(section))
        } else if info.id == "stashes" {
            Some("stashes")
        } else {
            None
        };
        if let Some(section_id) = toggled_id {
            title = title.on_click(context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                let arguments = CommandArguments::default().with("section", section_id);
                run_command_later(context, TOGGLE_CHANGES_SECTION, arguments);
            }));
        }
        let buttons = Self::render_section_buttons(info, theme, window, context, is_filtering);
        div()
            .debug_selector({
                let id = info.id;
                move || format!("git-section-{id}")
            })
            .relative()
            .flex_none()
            .h(to_pixels(metrics.git_changes_section_header_height))
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .group(group_name)
            .child(hover_line)
            .child(title)
            .child(buttons)
            .into_any_element()
    }

    /// Returns the buttons at the right end of a section's header (GITCHANGES-006, GITCHANGES-007).
    fn render_section_buttons(info: &SectionInfo, theme: &Theme, window: &Window, context: &Context<'_, Self>, is_filtering: bool) -> Div {
        let metrics = &theme.metrics;
        let mut buttons = div().flex().flex_row().items_center().flex_none().h_full();
        if let Some(command) = info.all_button {
            let (selector, icon_name) = if command == STAGE_ALL { ("git.stage-all-button", "stage") } else { ("git.unstage-all-button", "unstage") };
            let tooltip = all_button_tooltip(command, is_filtering);
            let bounds = ToolbarButtonBounds::default();
            let tip_bounds = Rc::clone(&bounds);
            let button = div()
                .id(selector)
                .debug_selector(move || selector.to_owned())
                .relative()
                .flex_none()
                .size(to_pixels(metrics.git_changes_section_header_button))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(icon_name, window))
                .child(record_bounds(Rc::clone(&bounds)))
                .on_click(context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                    let outcome = CommandDispatcher::run(command, &CommandArguments::default(), context);
                    tracing::debug!(?outcome, "section all button clicked");
                }))
                .tooltip(TooltipView::builder_below(move |_| SharedString::from(tooltip), tip_bounds, false));
            buttons = buttons.child(style_header_button(button, theme));
        }
        if let Some(section) = info.section {
            let section_id = section_name(section);
            let selector = format!("git-section-{section_id}-menu-button");
            let bounds = ToolbarButtonBounds::default();
            let click_bounds = Rc::clone(&bounds);
            let tip_bounds = Rc::clone(&bounds);
            let is_implemented = CommandDispatcher::is_menu_implemented(context, &section_menu(SettingsRegistry::get(context, &OPEN_FILE_AS_DEFAULT_ACTION)));
            let glyph = chevron_with_wash("additional-operations", !is_implemented, theme, window);
            let selector_debug = selector.clone();
            let button = div()
                .id(ElementId::Name(selector.into()))
                .debug_selector(move || selector_debug)
                .relative()
                .flex_none()
                .size(to_pixels(metrics.git_changes_section_header_button))
                .flex()
                .items_center()
                .justify_center()
                .mr(to_pixels(metrics.git_changes_section_header_right_inset))
                .child(glyph)
                .child(record_bounds(Rc::clone(&bounds)))
                .on_click(context.listener(move |this: &mut Self, _: &ClickEvent, menu_window: &mut Window, context: &mut Context<'_, Self>| {
                    this.open_section_menu(section, &click_bounds, menu_window, context);
                }))
                .tooltip(TooltipView::builder_below(move |_| SharedString::from("Options"), tip_bounds, false));
            buttons = buttons.child(style_header_button(button, theme));
        }
        buttons
    }

    /// Returns the box with the tree of `section` (GITCHANGES-045).
    fn render_tree_box(&self, info: &SectionInfo, section: ChangeSection, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let min_rows = info.tree_rows.min(metrics.git_changes_min_tree_rows).max(1);
        let min_height = row_grow(min_rows) * metrics.git_changes_tree_row_height.get() + 2.0 * metrics.git_changes_border.get();
        let margin_bottom = if section == ChangeSection::Changes { 0.0 } else { metrics.git_changes_section_spacing.get() };
        let index = section_index(section);
        let tree = self.trees.get(index).cloned();
        let focus = self.tree_focus.get(index).cloned();
        let mut box_element = div()
            .debug_selector(move || format!("git-tree-{}", section_name(section)))
            .relative()
            .flex_grow(row_grow(info.tree_rows.max(1)))
            .flex_basis(px(0.0))
            .min_h(px(min_height))
            .min_w_0()
            .mb(px(margin_bottom))
            .mt(to_pixels(metrics.git_changes_tree_gap))
            .border_1()
            .border_color(to_color(theme.colors.git_box_border));
        if let Some(tree) = tree {
            box_element = box_element.child(tree);
        }
        if let Some(focus) = focus {
            let click_focus = focus.clone();
            box_element = box_element.track_focus(&focus).on_mouse_down(
                MouseButton::Left,
                context.listener(move |this: &mut Self, _: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>| {
                    window.focus(&click_focus, context);
                    this.view.focus_section(section);
                    context.notify();
                }),
            );
            let right_focus = self.tree_focus.get(index).cloned();
            if let Some(right_focus) = right_focus {
                box_element = box_element.on_mouse_down(
                    MouseButton::Right,
                    context.listener(move |this: &mut Self, _: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>| {
                        window.focus(&right_focus, context);
                        this.view.focus_section(section);
                        context.notify();
                    }),
                );
            }
        }
        box_element.into_any_element()
    }

    /// Returns the line that says why a section has no rows (GITCHANGES-011, GITCHANGES-012).
    fn render_empty_section(text: &'static str, theme: &Theme) -> AnyElement {
        let metrics = &theme.metrics;
        div()
            .flex_none()
            .h(to_pixels(metrics.git_changes_empty_section_height))
            .w_full()
            .pl(px(metrics.git_changes_section_header_chevron.get() + metrics.git_changes_section_header_text_gap.get()))
            .text_color(to_color(theme.colors.git_empty_section_text))
            .child(text)
            .into_any_element()
    }
}

/// Returns `rows` as the number that flex grow takes, capped at the largest `u16`, which is exact in `f32`.
fn row_grow(rows: usize) -> f32 {
    f32::from(u16::try_from(rows).unwrap_or(u16::MAX))
}

/// Returns whether both are the same tree, which is when both are none or both are the same one.
fn same_trees(one: Option<&Arc<ChangeTrees>>, other: Option<&Arc<ChangeTrees>>) -> bool {
    match (one, other) {
        (None, None) => true,
        (Some(one), Some(other)) => Arc::ptr_eq(one, other),
        (Some(_), None) | (None, Some(_)) => false,
    }
}

/// Returns the arrow at the right end of the branch box (GITCHANGES-020).
fn branch_arrow(branch: &BranchInfo, theme: &Theme, window: &Window) -> Div {
    let metrics = &theme.metrics;
    let colors = &theme.colors;
    let arrow_glyph = div().relative().flex().child(icon("dropdown-arrow", window));
    div()
        .debug_selector(|| "git-branch-box-arrow".to_owned())
        .relative()
        .w(to_pixels(metrics.git_changes_branch_box_arrow_width))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .child(if branch.is_implemented {
            arrow_glyph.into_any_element()
        } else {
            arrow_glyph.child(div().absolute().inset_0().bg(to_color(colors.not_implemented_icon_wash))).into_any_element()
        })
}

/// Returns the line that shows under the pointer over the header of a section, across the whole width of the window
/// (GITCHANGES-006, THEMEDARK-170).
fn section_hover_line(group_name: SharedString, theme: &Theme, extension: HoverLineExtension) -> Div {
    let line_color = to_color(theme.colors.git_section_hover_line);
    div()
        .absolute()
        .top_0()
        .left(-extension.left)
        .right(-extension.right)
        .h(to_pixels(theme.metrics.git_changes_border))
        .bg(transparent_black())
        .group_hover(group_name, move |style| style.bg(line_color))
}

/// Returns the minimum height that the sections above Stashes take, so that a window that is too low scrolls as a whole (GITCHANGES-004).
fn sections_min_height(summary: &RenderSummary, theme: &Theme, is_filter_shown: bool) -> f32 {
    let metrics = &theme.metrics;
    let mut total = 0.0;
    for info in summary.sections.iter().filter(|info| info.id != "stashes") {
        total += metrics.git_changes_section_header_height.get();
        if let Some(section) = info.section {
            if is_filter_shown && info.is_expanded {
                total += metrics.git_changes_filter_height.get() + metrics.git_changes_filter_gap.get();
            }
            if info.has_tree {
                let min_rows = info.tree_rows.min(metrics.git_changes_min_tree_rows).max(1);
                total += row_grow(min_rows) * metrics.git_changes_tree_row_height.get()
                    + 2.0 * metrics.git_changes_border.get()
                    + metrics.git_changes_tree_gap.get();
                if section != ChangeSection::Changes {
                    total += metrics.git_changes_section_spacing.get();
                }
            } else if info.is_expanded && info.text.is_some() {
                total += metrics.git_changes_empty_section_height.get();
            }
        }
    }
    total
}

/// Returns `glyph` in its 16 px square, under the not-implemented wash when `is_marked` (NOTDONE-003).
fn chevron_with_wash(name: &'static str, is_marked: bool, theme: &Theme, window: &Window) -> Div {
    let glyph = div().relative().child(icon(name, window));
    if is_marked { glyph.child(div().absolute().inset_0().bg(to_color(theme.colors.not_implemented_icon_wash))) } else { glyph }
}

/// Returns `button` with the border and the fill of a header button under the pointer (THEMEDARK-168).
fn style_header_button(button: Stateful<Div>, theme: &Theme) -> Stateful<Div> {
    let fill = to_color(theme.colors.git_header_button_hover_fill);
    let border = to_color(theme.colors.git_header_button_hover_border);
    button.border_1().border_color(transparent_black()).hover(move |style| style.bg(fill).border_color(border))
}

/// Returns a link button with the debug selector `selector`, which runs `click` (THEMEDARK-177).
fn link_element(selector: &'static str, label: &'static str, theme: &Theme, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Stateful<Div> {
    div()
        .id(selector)
        .debug_selector(move || selector.to_owned())
        .flex_none()
        .text_color(to_color(theme.colors.link_text))
        .underline()
        .child(label)
        .on_click(click)
}

/// Returns an element that records the bounds it is drawn at in `bounds`.
fn record_bounds(bounds: ToolbarButtonBounds) -> AnyElement {
    let cell = bounds;
    canvas(move |drawn, _, _| cell.set(Some(drawn)), |_, (), _, _| {}).absolute().top_0().left_0().size_full().into_any_element()
}
