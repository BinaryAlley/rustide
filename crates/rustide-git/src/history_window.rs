//! The [`GitRepositoryWindow`] type and its registration: the Git Repository window as a tab among the documents (GITHISTORY-001 to GITHISTORY-091).

use std::{
    collections::BTreeSet,
    fmt, mem,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use async_channel::Sender;
use gpui::{
    AnyElement, AnyView, App, AppContext as _, AsyncApp, Bounds, ClickEvent, ClipboardItem, Context, ElementId, Entity, FocusHandle, Focusable, FontWeight,
    Image, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, UniformListScrollHandle, WeakEntity, Window, canvas, div, img,
    prelude::FluentBuilder as _, px, transparent_black, uniform_list,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome, MenuCommandRow, MenuItem};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, CommandHandler, DocumentEntry, DocumentView, DocumentVisibility, DocumentWell, FileAccess, ListScrollBar, MenuPopup,
    MenuPopupEvent, ModalDialog, RowExpansion, SecondView, SettingsRegistry, StatePart, StateRegistry, TextField, TextFieldEvent, TextFieldStyle, TextPart,
    ToolbarButton, ToolbarButtonBounds, ToolbarItem, TooltipView, TreeRow, TreeRowButton, TreeView, TreeViewEvent, dialog_text_field_style, icon, icon_of_size,
    is_context_menu_key, menu_rows_state, pointer_capture, show_row_for_menu, to_color, to_pixels, toolbar_state,
};

use crate::{
    CommitCounts, CommitFile, CommitLabel, CommitLabelKind, CommitPerson, CommitSets, DOWNLOAD_AUTHOR_IMAGES, GitMessage, GitService, HistoryCommit,
    HistoryReading, HistoryRequest, RefsReading, RepositoryPath, RepositoryReading, RepositorySnapshot,
    author_pictures::AuthorPictureCommit,
    bar_message::BarMessage,
    commit_file_tree::{CommitFileTree, CommitTreeRow},
    compare_commands::may_read,
    git_commands::{CLOSE_MESSAGE, REFRESH},
    git_settings::CHECK_OUT_BRANCHES_WITH_DOUBLE_CLICK_OR_ENTER,
    history_author::{color_index, initials},
    history_commands::{
        AMEND_COMMIT_MESSAGE, CANCEL_EDIT_COMMIT_MESSAGE, CANCEL_NEW_TAG, CANCEL_SQUASH, CHECKOUT_BRANCH, CLEAR_TOGGLED_BRANCHES, CLOSE_COMMIT_DETAILS,
        COMPARE_WITH_PREVIOUS, CONFIRM_NEW_TAG, CONFIRM_SQUASH, COPY_COMMIT_DETAILS, COPY_COMMIT_ID, EDIT_COMMIT_MESSAGE, FETCH, GO_TO_CHILD, GO_TO_PARENT,
        GRAPH_COLOR_NAMES, KEY_CONTEXT, MANAGE_BRANCHES, NEW_TAG, OPEN_COMMIT_DETAILS_IN_TAB, PULL, PUSH, REVERT_COMMIT, SELECT_BRANCH, SELECT_COMMIT,
        SELECT_COMMIT_WITH_CTRL, SET_BRANCH_FILTER, SET_HISTORY_FILTER, SET_NEW_TAG_MESSAGE, SET_NEW_TAG_NAME, SET_SQUASH_MESSAGE, SHOW_COMMIT_DETAILS,
        SHOW_NEW_TAG_DIALOG, SHOW_SQUASH_DIALOG, SQUASH_COMMITS, SYNC, TOGGLE_BRANCH_FOLDER, TOGGLE_BRANCH_IN_HISTORY, TOGGLE_BRANCHES_PANE,
        TOGGLE_COMMIT_DETAILS_FULL_HEIGHT, TOGGLE_FIRST_PARENT, TOGGLE_HISTORY_BAND, TOGGLE_LOCAL_BRANCH_LABELS, TOGGLE_REMOTE_BRANCH_LABELS,
        TOGGLE_TAG_LABELS, TOGGLE_UNSYNCED_ONLY, VIEW_FILE_HISTORY, VIEW_GIT_REPOSITORY as OPEN_GIT_REPOSITORY, branch_context_menu, commit_context_menu,
        commit_file_context_menu, details_changes_menu, details_more_menu, remote_folder_context_menu, reset_submenu, tag_context_menu, window_commands,
    },
    history_comparison::DetailsComparison,
    history_details_tab::open_commit_details_tab,
    history_dialogs::{open_new_tag_dialog, open_squash_dialog},
    history_filter::{EarlierFilters, HistoryFilter, HistoryFilterField},
    history_graph::{GraphCarry, GraphRow, layout_graph, layout_graph_first_parent},
    history_questions::KnownHistory,
    history_tree::{BranchRowKind, BranchTree, BranchTreeRow, BranchTreeView},
    named_places::NamedPlaces,
    repository_state::RepositoryState,
};

/// The identifier under which the document well keeps the window's tab (DOCWELL-040).
const DOCUMENT_KEY: &str = "git-repository";

/// The identifier of the long state `git.history` (GITHISTORY-091).
const HISTORY_STATE: &str = "git.history";

/// How many commits a page of the history holds (GITHISTORY-037).
const PAGE_SIZE: usize = 200;

/// How many of the newest commits the window shares with the Git service for checks before a question (GITHISTORY-061, GITHISTORY-062).
const KNOWN_HISTORY_LIMIT: usize = 2_000;

/// The label of the Reset link in the commit details (GITHISTORY-050).
const RESET_LINK_LABEL: &str = "Reset ▾";

/// What the window asks its background task for when a state read goes past the commits that were read so far (GITHISTORY-091).
#[derive(Debug, Clone, Copy)]
enum WindowRequest {
    /// Read the next page of commits.
    LoadMore,
}

/// How the window was asked to open: the branch, tag, commit or file whose history it shows (GITHISTORY-001, GITCHANGES-023, GITCHANGES-083).
#[derive(Debug, Clone, PartialEq, Eq)]
enum PendingOpen {
    /// A branch, local or remote, by name.
    Branch(String),
    /// A tag, by name.
    Tag(String),
    /// A commit, by id or short id.
    Commit(String),
    /// The history of a file or folder, given by its path in the repository.
    File(RepositoryPath),
}

/// What a context menu of the window is open on.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ContextTarget {
    /// A branch row in the tree, by name.
    Branch(String),
    /// A tag row in the tree, by name.
    Tag(String),
    /// A folder of branches of the server.
    RemoteFolder,
    /// A commit row in the history.
    Commit(String),
    /// A file row in the commit details.
    File(PathBuf),
    /// The "..." button beside Reset in the commit details.
    DetailsMore,
    /// The "..." button of the Changes section in the commit details.
    DetailsChanges,
    /// The drop-down arrow of Filter History, with the earlier texts.
    EarlierFilters,
    /// The "Reset" link in the commit details.
    ResetLink,
}

/// A popup that is open, with what it belongs to.
struct OpenPopup {
    /// The popup.
    popup: Entity<MenuPopup>,
    /// The subscription to its events.
    _subscription: Subscription,
}

/// What a row of the history list stands for (GITHISTORY-030 to GITHISTORY-032).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HistoryRow {
    /// The band of the incoming commits.
    IncomingBand,
    /// The band of the local history.
    LocalBand,
    /// The commit at this index in the window's commits.
    Commit(usize),
}

/// The form of the New Tag dialog (GITHISTORY-060).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NewTagForm {
    /// The commit the tag points at.
    pub(crate) commit: String,
    /// The name typed.
    pub(crate) name: String,
    /// The message typed.
    pub(crate) message: String,
}

/// The form of the Squash Commits dialog (GITHISTORY-062).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SquashForm {
    /// The commits to squash, oldest first.
    pub(crate) commits: Vec<String>,
    /// The message typed.
    pub(crate) message: String,
}

/// The Git Repository window: the branches and tags at the left, the history and the details of a commit at the right (GITHISTORY-001 to GITHISTORY-091).
#[expect(
    clippy::struct_excessive_bools,
    reason = "the fields are independent flags of the window's panel, history options, loads and bands that its commands toggle one by one; each is a two-state toggle, so an enum per flag would only name the same two states"
)]
pub struct GitRepositoryWindow {
    /// The Git service of the open solution.
    pub(crate) service: Entity<GitService>,
    /// The open documents, among which the window is a tab.
    documents: Entity<DocumentWell>,
    /// The document identifier that the well keeps the tab under.
    document_path: PathBuf,
    /// The title that the tab shows (GITHISTORY-002).
    title: SharedString,
    /// A focus that the next drawing moves the keyboard to, when a command that has no window asked for it.
    pending_focus: Option<FocusHandle>,
    /// The window's own focus, which goes to the history when Enter is pressed on a branch (GITHISTORY-017).
    window_focus: FocusHandle,
    /// The focus of the history list.
    history_focus: FocusHandle,
    /// The focus of the branch tree.
    tree_focus: FocusHandle,
    /// The branch tree view.
    tree: Entity<TreeView>,
    /// The box that filters the branches and tags (GITHISTORY-016).
    branch_filter_field: Entity<TextField>,
    /// The box that filters the history (GITHISTORY-022).
    history_filter_field: Entity<TextField>,
    /// The tree of the files of the commit whose details are shown (GITHISTORY-050).
    details_tree: Entity<TreeView>,
    /// The box that edits the message of the newest commit (GITHISTORY-051), while it is edited.
    edit_message_field: Option<Entity<TextField>>,
    /// The text of the message being edited.
    edited_message: String,
    /// Whether the window has been opened at least once; reading starts then.
    has_been_opened: bool,
    /// The top folder whose branches and tags were read.
    refs_top: Option<PathBuf>,
    /// The branches and tags that were read.
    refs: Option<Arc<RefsReading>>,
    /// Why the branches and tags could not be read.
    refs_error: Option<String>,
    /// The expanded state of the folders of the branch tree (GITHISTORY-011).
    tree_view: BranchTreeView,
    /// The text of the branch filter box (GITHISTORY-016).
    branch_filter: String,
    /// The row of the branch tree that is selected (GITHISTORY-013).
    selected_row: BranchRowKind,
    /// The local branches whose commits were added to the history (GITHISTORY-015).
    toggled_branches: BTreeSet<String>,
    /// Whether merges show without their merged line (GITHISTORY-020).
    first_parent_only: bool,
    /// Whether only commits that are not exchanged with the server show (GITHISTORY-020).
    unsynced_only: bool,
    /// Whether the labels of local branches show (GITHISTORY-020).
    show_local_labels: bool,
    /// Whether the labels of branches of the server show.
    show_remote_labels: bool,
    /// Whether the labels of tags show.
    show_tag_labels: bool,
    /// The commits read so far, newest first.
    commits: Vec<HistoryCommit>,
    /// The graph of the commits read so far, parallel to `commits`.
    graph: Vec<GraphRow>,
    /// What the graph layout carries to the next page.
    graph_carry: GraphCarry,
    /// Whether the repository has more commits than were read so far.
    has_more: bool,
    /// Whether a page of the history is being read.
    is_loading_history: bool,
    /// Whether the branches and tags are being read.
    is_loading_refs: bool,
    /// Whether the commits that only one side of the server has are being read.
    is_loading_sets: bool,
    /// Why the history could not be read.
    history_error: Option<String>,
    /// The top folder and references that the history in `commits` was read for.
    loaded_source: Option<(PathBuf, Vec<String>, Option<RepositoryPath>)>,
    /// The references that the incoming and outgoing sets were read for.
    sets_source: Option<(PathBuf, Vec<String>)>,
    /// The commits that only one side of the server has (GITHISTORY-032).
    sets: Option<CommitSets>,
    /// The text typed into Filter History, which starts the search on Enter (GITHISTORY-022).
    history_filter_input: String,
    /// The filter whose results are shown, if any (GITHISTORY-022).
    active_filter: Option<HistoryFilter>,
    /// The texts that earlier searches had, for the drop-down arrow (GITHISTORY-022).
    earlier_filters: EarlierFilters,
    /// The rows of the history list, top to bottom (GITHISTORY-030 to GITHISTORY-032).
    rows: Vec<HistoryRow>,
    /// The selected commit, or `None` when none is (GITHISTORY-013, GITHISTORY-032).
    selected_commit: Option<String>,
    /// The commits selected together with the selected one with Ctrl (GITHISTORY-060).
    multi_selected: BTreeSet<String>,
    /// The commit whose details are shown, if they are (GITHISTORY-050).
    details_commit: Option<String>,
    /// The commit whose details are shown when the history does not list it, such as one of another branch (GITHISTORY-050).
    unlisted_commit: Option<HistoryCommit>,
    /// The search for the commit whose details are to be shown, which ends when it is dropped.
    finding_commit: Option<Task<()>>,
    /// Whether the commit details take the whole height (GITHISTORY-050).
    is_details_full_height: bool,
    /// Whether the message of the newest commit is being edited (GITHISTORY-051).
    is_editing_message: bool,
    /// The files of the commit whose details are shown.
    details_files: Vec<CommitFile>,
    /// The commit that `details_files` belong to.
    details_files_commit: Option<String>,
    /// The collapsed folders of the commit details' file tree.
    details_collapsed: BTreeSet<String>,
    /// The selected file of the commit details.
    details_selected_file: Option<RepositoryPath>,
    /// The comparison of that file with the version before (COMPARE-072).
    pub(crate) details_comparison: DetailsComparison,
    /// Whether the branches part at the left is collapsed to its strip (GITHISTORY-003).
    is_left_collapsed: bool,
    /// How wide the branches part is while it is not collapsed (GITHISTORY-003).
    left_width: f32,
    /// Where a drag of the divider started: the pointer's x and the left width then.
    divider_drag: Option<(Pixels, f32)>,
    /// The open popup, if one is open.
    popup: Option<OpenPopup>,
    /// Where a context menu that was asked for by the right click or the keyboard opens at the next drawing.
    pending_context_position: Option<Point<Pixels>>,
    /// The target a context menu was asked for by the right click or the keyboard.
    pending_context_target: Option<ContextTarget>,
    /// The target of the open context menu.
    context_target: Option<ContextTarget>,
    /// The row of the branch tree that a context menu is open on.
    context_tree_row: Option<usize>,
    /// The history's scroll position.
    scroll: UniformListScrollHandle,
    /// The history's scroll bar.
    scroll_bar: ListScrollBar,
    /// The scroll position of the commit details' message box.
    message_scroll: ScrollHandle,
    /// The scroll bar of the commit details' message box.
    message_scroll_bar: ListScrollBar,
    /// Whether the bands of the history are collapsed: the incoming and the local one.
    is_incoming_collapsed: bool,
    /// Whether the band of the local history is collapsed.
    is_local_collapsed: bool,
    /// Whether the user collapsed or expanded the incoming band themselves, so that an empty band that fills later is left as they chose.
    incoming_collapsed_chosen: bool,
    /// The New Tag dialog's form, while the dialog is open.
    new_tag_form: Option<NewTagForm>,
    /// The Squash Commits dialog's form, while the dialog is open.
    squash_form: Option<SquashForm>,
    /// Goes up with each history read, so that a result for another history or branch is dropped (GITBASE-015).
    history_generation: u64,
    /// Goes up with each read of the branches and tags.
    refs_generation: u64,
    /// Goes up with each read of the commit sets.
    sets_generation: u64,
    /// Goes up with each read of the files of a commit.
    files_generation: u64,
    /// What was asked of the background task by state reads that went past the commits read so far.
    request_sender: Sender<WindowRequest>,
    /// The number of the service's state that the window last saw, to read the repository again when it changed (GITBASE-011).
    last_state_number: u64,
    /// The number of the service's successful operations that the window last saw, to read branches and tags again (GITHISTORY-090).
    last_refs_epoch: u64,
    /// How the window was asked to open, applied once the branches, tags and history are there (GITHISTORY-001).
    pending_open: Option<PendingOpen>,
    /// The window of the New Tag dialog, while it is open (GITHISTORY-060).
    new_tag_dialog: Option<ModalDialog>,
    /// The window of the Squash Commits dialog, while it is open (GITHISTORY-062).
    squash_dialog: Option<ModalDialog>,
    /// The subscriptions to the service, the boxes, the trees and the settings.
    subscriptions: Vec<Subscription>,
}

impl fmt::Debug for GitRepositoryWindow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("GitRepositoryWindow")
    }
}

impl GitRepositoryWindow {
    /// Creates the window over `service`, kept in `documents` as a tab when it is opened (GITHISTORY-001).
    #[expect(clippy::too_many_lines, reason = "the window's state is built once, field by field, in the order its struct declares")]
    fn new(service: &Entity<GitService>, documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let branch_filter_field = context.new(|field_context| TextField::new("", field_style(style), field_context));
        let history_filter_field = context.new(|field_context| TextField::new("", field_style(style), field_context));
        let window_focus = context.focus_handle();
        let history_focus = context.focus_handle();
        let tree_focus = context.focus_handle();
        let tree = context.new(|tree_context| {
            let theme = ActiveTheme::of(tree_context);
            let metrics = &theme.metrics;
            let colors = &theme.colors;
            let mut tree = TreeView::new()
                .with_name("git-branches")
                .without_status_slot()
                .with_row_geometry(metrics.git_history_row_height, metrics.git_history_indent)
                .with_row_colors(colors.git_history_tree_text, colors.git_history_tree_dim_text, colors.git_tree_row_hover_fill);
            tree.mark_row_under_pointer(tree_context);
            tree
        });
        let details_tree = context.new(|tree_context| {
            let theme = ActiveTheme::of(tree_context);
            let metrics = &theme.metrics;
            let colors = &theme.colors;
            TreeView::new()
                .with_name("git-commit-files")
                .without_status_slot()
                .with_row_geometry(metrics.git_changes_tree_row_height, metrics.git_changes_tree_indent)
                .with_row_colors(colors.git_tree_file_text, colors.git_tree_dim_text, colors.git_tree_row_hover_fill)
        });
        let (request_sender, requests) = async_channel::unbounded();
        let subscriptions = vec![
            context.observe(service, |this, _, context| this.service_changed(context)),
            context.subscribe(&branch_filter_field, |this, _, event: &TextFieldEvent, context| this.branch_filter_changed(event, context)),
            context.subscribe(&history_filter_field, |this, _, event: &TextFieldEvent, context| this.history_filter_changed(event, context)),
            context.subscribe(&tree, |this, _, event: &TreeViewEvent, context| this.tree_event(event, context)),
            context.subscribe(&details_tree, |this, _, event: &TreeViewEvent, context| this.details_tree_event(event, context)),
            context.observe_global::<SettingsRegistry>(|this, context| {
                this.request_author_pictures(&this.commits, context);
                context.notify();
            }),
        ];
        context
            .spawn(async move |window: WeakEntity<Self>, task_context: &mut AsyncApp| {
                while matches!(requests.recv().await, Ok(WindowRequest::LoadMore)) {
                    if window.update(task_context, Self::load_more).is_err() {
                        break;
                    }
                }
            })
            .detach();
        Self {
            service: service.clone(),
            documents: documents.clone(),
            document_path: PathBuf::from(DOCUMENT_KEY),
            title: SharedString::from("Git Repository"),
            pending_focus: None,
            window_focus,
            history_focus,
            tree_focus,
            tree,
            branch_filter_field,
            history_filter_field,
            details_tree,
            edit_message_field: None,
            edited_message: String::new(),
            has_been_opened: false,
            refs_top: None,
            refs: None,
            refs_error: None,
            tree_view: BranchTreeView::default(),
            branch_filter: String::new(),
            selected_row: BranchRowKind::Repository,
            toggled_branches: BTreeSet::new(),
            first_parent_only: false,
            unsynced_only: false,
            show_local_labels: true,
            show_remote_labels: false,
            show_tag_labels: true,
            commits: Vec::new(),
            graph: Vec::new(),
            graph_carry: GraphCarry::default(),
            has_more: false,
            is_loading_history: false,
            is_loading_refs: false,
            is_loading_sets: false,
            history_error: None,
            loaded_source: None,
            sets_source: None,
            sets: None,
            history_filter_input: String::new(),
            active_filter: None,
            earlier_filters: EarlierFilters::default(),
            rows: Vec::new(),
            selected_commit: None,
            multi_selected: BTreeSet::new(),
            details_commit: None,
            unlisted_commit: None,
            finding_commit: None,
            is_details_full_height: false,
            is_editing_message: false,
            details_files: Vec::new(),
            details_files_commit: None,
            details_collapsed: BTreeSet::new(),
            details_selected_file: None,
            details_comparison: DetailsComparison::new(),
            is_left_collapsed: false,
            left_width: ActiveTheme::of(context).metrics.git_history_left_width.get(),
            divider_drag: None,
            popup: None,
            pending_context_position: None,
            pending_context_target: None,
            context_target: None,
            context_tree_row: None,
            scroll: UniformListScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
            message_scroll: ScrollHandle::new(),
            message_scroll_bar: ListScrollBar::default(),
            is_incoming_collapsed: true,
            is_local_collapsed: false,
            incoming_collapsed_chosen: false,
            new_tag_form: None,
            squash_form: None,
            history_generation: 0,
            refs_generation: 0,
            sets_generation: 0,
            files_generation: 0,
            last_state_number: 0,
            last_refs_epoch: 0,
            pending_open: None,
            new_tag_dialog: None,
            squash_dialog: None,
            request_sender,
            subscriptions,
        }
    }

    /// Returns the top folder of the usable repository that the service shows, if there is one.
    fn top_folder(&self, app: &App) -> Option<PathBuf> {
        self.service.read(app).state().snapshot().map(|snapshot| snapshot.top_folder.clone())
    }

    /// Updates the title that the tab shows from the service's state (GITHISTORY-002).
    fn update_title(&mut self, app: &App) {
        let title = SharedString::from(self.title_text(app));
        if title != self.title {
            self.title = title;
        }
    }

    /// Returns the form of the New Tag dialog, while it is open (GITHISTORY-060).
    pub(crate) fn new_tag_form(&self) -> Option<NewTagForm> {
        self.new_tag_form.clone()
    }

    /// Returns the form of the Squash Commits dialog, while it is open (GITHISTORY-062).
    pub(crate) fn squash_form(&self) -> Option<SquashForm> {
        self.squash_form.clone()
    }

    /// Returns the commit counts of the current branch, when the repository has a server.
    fn current_counts(&self, app: &App) -> Option<CommitCounts> {
        self.service.read(app).state().snapshot().and_then(|snapshot| snapshot.commit_counts)
    }

    /// Returns the title that the tab and the states show (GITHISTORY-002).
    fn title_text(&self, app: &App) -> String {
        let service = self.service.read(app);
        let state = service.state();
        let Some(snapshot) = state.snapshot() else {
            return "Git Repository".to_owned();
        };
        let name =
            snapshot.top_folder.file_name().map_or_else(|| snapshot.top_folder.to_string_lossy().into_owned(), |name| name.to_string_lossy().into_owned());
        let branch = match (&snapshot.branch, &snapshot.commit) {
            (Some(branch), _) => Some(branch.clone()),
            (None, Some(commit)) => Some(short_id(commit)),
            (None, None) => None,
        };
        match branch {
            Some(branch) => format!("Git Repository - {name} ({branch})"),
            None => format!("Git Repository - {name}"),
        }
    }

    /// Starts reading the branches, tags and history when the window is shown for the first time or the repository changed (GITHISTORY-037, GITBRANCH-072).
    fn reload_all(&mut self, context: &mut Context<'_, Self>) {
        let Some(top_folder) = self.top_folder(context) else {
            self.refs = None;
            self.refs_top = None;
            self.commits.clear();
            self.graph.clear();
            self.rows.clear();
            self.has_more = false;
            self.is_loading_refs = false;
            self.is_loading_history = false;
            self.is_loading_sets = false;
            self.refs_error = None;
            self.history_error = None;
            self.sets_source = None;
            self.sets = None;
            self.forget_known_history(context);
            context.notify();
            return;
        };
        self.refs_generation = self.refs_generation.saturating_add(1);
        let generation = self.refs_generation;
        self.is_loading_refs = true;
        self.refs_error = None;
        self.refs_top = Some(top_folder.clone());
        // The repository was read again, so which commits the server has and the shown references do not is read again too (GITHISTORY-032).
        self.sets_source = None;
        self.sets = None;
        let reader = self.service.read(context).repository_reader();
        let read_top = top_folder.clone();
        let window = context.weak_entity();
        context
            .spawn(async move |_, task_context: &mut AsyncApp| {
                let reading = task_context.background_spawn(async move { reader.read_refs(&read_top) }).await;
                if window.update(task_context, |this, update_context| this.refs_arrived(generation, &top_folder, reading, update_context)).is_err() {
                    tracing::debug!("the Git Repository window was gone before the branches were read");
                }
            })
            .detach();
        context.notify();
    }

    /// Takes over the branches and tags that were read (GITHISTORY-011).
    fn refs_arrived(&mut self, generation: u64, top_folder: &Path, reading: Result<RefsReading, String>, context: &mut Context<'_, Self>) {
        if generation != self.refs_generation || self.top_folder(context).as_deref() != Some(top_folder) {
            return;
        }
        self.is_loading_refs = false;
        match reading {
            Ok(refs) => {
                self.refs_error = None;
                self.toggled_branches.retain(|name| refs.branch(name).is_some());
                self.refs = Some(Arc::new(refs));
                self.normalize_selection();
                self.apply_pending_open(context);
            }
            Err(problem) => {
                self.refs_error = Some(problem);
                self.refs = None;
            }
        }
        self.sync_tree(context);
        self.reload_history(context);
        context.notify();
    }

    /// Makes the selected row one that the references hold, with the current branch selected at first (GITHISTORY-013).
    fn normalize_selection(&mut self) {
        let Some(refs) = &self.refs else { return };
        let refs = Arc::clone(refs);
        let valid = match &self.selected_row {
            BranchRowKind::Repository | BranchRowKind::Tags => true,
            BranchRowKind::Folder(key) => {
                key == "remotes" || refs.branches.iter().any(|branch| branch.is_remote) && (key.starts_with("remotes/") || key == "tags")
            }
            BranchRowKind::LocalBranch(name) => refs.branch(name).is_some_and(|branch| !branch.is_remote),
            BranchRowKind::RemoteBranch(name) => refs.branch(name).is_some_and(|branch| branch.is_remote),
            BranchRowKind::Tag(name) => refs.tag(name).is_some(),
        };
        if !valid {
            self.selected_row = refs.current_branch().map_or(BranchRowKind::Repository, |branch| BranchRowKind::LocalBranch(branch.name.clone()));
        }
    }

    /// Returns the references whose history the window shows: the selected branch, tag or commit and the toggled branches (GITHISTORY-013, GITHISTORY-015).
    fn source_refs(&self, app: &App) -> Vec<String> {
        let mut refs = Vec::new();
        let base = match &self.selected_row {
            BranchRowKind::LocalBranch(name) => Some(format!("refs/heads/{name}")),
            BranchRowKind::RemoteBranch(name) => Some(format!("refs/remotes/{name}")),
            BranchRowKind::Tag(name) => Some(format!("refs/tags/{name}")),
            BranchRowKind::Repository | BranchRowKind::Folder(_) | BranchRowKind::Tags => self
                .service
                .read(app)
                .state()
                .snapshot()
                .and_then(|snapshot| snapshot.branch.as_ref().map(|branch| format!("refs/heads/{branch}")).or_else(|| snapshot.commit.clone())),
        };
        if let Some(base) = base {
            refs.push(base);
        }
        for branch in &self.toggled_branches {
            let Some(known) = self.refs.as_ref().and_then(|reading| reading.branch(branch)) else { continue };
            let ref_name = known.ref_name();
            if !refs.contains(&ref_name) {
                refs.push(ref_name);
            }
        }
        refs
    }

    /// Returns the refs whose commits the history holds: the branches shown and the branch on the server that each follows, whose commits are the incoming
    /// ones (GITHISTORY-031).
    fn history_refs(&self, branch_refs: &[String]) -> Vec<String> {
        let mut refs = branch_refs.to_vec();
        if let Some(reading) = &self.refs {
            for reference in branch_refs {
                let Some(name) = reference.strip_prefix("refs/heads/") else { continue };
                let Some(upstream) = reading.branch(name).filter(|branch| !branch.is_remote).and_then(|branch| branch.upstream.as_deref()) else { continue };
                let remote_ref = format!("refs/remotes/{upstream}");
                if !refs.contains(&remote_ref) {
                    refs.push(remote_ref);
                }
            }
        }
        refs
    }

    /// Returns the path whose history alone is read, for View History of a file or folder (GITCHANGES-083).
    fn source_path(&self) -> Option<RepositoryPath> {
        self.active_filter
            .as_ref()
            .filter(|filter| filter.field == HistoryFilterField::File && filter.is_active())
            .and_then(|filter| RepositoryPath::from_text(filter.text.trim()))
    }

    /// Reads the first page of the history that the current selection shows (GITHISTORY-037).
    fn reload_history(&mut self, context: &mut Context<'_, Self>) {
        let Some(top_folder) = self.top_folder(context) else { return };
        let refs = self.source_refs(context);
        let path = self.source_path();
        self.forget_known_history(context);
        self.commits.clear();
        self.graph.clear();
        self.graph_carry = GraphCarry::default();
        self.has_more = false;
        self.history_error = None;
        self.loaded_source = Some((top_folder.clone(), refs.clone(), path.clone()));
        if refs.is_empty() {
            self.is_loading_history = false;
            self.rows.clear();
            self.selected_commit = None;
            context.notify();
            return;
        }
        self.history_generation = self.history_generation.saturating_add(1);
        let generation = self.history_generation;
        self.is_loading_history = true;
        let reader = self.service.read(context).repository_reader();
        let request_refs = self.history_refs(&refs);
        let request = HistoryRequest { refs: request_refs, first_parent_only: self.first_parent_only, skip: 0, count: PAGE_SIZE, path };
        let read_top = top_folder.clone();
        let arrived_top = top_folder.clone();
        let arrived_refs = refs.clone();
        let window = context.weak_entity();
        context
            .spawn(async move |_, task_context: &mut AsyncApp| {
                let reading = task_context.background_spawn(async move { reader.read_history(&read_top, &request) }).await;
                if window
                    .update(task_context, |this, update_context| this.history_arrived(generation, &arrived_top, &arrived_refs, reading, update_context))
                    .is_err()
                {
                    tracing::debug!("the Git Repository window was gone before the history was read");
                }
            })
            .detach();
        if self.sets_source.as_ref() != Some(&(top_folder.clone(), refs.clone())) {
            self.read_commit_sets(top_folder, refs, context);
        }
        context.notify();
    }

    /// Takes over the first page of the history that was read (GITHISTORY-037).
    fn history_arrived(
        &mut self,
        generation: u64,
        top_folder: &Path,
        refs: &[String],
        reading: Result<HistoryReading, String>,
        context: &mut Context<'_, Self>,
    ) {
        if generation != self.history_generation || self.top_folder(context).as_deref() != Some(top_folder) {
            return;
        }
        self.is_loading_history = false;
        match reading {
            Ok(mut reading) => {
                if let Some(sets) = self.sets.as_ref().filter(|_| self.sets_source.as_ref() == Some(&(top_folder.to_path_buf(), refs.to_vec()))) {
                    apply_sets(&mut reading.commits, sets);
                }
                let (graph, carry) = if self.first_parent_only {
                    layout_graph_first_parent(&reading.commits, GraphCarry::default())
                } else {
                    layout_graph(&reading.commits, GraphCarry::default())
                };
                self.commits = reading.commits;
                self.graph = graph;
                self.graph_carry = carry;
                self.has_more = reading.has_more;
                self.history_error = None;
                self.request_author_pictures(&self.commits, context);
            }
            Err(problem) => {
                self.history_error = Some(problem);
                self.has_more = false;
            }
        }
        self.after_history_changed();
        self.ensure_selected_commit_visible();
        self.apply_pending_open(context);
        self.publish_known_history(context);
        if self.is_loading_more_wanted() {
            self.load_more(context);
        }
        context.notify();
    }

    /// Reads the next page of the history (GITHISTORY-037).
    fn load_more(&mut self, context: &mut Context<'_, Self>) {
        if self.is_loading_history || !self.has_more {
            return;
        }
        let Some(top_folder) = self.top_folder(context) else { return };
        let Some((source_top, refs, path)) = self.loaded_source.clone() else { return };
        if source_top != top_folder || refs.is_empty() {
            return;
        }
        self.history_generation = self.history_generation.saturating_add(1);
        let generation = self.history_generation;
        self.is_loading_history = true;
        let reader = self.service.read(context).repository_reader();
        let request_refs = self.history_refs(&refs);
        let request = HistoryRequest { refs: request_refs, first_parent_only: self.first_parent_only, skip: self.commits.len(), count: PAGE_SIZE, path };
        let read_top = top_folder.clone();
        let window = context.weak_entity();
        context
            .spawn(async move |_, task_context: &mut AsyncApp| {
                let reading = task_context.background_spawn(async move { reader.read_history(&read_top, &request) }).await;
                if window.update(task_context, |this, update_context| this.more_arrived(generation, &top_folder, &refs, reading, update_context)).is_err() {
                    tracing::debug!("the Git Repository window was gone before more commits were read");
                }
            })
            .detach();
        context.notify();
    }

    /// Takes over the next page of the history that was read (GITHISTORY-037).
    fn more_arrived(&mut self, generation: u64, top_folder: &Path, refs: &[String], reading: Result<HistoryReading, String>, context: &mut Context<'_, Self>) {
        if generation != self.history_generation || self.top_folder(context).as_deref() != Some(top_folder) {
            return;
        }
        self.is_loading_history = false;
        match reading {
            Ok(mut reading) => {
                if let Some(sets) = self.sets.as_ref().filter(|_| self.sets_source.as_ref() == Some(&(top_folder.to_path_buf(), refs.to_vec()))) {
                    apply_sets(&mut reading.commits, sets);
                }
                let carry = mem::take(&mut self.graph_carry);
                let (graph, carry) =
                    if self.first_parent_only { layout_graph_first_parent(&reading.commits, carry) } else { layout_graph(&reading.commits, carry) };
                self.graph.extend(graph);
                let first_new = self.commits.len();
                self.commits.extend(reading.commits);
                if let Some(fresh) = self.commits.get(first_new..) {
                    self.request_author_pictures(fresh, context);
                }
                self.graph_carry = carry;
                self.has_more = reading.has_more;
            }
            Err(problem) => {
                self.history_error = Some(problem);
                self.has_more = false;
            }
        }
        self.after_history_changed();
        self.apply_pending_open(context);
        self.publish_known_history(context);
        if self.is_loading_more_wanted() {
            self.load_more(context);
        }
        context.notify();
    }

    /// Asks the Git service for the pictures of the authors and committers of `commits` (GITHISTORY-035).
    fn request_author_pictures(&self, commits: &[HistoryCommit], context: &mut Context<'_, Self>) {
        let commits: Vec<AuthorPictureCommit> = commits
            .iter()
            .map(|commit| AuthorPictureCommit {
                id: commit.id.clone(),
                author_email: commit.author.email.clone(),
                committer_email: commit.committer.email.clone(),
            })
            .collect();
        if commits.is_empty() {
            return;
        }
        self.service.update(context, |git, git_context| git.request_author_pictures(&commits, git_context));
    }

    /// Returns the downloaded picture of `person`, when downloading author images is on and one arrived (GITHISTORY-035).
    fn author_picture(&self, person: &CommitPerson, app: &App) -> Option<Arc<Image>> {
        if !SettingsRegistry::get(app, &DOWNLOAD_AUTHOR_IMAGES) {
            return None;
        }
        self.service.read(app).author_picture(&person.email)
    }

    /// Tells the Git service what the window has read of the references and the history, for checks of a commit before it asks
    /// (GITHISTORY-061, GITHISTORY-062).
    fn publish_known_history(&self, context: &mut Context<'_, Self>) {
        let Some((top_folder, source_refs, source_path)) = &self.loaded_source else {
            self.forget_known_history(context);
            return;
        };
        let stored = self.commits.get(..KNOWN_HISTORY_LIMIT).unwrap_or(&self.commits);
        let known = KnownHistory {
            top_folder: Some(top_folder.clone()),
            source_refs: source_refs.clone(),
            source_path: source_path.as_ref().map(RepositoryPath::to_text),
            is_first_parent_only: self.first_parent_only,
            has_more: self.has_more || stored.len() < self.commits.len(),
            refs: self.refs.clone(),
            commits: stored.to_vec(),
        };
        self.service.update(context, |git, _| git.set_known_history(Some(known)));
    }

    /// Tells the Git service that what the window read before is no longer its history.
    fn forget_known_history(&self, context: &mut Context<'_, Self>) {
        self.service.update(context, |git, _| git.set_known_history(None));
    }

    /// Returns whether a filter that reads the whole history or the unsynced-only view still needs more pages (GITHISTORY-022).
    fn is_loading_more_wanted(&self) -> bool {
        self.has_more && (self.is_filtering() || self.unsynced_only)
    }

    /// Reads the commits that only one side of the server has (GITHISTORY-032).
    fn read_commit_sets(&mut self, top_folder: PathBuf, refs: Vec<String>, context: &mut Context<'_, Self>) {
        self.sets_generation = self.sets_generation.saturating_add(1);
        let generation = self.sets_generation;
        self.is_loading_sets = true;
        self.sets_source = Some((top_folder.clone(), refs.clone()));
        self.sets = None;
        let reader = self.service.read(context).repository_reader();
        let read_top = top_folder.clone();
        let window = context.weak_entity();
        context
            .spawn(async move |_, task_context: &mut AsyncApp| {
                let reading = task_context.background_spawn(async move { reader.read_commit_sets(&read_top, &refs) }).await;
                if window.update(task_context, |this, update_context| this.sets_arrived(generation, &top_folder, reading, update_context)).is_err() {
                    tracing::debug!("the Git Repository window was gone before the server's commits were read");
                }
            })
            .detach();
    }

    /// Takes over the commits that only one side of the server has (GITHISTORY-032).
    fn sets_arrived(&mut self, generation: u64, top_folder: &Path, reading: Result<CommitSets, String>, context: &mut Context<'_, Self>) {
        if generation != self.sets_generation || self.top_folder(context).as_deref() != Some(top_folder) {
            return;
        }
        self.is_loading_sets = false;
        if let Ok(sets) = reading {
            apply_sets(&mut self.commits, &sets);
            if !sets.incoming.is_empty() && !self.incoming_collapsed_chosen {
                self.is_incoming_collapsed = false;
            }
            self.sets = Some(sets);
        } else {
            self.sets = None;
        }
        self.after_history_changed();
        if self.is_loading_more_wanted() {
            self.load_more(context);
        }
        context.notify();
    }

    /// Rebuilds the rows of the history list after what it shows changed (GITHISTORY-030 to GITHISTORY-032).
    fn after_history_changed(&mut self) {
        self.rows = self.build_rows();
    }

    /// Returns whether a filter is active that turns the history into a plain list (GITHISTORY-022).
    fn is_filtering(&self) -> bool {
        self.active_filter.as_ref().is_some_and(HistoryFilter::is_active)
    }

    /// Builds the rows that the history list shows (GITHISTORY-030 to GITHISTORY-032).
    fn build_rows(&self) -> Vec<HistoryRow> {
        let filtering = self.is_filtering();
        let shows = |commit: &HistoryCommit| -> bool {
            if self.unsynced_only && !filtering && !(commit.is_outgoing || commit.is_incoming) {
                return false;
            }
            match &self.active_filter {
                Some(filter) if filter.is_active() => filter.matches(commit),
                Some(_) | None => true,
            }
        };
        let mut rows = Vec::new();
        if filtering {
            for (index, commit) in self.commits.iter().enumerate() {
                if shows(commit) {
                    rows.push(HistoryRow::Commit(index));
                }
            }
            return rows;
        }
        if self.toggled_branches.is_empty() {
            rows.push(HistoryRow::IncomingBand);
            if !self.is_incoming_collapsed {
                for (index, commit) in self.commits.iter().enumerate() {
                    if commit.is_incoming && shows(commit) {
                        rows.push(HistoryRow::Commit(index));
                    }
                }
            }
            rows.push(HistoryRow::LocalBand);
            if !self.is_local_collapsed {
                for (index, commit) in self.commits.iter().enumerate() {
                    if !commit.is_incoming && shows(commit) {
                        rows.push(HistoryRow::Commit(index));
                    }
                }
            }
        } else {
            rows.push(HistoryRow::LocalBand);
            for (index, commit) in self.commits.iter().enumerate() {
                if shows(commit) {
                    rows.push(HistoryRow::Commit(index));
                }
            }
        }
        rows
    }

    /// Returns the labels that point at `commit_id` and are shown (GITHISTORY-033).
    fn labels_for(&self, commit_id: &str) -> Vec<CommitLabel> {
        let Some(refs) = &self.refs else { return Vec::new() };
        let mut labels = Vec::new();
        for branch in refs.branches.iter().filter(|branch| branch.commit == commit_id) {
            if branch.is_remote {
                if self.show_remote_labels {
                    labels.push(CommitLabel { kind: CommitLabelKind::RemoteBranch, name: branch.name.clone() });
                }
            } else if self.show_local_labels {
                labels.push(CommitLabel { kind: CommitLabelKind::LocalBranch, name: branch.name.clone() });
            }
        }
        if self.show_tag_labels {
            for tag in refs.tags.iter().filter(|tag| tag.commit == commit_id) {
                labels.push(CommitLabel { kind: CommitLabelKind::Tag, name: tag.name.clone() });
            }
        }
        labels
    }

    /// Returns the index of the commit whose id starts with or equals `text`, or that a branch or tag named `text` points at.
    fn find_commit(&self, text: &str) -> Option<usize> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        if let Some(index) = self.commits.iter().position(|commit| commit.id == text) {
            return Some(index);
        }
        if let Some(index) = self.commits.iter().position(|commit| commit.id.starts_with(text)) {
            return Some(index);
        }
        let commit = self.commit_named(text)?;
        self.commits.iter().position(|known| known.id == commit)
    }

    /// Returns the id of the commit that the branch or tag named `text` points at.
    fn commit_named(&self, text: &str) -> Option<String> {
        let refs = self.refs.as_ref()?;
        refs.branches
            .iter()
            .find(|branch| branch.name == text || branch.ref_name() == text)
            .map(|branch| branch.commit.clone())
            .or_else(|| refs.tags.iter().find(|tag| tag.name == text).map(|tag| tag.commit.clone()))
    }

    /// Makes the selected commit the newest one of the history when none is selected (GITHISTORY-013, GITHISTORY-032).
    fn ensure_selected_commit_visible(&mut self) {
        if let Some(selected) = &self.selected_commit
            && self.commits.iter().any(|commit| commit.id == *selected)
        {
            return;
        }
        self.selected_commit = self.rows.iter().find_map(|row| match row {
            HistoryRow::Commit(index) => self.commits.get(*index).map(|commit| commit.id.clone()),
            HistoryRow::IncomingBand | HistoryRow::LocalBand => None,
        });
    }

    /// Returns the index of the row of the selected commit in the list, if it is shown.
    fn selected_row_index(&self) -> Option<usize> {
        let selected = self.selected_commit.as_ref()?;
        self.rows.iter().position(|row| matches!(row, HistoryRow::Commit(index) if self.commits.get(*index).is_some_and(|commit| commit.id == *selected)))
    }

    /// Rebuilds the branch tree and gives it its rows (GITHISTORY-011).
    fn sync_tree(&mut self, context: &mut Context<'_, Self>) {
        let Some(refs) = self.refs.clone() else {
            self.tree.update(context, |tree, tree_context| tree.set_row_source(0, |_, _| Vec::new(), None, tree_context));
            return;
        };
        let counts = self.current_counts(context);
        let repository_name = self.service.read(context).state().snapshot().map_or_else(String::new, |snapshot| {
            snapshot.top_folder.file_name().map_or_else(|| snapshot.top_folder.to_string_lossy().into_owned(), |name| name.to_string_lossy().into_owned())
        });
        let tree = BranchTree::build(&refs, &repository_name, counts, &self.branch_filter, &self.tree_view);
        let rows = Arc::new(tree.rows);
        let selected_index = rows.iter().position(|row| row.kind == self.selected_row);
        let toggled = self.toggled_branches.clone();
        let rows_for_source = Arc::clone(&rows);
        self.tree.update(context, |tree_view, tree_context| {
            tree_view.set_row_source(
                rows.len(),
                move |range, _| range.filter_map(|index| rows_for_source.get(index)).map(|row| tree_row(row, &toggled)).collect(),
                selected_index,
                tree_context,
            );
            tree_view.set_context_row(self.context_tree_row, tree_context);
        });
    }

    /// Returns the repository's name for the tree's first row.
    fn repository_name(&self) -> String {
        self.refs_top.as_ref().and_then(|top| top.file_name().map(|name| name.to_string_lossy().into_owned())).unwrap_or_default()
    }

    /// Handles what the pointer and the keys do in the branch tree (GITHISTORY-013, GITHISTORY-015, GITHISTORY-017).
    fn tree_event(&mut self, event: &TreeViewEvent, context: &mut Context<'_, Self>) {
        match event {
            TreeViewEvent::Selected(index) => self.tree_row_selected(*index, context),
            TreeViewEvent::Toggled(index) => self.tree_row_toggled(*index, context),
            TreeViewEvent::Activated(index) => self.tree_row_activated(*index, context),
            TreeViewEvent::ButtonPressed { index, command } => self.tree_row_button(*index, *command, context),
            TreeViewEvent::ContextMenuRequested { index, position } => self.tree_context_requested(*index, *position, context),
            TreeViewEvent::HeadingClicked(_) => {}
        }
    }

    /// Returns the kind of the tree row at `index`.
    fn tree_row_kind(&self, index: usize) -> Option<BranchRowKind> {
        self.visible_tree_rows().into_iter().nth(index).map(|row| row.kind)
    }

    /// Returns the visible rows of the branch tree as they are now.
    fn visible_tree_rows(&self) -> Vec<BranchTreeRow> {
        let Some(refs) = self.refs.as_ref() else { return Vec::new() };
        BranchTree::build(refs, &self.repository_name(), None, &self.branch_filter, &self.tree_view).rows
    }

    /// Selects the row at `index` of the branch tree, which shows the history of a branch or tag without checking it out (GITHISTORY-013).
    fn tree_row_selected(&mut self, index: usize, context: &mut Context<'_, Self>) {
        let Some(kind) = self.tree_row_kind(index) else { return };
        let changes_source = matches!(kind, BranchRowKind::LocalBranch(_) | BranchRowKind::RemoteBranch(_) | BranchRowKind::Tag(_) | BranchRowKind::Repository)
            && kind != self.selected_row;
        self.selected_row = kind;
        self.sync_tree(context);
        if changes_source {
            self.reload_history(context);
        }
        context.notify();
    }

    /// Expands or collapses the folder at `index` of the branch tree (GITHISTORY-011).
    fn tree_row_toggled(&mut self, index: usize, context: &mut Context<'_, Self>) {
        let Some(kind) = self.tree_row_kind(index) else { return };
        match kind {
            BranchRowKind::Folder(key) => self.toggle_folder(&key, context),
            BranchRowKind::Tags => {
                self.tree_view.toggle("tags");
                self.sync_tree(context);
                context.notify();
            }
            BranchRowKind::Repository => {
                self.tree_view.toggle("repository");
                self.sync_tree(context);
                context.notify();
            }
            BranchRowKind::LocalBranch(_) | BranchRowKind::RemoteBranch(_) | BranchRowKind::Tag(_) => {}
        }
    }

    /// Turns the folder with `key` from expanded to collapsed or the other way.
    fn toggle_folder(&mut self, key: &str, context: &mut Context<'_, Self>) {
        self.tree_view.toggle(key);
        self.sync_tree(context);
        context.notify();
    }

    /// Runs what a double click on the row at `index` does (GITHISTORY-017).
    fn tree_row_activated(&mut self, index: usize, context: &mut Context<'_, Self>) {
        let Some(kind) = self.tree_row_kind(index) else { return };
        match kind {
            BranchRowKind::Folder(_) | BranchRowKind::Tags | BranchRowKind::Repository => self.tree_row_toggled(index, context),
            BranchRowKind::LocalBranch(name) | BranchRowKind::RemoteBranch(name) => {
                if SettingsRegistry::get(context, &CHECK_OUT_BRANCHES_WITH_DOUBLE_CLICK_OR_ENTER) {
                    run_command_later(context, CHECKOUT_BRANCH, CommandArguments::default().with("branch", name));
                }
            }
            BranchRowKind::Tag(_) => {}
        }
    }

    /// Moves the focus to the history at the first commit, as Enter on a branch does when the setting is off (GITHISTORY-017).
    fn focus_history_first_commit(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        if let Some(commit) = self.rows.iter().find_map(|row| match row {
            HistoryRow::Commit(index) => self.commits.get(*index).map(|commit| commit.id.clone()),
            HistoryRow::IncomingBand | HistoryRow::LocalBand => None,
        }) {
            self.selected_commit = Some(commit);
            self.multi_selected.clear();
            if let Some(row_index) = self.selected_row_index() {
                self.scroll.scroll_to_item(row_index, gpui::ScrollStrategy::Nearest);
            }
        }
        window.focus(&self.history_focus, context);
        context.notify();
    }

    /// Runs the command of a button of the row at `index` of the branch tree (GITHISTORY-015).
    fn tree_row_button(&mut self, index: usize, command: CommandId, context: &mut Context<'_, Self>) {
        let Some(kind) = self.tree_row_kind(index) else { return };
        if command == TOGGLE_BRANCH_IN_HISTORY
            && let BranchRowKind::LocalBranch(name) | BranchRowKind::RemoteBranch(name) = kind
        {
            run_command_later(context, TOGGLE_BRANCH_IN_HISTORY, CommandArguments::default().with("branch", name));
        }
    }

    /// Opens the context menu of the row at `index` of the branch tree, and selects the row (GITHISTORY-013).
    fn tree_context_requested(&mut self, index: usize, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        let Some(kind) = self.tree_row_kind(index) else { return };
        let changes_source = matches!(kind, BranchRowKind::LocalBranch(_) | BranchRowKind::RemoteBranch(_) | BranchRowKind::Tag(_) | BranchRowKind::Repository)
            && kind != self.selected_row;
        self.selected_row = kind.clone();
        self.context_tree_row = Some(index);
        let target = match &kind {
            BranchRowKind::LocalBranch(name) | BranchRowKind::RemoteBranch(name) => Some(ContextTarget::Branch(name.clone())),
            BranchRowKind::Tag(name) => Some(ContextTarget::Tag(name.clone())),
            BranchRowKind::Folder(key) if key.starts_with("remotes/") => Some(ContextTarget::RemoteFolder),
            BranchRowKind::Folder(_) | BranchRowKind::Tags | BranchRowKind::Repository => None,
        };
        self.pending_context_position = Some(position);
        self.pending_context_target = target;
        self.sync_tree(context);
        if changes_source {
            self.reload_history(context);
        }
        context.notify();
    }

    /// Handles the keys of the window (GITHISTORY-017, GITHISTORY-016, GITHISTORY-022).
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let tree_focused = self.tree_focus.is_focused(window);
        let filter_focused = self.branch_filter_field.read(context).focus_handle(context).is_focused(window);
        if modifiers.alt && !modifiers.control && !modifiers.shift && (key == "up" || key == "down") {
            let target = if filter_focused { self.tree_focus.clone() } else { self.branch_filter_field.read(context).focus_handle(context) };
            window.focus(&target, context);
            context.stop_propagation();
            return;
        }
        if tree_focused {
            if key == "enter" && !modifiers.modified() {
                if let Some(index) = self.tree.read(context).selected_index()
                    && let Some(kind) = self.tree_row_kind(index)
                {
                    match kind {
                        BranchRowKind::Folder(_) | BranchRowKind::Tags | BranchRowKind::Repository => self.tree_row_toggled(index, context),
                        BranchRowKind::LocalBranch(name) | BranchRowKind::RemoteBranch(name) => {
                            if SettingsRegistry::get(context, &CHECK_OUT_BRANCHES_WITH_DOUBLE_CLICK_OR_ENTER) {
                                run_command_later(context, CHECKOUT_BRANCH, CommandArguments::default().with("branch", name));
                            } else {
                                self.focus_history_first_commit(window, context);
                            }
                        }
                        BranchRowKind::Tag(_) => self.focus_history_first_commit(window, context),
                    }
                }
                context.stop_propagation();
                return;
            }
            if self.tree.update(context, |view, tree_context| view.key_down(event, tree_context)) {
                context.stop_propagation();
                return;
            }
        }
        if is_context_menu_key(&event.keystroke) && self.window_focus.is_focused(window) {
            self.open_menu_of_selected_commit(context);
            context.stop_propagation();
            return;
        }
        if key == "escape" && self.is_filtering() {
            run_set_filter(context, "");
            context.stop_propagation();
        }
    }

    /// Opens the context menu of the selected commit directly below its row, which is scrolled into view first, unless the details of a commit cover the list
    /// (GITHISTORY-060, CTXMENU-010).
    fn open_menu_of_selected_commit(&mut self, context: &mut Context<'_, Self>) {
        if self.details_commit.is_some() && self.is_details_full_height {
            return;
        }
        let (Some(row), Some(commit)) = (self.selected_row_index(), self.selected_commit.clone()) else { return };
        let row_height = to_pixels(ActiveTheme::of(context).metrics.git_history_row_height);
        self.pending_context_position = Some(show_row_for_menu(&self.scroll, row, row_height));
        self.pending_context_target = Some(ContextTarget::Commit(commit));
        context.notify();
    }

    /// Handles a change of the text in the branch filter box (GITHISTORY-016).
    /// Puts `text` into the branch filter box and filters the branch tree with it (GITHISTORY-016).
    pub(crate) fn apply_branch_filter(&mut self, text: &str, context: &mut Context<'_, Self>) {
        let text = text.to_owned();
        self.branch_filter.clone_from(&text);
        let field = self.branch_filter_field.clone();
        field.update(context, |field, field_context| {
            if field.text() != text {
                field.set_text(&text, field_context);
            }
        });
        self.sync_tree(context);
        context.notify();
    }

    /// Notes what was typed into the branch filter box and filters the branch tree with it (GITHISTORY-016).
    fn branch_filter_changed(&mut self, event: &TextFieldEvent, context: &mut Context<'_, Self>) {
        if !matches!(event, TextFieldEvent::Changed) {
            return;
        }
        self.branch_filter = self.branch_filter_field.read(context).text().to_owned();
        self.sync_tree(context);
        context.notify();
    }

    /// Handles Enter and Esc in the Filter History box (GITHISTORY-022).
    fn history_filter_changed(&mut self, event: &TextFieldEvent, context: &mut Context<'_, Self>) {
        match event {
            TextFieldEvent::Submitted(_) => {
                let text = self.history_filter_field.read(context).text().to_owned();
                run_command_later(context, SET_HISTORY_FILTER, CommandArguments::default().with("text", text));
            }
            TextFieldEvent::Changed => {
                self.history_filter_input = self.history_filter_field.read(context).text().to_owned();
                context.notify();
            }
            TextFieldEvent::Cancelled => {
                if self.is_filtering() {
                    run_set_filter(context, "");
                }
            }
        }
    }

    /// Reads the files of the commit whose details are shown (GITHISTORY-050).
    fn read_details_files(&mut self, context: &mut Context<'_, Self>) {
        let Some(commit) = self.details_commit.clone() else {
            self.details_files.clear();
            self.details_files_commit = None;
            return;
        };
        if self.details_files_commit.as_deref() == Some(commit.as_str()) {
            return;
        }
        let Some(top_folder) = self.top_folder(context) else { return };
        self.files_generation = self.files_generation.saturating_add(1);
        let generation = self.files_generation;
        self.details_files_commit = Some(commit.clone());
        let commit_for_state = commit.clone();
        self.service.update(context, |git, git_context| git.begin_commit_files(&commit_for_state, git_context));
        let reader = self.service.read(context).repository_reader();
        let window = context.weak_entity();
        let read_top = top_folder;
        let read_commit = commit.clone();
        context
            .spawn(async move |_, task_context: &mut AsyncApp| {
                let reading = task_context.background_spawn(async move { reader.read_commit_files(&read_top, &read_commit) }).await;
                if window.update(task_context, |this, update_context| this.files_arrived(generation, &commit, reading, update_context)).is_err() {
                    tracing::debug!("the Git Repository window was gone before the files of the commit were read");
                }
            })
            .detach();
        context.notify();
    }

    /// Takes over the files of a commit that were read (GITHISTORY-050).
    fn files_arrived(&mut self, generation: u64, commit: &str, reading: Result<Vec<CommitFile>, GitMessage>, context: &mut Context<'_, Self>) {
        if generation != self.files_generation || self.details_commit.as_deref() != Some(commit) {
            return;
        }
        if let Ok(files) = reading {
            self.details_selected_file = files.first().map(|file| file.path.clone());
            let commit_for_state = commit.to_owned();
            let files_for_state = files.clone();
            self.service.update(context, |git, git_context| git.show_commit_files(&commit_for_state, files_for_state, git_context));
            self.details_files = files;
        } else {
            self.details_files.clear();
            self.details_selected_file = None;
        }
        self.sync_details_tree(context);
        self.follow_selected_file(context);
        context.notify();
    }

    /// Gives the tree of the commit's files its rows (GITHISTORY-050).
    fn sync_details_tree(&mut self, context: &mut Context<'_, Self>) {
        let tree = CommitFileTree::build(&self.details_files, &self.details_collapsed);
        let rows = Arc::new(tree.rows);
        let selected_index = self.details_selected_file.as_ref().and_then(|path| rows.iter().position(|row| row.path.as_ref() == Some(path)));
        let rows_for_source = Arc::clone(&rows);
        self.details_tree.update(context, |tree_view, tree_context| {
            tree_view.set_row_source(
                rows.len(),
                move |range, _| range.filter_map(|index| rows_for_source.get(index)).map(commit_file_tree_row).collect(),
                selected_index,
                tree_context,
            );
        });
    }

    /// Handles what the pointer and the keys do in the tree of the commit's files (GITHISTORY-050).
    fn details_tree_event(&mut self, event: &TreeViewEvent, context: &mut Context<'_, Self>) {
        let rows = CommitFileTree::build(&self.details_files, &self.details_collapsed).rows;
        match event {
            TreeViewEvent::Selected(index) => {
                if let Some(CommitTreeRow { path: Some(path), .. }) = rows.get(*index) {
                    self.details_selected_file = Some(path.clone());
                    let selected_index = (*index < rows.len()).then_some(*index);
                    self.details_tree.update(context, |tree, tree_context| tree.set_selected(selected_index, tree_context));
                    self.follow_selected_file(context);
                }
            }
            TreeViewEvent::Toggled(index) => {
                if let Some(CommitTreeRow { is_folder: true, tooltip, .. }) = rows.get(*index) {
                    let key = tooltip.clone();
                    if !self.details_collapsed.remove(&key) {
                        self.details_collapsed.insert(key);
                    }
                    self.sync_details_tree(context);
                    context.notify();
                }
            }
            TreeViewEvent::Activated(index) => {
                if let Some(CommitTreeRow { path: Some(path), is_folder: false, .. }) = rows.get(*index)
                    && let Some(absolute) = self.absolute_path(context, path)
                    && let Some(commit) = self.details_commit_info()
                {
                    let arguments = CommandArguments::default().with("path", absolute.to_string_lossy().into_owned()).with("commit", commit.id.clone());
                    run_command_later(context, COMPARE_WITH_PREVIOUS, arguments);
                }
            }
            TreeViewEvent::ButtonPressed { .. } | TreeViewEvent::HeadingClicked(_) => {}
            TreeViewEvent::ContextMenuRequested { index, position } => {
                if let Some(CommitTreeRow { path: Some(path), is_folder: false, .. }) = rows.get(*index)
                    && let Some(absolute) = self.absolute_path(context, path)
                {
                    self.pending_context_position = Some(*position);
                    self.pending_context_target = Some(ContextTarget::File(absolute));
                    context.notify();
                }
            }
        }
    }

    /// Returns the absolute path of `path` below the repository's top folder.
    fn absolute_path(&self, app: &App, path: &RepositoryPath) -> Option<PathBuf> {
        let top = self.top_folder(app)?;
        rustide_platform::path_from_bytes(path.as_bytes()).map(|relative| top.join(relative))
    }

    /// Returns the commit whose details are shown, with the file that is selected in them, if there is one.
    pub(crate) fn selected_file_of_details(&self) -> Option<(String, RepositoryPath)> {
        self.details_commit.clone().zip(self.details_selected_file.clone())
    }

    /// Returns the commit whose details are shown, if it was read.
    fn details_commit_info(&self) -> Option<&HistoryCommit> {
        let id = self.details_commit.as_deref()?;
        self.commits.iter().chain(&self.unlisted_commit).find(|commit| commit.id == id)
    }

    /// Returns whether the commit `commit` is the newest commit of the current branch, which can be amended (GITHISTORY-051).
    fn is_newest_commit(&self, app: &App, commit: &str) -> bool {
        self.service.read(app).state().snapshot().is_some_and(|snapshot| snapshot.commit.as_deref() == Some(commit))
    }
}

/// Returns the tree view's row for `row`, the row of the branch tree.
fn tree_row(row: &BranchTreeRow, toggled: &BTreeSet<String>) -> TreeRow {
    let expansion = match row.expansion {
        Some(true) => RowExpansion::Expanded,
        Some(false) => RowExpansion::Collapsed,
        None => RowExpansion::None,
    };
    let mut tree_row = TreeRow { expansion, is_bold: row.is_bold, ..TreeRow::new(row.depth, row.text.clone(), row.icon) };
    if let Some(suffix) = &row.suffix {
        tree_row = tree_row.with_dimmed_suffix(suffix);
    }
    if let Some(counts) = &row.counts {
        tree_row = tree_row.with_dimmed_suffix(format!("  {counts}"));
    }
    if let Some(icon_name) = row.trailing_icon {
        tree_row = tree_row.with_trailing_icon(icon_name);
    }
    tree_row = tree_row.with_tooltip(row.tooltip.clone());
    if let BranchRowKind::LocalBranch(name) | BranchRowKind::RemoteBranch(name) = &row.kind {
        let is_toggled = toggled.contains(name);
        let button = TreeRowButton::new(TOGGLE_BRANCH_IN_HISTORY, "eye", "Toggle Branch in History");
        tree_row = tree_row.with_buttons(vec![button]);
        if is_toggled {
            tree_row = tree_row.with_buttons_always_shown();
        }
    }
    tree_row
}

/// Returns the tree view's row for `row`, the row of the commit's files tree, with the icon that it has in the Git Changes window (GITHISTORY-050).
pub(crate) fn commit_file_tree_row(row: &CommitTreeRow) -> TreeRow {
    let mut tree_row = TreeRow::new(row.depth, row.text.clone(), row.icon_name());
    tree_row.expansion = match row.is_expanded {
        Some(true) => RowExpansion::Expanded,
        Some(false) => RowExpansion::Collapsed,
        None => RowExpansion::None,
    };
    if let Some(letter) = row.letter {
        tree_row = tree_row.with_letter(letter);
    }
    if row.is_folder {
        tree_row = tree_row.with_dimmed_text();
    }
    tree_row.with_tooltip(row.tooltip.clone())
}

/// Returns the name that the state uses for `kind`.
fn row_kind_name(kind: &BranchRowKind) -> &'static str {
    match kind {
        BranchRowKind::Repository => "repository",
        BranchRowKind::Folder(_) => "folder",
        BranchRowKind::LocalBranch(_) => "local-branch",
        BranchRowKind::RemoteBranch(_) => "remote-branch",
        BranchRowKind::Tags => "tags",
        BranchRowKind::Tag(_) => "tag",
    }
}

/// Marks the commits of `commits` that `sets` says are outgoing or incoming (GITHISTORY-032).
fn apply_sets(commits: &mut [HistoryCommit], sets: &CommitSets) {
    for commit in commits {
        commit.is_outgoing = sets.is_outgoing(&commit.id);
        commit.is_incoming = sets.is_incoming(&commit.id);
    }
}

/// Returns the short form of the commit `commit`, of eight characters (GITCHANGES-020).
pub(crate) fn short_id(commit: &str) -> String {
    commit.chars().take(8).collect()
}

/// Returns `style` with the colors of the Git windows' boxes (THEMEDARK-160, THEMEDARK-161).
fn field_style(style: TextFieldStyle) -> TextFieldStyle {
    style
}

/// Runs `command` with `arguments` once the current update is over, as a click or a key of the window does.
pub(crate) fn run_command_later(context: &mut Context<'_, GitRepositoryWindow>, command: CommandId, arguments: CommandArguments) {
    context.defer(move |app| {
        let outcome = CommandDispatcher::run(command, &arguments, app);
        tracing::debug!(%command, ?outcome, "Git Repository window command");
    });
}

/// Runs `git.set-history-filter` with `text` and no particular field, once the event at hand is over.
fn run_set_filter(context: &mut Context<'_, GitRepositoryWindow>, text: &str) {
    let arguments = CommandArguments::default().with("text", text.to_owned());
    run_command_later(context, SET_HISTORY_FILTER, arguments);
}

/// Returns the place in the repository that `text` names, in the absolute plain or quoted form, or also relative to the top folder when `allow_relative`
/// says so (GITBASE-090, GITBASE-093). Git's own data folder is refused (GITBASE-098), and so is a place that whoever asks may not name (GITBASE-085).
fn repository_place(places: &NamedPlaces<'_>, text: &str, allow_relative: bool) -> Result<RepositoryPath, String> {
    let place = match places.named(text) {
        Ok(Some(place)) => place,
        Ok(None) => return Err(format!("{text} is the repository's folder itself.")),
        Err(problem) => {
            if !allow_relative {
                return Err(problem);
            }
            let Some(place) = RepositoryPath::from_text(text) else { return Err(problem) };
            if is_absolute_place(&place) {
                return Err(problem);
            }
            places.check(Some(&place))?;
            place
        }
    };
    if place.as_bytes().split(|byte| *byte == b'/').any(|name| name.eq_ignore_ascii_case(b".git")) {
        return Err(format!("{text} is not in the repository."));
    }
    Ok(place)
}

/// Returns whether the bytes of `place` are an absolute path.
fn is_absolute_place(place: &RepositoryPath) -> bool {
    let bytes = place.as_bytes();
    bytes.first() == Some(&b'/')
        || bytes.first() == Some(&b'\\')
        || (bytes.len() >= 2 && bytes.get(1) == Some(&b':') && bytes.first().is_some_and(u8::is_ascii_alphabetic))
}

impl Focusable for GitRepositoryWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.window_focus.clone()
    }
}

impl DocumentView for GitRepositoryWindow {
    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn path(&self) -> &Path {
        &self.document_path
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> serde_json::Value {
        serde_json::json!({ "kind": "git-repository" })
    }

    fn held_view(&self, _: &App) -> Option<AnyView> {
        self.details_comparison.view().map(|comparison| comparison.clone().into())
    }

    fn text_parts(&self, app: &App) -> Vec<TextPart> {
        self.details_comparison.view().map_or_else(Vec::new, |comparison| comparison.read(app).text_parts(app))
    }

    fn second_view(&self, app: &App) -> Option<SecondView> {
        self.details_comparison.view()?.read(app).second_view(app)
    }

    fn set_visibility(&mut self, visibility: DocumentVisibility, context: &mut Context<'_, Self>) {
        self.set_comparison_visibility(visibility, context);
    }
}

impl GitRepositoryWindow {
    /// Notes that the service changed: the title follows the branch, and the window reads the repository again when its state changed (GITBASE-011,
    /// GITHISTORY-038).
    fn service_changed(&mut self, context: &mut Context<'_, Self>) {
        self.update_title(context);
        let (number, epoch) = {
            let service = self.service.read(context);
            (service.state_number(), service.refs_epoch())
        };
        if number != self.last_state_number || (epoch != self.last_refs_epoch && self.has_been_opened) {
            self.last_state_number = number;
            self.last_refs_epoch = epoch;
            if self.has_been_opened {
                self.reload_all(context);
            }
        } else if self.has_been_opened && self.refs.is_none() && !self.is_loading_refs && self.top_folder(context).is_some() {
            self.reload_all(context);
        }
        if self.refs.is_some() {
            self.sync_tree(context);
        }
        context.notify();
    }

    /// Opens the window as a tab among the documents, or brings its tab to the front, and shows the branch, tag, commit or file that `arguments`
    /// names (GITHISTORY-001, GITCHANGES-023, GITCHANGES-037).
    fn open_window(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.has_been_opened = true;
        self.pending_focus = Some(self.window_focus.clone());
        self.update_title(context);
        if let Some(file) = arguments.get("file").filter(|file| !file.is_empty()) {
            let relative = self.relative_for_file(context, file)?;
            self.pending_open = Some(PendingOpen::File(relative));
        } else if let Some(tag) = arguments.get("tag").filter(|tag| !tag.is_empty()) {
            self.pending_open = Some(PendingOpen::Tag(tag.to_owned()));
        } else if let Some(branch) = arguments.get("branch").filter(|branch| !branch.is_empty()) {
            self.pending_open = Some(PendingOpen::Branch(branch.to_owned()));
        } else if let Some(commit) = arguments.get("commit").filter(|commit| !commit.is_empty()) {
            self.pending_open = Some(PendingOpen::Commit(commit.to_owned()));
        }
        let entity = context.entity();
        let key = self.document_path.clone();
        let documents = self.documents.clone();
        context.defer(move |deferred_app| {
            if documents.read(deferred_app).find(&key).is_some() {
                if let Err(error) = documents.update(deferred_app, |well, well_context| well.activate(&key, well_context)) {
                    tracing::debug!(%error, "the Git Repository window could not be activated");
                }
            } else {
                let entry = DocumentEntry::new(&entity, deferred_app);
                documents.update(deferred_app, |well, well_context| well.open(entry, well_context));
            }
        });
        let top_folder = self.top_folder(context);
        let needs_load = self.refs.is_none() || self.refs_top != top_folder || self.loaded_source.is_none();
        if needs_load {
            let service = self.service.read(context);
            self.last_state_number = service.state_number();
            self.last_refs_epoch = service.refs_epoch();
            self.reload_all(context);
        } else {
            let changed = self.apply_pending_open(context);
            if changed {
                self.reload_history(context);
            }
        }
        context.notify();
        Ok(())
    }

    /// Returns the place of the file or folder `text` names below the repository's top folder, when `text` is an absolute path, its quoted form, or
    /// one below the top folder (GITBASE-090, GITBASE-093).
    fn relative_for_file(&self, app: &App, text: &str) -> Result<RepositoryPath, String> {
        let access = FileAccess::now(app);
        let service = self.service.read(app);
        let snapshot = service.state().usable_snapshot()?;
        repository_place(&NamedPlaces::new(snapshot, &access), text, true)
    }

    /// Applies the branch, tag, commit or file that the window was asked to show, when the data it needs is there. Returns whether the history has to
    /// be read again.
    fn apply_pending_open(&mut self, context: &mut Context<'_, Self>) -> bool {
        let Some(pending) = self.pending_open.clone() else { return false };
        match pending {
            PendingOpen::Branch(name) => {
                let Some(refs) = self.refs.clone() else { return false };
                let row = refs
                    .branch(&name)
                    .map(
                        |branch| {
                            if branch.is_remote { BranchRowKind::RemoteBranch(branch.name.clone()) } else { BranchRowKind::LocalBranch(branch.name.clone()) }
                        },
                    )
                    .or_else(|| {
                        refs.branch(name.trim_start_matches("refs/heads/"))
                            .filter(|_| !name.starts_with("refs/remotes/"))
                            .map(|branch| BranchRowKind::LocalBranch(branch.name.clone()))
                    });
                let Some(row) = row else { return false };
                self.pending_open = None;
                self.selected_row = row;
                self.sync_tree(context);
                true
            }
            PendingOpen::Tag(name) => {
                let Some(refs) = self.refs.clone() else { return false };
                let Some(tag) = refs.tag(&name) else { return false };
                self.pending_open = None;
                self.selected_row = BranchRowKind::Tag(tag.name.clone());
                self.sync_tree(context);
                true
            }
            PendingOpen::Commit(text) => {
                if let Some(index) = self.find_commit(&text) {
                    let id = self.commits.get(index).map(|commit| commit.id.clone());
                    self.pending_open = None;
                    if let Some(id) = id {
                        self.select_commit_id(&id, context);
                    }
                } else if self.has_more && !self.is_loading_history {
                    self.load_more(context);
                } else if !self.is_loading_history && !self.commits.is_empty() {
                    self.pending_open = None;
                }
                false
            }
            PendingOpen::File(relative) => {
                self.pending_open = None;
                let text = relative.to_text();
                self.active_filter = Some(HistoryFilter::new(text.clone(), HistoryFilterField::File));
                self.history_filter_input.clone_from(&text);
                self.set_history_filter_field(&text, context);
                self.earlier_filters.remember_filter(&text, HistoryFilterField::File);
                true
            }
        }
    }

    /// Puts `text` into the Filter History box.
    fn set_history_filter_field(&self, text: &str, context: &mut Context<'_, Self>) {
        let field = self.history_filter_field.clone();
        field.update(context, |field, field_context| {
            if field.text() != text {
                field.set_text(text, field_context);
            }
        });
    }

    /// Selects the commit with the whole id `id` and scrolls it into view (GITHISTORY-013, GITHISTORY-090).
    fn select_commit_id(&mut self, id: &str, context: &mut Context<'_, Self>) {
        self.selected_commit = Some(id.to_owned());
        self.multi_selected.clear();
        self.finding_commit = None;
        if self.details_commit.is_some() && self.details_commit.as_deref() != Some(id) {
            self.details_commit = Some(id.to_owned());
            self.is_editing_message = false;
            self.edit_message_field = None;
            self.details_files.clear();
            self.details_files_commit = None;
            self.details_collapsed.clear();
            self.details_selected_file = None;
            self.message_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
            self.read_details_files(context);
        }
        if let Some(row_index) = self.selected_row_index() {
            self.scroll.scroll_to_item(row_index, gpui::ScrollStrategy::Nearest);
        }
        context.notify();
    }

    /// Dispatches a command of the window (AGENTS.md rule 22).
    #[expect(clippy::too_many_lines, reason = "the dispatch names every command of the window in one match so that none is missing from the list")]
    fn command(&mut self, id: CommandId, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        match id {
            OPEN_GIT_REPOSITORY | MANAGE_BRANCHES => self.open_window(arguments, context),
            GO_TO_CHILD => self.go_to_child(context),
            GO_TO_PARENT => self.go_to_parent(context),
            SELECT_BRANCH => self.select_branch(arguments, context),
            TOGGLE_BRANCH_IN_HISTORY => self.toggle_branch_in_history(arguments, context),
            CLEAR_TOGGLED_BRANCHES => self.clear_toggled_branches(context),
            SET_HISTORY_FILTER => self.set_history_filter(arguments, context),
            TOGGLE_FIRST_PARENT => {
                self.first_parent_only = !self.first_parent_only;
                self.reload_history(context);
                Ok(())
            }
            TOGGLE_UNSYNCED_ONLY => {
                if !self.toggled_branches.is_empty() {
                    return Err("Showing only unsynced commits is not available while several branches are shown.".to_owned());
                }
                self.unsynced_only = !self.unsynced_only;
                self.rebuild_rows_and_more(context);
                Ok(())
            }
            TOGGLE_LOCAL_BRANCH_LABELS => {
                self.show_local_labels = !self.show_local_labels;
                self.rebuild_rows_and_more(context);
                Ok(())
            }
            TOGGLE_REMOTE_BRANCH_LABELS => {
                self.show_remote_labels = !self.show_remote_labels;
                self.rebuild_rows_and_more(context);
                Ok(())
            }
            TOGGLE_TAG_LABELS => {
                self.show_tag_labels = !self.show_tag_labels;
                self.rebuild_rows_and_more(context);
                Ok(())
            }
            SELECT_COMMIT => self.select_commit(arguments, NotExtend::No, context),
            SELECT_COMMIT_WITH_CTRL => self.select_commit(arguments, NotExtend::Toggle, context),
            SHOW_COMMIT_DETAILS => self.show_commit_details(arguments, context),
            CLOSE_COMMIT_DETAILS => {
                self.details_commit = None;
                self.finding_commit = None;
                self.details_files.clear();
                self.details_files_commit = None;
                self.details_collapsed.clear();
                self.details_selected_file = None;
                self.follow_selected_file(context);
                self.is_editing_message = false;
                self.edit_message_field = None;
                context.notify();
                Ok(())
            }
            TOGGLE_COMMIT_DETAILS_FULL_HEIGHT => {
                self.is_details_full_height = !self.is_details_full_height;
                context.notify();
                Ok(())
            }
            OPEN_COMMIT_DETAILS_IN_TAB => self.open_details_in_new_tab(context),
            EDIT_COMMIT_MESSAGE => self.edit_commit_message(arguments, context),
            COPY_COMMIT_ID => self.copy_commit_id(arguments, context),
            COPY_COMMIT_DETAILS => self.copy_commit_details(arguments, context),
            SHOW_NEW_TAG_DIALOG => self.show_new_tag_dialog(arguments, context),
            SET_NEW_TAG_NAME => {
                if let Some(form) = self.new_tag_form.as_mut() {
                    text_into(&mut form.name, arguments, "name");
                }
                context.notify();
                Ok(())
            }
            SET_NEW_TAG_MESSAGE => {
                if let Some(form) = self.new_tag_form.as_mut() {
                    text_into(&mut form.message, arguments, "message");
                }
                context.notify();
                Ok(())
            }
            CONFIRM_NEW_TAG => self.confirm_new_tag(context),
            CANCEL_NEW_TAG => {
                self.close_new_tag_dialog(context);
                Ok(())
            }
            SHOW_SQUASH_DIALOG => self.show_squash_dialog(arguments, context),
            SET_SQUASH_MESSAGE => {
                if let Some(form) = self.squash_form.as_mut() {
                    text_into(&mut form.message, arguments, "message");
                }
                context.notify();
                Ok(())
            }
            CONFIRM_SQUASH => self.confirm_squash(context),
            CANCEL_SQUASH => {
                self.close_squash_dialog(context);
                Ok(())
            }
            TOGGLE_BRANCHES_PANE => {
                self.is_left_collapsed = !self.is_left_collapsed;
                context.notify();
                Ok(())
            }
            SET_BRANCH_FILTER => {
                self.apply_branch_filter(arguments.get("text").unwrap_or_default(), context);
                Ok(())
            }
            TOGGLE_BRANCH_FOLDER => {
                let key = arguments.get("folder").ok_or_else(|| "The folder is missing.".to_owned())?;
                self.toggle_folder(key, context);
                Ok(())
            }
            VIEW_FILE_HISTORY => self.view_file_history(arguments, context),
            TOGGLE_HISTORY_BAND => {
                let band = arguments.get("band").ok_or_else(|| "The band is missing.".to_owned())?;
                match band {
                    "incoming" => {
                        self.is_incoming_collapsed = !self.is_incoming_collapsed;
                        self.incoming_collapsed_chosen = true;
                    }
                    "local" => self.is_local_collapsed = !self.is_local_collapsed,
                    other => return Err(format!("There is no band {other}. Use incoming or local.")),
                }
                self.after_history_changed();
                context.notify();
                Ok(())
            }
            CANCEL_EDIT_COMMIT_MESSAGE => {
                self.is_editing_message = false;
                self.edit_message_field = None;
                context.notify();
                Ok(())
            }
            _ => Err(format!("The Git Repository window does not know the command {id}.")),
        }
    }

    /// Rebuilds the rows after a toggle changed what the history shows (GITHISTORY-020, GITHISTORY-022).
    fn rebuild_rows_and_more(&mut self, context: &mut Context<'_, Self>) {
        self.after_history_changed();
        if self.is_loading_more_wanted() {
            self.load_more(context);
        }
        context.notify();
    }

    /// Selects the commit before the selected one (GITHISTORY-020, GITHISTORY-060).
    fn go_to_parent(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(selected) = self.selected_commit.clone() else { return Err("No commit is selected.".to_owned()) };
        let Some(index) = self.commits.iter().position(|commit| commit.id == selected) else {
            return Err("The selected commit is not in the history.".to_owned());
        };
        let Some(parent) = self.commits.get(index).and_then(|commit| commit.parents.first()).cloned() else {
            return Err("The selected commit has no parent.".to_owned());
        };
        let Some(parent) = self.commits.iter().find(|commit| commit.id == parent).map(|commit| commit.id.clone()) else {
            return Err("The parent commit is not in the history that was read.".to_owned());
        };
        self.select_commit_id(&parent, context);
        Ok(())
    }

    /// Selects the next newer commit of the line (GITHISTORY-020, GITHISTORY-060).
    fn go_to_child(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(selected) = self.selected_commit.clone() else { return Err("No commit is selected.".to_owned()) };
        let Some(child) = self.child_of(&selected) else { return Err("The selected commit has no newer commit in the history.".to_owned()) };
        self.select_commit_id(&child, context);
        Ok(())
    }

    /// Returns the id of the nearest newer commit of the line of `commit`, if it is in the history.
    fn child_of(&self, commit: &str) -> Option<String> {
        let index = self.commits.iter().position(|known| known.id == commit)?;
        self.commits.iter().take(index).rev().find(|candidate| candidate.parents.iter().any(|parent| parent == commit)).map(|candidate| candidate.id.clone())
    }

    /// Returns the index of the parent of the selected commit in the history, if it is there.
    fn parent_index(&self) -> Option<usize> {
        let selected = self.selected_commit.as_ref()?;
        let index = self.commits.iter().position(|commit| commit.id == *selected)?;
        let parent = self.commits.get(index)?.parents.first()?;
        self.commits.iter().position(|commit| commit.id == *parent)
    }

    /// Selects the branch or tag that `arguments` names, which shows its history without checking it out (GITHISTORY-013, GITHISTORY-090).
    fn select_branch(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let name = arguments.get("branch").ok_or_else(|| "The branch is missing.".to_owned())?;
        let kind = self.branch_row_for(name).ok_or_else(|| format!("There is no branch or tag named {name}."))?;
        let changed = kind != self.selected_row;
        self.selected_row = kind;
        self.sync_tree(context);
        if changed {
            self.reload_history(context);
        }
        context.notify();
        Ok(())
    }

    /// Returns the tree row of the branch or tag named `name`: a local branch, a branch of the server, a tag, or the repository row.
    fn branch_row_for(&self, name: &str) -> Option<BranchRowKind> {
        if name == "repository" || name == "HEAD" {
            return Some(BranchRowKind::Repository);
        }
        if let Some(key) = name.strip_prefix("branch:") {
            return Some(BranchRowKind::LocalBranch(key.to_owned()));
        }
        if let Some(key) = name.strip_prefix("remote:") {
            return Some(BranchRowKind::RemoteBranch(key.to_owned()));
        }
        if let Some(key) = name.strip_prefix("tag:") {
            return Some(BranchRowKind::Tag(key.to_owned()));
        }
        let refs = self.refs.as_ref()?;
        if let Some(name) = name.strip_prefix("refs/heads/") {
            return refs.branch(name).filter(|branch| !branch.is_remote).map(|branch| BranchRowKind::LocalBranch(branch.name.clone()));
        }
        if let Some(name) = name.strip_prefix("refs/remotes/") {
            return refs.branch(name).filter(|branch| branch.is_remote).map(|branch| BranchRowKind::RemoteBranch(branch.name.clone()));
        }
        if let Some(name) = name.strip_prefix("refs/tags/") {
            return refs.tag(name).map(|tag| BranchRowKind::Tag(tag.name.clone()));
        }
        if let Some(branch) = refs.branch(name) {
            return Some(if branch.is_remote { BranchRowKind::RemoteBranch(branch.name.clone()) } else { BranchRowKind::LocalBranch(branch.name.clone()) });
        }
        if let Some(tag) = refs.tag(name) {
            return Some(BranchRowKind::Tag(tag.name.clone()));
        }
        None
    }

    /// Adds the branch that `arguments` names to the history or takes it out again (GITHISTORY-015, GITHISTORY-090).
    fn toggle_branch_in_history(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let branch = arguments.get("branch").ok_or_else(|| "The branch is missing.".to_owned())?.to_owned();
        let known = self.refs.as_ref().and_then(|refs| refs.branch(&branch));
        if known.is_none() {
            return Err(format!("There is no branch named {branch}."));
        }
        if !self.toggled_branches.remove(&branch) {
            self.toggled_branches.insert(branch);
        }
        self.sync_tree(context);
        self.reload_history(context);
        context.notify();
        Ok(())
    }

    /// Takes every branch out of the history that was added to it (GITHISTORY-015).
    fn clear_toggled_branches(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.toggled_branches.is_empty() {
            return Err("There are no branches added to the history.".to_owned());
        }
        self.toggled_branches.clear();
        self.sync_tree(context);
        self.reload_history(context);
        context.notify();
        Ok(())
    }

    /// Applies the Filter History text and field (GITHISTORY-022, GITHISTORY-090).
    fn set_history_filter(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let field_name = arguments.get("field").unwrap_or_default();
        let field = HistoryFilterField::parse(field_name)
            .ok_or_else(|| format!("{field_name} is not a field of the history. Use all, message, id, author or file."))?;
        let text = arguments.get("text").unwrap_or_default().trim().to_owned();
        if text.is_empty() {
            self.history_filter_input.clone_from(&text);
            self.set_history_filter_field(&text, context);
            self.active_filter = None;
            self.reload_history(context);
            context.notify();
            return Ok(());
        }
        let text = if field == HistoryFilterField::File { self.relative_for_file(context, &text)?.to_text() } else { text };
        self.history_filter_input.clone_from(&text);
        self.set_history_filter_field(&text, context);
        self.active_filter = Some(HistoryFilter::new(text.clone(), field));
        self.earlier_filters.remember_filter(&text, field);
        self.reload_history(context);
        context.notify();
        Ok(())
    }

    /// Selects the commit that `arguments` names, or the selected one, and with Ctrl adds it to or takes it out of a multiple selection (GITHISTORY-060,
    /// GITHISTORY-090).
    fn select_commit(&mut self, arguments: &CommandArguments, extend: NotExtend, context: &mut Context<'_, Self>) -> Result<(), String> {
        let text = arguments.get("commit").map(str::to_owned).or_else(|| self.selected_commit.clone()).ok_or_else(|| "No commit is selected.".to_owned())?;
        let index = self.find_commit(&text).ok_or_else(|| format!("There is no commit {text} in the history."))?;
        let id = self.commits.get(index).map(|commit| commit.id.clone()).ok_or_else(|| format!("There is no commit {text} in the history."))?;
        let was_selected = self.multi_selected.contains(&id);
        match extend {
            NotExtend::No => {
                self.multi_selected.clear();
                self.select_commit_id(&id, context);
            }
            NotExtend::Toggle => {
                if was_selected {
                    self.multi_selected.remove(&id);
                } else {
                    self.multi_selected.insert(id.clone());
                }
                self.selected_commit = Some(id);
                context.notify();
            }
        }
        Ok(())
    }

    /// Shows the details of the commit that `arguments` names, or of the selected one (GITHISTORY-050).
    fn show_commit_details(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let text = arguments.get("commit").map(str::to_owned).or_else(|| self.selected_commit.clone()).ok_or_else(|| "No commit is selected.".to_owned())?;
        if self.documents.read(context).find(&self.document_path).is_none() {
            return Err("The history is not open. The Git Repository window shows it.".to_owned());
        }
        self.finding_commit = None;
        let listed = self.find_commit(&text).and_then(|index| self.commits.get(index)).map(|commit| commit.id.clone());
        let Some(id) = listed else { return self.find_unlisted_commit(self.commit_named(&text).unwrap_or(text), context) };
        if self.selected_commit.as_deref() != Some(id.as_str()) {
            self.selected_commit = Some(id.clone());
            self.multi_selected.clear();
        }
        self.show_details_of(id, context);
        Ok(())
    }

    /// Reads the commit whose id begins with `id`, which the history does not list, in the background, and shows its details. When there is none, the message
    /// bar says so.
    ///
    /// # Errors
    ///
    /// Returns that there is no repository that can be used.
    fn find_unlisted_commit(&mut self, id: String, context: &Context<'_, Self>) -> Result<(), String> {
        let git = self.service.read(context);
        let top_folder = git.state().usable_snapshot()?.top_folder.clone();
        let (reader, guard) = (git.repository_reader(), git.reading_guard());
        let finding = context.background_spawn(async move {
            may_read(&guard, &top_folder)?;
            reader.find_commit(&top_folder, &id)
        });
        self.finding_commit = Some(context.spawn(async move |window: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let found = finding.await;
            let shown = window.update(task_context, |this, update_context| match found {
                Ok(commit) => {
                    let id = commit.id.clone();
                    this.unlisted_commit = Some(commit);
                    this.show_details_of(id, update_context);
                }
                Err(message) => this.service.update(update_context, |service, git_context| service.show_information(message, git_context)),
            });
            tracing::trace!(is_there = shown.is_ok(), "a commit that the history does not list was looked for");
        }));
        Ok(())
    }

    /// Shows the details of the commit with the whole id `id`.
    fn show_details_of(&mut self, id: String, context: &mut Context<'_, Self>) {
        if self.details_commit.as_deref() != Some(id.as_str()) {
            self.details_commit = Some(id);
            self.is_editing_message = false;
            self.edit_message_field = None;
            self.details_selected_file = None;
            self.details_collapsed.clear();
            self.details_files.clear();
            self.details_files_commit = None;
            self.message_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
            self.read_details_files(context);
        }
        context.notify();
    }

    /// Opens the details of the commit that is shown in a tab of their own (GITHISTORY-050).
    fn open_details_in_new_tab(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(commit) = self.details_commit_info().cloned() else { return Err("No commit's details are shown.".to_owned()) };
        open_commit_details_tab(&self.service, &self.documents, commit, context)
    }

    /// Returns the commit that a command acts on: the argument, the commit whose details are shown, or the selected one.
    fn target_commit(&self, arguments: &CommandArguments) -> Result<HistoryCommit, String> {
        let text = arguments
            .get("commit")
            .map(str::to_owned)
            .or_else(|| self.details_commit.clone())
            .or_else(|| self.selected_commit.clone())
            .ok_or_else(|| "No commit is selected.".to_owned())?;
        if let Some(shown) = self.details_commit_info().filter(|commit| commit.id == text) {
            return Ok(shown.clone());
        }
        let index = self.find_commit(&text).ok_or_else(|| format!("There is no commit {text} in the history."))?;
        self.commits.get(index).cloned().ok_or_else(|| format!("There is no commit {text} in the history."))
    }

    /// Starts editing the message of the newest commit in its details (GITHISTORY-051).
    fn edit_commit_message(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let commit = self.target_commit(arguments)?;
        if !self.is_newest_commit(context, &commit.id) {
            return Err("Only the message of the newest commit of the branch can be edited here.".to_owned());
        }
        if self.details_commit.as_deref() != Some(commit.id.as_str()) {
            self.details_commit = Some(commit.id.clone());
            self.details_files.clear();
            self.details_files_commit = None;
            self.message_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
            self.read_details_files(context);
        }
        self.is_editing_message = true;
        self.edited_message.clone_from(&commit.message);
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| TextField::with_several_lines(&commit.message, style, field_context));
        let edited_field = field.clone();
        let subscription = context.subscribe(&field, move |this: &mut Self, _, event: &TextFieldEvent, update_context: &mut Context<'_, Self>| {
            if matches!(event, TextFieldEvent::Changed) {
                edited_field.read(update_context).text().clone_into(&mut this.edited_message);
                update_context.notify();
            }
        });
        self.subscriptions.push(subscription);
        self.edit_message_field = Some(field);
        context.notify();
        Ok(())
    }

    /// Copies the whole id of a commit to the clipboard (GITHISTORY-050).
    fn copy_commit_id(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let commit = self.target_commit(arguments)?;
        context.write_to_clipboard(ClipboardItem::new_string(commit.id));
        Ok(())
    }

    /// Copies the whole details of a commit to the clipboard (GITHISTORY-050).
    fn copy_commit_details(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let commit = self.target_commit(arguments)?;
        let text =
            format!("Commit: {}\nAuthor: {} <{}>\nDate: {}\n\n{}", commit.id, commit.author.name, commit.author.email, commit.author_date, commit.message);
        context.write_to_clipboard(ClipboardItem::new_string(text));
        Ok(())
    }

    /// Opens the dialog that asks for the name and message of a new tag (GITHISTORY-060).
    fn show_new_tag_dialog(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let commit = self.target_commit(arguments)?.id;
        // The dialog is asked for first, so that one that may not open now leaves no form behind (OPTIONS-005).
        let dialog = open_new_tag_dialog(&context.entity(), context).map_err(|error| error.to_string())?;
        self.new_tag_form = Some(NewTagForm { commit, name: String::new(), message: String::new() });
        self.new_tag_dialog = dialog;
        context.notify();
        Ok(())
    }

    /// Closes the New Tag dialog without creating a tag (GITHISTORY-060).
    fn close_new_tag_dialog(&mut self, context: &mut Context<'_, Self>) {
        self.new_tag_form = None;
        if let Some(dialog) = self.new_tag_dialog.take() {
            dialog.close(context);
        }
        context.notify();
    }

    /// Creates the tag that the New Tag dialog holds (GITHISTORY-060).
    fn confirm_new_tag(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(form) = self.new_tag_form.clone() else { return Err("The New Tag dialog is not open.".to_owned()) };
        let tag = form.name.trim().to_owned();
        if tag.is_empty() {
            return Err("Type a name for the tag first.".to_owned());
        }
        self.close_new_tag_dialog(context);
        let mut arguments = CommandArguments::default().with("tag", tag).with("commit", form.commit);
        if !form.message.is_empty() {
            arguments = arguments.with("message", form.message);
        }
        let outcome = CommandDispatcher::run(NEW_TAG, &arguments, context);
        match outcome {
            CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
            CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => Err(message),
            CommandOutcome::Unknown => Err("The tag could not be created.".to_owned()),
        }
    }

    /// Opens the dialog that edits the message of the commits to squash (GITHISTORY-062).
    fn show_squash_dialog(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let mut commits = Vec::new();
        if let Some(text) = arguments.get("commits").filter(|text| !text.trim().is_empty()) {
            for part in text.split([',', ' ', '\n', '\r', '\t']) {
                let trimmed = part.trim();
                if !trimmed.is_empty() && !commits.contains(&trimmed.to_owned()) {
                    commits.push(trimmed.to_owned());
                }
            }
        } else {
            let mut selected: BTreeSet<String> = self.multi_selected.clone();
            if let Some(commit) = &self.selected_commit {
                selected.insert(commit.clone());
            }
            for commit in self.commits.iter().rev() {
                if selected.contains(&commit.id) {
                    commits.push(commit.id.clone());
                }
            }
        }
        if commits.len() < 2 {
            return Err("Select at least two commits to squash.".to_owned());
        }
        let mut resolved = Vec::with_capacity(commits.len());
        for text in &commits {
            let Some(index) = self.find_commit(text) else { return Err(format!("There is no commit {text} in the history.")) };
            if let Some(commit) = self.commits.get(index) {
                resolved.push(commit.id.clone());
            }
        }
        let ordered: Vec<String> = self.commits.iter().rev().filter(|commit| resolved.contains(&commit.id)).map(|commit| commit.id.clone()).collect();
        let message = self
            .commits
            .iter()
            .rev()
            .filter(|commit| ordered.contains(&commit.id))
            .map(|commit| commit.message.trim().to_owned())
            .collect::<Vec<_>>()
            .join("\n\n");
        // The dialog is asked for first, so that one that may not open now leaves no form behind (OPTIONS-005).
        let dialog = open_squash_dialog(&context.entity(), context).map_err(|error| error.to_string())?;
        self.squash_form = Some(SquashForm { commits: ordered, message });
        self.squash_dialog = dialog;
        context.notify();
        Ok(())
    }

    /// Closes the Squash Commits dialog without squashing (GITHISTORY-062).
    fn close_squash_dialog(&mut self, context: &mut Context<'_, Self>) {
        self.squash_form = None;
        if let Some(dialog) = self.squash_dialog.take() {
            dialog.close(context);
        }
        context.notify();
    }

    /// Starts the squash that the Squash Commits dialog holds (GITHISTORY-062).
    fn confirm_squash(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(form) = self.squash_form.clone() else { return Err("The Squash Commits dialog is not open.".to_owned()) };
        let message = form.message.trim().to_owned();
        if message.is_empty() {
            return Err("Type a message for the squashed commit first.".to_owned());
        }
        self.close_squash_dialog(context);
        let arguments = CommandArguments::default().with("commits", form.commits.join(",")).with("message", message);
        let outcome = CommandDispatcher::run(SQUASH_COMMITS, &arguments, context);
        match outcome {
            CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
            CommandOutcome::Failed { message: problem } | CommandOutcome::NotImplemented { message: problem } => Err(problem),
            CommandOutcome::Unknown => Err("The commits could not be squashed.".to_owned()),
        }
    }

    /// Shows the history of the file or folder that `arguments` names, or of the selected row of the Git Changes window (GITCHANGES-083). Either has to be
    /// a place that whoever runs the command may name (GITBASE-085).
    fn view_file_history(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let access = FileAccess::now(context);
        let relative = {
            let service = self.service.read(context);
            let places = NamedPlaces::new(service.state().usable_snapshot()?, &access);
            if let Some(text) = arguments.get("path") {
                repository_place(&places, text, false)?
            } else {
                let selected = service.selected_change_place().ok_or_else(|| "No changed file is selected.".to_owned())?;
                places.check(Some(&selected))?;
                selected
            }
        };
        self.pending_open = Some(PendingOpen::File(relative));
        self.open_window(&CommandArguments::default(), context)
    }

    /// Returns whether the command `id` can run now, for its buttons and rows (GITHISTORY-020).
    fn is_enabled_command(&self, id: CommandId, app: &App) -> bool {
        match id {
            GO_TO_CHILD => self.selected_commit.as_ref().is_some_and(|commit| self.child_of(commit).is_some()),
            GO_TO_PARENT => self.parent_index().is_some(),
            TOGGLE_UNSYNCED_ONLY => {
                self.toggled_branches.is_empty() && self.service.read(app).state().snapshot().is_some_and(|snapshot| snapshot.commit_counts.is_some())
            }
            CLEAR_TOGGLED_BRANCHES => !self.toggled_branches.is_empty(),
            _ => true,
        }
    }

    /// Returns the toolbar's items, left to right (GITHISTORY-020).
    fn toolbar_items(&self) -> Vec<ToolbarItem> {
        let button = |id: CommandId, icon_name: &'static str, tooltip: &str, is_checked: Option<bool>| {
            let mut button = ToolbarButton::new(id, icon_name, tooltip.to_owned());
            if let Some(is_checked) = is_checked {
                button = button.checked(is_checked);
            }
            ToolbarItem::Button(button)
        };
        vec![
            button(REFRESH, "refresh", "Refresh", None),
            ToolbarItem::Separator,
            button(GO_TO_CHILD, "go-to-child", "Go to Child (Alt+PgUp)", None),
            button(GO_TO_PARENT, "go-to-parent", "Go to Parent (Alt+PgDn)", None),
            ToolbarItem::Separator,
            button(TOGGLE_FIRST_PARENT, "first-parent", "Show First Parent Only", Some(self.first_parent_only)),
            button(TOGGLE_UNSYNCED_ONLY, "unsynced-only", "Show Outgoing / Incoming Only", Some(self.unsynced_only)),
            ToolbarItem::Separator,
            button(TOGGLE_LOCAL_BRANCH_LABELS, "branch", "Show Local Branches", Some(self.show_local_labels)),
            button(TOGGLE_REMOTE_BRANCH_LABELS, "branch-remote", "Show Remote Branches", Some(self.show_remote_labels)),
            button(TOGGLE_TAG_LABELS, "tag", "Show Tags", Some(self.show_tag_labels)),
            ToolbarItem::Separator,
            button(CLEAR_TOGGLED_BRANCHES, "clear-toggled-branches", "Clear Toggled Branches in History", None),
        ]
    }

    /// Returns the counts of the incoming and outgoing commits that the bands show (GITHISTORY-031).
    fn band_counts(&self, app: &App) -> (u64, u64) {
        if let Some(sets) = &self.sets {
            return (u64::try_from(sets.incoming.len()).unwrap_or(u64::MAX), u64::try_from(sets.outgoing.len()).unwrap_or(u64::MAX));
        }
        let snapshot = self.service.read(app).state().snapshot();
        let is_current = match &self.selected_row {
            BranchRowKind::Repository => true,
            BranchRowKind::LocalBranch(name) => snapshot.and_then(|snapshot| snapshot.branch.as_deref()) == Some(name.as_str()),
            BranchRowKind::RemoteBranch(_) | BranchRowKind::Tag(_) | BranchRowKind::Folder(_) | BranchRowKind::Tags => false,
        };
        if is_current {
            snapshot.and_then(|snapshot| snapshot.commit_counts).map_or((0, 0), |counts| (counts.incoming, counts.outgoing))
        } else {
            let outgoing = self.commits.iter().filter(|commit| commit.is_outgoing).count();
            let incoming = self.commits.iter().filter(|commit| commit.is_incoming).count();
            (u64::try_from(incoming).unwrap_or(u64::MAX), u64::try_from(outgoing).unwrap_or(u64::MAX))
        }
    }

    /// Returns the names that the line below the toolbar names, each with the id of the commit its link scrolls to (GITHISTORY-021).
    fn shown_names(&self, app: &App) -> Vec<(String, String)> {
        let mut names = Vec::new();
        let snapshot = self.service.read(app).state().snapshot().cloned();
        let base = match &self.selected_row {
            BranchRowKind::LocalBranch(name) => Some((name.clone(), self.refs.as_ref().and_then(|refs| refs.branch(name)).map(|branch| branch.commit.clone()))),
            BranchRowKind::RemoteBranch(name) => {
                Some((name.clone(), self.refs.as_ref().and_then(|refs| refs.branch(name)).map(|branch| branch.commit.clone())))
            }
            BranchRowKind::Tag(name) => Some((name.clone(), self.refs.as_ref().and_then(|refs| refs.tag(name)).map(|tag| tag.commit.clone()))),
            BranchRowKind::Repository | BranchRowKind::Folder(_) | BranchRowKind::Tags => snapshot.as_ref().map(|snapshot| {
                let name = snapshot.branch.clone().or_else(|| snapshot.commit.as_ref().map(|commit| short_id(commit))).unwrap_or_default();
                (name, snapshot.commit.clone())
            }),
        };
        if let Some((name, commit)) = base
            && !name.is_empty()
        {
            names.push((name, commit.unwrap_or_default()));
        }
        for branch in &self.toggled_branches {
            let commit = self.refs.as_ref().and_then(|refs| refs.branch(branch)).map_or_default(|known| known.commit.clone());
            names.push((branch.clone(), commit));
        }
        names
    }

    /// Returns the commands that a link of the band `kind` runs, with whether each can be used now (GITREMOTE-010, GITHISTORY-031).
    fn band_links(&self, app: &App, kind: BandKind) -> Vec<(&'static str, CommandId, bool)> {
        let service = self.service.read(app);
        let state = service.state();
        let snapshot = state.snapshot();
        let has_remote = snapshot.is_some_and(|snapshot| !snapshot.remotes.is_empty() && snapshot.ongoing_operation.is_none());
        let can_use = state.has_usable_repository() && has_remote;
        let follows_server_branch = snapshot.is_some_and(RepositorySnapshot::follows_server_branch);
        let has_branch = snapshot.is_some_and(|snapshot| snapshot.branch.is_some());
        let links: [(&'static str, CommandId, bool); 2] = match kind {
            BandKind::Incoming => [("Fetch", FETCH, can_use), ("Pull", PULL, can_use && follows_server_branch)],
            BandKind::Local => [("Push", PUSH, can_use && has_branch), ("Sync", SYNC, can_use && follows_server_branch)],
        };
        links.into_iter().map(|(label, command, is_enabled)| (label, command, is_enabled && CommandDispatcher::is_implemented(app, command))).collect()
    }

    /// Returns the `git.tags` state (GITHISTORY-091).
    fn tags_json(&self, part: StatePart, app: &App) -> serde_json::Value {
        let service = self.service.read(app);
        let tags = service.state().snapshot().map_or(&[][..], |snapshot| snapshot.tags.as_slice());
        let listed = tags.iter().skip(part.start());
        let list = part.read_items(listed.map(|tag| serde_json::json!({ "name": tag.name, "commit": tag.commit, "message": tag.message })));
        serde_json::json!({ "tags": list, "tagCount": tags.len(), "firstTag": part.start() })
    }

    /// Returns the `git.history` state, with the part of `commits` that `part` asks for (GITHISTORY-091).
    #[expect(clippy::too_many_lines, reason = "the state is one JSON document written in one place so that its parts and the drawing read the same names")]
    fn history_state(&self, part: StatePart, app: &App) -> serde_json::Value {
        let shown: Vec<usize> = self
            .rows
            .iter()
            .filter_map(|row| match row {
                HistoryRow::Commit(index) => Some(*index),
                HistoryRow::IncomingBand | HistoryRow::LocalBand => None,
            })
            .collect();
        let count = shown.len();
        let end = part.start().saturating_add(part.count());
        if end > count && self.has_more && !self.is_loading_history {
            let _is_sent = self.request_sender.try_send(WindowRequest::LoadMore).is_ok();
        }
        let asked_for = shown.iter().skip(part.start()).take(part.count());
        let commits = part.read_items(asked_for.filter_map(|index| self.commits.get(*index).map(|commit| (*index, commit))).map(|(index, commit)| {
            let labels: Vec<serde_json::Value> = self
                .labels_for(&commit.id)
                .iter()
                .map(|label| serde_json::json!({ "kind": label.kind.name(), "name": label.name, "tooltip": label.tooltip() }))
                .collect();
            let color = self.graph.get(index).map_or(0, |row| row.node_color);
            serde_json::json!({
                "id": commit.id,
                "parents": commit.parents,
                "labels": labels,
                "message": commit.message,
                "author": { "name": commit.author.name, "email": commit.author.email },
                "committer": { "name": commit.committer.name, "email": commit.committer.email },
                "date": commit.author_date,
                "committerDate": commit.committer_date,
                "isOutgoing": commit.is_outgoing,
                "isIncoming": commit.is_incoming,
                "isMerge": commit.is_merge(),
                "isSelected": self.selected_commit.as_deref() == Some(commit.id.as_str()),
                "isDetails": self.details_commit.as_deref() == Some(commit.id.as_str()),
                "graphColor": GRAPH_COLOR_NAMES.get(color).copied().unwrap_or("first"),
            })
        }));
        let (incoming, outgoing) = self.band_counts(app);
        let names = self.shown_names(app);
        let names_label = if names.len() > 1 { "Branches / Tags:" } else { "Branch / Tag:" };
        let link_state = |kind: BandKind| -> Vec<serde_json::Value> {
            if !self.toggled_branches.is_empty() {
                return Vec::new();
            }
            self.band_links(app, kind)
                .into_iter()
                .map(|(label, command, is_enabled)| {
                    serde_json::json!({
                        "label": label,
                        "command": command.as_str(),
                        "isImplemented": CommandDispatcher::is_implemented(app, command),
                        "isEnabled": is_enabled,
                    })
                })
                .collect()
        };
        let toolbar_items = self.toolbar_items();
        let bars = toolbar_state(&toolbar_items, app);
        let message = self.service.read(app).bar_message().map(BarMessage::to_json);
        let details = self.details_commit.as_ref().map(|commit| {
            serde_json::json!({
                "commit": commit,
                "shortId": short_id(commit),
                "isFullHeight": self.is_details_full_height,
                "isEditingMessage": self.is_editing_message,
                "editedMessage": self.edited_message,
                "canAmend": self.is_newest_commit(app, commit),
            })
        });
        let context_menu = match &self.context_target {
            Some(target) => {
                let rows = self.context_menu_rows(target, app);
                menu_rows_state(&rows, app)
            }
            None => serde_json::Value::Array(Vec::new()),
        };
        let context_menu = if context_menu.is_array() { context_menu } else { serde_json::Value::Array(Vec::new()) };
        let filter = self.active_filter.as_ref();
        serde_json::json!({
            "commits": commits,
            "commitCount": count,
            "firstCommit": part.start(),
            "hasMore": self.has_more,
            "isLoading": self.is_loading_refs || self.is_loading_history || self.is_loading_sets,
            "isLoadingMore": self.is_loading_history,
            "error": self.history_error.clone().or_else(|| self.refs_error.clone()),
            "title": self.title.to_string(),
            "selectedBranch": self.selected_row.key(),
            "selectedCommit": self.selected_commit,
            "selectedCommits": self.multi_selected.iter().collect::<Vec<_>>(),
            "toggledBranches": self.toggled_branches.iter().collect::<Vec<_>>(),
            "branchFilter": self.branch_filter,
            "expandedFolders": self.tree_view.expanded,
            "isLeftCollapsed": self.is_left_collapsed,
            "leftWidth": self.left_width,
            "filter": {
                "text": self.history_filter_input,
                "activeText": filter.map(|filter| filter.text.clone()),
                "field": filter.map_or("all", |filter| filter.field.name()),
                "isActive": self.is_filtering(),
                "earlier": self.earlier_filters.entries(),
            },
            "isFiltering": self.is_filtering(),
            "bands": {
                "incomingCount": incoming,
                "outgoingCount": outgoing,
                "isIncomingCollapsed": self.is_incoming_collapsed,
                "isLocalCollapsed": self.is_local_collapsed,
                "isSingleBand": !self.toggled_branches.is_empty(),
                "incomingLinks": link_state(BandKind::Incoming),
                "localLinks": link_state(BandKind::Local),
            },
            "names": {
                "label": names_label,
                "links": names.iter().map(|(name, commit)| serde_json::json!({ "name": name, "commit": commit })).collect::<Vec<_>>(),
            },
            "toolbar": bars,
            "filterHistory": {
                "text": self.history_filter_input,
                "isActive": self.is_filtering(),
                "earlier": self.earlier_filters.entries(),
                "isSearching": self.is_loading_history,
            },
            "details": details,
            "newTag": self.new_tag_form.as_ref().map(|form| serde_json::json!({ "commit": form.commit, "name": form.name, "message": form.message })),
            "squash": self.squash_form.as_ref().map(|form| serde_json::json!({ "commits": form.commits, "message": form.message })),
            "contextMenu": context_menu,
            "isContextMenuOpen": self.context_target.is_some(),
            "message": message,
            "isImplemented": true,
            "graphColors": GRAPH_COLOR_NAMES,
            "treeRows": self.branch_rows_json_with(app),
        })
    }

    /// Returns the branch tree's visible rows as state, with the counts that the snapshot knows.
    fn branch_rows_json_with(&self, app: &App) -> Vec<serde_json::Value> {
        let Some(refs) = self.refs.as_ref() else { return Vec::new() };
        let counts = self.current_counts(app);
        BranchTree::build(refs, &self.repository_name(), counts, &self.branch_filter, &self.tree_view)
            .rows
            .iter()
            .map(|row| {
                serde_json::json!({
                    "key": row.kind.key(),
                    "kind": row_kind_name(&row.kind),
                    "text": row.text,
                    "depth": row.depth,
                    "isSelected": row.kind == self.selected_row,
                    "isExpanded": row.expansion,
                    "isBold": row.is_bold,
                    "counts": row.counts,
                    "isToggled": matches!(&row.kind, BranchRowKind::LocalBranch(name) | BranchRowKind::RemoteBranch(name) if self.toggled_branches.contains(name)),
                })
            })
            .collect()
    }

    /// Returns the rows of the context menu of `target`, if it has one.
    fn context_menu_rows(&self, target: &ContextTarget, app: &App) -> Vec<MenuItem> {
        match target {
            ContextTarget::Branch(name) => {
                let Some(refs) = self.refs.as_ref() else { return Vec::new() };
                let Some(branch) = refs.branch(name) else { return Vec::new() };
                let current = refs.current_branch().map(|current_branch| current_branch.name.as_str());
                branch_context_menu(&branch.name, branch.is_current, branch.is_remote, branch.upstream.is_some(), current)
            }
            ContextTarget::Tag(name) => {
                self.refs.as_ref().and_then(|refs| refs.tag(name)).map_or_else(Vec::new, |tag| tag_context_menu(&tag.name, &tag.commit))
            }
            ContextTarget::RemoteFolder => remote_folder_context_menu(),
            ContextTarget::Commit(id) => {
                let Some(commit) = self.commits.iter().find(|commit| commit.id == *id) else { return Vec::new() };
                let mut selected: Vec<String> = self.multi_selected.iter().cloned().collect();
                if !selected.contains(id) {
                    selected.push(id.clone());
                }
                selected.sort_by_key(|known| self.commits.iter().position(|candidate| candidate.id == *known).map_or(usize::MAX, |index| usize::MAX - index));
                let is_head = self.selected_row_is_current_branch() && self.commits.first().is_some_and(|newest| newest.id == commit.id);
                commit_context_menu(&commit.id, is_head, commit.is_merge(), &selected)
            }
            ContextTarget::File(path) => {
                self.details_commit_info().map_or_else(Vec::new, |commit| commit_file_context_menu(&path.to_string_lossy(), &commit.id))
            }
            ContextTarget::DetailsMore => {
                self.details_commit_info().map_or_else(Vec::new, |commit| details_more_menu(&commit.id, self.is_newest_commit(app, &commit.id)))
            }
            ContextTarget::DetailsChanges => details_changes_menu(),
            ContextTarget::ResetLink => self.details_commit.as_ref().map_or_else(Vec::new, |commit| vec![reset_submenu(commit)]),
            ContextTarget::EarlierFilters => {
                if self.earlier_filters.is_empty() {
                    Vec::new()
                } else {
                    self.earlier_filters
                        .entries()
                        .iter()
                        .enumerate()
                        .map(|(index, text)| {
                            MenuItem::CommandRow(
                                MenuCommandRow::new(SET_HISTORY_FILTER)
                                    .with_own_label(text.clone())
                                    .with_argument("text", text)
                                    .with_argument("field", self.earlier_filters.field_of(index).name()),
                            )
                        })
                        .collect()
                }
            }
        }
    }

    /// Returns whether the history shows the current branch, whose newest commit can be amended or cherry-picked against.
    fn selected_row_is_current_branch(&self) -> bool {
        match &self.selected_row {
            BranchRowKind::Repository => true,
            BranchRowKind::LocalBranch(name) => self.refs.as_ref().is_some_and(|refs| refs.branch(name).is_some_and(|branch| branch.is_current)),
            BranchRowKind::RemoteBranch(_) | BranchRowKind::Tag(_) | BranchRowKind::Folder(_) | BranchRowKind::Tags => false,
        }
    }
}

/// Whether a selection of a commit adds to a multiple selection (GITHISTORY-060).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NotExtend {
    /// Selects only this commit.
    No,
    /// Adds the commit to the multiple selection or takes it out.
    Toggle,
}

/// The kind of a band of the history (GITHISTORY-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BandKind {
    /// The commits the server has that the shown branches do not.
    Incoming,
    /// The commits of the shown branches.
    Local,
}

/// Copies the argument `name` of `arguments` into `slot`, when it is there.
fn text_into(slot: &mut String, arguments: &CommandArguments, name: &str) {
    if let Some(text) = arguments.get(name) {
        slot.clear();
        slot.push_str(text);
    }
}

/// Registers the Git Repository window: its commands, its enablements and the states `git.history`, `git.branches`, `git.tags` and `git.commit-files`
/// (GITHISTORY-001, GITHISTORY-090, GITHISTORY-091). It does not keep `service` alive.
///
/// # Errors
///
/// Returns the identifier of a command that is registered twice.
pub fn register_git_repository_window(app: &mut App, service: &Entity<GitService>) -> Result<Entity<GitRepositoryWindow>, rustide_commands::CommandError> {
    let documents = service.read(app).documents_well();
    let window = app.new(|context| GitRepositoryWindow::new(service, &documents, context));
    let registered = window.downgrade();
    service.update(app, |git, context| {
        git.git_repository_window = Some(registered);
        git.refresh_branches(context);
    });
    for command in window_commands() {
        let id = command.id;
        let entity = window.clone();
        let handler: CommandHandler = Rc::new(move |arguments, handler_app| entity.update(handler_app, |this, context| this.command(id, arguments, context)));
        CommandDispatcher::register(app, command, Some(handler))?;
    }
    register_command_states(app, &window);
    register_history_states(app, &window);
    Ok(window)
}

/// Registers the enablements of the window's commands that can be disabled (GITHISTORY-020, GITHISTORY-015).
fn register_command_states(app: &mut App, window: &Entity<GitRepositoryWindow>) {
    for id in [GO_TO_CHILD, GO_TO_PARENT, TOGGLE_UNSYNCED_ONLY, CLEAR_TOGGLED_BRANCHES] {
        let shown = window.downgrade();
        let enablement =
            Rc::new(move |enabled_app: &App| shown.upgrade().is_some_and(|upgraded| upgraded.read(enabled_app).is_enabled_command(id, enabled_app)));
        CommandDispatcher::set_enablement(app, id, enablement);
    }
}

/// Registers the long states of the Git Repository window (GITHISTORY-091, GITBRANCH-071).
fn register_history_states(app: &mut App, window: &Entity<GitRepositoryWindow>) {
    let history_window = window.downgrade();
    let history = StateRegistry::register_long(
        app,
        HISTORY_STATE,
        "The Git Repository window: its commits as shown, from firstCommit on out of commitCount, each with its id, parents, labels, message, author, committer, date, whether it is outgoing or incoming and whether it is selected; whether the repository has more commits than were read so far; the selected branch, commit and commit details; the branches toggled, the filters, the toolbar, the bands with their links, the names shown as links, the context menu and the message bar.",
        Rc::new(move |reader_app: &App, part: StatePart| {
            history_window.upgrade().map_or_else(
                || serde_json::json!({ "commits": [], "commitCount": 0, "firstCommit": part.start() }),
                |shown| shown.read(reader_app).history_state(part, reader_app),
            )
        }),
    );
    if let Err(id) = history {
        tracing::warn!(id, "the state git.history is already registered");
    }
    let tags_window = window.downgrade();
    let tags = StateRegistry::register_long(
        app,
        "git.tags",
        "The tags of the repository: each with its name, the commit it points at and the first line of its message; from firstTag on out of tagCount.",
        Rc::new(move |reader_app: &App, part: StatePart| {
            tags_window.upgrade().map_or_else(
                || serde_json::json!({ "tags": [], "tagCount": 0, "firstTag": part.start() }),
                |shown| shown.read(reader_app).tags_json(part, reader_app),
            )
        }),
    );
    if let Err(id) = tags {
        tracing::warn!(id, "the state git.tags is already registered");
    }
}

impl GitRepositoryWindow {
    /// Opens the popup `target` with `items` at `origin` (GITHISTORY-013, GITHISTORY-060).
    fn open_popup(&mut self, target: ContextTarget, items: Vec<MenuItem>, origin: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        if items.is_empty() {
            return;
        }
        let popup = context.new(|popup_context| MenuPopup::new(items, origin, window, popup_context));
        let subscription = context.subscribe(&popup, move |this, _, event: &MenuPopupEvent, context| {
            if matches!(event, MenuPopupEvent::Dismissed) {
                this.popup_dismissed(context);
            }
        });
        self.context_target = Some(target);
        self.popup = Some(OpenPopup { popup, _subscription: subscription });
        context.notify();
    }

    /// Notes that the popup was closed.
    fn popup_dismissed(&mut self, context: &mut Context<'_, Self>) {
        self.popup = None;
        self.context_target = None;
        self.pending_context_position = None;
        self.pending_context_target = None;
        if self.context_tree_row.take().is_some() {
            self.sync_tree(context);
        }
        context.notify();
    }

    /// Opens the context menu that the right click or the keyboard asked for at the next drawing (GITHISTORY-013, GITHISTORY-060).
    fn open_pending_context_menu(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(position) = self.pending_context_position.take() else { return };
        let Some(target) = self.pending_context_target.take() else { return };
        let items = self.context_menu_rows(&target, context);
        if items.is_empty() {
            return;
        }
        self.open_popup(target, items, position, window, context);
    }

    /// Returns the message bar, when there is a message (GITBASE-034).
    #[expect(clippy::too_many_lines, reason = "the bar's glyph, text, commit link, action link and close button are built in one row")]
    fn render_message_bar(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Option<AnyElement> {
        let bar = self.service.read(context).bar_message()?.clone();
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let pad = to_pixels(metrics.git_changes_message_bar_padding);
        let gap = to_pixels(metrics.git_changes_message_bar_gap);
        let glyph = if bar.is_warning() { "warning" } else { "message" };
        let mut element = div()
            .debug_selector(|| "git-history-message-bar".to_owned())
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
        if let Some(commit) = bar.commit_link().filter(|_| bar.text().starts_with("Commit ")) {
            let short = short_id(commit);
            let text = bar.text().to_owned();
            let rest = text.strip_prefix("Commit ").unwrap_or_default().to_owned();
            let after = rest.strip_prefix(short.as_str()).unwrap_or_default().to_owned();
            let before = "Commit ".to_owned();
            let is_implemented = CommandDispatcher::is_implemented(context, OPEN_GIT_REPOSITORY);
            let link_color = if is_implemented { colors.link_text } else { colors.not_implemented_text };
            let arguments = CommandArguments::default().with("commit", commit.to_owned());
            let click = context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
                run_command_later(click_context, OPEN_GIT_REPOSITORY, arguments.clone());
            });
            element = element.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .child(before)
                    .child(
                        div()
                            .id("git-history-message-bar-commit")
                            .debug_selector(|| "git-history-message-bar-commit".to_owned())
                            .cursor_pointer()
                            .text_color(to_color(link_color))
                            .underline()
                            .child(short)
                            .on_click(click),
                    )
                    .child(after),
            );
        } else {
            element = element.child(div().flex_1().min_w_0().whitespace_normal().child(bar.text().to_owned()));
        }
        if let Some(action) = bar.action() {
            let command = action.command;
            let arguments = action.arguments.clone();
            let click = context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
                run_command_later(click_context, command, arguments.clone());
            });
            element = element.child(
                div()
                    .id("git-history-message-bar-action")
                    .debug_selector(|| "git-history-message-bar-action".to_owned())
                    .flex_none()
                    .cursor_pointer()
                    .text_color(to_color(colors.link_text))
                    .underline()
                    .child(action.label)
                    .on_click(click),
            );
        }
        let close = div()
            .id("git-history-message-bar-close")
            .debug_selector(|| "git-history-message-bar-close".to_owned())
            .flex_none()
            .child(icon("close", window))
            .on_click(context.listener(|_: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
                run_command_later(click_context, CLOSE_MESSAGE, CommandArguments::default());
            }));
        Some(element.child(close).into_any_element())
    }

    /// Returns what the window shows when there is no usable repository (GITHISTORY-001, GITBASE-004).
    fn render_notice(state: &RepositoryState, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let (text, link) = match state {
            RepositoryState::NoSolution => ("Open a solution to see its Git history.".to_owned(), None),
            RepositoryState::Reading => ("Reading the repository...".to_owned(), None),
            RepositoryState::NotRead => ("The Git repository has not been read yet.".to_owned(), Some(("Refresh", "git.refresh"))),
            RepositoryState::Read { reading, .. } => match reading {
                RepositoryReading::Ready(_) => (String::new(), None),
                RepositoryReading::NoRepository => ("This solution is not in a Git repository.".to_owned(), None),
                RepositoryReading::GitNotFound => {
                    ("Git was not found on this computer. Install it, then choose Try Again.".to_owned(), Some(("Try Again", "git.refresh")))
                }
                RepositoryReading::GitTooOld { installed, needed } => {
                    (format!("Rustide needs Git {needed} or later. This computer has {installed}."), Some(("Try Again", "git.refresh")))
                }
                RepositoryReading::Unreadable { message } => {
                    (format!("The repository could not be read.\n{}", message.as_str()), Some(("Try Again", "git.refresh")))
                }
            },
        };
        let mut notice_body = div()
            .debug_selector(|| "git-history-notice".to_owned())
            .flex()
            .flex_col()
            .items_start()
            .p(to_pixels(theme.metrics.git_changes_side_inset))
            .text_color(to_color(theme.colors.text_primary))
            .child(div().whitespace_normal().child(text));
        if let Some((label, command)) = link {
            let id = CommandId::new(command);
            let is_implemented = CommandDispatcher::is_implemented(context, id);
            let color = if is_implemented { theme.colors.link_text } else { theme.colors.not_implemented_text };
            let mut link_element = div()
                .id("git-history-notice-link")
                .debug_selector(|| "git-history-notice-link".to_owned())
                .mt(to_pixels(theme.metrics.git_changes_commit_gap))
                .text_color(to_color(color));
            if is_implemented {
                link_element = link_element.cursor_pointer().hover(gpui::Styled::underline);
            }
            notice_body = notice_body.child(link_element.child(label).on_click(context.listener(
                move |_: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
                    run_command_later(click_context, id, CommandArguments::default());
                },
            )));
        }
        notice_body.into_any_element()
    }

    /// Returns the collapsed strip of the branches part at the left (GITHISTORY-003).
    fn render_collapsed_left(theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let expand = div()
            .id("git-expand-branches")
            .debug_selector(|| "git-expand-branches".to_owned())
            .flex_none()
            .size(to_pixels(metrics.git_history_row_height))
            .flex()
            .items_center()
            .justify_center()
            .text_color(to_color(colors.git_history_tree_text))
            .child(">")
            .on_click(context.listener(|_: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
                run_command_later(click_context, TOGGLE_BRANCHES_PANE, CommandArguments::default());
            }));
        div()
            .debug_selector(|| "git-branches-collapsed".to_owned())
            .flex_none()
            .w(to_pixels(metrics.git_history_collapsed_width))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(to_pixels(metrics.git_history_gap_medium))
            .pt(to_pixels(metrics.git_history_gap_small))
            .child(expand)
            .child(icon("branch", window))
            .into_any_element()
    }

    /// Returns the branches part at the left: the repository, the filter box, the header and the tree (GITHISTORY-010 to GITHISTORY-016).
    #[expect(clippy::too_many_lines, reason = "the pane's header, filter box and tree are built top to bottom in one place")]
    fn render_left(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let snapshot = self.service.read(context).state().snapshot().cloned();
        let repository_name = snapshot.as_ref().map_or_else(
            || "Git Repository".to_owned(),
            |snapshot| {
                snapshot.top_folder.file_name().map_or_else(|| snapshot.top_folder.to_string_lossy().into_owned(), |name| name.to_string_lossy().into_owned())
            },
        );
        let branch_name = snapshot.as_ref().and_then(|snapshot| snapshot.branch.clone().or_else(|| snapshot.commit.as_ref().map(|commit| short_id(commit))));
        let mut title = div().flex().flex_row().items_center().min_w_0().gap(to_pixels(metrics.git_history_gap_small)).child(icon("repository", window)).child(
            div().debug_selector(|| "git-branches-repository".to_owned()).min_w_0().truncate().font_weight(FontWeight::BOLD).child(match &branch_name {
                Some(branch) => format!("{repository_name} ({branch})"),
                None => repository_name,
            }),
        );
        let collapse = div()
            .id("git-collapse-branches")
            .debug_selector(|| "git-collapse-branches".to_owned())
            .flex_none()
            .ml_auto()
            .px(to_pixels(metrics.git_history_gap_tight))
            .text_color(to_color(colors.git_history_tree_text))
            .child("<")
            .on_click(context.listener(|_: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
                run_command_later(click_context, TOGGLE_BRANCHES_PANE, CommandArguments::default());
            }));
        title = title.child(collapse);
        let header_row = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(to_pixels(metrics.git_history_box_height))
            .pl(to_pixels(metrics.git_history_left_inset))
            .child(title);
        // The filter box.
        let filter_focus = self.branch_filter_field.read(context).focus_handle(context);
        let shows_placeholder = self.branch_filter_field.read(context).text().is_empty();
        let filter_box = div()
            .debug_selector(|| "git-branch-filter".to_owned())
            .relative()
            .flex_none()
            .ml(to_pixels(metrics.git_history_left_inset))
            .mt(to_pixels(metrics.git_history_left_inset))
            .w(to_pixels(metrics.git_history_branch_filter_width))
            .h(to_pixels(metrics.git_history_box_height))
            .bg(to_color(colors.git_box_fill))
            .border_1()
            .border_color(to_color(colors.git_box_border))
            .child(
                div()
                    .size_full()
                    .pl(to_pixels(metrics.git_changes_filter_text_inset))
                    .pr(px(metrics.git_changes_filter_glyph_size.get() + metrics.git_changes_filter_glyph_right.get() + 4.0))
                    .flex()
                    .items_center()
                    .text_color(to_color(colors.git_box_text))
                    .track_focus(&filter_focus)
                    .child(self.branch_filter_field.clone()),
            )
            .children(shows_placeholder.then(|| {
                div()
                    .debug_selector(|| "git-branch-filter-placeholder".to_owned())
                    .absolute()
                    .left(to_pixels(metrics.git_changes_filter_text_inset))
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .text_color(to_color(colors.git_box_placeholder))
                    .child("Filter")
            }))
            .child(
                div()
                    .absolute()
                    .right(to_pixels(metrics.git_changes_filter_glyph_right))
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .child(icon("search", window)),
            );
        // The header "Branches / Tags" with its chevron.
        let tree_collapsed = self.tree_view.expanded.get("repository").is_some_and(|expanded| !expanded);
        let chevron_name = if tree_collapsed { "chevron-collapsed" } else { "chevron-expanded" };
        let tree_header = div()
            .id("git-branches-header")
            .debug_selector(|| "git-branches-header".to_owned())
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .h(to_pixels(metrics.git_history_row_height))
            .ml(to_pixels(metrics.git_history_gap_small))
            .mt(to_pixels(metrics.git_history_gap_small))
            .text_color(to_color(colors.git_history_tree_text))
            .child(icon(chevron_name, window))
            .child(div().ml(to_pixels(metrics.git_history_gap_tight)).child("Branches / Tags"))
            .on_click(context.listener(|this: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
                this.tree_view.toggle("repository");
                this.sync_tree(click_context);
                click_context.notify();
            }));
        let mut left = div()
            .debug_selector(|| "git-branches-pane".to_owned())
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .h_full()
            .w(px(self.left_width))
            .pr(to_pixels(metrics.git_history_left_inset))
            .overflow_hidden()
            .child(header_row)
            .child(filter_box)
            .child(tree_header);
        if !tree_collapsed {
            let tree_box = div()
                .debug_selector(|| "git-branches-tree".to_owned())
                .relative()
                .flex_1()
                .min_h_0()
                .ml(to_pixels(metrics.git_history_tree_left))
                .mt(to_pixels(metrics.git_history_gap_small))
                .w(px((self.left_width - metrics.git_history_tree_left.get() - metrics.git_history_left_inset.get()).max(40.0)))
                .border_1()
                .border_color(to_color(colors.git_box_border))
                .track_focus(&self.tree_focus)
                .on_mouse_down(
                    MouseButton::Left,
                    context.listener(|this: &mut Self, _: &MouseDownEvent, focus_window: &mut Window, click_context: &mut Context<'_, Self>| {
                        focus_window.focus(&this.tree_focus, click_context);
                    }),
                )
                .child(self.tree.clone());
            left = left.child(tree_box);
        }
        left.into_any_element()
    }

    /// Returns the toolbar: the buttons and the Filter History box at the right (GITHISTORY-020, GITHISTORY-022).
    #[expect(clippy::too_many_lines, reason = "the toolbar's buttons, filter box and arrow are built in one row")]
    fn render_toolbar(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let buttons = div().flex().flex_row().items_center().gap(to_pixels(metrics.git_history_toolbar_gap)).children(self.toolbar_items());
        let filter_focus = self.history_filter_field.read(context).focus_handle(context);
        let shows_placeholder = self.history_filter_field.read(context).text().is_empty();
        let is_active = self.is_filtering();
        let glyph = if is_active { "close" } else { "search" };
        let glyph_selector = if is_active { "git-filter-history-cross" } else { "git-filter-history-magnifier" };
        let glyph_click = context.listener(move |this: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
            if this.is_filtering() {
                run_set_filter(click_context, "");
            } else {
                let text = this.history_filter_field.read(click_context).text().to_owned();
                if !text.trim().is_empty() {
                    run_command_later(click_context, SET_HISTORY_FILTER, CommandArguments::default().with("text", text));
                }
            }
        });
        let arrow_bounds = ToolbarButtonBounds::default();
        let arrow_bounds_for_click = Rc::clone(&arrow_bounds);
        let window_for_arrow = context.weak_entity();
        let arrow_click = move |_: &ClickEvent, arrow_window: &mut Window, arrow_app: &mut App| {
            let origin = arrow_bounds_for_click.get().map_or_else(|| gpui::point(px(0.0), px(0.0)), |bounds| gpui::point(bounds.left(), bounds.bottom()));
            if let Some(open_window) = window_for_arrow.upgrade() {
                open_window.update(arrow_app, |this, update_context| {
                    this.open_popup(
                        ContextTarget::EarlierFilters,
                        this.context_menu_rows(&ContextTarget::EarlierFilters, update_context),
                        origin,
                        arrow_window,
                        update_context,
                    );
                });
            }
        };
        let arrow_cell = Rc::clone(&arrow_bounds);
        let arrow = div()
            .id("git-filter-history-arrow")
            .debug_selector(|| "git-filter-history-arrow".to_owned())
            .absolute()
            .right(to_pixels(metrics.git_history_gap_tight))
            .top_0()
            .bottom_0()
            .w(to_pixels(metrics.git_history_filter_icon_box))
            .flex()
            .items_center()
            .justify_center()
            .child(icon("dropdown-arrow", window))
            .child(canvas(move |bounds, _, _| arrow_cell.set(Some(bounds)), |_, (), _, _| {}).absolute().top_0().left_0().size_full())
            .on_click(arrow_click);
        let filter_box = div()
            .id("git-filter-history")
            .debug_selector(|| "git-filter-history".to_owned())
            .relative()
            .flex_none()
            .ml_auto()
            .w(to_pixels(metrics.git_history_filter_width))
            .h(to_pixels(metrics.git_history_filter_height))
            .bg(to_color(colors.git_filter_history_fill))
            .border_1()
            .border_color(to_color(colors.git_filter_history_border))
            .text_color(to_color(colors.git_filter_history_text))
            .child(
                div()
                    .size_full()
                    .pl(to_pixels(metrics.git_changes_filter_text_inset))
                    .pr(to_pixels(metrics.git_history_filter_text_right))
                    .flex()
                    .items_center()
                    .track_focus(&filter_focus)
                    .child(self.history_filter_field.clone()),
            )
            .children(shows_placeholder.then(|| {
                div()
                    .debug_selector(|| "git-filter-history-placeholder".to_owned())
                    .absolute()
                    .left(to_pixels(metrics.git_changes_filter_text_inset))
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .text_color(to_color(colors.git_filter_history_text))
                    .child("Filter History")
            }))
            .child(
                div()
                    .id(ElementId::Name(glyph_selector.into()))
                    .debug_selector(move || glyph_selector.to_owned())
                    .absolute()
                    .right(to_pixels(metrics.git_history_filter_icon_right))
                    .top_0()
                    .bottom_0()
                    .w(to_pixels(metrics.git_history_filter_icon_box))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(glyph, window))
                    .on_click(glyph_click),
            )
            .child(arrow);
        div()
            .debug_selector(|| "git-history-toolbar".to_owned())
            .relative()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .h(to_pixels(metrics.git_history_toolbar_height))
            .pr(to_pixels(metrics.git_history_left_inset))
            .gap(to_pixels(metrics.git_history_gap_tight))
            .child(buttons)
            .child(filter_box)
            .into_any_element()
    }

    /// Returns the line with the names of the branches and tags shown, as links (GITHISTORY-021).
    fn render_names_line(&self, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let names = self.shown_names(context);
        let label = if names.len() > 1 { "Branches / Tags:" } else { "Branch / Tag:" };
        let mut line = div()
            .debug_selector(|| "git-history-names".to_owned())
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .flex_wrap()
            .gap(to_pixels(metrics.git_history_gap_small))
            .h(to_pixels(metrics.git_history_row_height))
            .pl(to_pixels(metrics.git_history_row_inset))
            .text_color(to_color(colors.text_secondary))
            .child(div().debug_selector(|| "git-history-names-label".to_owned()).flex_none().child(label));
        for (index, (name, commit)) in names.into_iter().enumerate() {
            if index > 0 {
                line = line.child(div().text_color(to_color(colors.git_history_link_separator)).child("|"));
            }
            let arguments = CommandArguments::default().with("commit", commit);
            let click = context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
                run_command_later(click_context, SELECT_COMMIT, arguments.clone());
            });
            line = line.child(
                div()
                    .id(ElementId::Name(format!("git-history-name-{index}").into()))
                    .debug_selector(move || format!("git-history-name-{index}"))
                    .flex_none()
                    .cursor_pointer()
                    .text_color(to_color(colors.link_text))
                    .hover(gpui::Styled::underline)
                    .child(name)
                    .on_click(click),
            );
        }
        let underline = div()
            .flex_none()
            .ml(to_pixels(metrics.git_history_row_inset))
            .h(px(metrics.git_history_names_line.get()))
            .bg(to_color(colors.git_history_heading_line));
        div().flex_none().flex().flex_col().pt(to_pixels(metrics.git_history_gap_small)).child(line).child(underline).into_any_element()
    }

    /// Returns the row of column headings of the history (GITHISTORY-030).
    fn render_headings(theme: &Theme) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let heading = |text: &'static str, width: Option<f32>| {
            let mut cell = div().flex_none().h_full().flex().items_center().min_w_0().truncate().child(text);
            cell = match width {
                Some(width) => cell.w(px(width)),
                None => cell.flex_1(),
            };
            cell
        };
        div()
            .debug_selector(|| "git-history-headings".to_owned())
            .flex_none()
            .w_full()
            .h(to_pixels(metrics.git_history_headings_height))
            .flex()
            .flex_row()
            .items_center()
            .pl(to_pixels(metrics.git_history_labels_offset))
            .border_t_1()
            .border_color(to_color(colors.git_history_heading_line))
            .text_color(to_color(colors.git_history_heading_text))
            .child(heading("Branch / Tag", Some(177.0)))
            .child(heading("Graph", Some(51.0)))
            .child(heading("", Some(25.0)))
            .child(heading("Message", None))
            .child(heading("Author", Some(metrics.git_history_author_width.get())))
            .child(heading("Date", Some(metrics.git_history_date_width.get())))
            .child(heading("ID", Some(metrics.git_history_id_width.get())))
            .into_any_element()
    }

    /// Returns the row `row_index` of the history list (GITHISTORY-031 to GITHISTORY-035).
    #[expect(
        clippy::too_many_lines,
        reason = "a history row's band or commit parts are laid out left to right in one place, with their click and context handlers"
    )]
    fn render_history_row(&self, row_index: usize, window: &mut Window, app: &App, entity: &Entity<Self>) -> AnyElement {
        let theme = ActiveTheme::of(app);
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let row_height = metrics.git_history_row_height.get();
        let Some(row) = self.rows.get(row_index).copied() else {
            return div().h(px(row_height)).into_any_element();
        };
        match row {
            HistoryRow::IncomingBand | HistoryRow::LocalBand => {
                let kind = if matches!(row, HistoryRow::IncomingBand) { BandKind::Incoming } else { BandKind::Local };
                let (incoming, outgoing) = self.band_counts(app);
                let is_collapsed = if matches!(kind, BandKind::Incoming) { self.is_incoming_collapsed } else { self.is_local_collapsed };
                let name = match kind {
                    BandKind::Incoming => format!("Incoming ({incoming})"),
                    BandKind::Local if self.toggled_branches.is_empty() => format!("Local History ({outgoing} Outgoing)"),
                    BandKind::Local => "Local History".to_owned(),
                };
                let chevron = if is_collapsed { "chevron-collapsed" } else { "chevron-expanded" };
                let band_argument = if matches!(kind, BandKind::Incoming) { "incoming" } else { "local" };
                let chevron_click = move |_event: &ClickEvent, _window: &mut Window, click_app: &mut App| {
                    let arguments = CommandArguments::default().with("band", band_argument);
                    let outcome = CommandDispatcher::run(TOGGLE_HISTORY_BAND, &arguments, click_app);
                    tracing::debug!(?outcome, "history band toggled");
                };
                let mut band = div()
                    .id(ElementId::Name(format!("git-history-band-{row_index}").into()))
                    .debug_selector({
                        let selector =
                            if matches!(kind, BandKind::Incoming) { "git-history-band-incoming".to_owned() } else { "git-history-band-local".to_owned() };
                        move || selector
                    })
                    .relative()
                    .h(px(row_height))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(to_pixels(metrics.git_history_gap_medium))
                    .pl(to_pixels(metrics.git_history_row_inset))
                    .child(div().absolute().left_0().right_0().top_0().h(to_pixels(metrics.git_history_band_height)).bg(to_color(colors.git_history_band)))
                    .child(
                        div()
                            .id(ElementId::Name(format!("git-history-band-chevron-{row_index}").into()))
                            .debug_selector({
                                let selector =
                                    if matches!(kind, BandKind::Incoming) { "git-history-band-incoming-chevron" } else { "git-history-band-local-chevron" }
                                        .to_owned();
                                move || selector
                            })
                            .relative()
                            .flex_none()
                            .flex()
                            .items_center()
                            .child(icon(chevron, window))
                            .on_click(chevron_click),
                    )
                    .child(div().relative().flex_none().text_color(to_color(colors.git_history_band_name)).child(name));
                if self.toggled_branches.is_empty() {
                    let links = self.band_links(app, kind);
                    for (index, (label, command, is_enabled)) in links.into_iter().enumerate() {
                        if index > 0 {
                            band = band.child(div().relative().text_color(to_color(colors.git_history_link_separator)).child("|"));
                        }
                        let is_implemented = CommandDispatcher::is_implemented(app, command);
                        let color = if is_implemented && is_enabled {
                            colors.link_text
                        } else if is_implemented {
                            colors.link_disabled_text
                        } else {
                            colors.not_implemented_text
                        };
                        let mut link = div()
                            .id(ElementId::Name(format!("git-history-band-link-{command}").into()))
                            .debug_selector({
                                let selector = format!("git-history-band-link-{command}");
                                move || selector
                            })
                            .relative()
                            .flex_none()
                            .text_color(to_color(color))
                            .child(label);
                        if is_implemented && is_enabled {
                            link = link.cursor_pointer().hover(gpui::Styled::underline).on_click(move |_: &ClickEvent, _: &mut Window, click_app: &mut App| {
                                let outcome = CommandDispatcher::run(command, &CommandArguments::default(), click_app);
                                tracing::debug!(?command, ?outcome, "history band link");
                            });
                        }
                        band = band.child(link);
                    }
                }
                band.into_any_element()
            }
            HistoryRow::Commit(commit_index) => {
                let Some(commit) = self.commits.get(commit_index) else {
                    return div().h(px(row_height)).into_any_element();
                };
                let is_selected = self.selected_commit.as_deref() == Some(commit.id.as_str());
                let labels = self.labels_for(&commit.id);
                let graph_row = self.graph.get(commit_index);
                let selector = format!("git-history-row-{row_index}");
                let graph_column = if self.is_filtering() {
                    None
                } else {
                    let lane_count = graph_row.map_or(1, |lanes| lanes.lane_count);
                    let graph_width = (f32::from(u16::try_from(lane_count).unwrap_or(u16::MAX)) * metrics.git_history_graph_lane.get()
                        + metrics.git_history_gap_medium.get())
                    .max(metrics.git_history_graph_width.get());
                    let graph = self.render_graph_canvas(commit_index, is_selected, graph_width, row_height, &theme);
                    let graph_selector = format!("{selector}-graph");
                    Some(div().debug_selector(move || graph_selector).flex_none().w(px(graph_width)).h_full().child(graph).into_any_element())
                };
                let _selector_for_bg = selector.clone();
                let is_outgoing = commit.is_outgoing;
                let arrow_width = metrics.git_history_arrow_width.get();
                let arrow = if is_outgoing {
                    let color = to_color(colors.git_history_outgoing_arrow);
                    let arrow_metrics = metrics.clone();
                    canvas(move |_, _, _| (), move |bounds, (), paint_window, _| paint_up_arrow(bounds, color, &arrow_metrics, paint_window))
                        .size_full()
                        .into_any_element()
                } else {
                    div().size_full().into_any_element()
                };
                let row_selector_outer = selector.clone();
                let id_click = commit.id.clone();
                let id_click_2 = commit.id.clone();
                let entity_for_context = entity.clone();
                let labels_element =
                    render_labels(&labels, graph_row.map_or(0, |lanes| lanes.node_color), metrics.git_history_labels_width.get(), &theme, window);
                let message = commit.subject().to_owned();
                let message_color = if message.is_empty() { colors.not_implemented_text } else { colors.git_history_message_text };
                let author_picture = self.author_picture(&commit.author, app);
                let author_cell = render_author(&commit.author, author_picture.as_ref(), &theme);
                let date = commit.author_date.clone();
                let short = commit.short_id();
                let tooltip_text = commit_tooltip(commit, self.top_folder(app).as_deref());
                let tooltip_bounds = ToolbarButtonBounds::default();
                let tooltip_bounds_recorder = Rc::clone(&tooltip_bounds);
                let tooltip_bounds_attach = Rc::clone(&tooltip_bounds);
                let labels_selector = format!("{selector}-labels");
                let message_selector = format!("{selector}-message");
                let arrow_selector = format!("{selector}-arrow");
                let author_selector = format!("{selector}-author");
                let date_selector = format!("{selector}-date");
                let id_selector = format!("{selector}-id");
                let message_empty = message.is_empty();
                let _commit_for_left = commit.id.clone();
                let _commit_for_right = commit.id.clone();
                div()
                    .id(ElementId::Name(row_selector_outer.clone().into()))
                    .debug_selector({
                        let outer = row_selector_outer;
                        move || outer
                    })
                    .relative()
                    .h(px(row_height))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .overflow_hidden()
                    .pl(to_pixels(metrics.git_history_labels_offset))
                    .when(is_selected, |selected| selected.bg(to_color(colors.git_history_selected_fill)))
                    .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, click_app| {
                        let command = if event.click_count >= 2 {
                            SHOW_COMMIT_DETAILS
                        } else if event.modifiers.control {
                            SELECT_COMMIT_WITH_CTRL
                        } else {
                            SELECT_COMMIT
                        };
                        let arguments = CommandArguments::default().with("commit", id_click.clone());
                        let outcome = CommandDispatcher::run(command, &arguments, click_app);
                        tracing::debug!(?command, ?outcome, "history row clicked");
                    })
                    .on_mouse_down(MouseButton::Right, move |event: &MouseDownEvent, _, click_app| {
                        entity_for_context.update(click_app, |this, update_context| {
                            if !this.multi_selected.contains(&id_click_2) {
                                this.select_commit_id(&id_click_2, update_context);
                            }
                            this.pending_context_position = Some(event.position);
                            this.pending_context_target = Some(ContextTarget::Commit(id_click_2.clone()));
                            update_context.notify();
                        });
                    })
                    .child(canvas(move |bounds, _, _| tooltip_bounds_recorder.set(Some(bounds)), |_, (), _, _| {}).absolute().top_0().left_0().size_full())
                    .child(
                        div()
                            .debug_selector(move || labels_selector)
                            .flex_none()
                            .w(to_pixels(metrics.git_history_labels_width))
                            .h_full()
                            .overflow_hidden()
                            .child(labels_element),
                    )
                    .children(graph_column)
                    .child(div().debug_selector(move || arrow_selector).flex_none().w(px(arrow_width)).h_full().child(arrow))
                    .child(
                        div()
                            .debug_selector(move || message_selector)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(to_color(if message_empty { colors.git_history_meta_text } else { message_color }))
                            .child(message),
                    )
                    .child(
                        div()
                            .debug_selector(move || author_selector)
                            .flex_none()
                            .w(to_pixels(metrics.git_history_author_width))
                            .h_full()
                            .overflow_hidden()
                            .child(author_cell),
                    )
                    .child(
                        div()
                            .debug_selector(move || date_selector)
                            .flex_none()
                            .w(to_pixels(metrics.git_history_date_width))
                            .h_full()
                            .truncate()
                            .text_color(to_color(colors.git_history_meta_text))
                            .child(date),
                    )
                    .child(
                        div()
                            .debug_selector(move || id_selector)
                            .flex_none()
                            .w(to_pixels(metrics.git_history_id_width))
                            .h_full()
                            .truncate()
                            .text_color(to_color(colors.git_history_meta_text))
                            .child(short),
                    )
                    .tooltip(TooltipView::builder_below(move |_| SharedString::from(tooltip_text.clone()), tooltip_bounds_attach, false))
                    .into_any_element()
            }
        }
    }

    /// Returns the graph of the commit at `commit_index` drawn into a canvas (GITHISTORY-034).
    fn render_graph_canvas(&self, commit_index: usize, is_selected: bool, _width: f32, height: f32, theme: &Theme) -> AnyElement {
        let Some(row) = self.graph.get(commit_index).cloned() else {
            return div().size_full().into_any_element();
        };
        let metrics = theme.metrics.clone();
        let colors =
            [theme.colors.git_graph_first_line, theme.colors.git_graph_violet_line, theme.colors.git_graph_green_line, theme.colors.git_graph_orange_line];
        let selected_color = to_color(theme.colors.git_graph_selected);
        let row_background = to_color(if is_selected { theme.colors.git_history_selected_fill } else { theme.colors.tool_window_background });
        let lane_width = metrics.git_history_graph_lane.get();
        let stroke_width = metrics.git_history_graph_line.get();
        let ring_size = metrics.git_history_graph_ring.get();
        let disc_size = metrics.git_history_graph_disc.get();
        let paint_colors: Vec<gpui::Hsla> = colors.iter().map(|color| to_color(*color)).collect();
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let lane_x = |lane: usize| bounds.left() + px(lane_width * (f32::from(u16::try_from(lane).unwrap_or(u16::MAX)) + 0.5));
                let center_y = bounds.top() + px(height / 2.0);
                for segment in &row.segments {
                    let color = if is_selected { selected_color } else { paint_colors.get(segment.color).copied().unwrap_or(selected_color) };
                    let start = gpui::point(lane_x(segment.from_lane), if segment.from_top { bounds.top() } else { center_y });
                    let end = gpui::point(lane_x(segment.to_lane), if segment.to_bottom { bounds.top() + px(height) } else { center_y });
                    let mut builder = gpui::PathBuilder::stroke(px(stroke_width));
                    builder.move_to(start);
                    builder.line_to(end);
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, color);
                    }
                }
                let node_color = if is_selected { selected_color } else { paint_colors.get(row.node_color).copied().unwrap_or(selected_color) };
                let x = lane_x(row.node_lane);
                if row.is_merge || is_selected {
                    let size = px(disc_size);
                    let node = Bounds::new(gpui::point(x - px(disc_size / 2.0), center_y - px(disc_size / 2.0)), gpui::size(size, size));
                    window.paint_quad(gpui::quad(node, px(disc_size / 2.0), node_color, px(0.0), transparent_black(), gpui::BorderStyle::Solid));
                } else {
                    let size = px(ring_size);
                    let node = Bounds::new(gpui::point(x - px(ring_size / 2.0), center_y - px(ring_size / 2.0)), gpui::size(size, size));
                    // The node covers the line inside its ring, so the line is not seen across it (GITHISTORY-034).
                    window.paint_quad(gpui::quad(node, px(ring_size / 2.0), row_background, px(0.0), transparent_black(), gpui::BorderStyle::Solid));
                    window.paint_quad(gpui::quad(node, px(ring_size / 2.0), transparent_black(), px(stroke_width), node_color, gpui::BorderStyle::Solid));
                }
            },
        )
        .size_full()
        .into_any_element()
    }

    /// Returns the commit details panel (GITHISTORY-050, GITHISTORY-051).
    #[expect(clippy::too_many_lines, reason = "the details panel's header, links, message, person lines and changes tree are built top to bottom in one place")]
    fn render_details(&self, theme: &Theme, window: &mut Window, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let Some(commit) = self.details_commit_info().cloned() else {
            return div().into_any_element();
        };
        let short = commit.short_id();
        let is_head = self.is_newest_commit(context, &commit.id);
        let title_row = div()
            .debug_selector(|| "git-commit-details-header".to_owned())
            .flex_none()
            .h(to_pixels(metrics.git_history_details_header_height))
            .flex()
            .flex_row()
            .items_center()
            .gap(to_pixels(metrics.git_history_gap_medium))
            .px(to_pixels(metrics.git_history_details_inset))
            .border_b_1()
            .border_color(to_color(colors.git_box_border))
            .child(
                div()
                    .debug_selector(|| "git-commit-details-title".to_owned())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::BOLD)
                    .child(format!("Commit {short}")),
            )
            .child(history_button("git-commit-details-open-tab", "Open in New Tab", theme, context, OPEN_COMMIT_DETAILS_IN_TAB, CommandArguments::default()))
            .child(history_button(
                "git-commit-details-full-height",
                if self.is_details_full_height { "Restore" } else { "Full Height" },
                theme,
                context,
                TOGGLE_COMMIT_DETAILS_FULL_HEIGHT,
                CommandArguments::default(),
            ))
            .child(
                div()
                    .id("git-commit-details-close")
                    .debug_selector(|| "git-commit-details-close".to_owned())
                    .flex_none()
                    .child(icon("close", window))
                    .on_click(context.listener(|_: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
                        run_command_later(click_context, CLOSE_COMMIT_DETAILS, CommandArguments::default());
                    })),
            );
        // The right part, 355 px wide.
        let label = |text: &'static str| div().flex_none().text_color(to_color(colors.text_primary)).child(text);
        let revert_arguments = CommandArguments::default().with("commit", commit.id.clone());
        let revert_is_enabled = !commit.is_merge() && CommandDispatcher::is_implemented(context, REVERT_COMMIT);
        let revert_color = if commit.is_merge() {
            colors.link_disabled_text
        } else if !CommandDispatcher::is_implemented(context, REVERT_COMMIT) {
            colors.not_implemented_text
        } else {
            colors.link_text
        };
        let mut revert =
            div().id("git-details-revert").debug_selector(|| "git-details-revert".to_owned()).flex_none().text_color(to_color(revert_color)).child("Revert");
        if revert_is_enabled {
            revert = revert.cursor_pointer().hover(gpui::Styled::underline).on_click(context.listener(
                move |_: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
                    run_command_later(click_context, REVERT_COMMIT, revert_arguments.clone());
                },
            ));
        }
        let reset_bounds = ToolbarButtonBounds::default();
        let reset_bounds_click = Rc::clone(&reset_bounds);
        let reset_window = context.weak_entity();
        let reset_commit = commit.id.clone();
        let reset = div()
            .id("git-details-reset")
            .debug_selector(|| "git-details-reset".to_owned())
            .relative()
            .flex_none()
            .cursor_pointer()
            .text_color(to_color(colors.link_text))
            .hover(gpui::Styled::underline)
            .child(RESET_LINK_LABEL)
            .child(
                canvas(
                    {
                        let bounds = Rc::clone(&reset_bounds);
                        move |drawn, _, _| bounds.set(Some(drawn))
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .on_click(move |_: &ClickEvent, reset_window_ref: &mut Window, reset_app: &mut App| {
                let origin = reset_bounds_click.get().map_or_else(|| gpui::point(px(0.0), px(0.0)), |bounds| gpui::point(bounds.left(), bounds.bottom()));
                if let Some(open_window) = reset_window.upgrade() {
                    open_window.update(reset_app, |this, update_context| {
                        let items = match reset_submenu(&reset_commit) {
                            MenuItem::Submenu { items, .. } => items,
                            MenuItem::Command(_) | MenuItem::CommandRow(_) | MenuItem::DisabledCommand(_) | MenuItem::Separator => Vec::new(),
                        };
                        this.open_popup(ContextTarget::ResetLink, items, origin, reset_window_ref, update_context);
                    });
                }
            });
        let more_bounds = ToolbarButtonBounds::default();
        let more_bounds_click = Rc::clone(&more_bounds);
        let more_window = context.weak_entity();
        let more = div()
            .id("git-details-more")
            .debug_selector(|| "git-details-more".to_owned())
            .relative()
            .flex_none()
            .child(icon("additional-operations", window))
            .child(
                canvas(
                    {
                        let bounds = Rc::clone(&more_bounds);
                        move |drawn, _, _| bounds.set(Some(drawn))
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .on_click(move |_: &ClickEvent, more_window_ref: &mut Window, more_app: &mut App| {
                let origin = more_bounds_click.get().map_or_else(|| gpui::point(px(0.0), px(0.0)), |bounds| gpui::point(bounds.left(), bounds.bottom()));
                if let Some(open_window) = more_window.upgrade() {
                    open_window.update(more_app, |this, update_context| {
                        let items = this
                            .details_commit_info()
                            .map_or_else(Vec::new, |shown| details_more_menu(&shown.id, this.is_newest_commit(update_context, &shown.id)));
                        this.open_popup(ContextTarget::DetailsMore, items, origin, more_window_ref, update_context);
                    });
                }
            });
        let id_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(to_pixels(metrics.git_history_gap_large))
            .child(label("ID:"))
            .child(div().debug_selector(|| "git-details-id".to_owned()).text_color(to_color(colors.git_history_message_text)).child(short))
            .child(revert)
            .child(reset)
            .child(div().ml_auto().child(more));
        let tags: Vec<CommitLabel> = self.labels_for(&commit.id).into_iter().filter(|candidate| candidate.kind == CommitLabelKind::Tag).collect();
        let tag_line = (!tags.is_empty()).then(|| {
            let mut line = div().flex().flex_row().items_center().gap(to_pixels(metrics.git_history_gap_small)).child(label("Tag:"));
            for tag in tags {
                let tag_name = tag.name.clone();
                let selector_name = tag.name;
                line = line.child(
                    div()
                        .debug_selector(move || format!("git-details-tag-{selector_name}"))
                        .px(to_pixels(metrics.git_history_gap_small))
                        .rounded(px(metrics.git_history_label_radius.get()))
                        .bg(to_color(colors.git_label_muted_fill))
                        .text_color(to_color(colors.git_label_text))
                        .child(tag_name),
                );
            }
            line
        });
        let is_message_scrolling = self.message_scroll_bar.is_needed(&self.message_scroll);
        let message_scroll_bar = is_message_scrolling.then(|| {
            self.message_scroll_bar.render(
                &self.message_scroll,
                "git-details-message-scroll-bar",
                |view: &mut Self| &mut view.message_scroll_bar,
                theme,
                context,
            )
        });
        let message_scroll_right = if is_message_scrolling { ListScrollBar::WIDTH } else { 0.0 };
        let mut message_box = div()
            .debug_selector(|| "git-details-message".to_owned())
            .relative()
            .w_full()
            .min_h(to_pixels(metrics.git_history_message_min_height))
            .max_h(to_pixels(metrics.git_history_message_max_height))
            .flex()
            .flex_col()
            .border_1()
            .border_color(to_color(colors.git_box_border))
            .bg(to_color(colors.git_box_fill))
            .text_color(to_color(colors.git_box_text))
            .child(
                div()
                    .id("git-details-message-text")
                    .debug_selector(|| "git-details-message-text".to_owned())
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&self.message_scroll)
                    .whitespace_normal()
                    .p(to_pixels(metrics.git_history_gap_small))
                    .pr(to_pixels(metrics.git_history_gap_small) + px(message_scroll_right))
                    .child(commit.message.clone()),
            )
            .child(self.message_scroll_bar.keep_in_step(&self.message_scroll, is_message_scrolling, context))
            .children(message_scroll_bar);
        if self.is_editing_message
            && let Some(field) = &self.edit_message_field
        {
            message_box = div()
                .debug_selector(|| "git-details-message".to_owned())
                .w_full()
                .min_h(to_pixels(metrics.git_history_message_edit_min_height))
                .border_1()
                .border_color(to_color(colors.git_box_border))
                .bg(to_color(colors.git_box_fill))
                .text_color(to_color(colors.git_box_text))
                .p(to_pixels(metrics.git_history_gap_small))
                .child(field.clone());
        }
        let mut message_row = div().flex().flex_row().items_center().gap(to_pixels(metrics.git_history_gap_small)).child(label("Message:"));
        if is_head {
            message_row = message_row.child(
                div()
                    .id("git-details-edit-message")
                    .debug_selector(|| "git-details-edit-message".to_owned())
                    .ml_auto()
                    .cursor_pointer()
                    .text_color(to_color(colors.link_text))
                    .hover(gpui::Styled::underline)
                    .child("Edit")
                    .on_click(context.listener(|_: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
                        run_command_later(click_context, EDIT_COMMIT_MESSAGE, CommandArguments::default());
                    })),
            );
        }
        let amend_arguments = CommandArguments::default().with("commit", commit.id.clone()).with("message", self.edited_message.clone());
        let amend_row = (self.is_editing_message && is_head).then(|| {
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(to_pixels(metrics.git_history_gap_medium))
                .child(history_button("git-details-amend", "Amend", theme, context, AMEND_COMMIT_MESSAGE, amend_arguments))
                .child(history_button("git-details-cancel-edit", "Cancel", theme, context, CANCEL_EDIT_COMMIT_MESSAGE, CommandArguments::default()))
        });
        let author_picture = self.author_picture(&commit.author, context);
        let author_row = div().debug_selector(|| "git-details-author".to_owned()).child(render_person_line(
            &commit.author,
            "Author",
            &commit.author_date,
            author_picture.as_ref(),
            theme,
        ));
        let committer_picture = self.author_picture(&commit.committer, context);
        let committer_row =
            commit.has_other_committer().then(|| render_person_line(&commit.committer, "Committer", &commit.committer_date, committer_picture.as_ref(), theme));
        let files_count = self.details_files.len();
        let changes_menu_bounds = ToolbarButtonBounds::default();
        let changes_menu_bounds_click = Rc::clone(&changes_menu_bounds);
        let changes_menu_window = context.weak_entity();
        let changes_more = div()
            .id("git-details-changes-more")
            .debug_selector(|| "git-details-changes-more".to_owned())
            .relative()
            .flex_none()
            .child(icon("additional-operations", window))
            .child(
                canvas(
                    {
                        let bounds = Rc::clone(&changes_menu_bounds);
                        move |drawn, _, _| bounds.set(Some(drawn))
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .on_click(move |_: &ClickEvent, menu_window: &mut Window, menu_app: &mut App| {
                let origin =
                    changes_menu_bounds_click.get().map_or_else(|| gpui::point(px(0.0), px(0.0)), |bounds| gpui::point(bounds.left(), bounds.bottom()));
                if let Some(open_window) = changes_menu_window.upgrade() {
                    open_window.update(menu_app, |this, update_context| {
                        this.open_popup(ContextTarget::DetailsChanges, details_changes_menu(), origin, menu_window, update_context);
                    });
                }
            });
        let changes_header = div()
            .flex()
            .flex_row()
            .items_center()
            .child(
                div()
                    .id("git-details-changes-title")
                    .debug_selector(|| "git-details-changes-title".to_owned())
                    .flex_1()
                    .child(format!("Changes ({files_count})"))
                    .font_weight(FontWeight::BOLD),
            )
            .child(changes_more);
        let changes_tree = div()
            .debug_selector(|| "git-details-changes-tree".to_owned())
            .relative()
            .flex_1()
            .min_h(to_pixels(metrics.git_history_message_edit_min_height))
            .border_1()
            .border_color(to_color(colors.git_box_border))
            .child(self.details_tree.clone());
        let right = div()
            .debug_selector(|| "git-details-right".to_owned())
            .flex_none()
            .w(to_pixels(metrics.git_history_details_width))
            .h_full()
            .border_l_1()
            .border_color(to_color(colors.git_box_border))
            .p(to_pixels(metrics.git_history_details_inset))
            .flex()
            .flex_col()
            .gap(to_pixels(metrics.git_history_gap_medium))
            .text_color(to_color(colors.text_primary))
            .child(id_row)
            .children(tag_line)
            .child(message_row)
            .child(message_box)
            .children(amend_row)
            .child(author_row)
            .children(committer_row)
            .child(changes_header)
            .child(changes_tree);
        let details_area = div().flex_1().min_h_0().w_full().flex().flex_row().child(self.details_comparison.render(theme)).child(right);
        div()
            .debug_selector(|| "git-commit-details".to_owned())
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(to_color(colors.git_box_border))
            .bg(to_color(colors.tool_window_background))
            .child(title_row)
            .child(details_area)
            .into_any_element()
    }

    /// Returns the whole repository part of the window (GITHISTORY-003, GITHISTORY-030).
    #[expect(clippy::too_many_lines, reason = "the window's two parts, their divider and the drag that moves it are built in one place")]
    fn render_repository(&mut self, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let left: AnyElement =
            if self.is_left_collapsed { Self::render_collapsed_left(theme, window, context) } else { self.render_left(theme, window, context) };
        let divider_drag = self.divider_drag;
        let divider_width = metrics.git_history_divider_width.get();
        let mut divider = div()
            .id("git-branches-divider")
            .debug_selector(|| "git-branches-divider".to_owned())
            .flex_none()
            .w(px(divider_width))
            .h_full()
            .bg(to_color(colors.git_history_divider))
            .on_mouse_down(
                MouseButton::Left,
                context.listener(|this: &mut Self, event: &MouseDownEvent, _: &mut Window, drag_context: &mut Context<'_, Self>| {
                    if !this.is_left_collapsed {
                        this.divider_drag = Some((event.position.x, this.left_width));
                        drag_context.notify();
                    }
                }),
            );
        let (min_left_width, max_left_width) = (theme.metrics.git_history_min_left_width.get(), theme.metrics.git_history_max_left_width.get());
        if divider_drag.is_some() {
            let moved = context.weak_entity();
            let released = context.weak_entity();
            let capture = pointer_capture(
                move |event, _, move_app| {
                    drop(moved.update(move_app, |this, move_context| {
                        if let Some((start_x, start_width)) = this.divider_drag {
                            let delta = f32::from(event.position.x - start_x);
                            this.left_width = (start_width + delta).clamp(min_left_width, max_left_width);
                            move_context.notify();
                        }
                    }));
                },
                move |_, _, up_app| {
                    drop(released.update(up_app, |this, up_context| {
                        this.divider_drag = None;
                        up_context.notify();
                    }));
                },
            );
            divider = divider.child(capture);
        }
        let mut right = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(self.render_toolbar(theme, window, context))
            .child(self.render_names_line(theme, context));
        let is_empty = self.commits.is_empty() && !self.is_loading_history;
        if self.details_commit.is_some() && self.is_details_full_height {
            right = right.child(self.render_details(theme, window, context));
        } else if self.details_commit.is_some() {
            right = right.child(div().flex_1().min_h_0().w_full().child(self.render_history_list(theme, context, is_empty)));
            right = right.child(self.render_details(theme, window, context));
        } else {
            right = right.child(div().flex_1().min_h_0().w_full().child(self.render_history_list(theme, context, is_empty)));
        }
        div().flex().flex_row().size_full().min_h_0().child(left).child(divider).child(right).into_any_element()
    }

    /// Returns the history list: the headings, the rows and the scroll bar (GITHISTORY-030 to GITHISTORY-038).
    fn render_history_list(&self, theme: &Theme, context: &mut Context<'_, Self>, is_empty: bool) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let entity = context.entity();
        let row_count = self.rows.len();
        let rows = uniform_list(SharedString::from("git-history-rows"), row_count, move |range: Range<usize>, list_window, list_app| {
            range.map(|index| entity.read(list_app).render_history_row(index, list_window, list_app, &entity)).collect::<Vec<_>>()
        })
        .track_scroll(&self.scroll)
        .size_full();
        let scroll_bar = self.scroll_bar.is_needed(&self.scroll.0.borrow().base_handle).then(|| {
            self.scroll_bar.render(&self.scroll.0.borrow().base_handle, "git-history-scroll-bar", |view: &mut Self| &mut view.scroll_bar, theme, context)
        });
        let pr = if scroll_bar.is_some() { ListScrollBar::WIDTH } else { 0.0 };
        let mut list_body = div().debug_selector(|| "git-history-area".to_owned()).relative().size_full().flex().flex_col().on_scroll(context.listener(
            |this: &mut Self, _: &gpui::ScrollEvent, _: &mut Window, scroll_context: &mut Context<'_, Self>| {
                if this.has_more && !this.is_loading_history {
                    this.load_more(scroll_context);
                }
            },
        ));
        if !self.is_filtering() {
            list_body = list_body.child(Self::render_headings(theme));
        }
        let body = if is_empty {
            let text = if self.history_error.is_some() {
                format!("The history could not be read. {}", self.history_error.clone().unwrap_or_default())
            } else if self.is_loading_history || self.is_loading_refs {
                "Reading the history...".to_owned()
            } else if self.service.read(context).state().snapshot().is_some_and(|snapshot| snapshot.commit.is_none()) {
                "This repository has no commits yet.".to_owned()
            } else {
                "Reading the history...".to_owned()
            };
            div()
                .debug_selector(|| "git-history-empty".to_owned())
                .flex_1()
                .min_h_0()
                .p(to_pixels(metrics.git_history_details_inset))
                .text_color(to_color(colors.text_secondary))
                .child(text)
                .into_any_element()
        } else {
            div().flex_1().min_h_0().w_full().pr(px(pr)).child(rows).into_any_element()
        };
        list_body.child(body).children(scroll_bar).into_any_element()
    }
}

impl Render for GitRepositoryWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some(focus) = self.pending_focus.take() {
            context.defer_in(window, move |_, focus_window, focus_context| focus_window.focus(&focus, focus_context));
        }
        self.open_pending_context_menu(window, context);
        self.keep_keyboard_of_comparison(window, context);
        let theme = ActiveTheme::of(context);
        let state = self.service.read(context).state();
        let message_bar = self.render_message_bar(&theme, window, context);
        let body = match state.snapshot() {
            Some(_) => self.render_repository(&theme, window, context),
            None => Self::render_notice(state, &theme, context),
        };
        div()
            .id("git-repository-window")
            .debug_selector(|| "git-repository".to_owned())
            .key_context(KEY_CONTEXT)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .track_focus(&self.window_focus)
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .on_key_down(context.listener(Self::key_down))
            .children(message_bar)
            .child(div().flex_1().min_h_0().w_full().child(body))
            .children(self.popup.as_ref().map(|popup| popup.popup.clone()))
    }
}

/// Returns a small text button of the commit details, with `selector`, that runs `command` with `arguments`.
fn history_button(
    selector: &'static str,
    label: &'static str,
    theme: &Theme,
    context: &Context<'_, GitRepositoryWindow>,
    command: CommandId,
    arguments: CommandArguments,
) -> AnyElement {
    div()
        .id(selector)
        .debug_selector(move || selector.to_owned())
        .flex_none()
        .px(to_pixels(theme.metrics.git_history_gap_medium))
        .py(to_pixels(theme.metrics.git_history_gap_tight))
        .border_1()
        .border_color(to_color(theme.colors.git_button_border))
        .bg(to_color(theme.colors.git_button_fill))
        .text_color(to_color(theme.colors.git_button_text))
        .child(label)
        .on_click(context.listener(move |_: &mut GitRepositoryWindow, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, GitRepositoryWindow>| {
            run_command_later(click_context, command, arguments.clone());
        }))
        .into_any_element()
}

/// Returns the labels of a commit as the history draws them: the first as a whole label and the others as small gray labels with their glyph only
/// (GITHISTORY-033).
fn render_labels(labels: &[CommitLabel], color_index: usize, width: f32, theme: &Theme, window: &Window) -> AnyElement {
    let metrics = &theme.metrics;
    let colors = &theme.colors;
    let line_color = graph_color(color_index, theme);
    let mut row = div().flex().flex_row().items_center().gap(to_pixels(metrics.git_history_gap_tight)).h_full().w(px(width)).overflow_hidden();
    for (index, label) in labels.iter().enumerate() {
        let selector = format!("git-label-{}-{}", label.name, index);
        if index == 0 {
            let (fill, text_color, border) = match label.kind {
                CommitLabelKind::LocalBranch | CommitLabelKind::Tag => (to_color(line_color), to_color(colors.git_label_text), transparent_black()),
                CommitLabelKind::RemoteBranch => (to_color(colors.git_label_remote_fill), to_color(line_color), to_color(line_color)),
            };
            let label_room = width - metrics.git_history_label_height.get() - 2.0 * metrics.git_history_label_pad.get();
            let name = shorten_label(&label.name, label_room, theme, window);
            row = row.child(
                div()
                    .id(ElementId::Name(selector.into()))
                    .flex_none()
                    .h(to_pixels(metrics.git_history_label_height))
                    .rounded(px(metrics.git_history_label_radius.get()))
                    .bg(fill)
                    .border_1()
                    .border_color(border)
                    .px(to_pixels(metrics.git_history_label_pad))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(to_pixels(metrics.git_history_gap_tight))
                    .text_color(text_color)
                    .child(icon_of_size(label.kind.icon(), metrics.git_history_label_height, window))
                    .child(name)
                    .tooltip(TooltipView::builder(label.tooltip())),
            );
        } else {
            row = row.child(
                div()
                    .id(ElementId::Name(selector.into()))
                    .flex_none()
                    .size(to_pixels(metrics.git_history_label_height))
                    .rounded(px(metrics.git_history_label_radius.get()))
                    .bg(to_color(colors.git_label_muted_fill))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon_of_size(label.kind.icon(), metrics.git_history_label_height, window))
                    .tooltip(TooltipView::builder(label.tooltip())),
            );
        }
    }
    row.into_any_element()
}

/// Returns the author's picture and name for a commit row (GITHISTORY-032, GITHISTORY-035). The picture is `picture` when one was downloaded, and a circle
/// with the author's initials in a color worked out from the name otherwise.
fn render_author(person: &CommitPerson, picture: Option<&Arc<Image>>, theme: &Theme) -> AnyElement {
    let metrics = &theme.metrics;
    let colors = &theme.colors;
    if person.name.is_empty() {
        return div().id("git-author-empty").debug_selector(|| "git-author-empty".to_owned()).size_full().into_any_element();
    }
    let palette = [
        colors.document_tab_lavender,
        colors.document_tab_gold,
        colors.document_tab_cyan,
        colors.document_tab_burgundy,
        colors.document_tab_green,
        colors.document_tab_brown,
        colors.document_tab_royal_blue,
        colors.document_tab_pumpkin,
        colors.document_tab_teal,
        colors.document_tab_magenta,
        colors.document_tab_pink,
    ];
    let fill = palette.get(color_index(&person.name, palette.len())).copied().unwrap_or(colors.document_tab_gray);
    let picture_size = to_pixels(metrics.git_history_author_picture);
    let picture_content = if let Some(image) = picture {
        img(Arc::clone(image)).debug_selector(|| "git-author-picture-image".to_owned()).size(picture_size).rounded_full().into_any_element()
    } else {
        div().debug_selector(|| "git-author-initials".to_owned()).child(initials(&person.name)).into_any_element()
    };
    div()
        .size_full()
        .flex()
        .flex_row()
        .items_center()
        .gap(to_pixels(metrics.git_history_gap_small))
        .child(
            div()
                .id("git-author-picture")
                .debug_selector(|| "git-author-picture".to_owned())
                .flex_none()
                .size(picture_size)
                .rounded_full()
                .when(picture.is_none(), |disc| disc.bg(to_color(fill)).flex().items_center().justify_center().text_color(to_color(colors.git_label_text)))
                .child(picture_content),
        )
        .child(
            div()
                .id("git-author-name")
                .debug_selector(|| "git-author-name".to_owned())
                .min_w_0()
                .truncate()
                .text_color(to_color(colors.git_history_meta_text))
                .child(person.name.clone()),
        )
        .into_any_element()
}

/// Returns the row of an author or committer in the commit details (GITHISTORY-050).
pub(crate) fn render_person_line(person: &CommitPerson, role: &'static str, date: &str, picture: Option<&Arc<Image>>, theme: &Theme) -> AnyElement {
    let colors = &theme.colors;
    if person.name.is_empty() {
        return div().text_color(to_color(colors.text_secondary)).child(format!("{role}: ")).into_any_element();
    }
    let picture = render_author(person, picture, theme);
    div()
        .debug_selector({
            let selector = match role {
                "Author" => "git-details-author",
                _ => "git-details-committer",
            };
            move || selector.to_owned()
        })
        .flex()
        .flex_row()
        .items_center()
        .gap(to_pixels(theme.metrics.git_history_gap_small))
        .child(div().flex_none().w(to_pixels(theme.metrics.git_history_author_picture)).h(to_pixels(theme.metrics.git_history_author_picture)).child(picture))
        .child(div().flex_1().min_w_0().truncate().child(person.name.clone()))
        .child(div().flex_none().text_color(to_color(colors.text_secondary)).child(role))
        .child(div().flex_none().text_color(to_color(colors.text_secondary)).child(date.to_owned()))
        .into_any_element()
}

/// Returns the color of the graph line number `color`.
fn graph_color(color: usize, theme: &Theme) -> rustide_theme::ThemeColor {
    match color % 4 {
        0 => theme.colors.git_graph_first_line,
        1 => theme.colors.git_graph_violet_line,
        2 => theme.colors.git_graph_green_line,
        _ => theme.colors.git_graph_orange_line,
    }
}

/// Returns `text` shortened at its start with "..." so that its end can be read, within `width` (GITHISTORY-033).
fn shorten_label(text: &str, width: f32, theme: &Theme, window: &Window) -> String {
    if width <= 0.0 {
        return String::new();
    }
    if f32::from(rustide_user_interface::text_width(window, theme, text)) <= width {
        return text.to_owned();
    }
    let characters: Vec<char> = text.chars().collect();
    let mut start = 0;
    loop {
        let candidate: String = characters.get(start..).map_or_default(|rest| rest.iter().collect());
        let shown = format!("...{candidate}");
        if start >= characters.len().saturating_sub(1) || f32::from(rustide_user_interface::text_width(window, theme, &shown)) <= width {
            return shown;
        }
        start += 1;
    }
}

/// Paints an arrow pointing up in `bounds`, for an outgoing commit (GITHISTORY-032). Its stem and head share one centre, so the head stands centred on
/// the stem (operator's comparison with Visual Studio, 2026-12-21).
fn paint_up_arrow(bounds: Bounds<Pixels>, color: gpui::Hsla, metrics: &rustide_theme::ThemeMetrics, window: &mut Window) {
    let center_x = bounds.left() + bounds.size.width / 2.0;
    let inset = to_pixels(metrics.git_history_arrow_inset);
    let top = bounds.top() + inset;
    let bottom = bounds.top() + bounds.size.height - inset;
    let half = to_pixels(metrics.git_history_arrow_half);
    let head = to_pixels(metrics.git_history_arrow_head);
    let mut builder = gpui::PathBuilder::stroke(to_pixels(metrics.git_history_arrow_stroke));
    builder.move_to(gpui::point(center_x, bottom));
    builder.line_to(gpui::point(center_x, top));
    builder.move_to(gpui::point(center_x - half, top + head));
    builder.line_to(gpui::point(center_x, top));
    builder.line_to(gpui::point(center_x + half, top + head));
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// Returns the tooltip of a commit row: the whole id, author and committer with e-mail address and date, the repository's path and the whole message
/// (GITHISTORY-050).
fn commit_tooltip(commit: &HistoryCommit, top_folder: Option<&Path>) -> String {
    let mut lines = vec![
        format!("Commit: {}", commit.id),
        format!("Author: {} <{}> {}", commit.author.name, commit.author.email, commit.author_date),
        format!("Committer: {} <{}> {}", commit.committer.name, commit.committer.email, commit.committer_date),
    ];
    if let Some(top_folder) = top_folder {
        lines.push(format!("Repository: {}", top_folder.display()));
    }
    lines.push(String::new());
    lines.push(commit.message.clone());
    if commit.message.is_empty() {
        lines.push("(This commit has no message.)".to_owned());
    }
    if commit.author.name.is_empty() {
        lines.push("(This commit has no author name.)".to_owned());
    }
    lines.join("\n")
}

#[cfg(test)]
#[path = "../tests/unit/history_window.rs"]
mod tests;
