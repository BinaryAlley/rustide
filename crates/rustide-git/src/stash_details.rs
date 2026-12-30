//! The tool window that shows the details of a stash (GITSTASH-026).

use std::{collections::BTreeSet, ops::Range, path::Path, sync::Arc};

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use rustide_commands::{Command, CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DefaultPlace, DockingService, RegistrationError, RowExpansion, ToolWindowEntry, ToolWindowId, TreeRow, TreeView,
    TreeViewEvent, add_tool_window, file_icon, to_color, to_pixels, tool_window,
};
use rustide_workspace::FileKind;

use crate::{
    GitService, RepositoryPath, Stash,
    changes_commands::{APPLY_STASH, COMPARE_WITH_PREVIOUS, DROP_STASH, POP_STASH},
    changes_model::{ChangeNode, SectionTree, committed_files_tree, shown_on_one_line},
    changes_rows::absolute_path_text,
    changes_window::GIT_CHANGES_WINDOW,
    commit_files_state::CommitFilesState,
};

/// The tool window's identifier (GITSTASH-026).
pub(crate) const STASH_DETAILS_WINDOW: ToolWindowId = ToolWindowId::new("git-stash-details");

/// The debug selector of the details the window holds.
const CONTENT: &str = "git-stash-details";

/// The command that the link to the commit a stash is based on runs. Commit details come with stage 6 (GITHISTORY-050), so it is a placeholder until then.
pub(crate) const VIEW_COMMIT_DETAILS: CommandId = CommandId::new("git.view-commit-details");

/// The tool window with the details of the stash that was opened last (GITSTASH-026).
struct StashDetailsWindow {
    /// The Git service of the open solution.
    service: Entity<GitService>,
    /// The focus handle of the window.
    focus_handle: FocusHandle,
    /// The tree of the files of the stash.
    files_tree: Entity<TreeView>,
    /// The collapsed folders of the tree of the files.
    collapsed: BTreeSet<RepositoryPath>,
    /// The tree of the files as it was built last.
    source_tree: Option<Arc<SectionTree>>,
    /// The nodes of the tree that are shown, in order.
    visible_nodes: Arc<[usize]>,
    /// The commit whose files the tree shows, so that what is collapsed is forgotten when another stash is shown.
    shown_commit: Option<String>,
    /// The state number of the files that the tree shows.
    shown_state_number: u64,
    /// The subscriptions to the service and the tree.
    _subscriptions: Vec<Subscription>,
}

impl StashDetailsWindow {
    /// Creates the window showing the details of `service`.
    fn new(service: &Entity<GitService>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let files_tree = context.new(|tree_context| {
            let theme = ActiveTheme::of(tree_context);
            let metrics = &theme.metrics;
            let colors = &theme.colors;
            let mut tree = TreeView::new()
                .with_name("git-stash-files")
                .without_status_slot()
                .with_scroll_bar_name("git-stash-files-scroll-bar")
                .with_row_geometry(metrics.git_changes_tree_row_height, metrics.git_changes_tree_indent)
                .with_row_colors(colors.git_tree_file_text, colors.git_tree_dim_text, colors.git_tree_row_hover_fill);
            tree.mark_row_under_pointer(tree_context);
            tree
        });
        let subscriptions = vec![
            context.observe(service, |this, _, context| this.follow_service(context)),
            context.subscribe(&files_tree, |this, _, event: &TreeViewEvent, context| this.handle_files_event(*event, context)),
        ];
        Self {
            service: service.clone(),
            focus_handle,
            files_tree,
            collapsed: BTreeSet::new(),
            source_tree: None,
            visible_nodes: Arc::from(Vec::new()),
            shown_commit: None,
            shown_state_number: 0,
            _subscriptions: subscriptions,
        }
    }

    /// Takes over what the service now holds and tells the window to draw again (GITSTASH-026).
    fn follow_service(&mut self, context: &mut Context<'_, Self>) {
        self.sync_files(context);
        context.notify();
    }

    /// Rebuilds the tree of the files when the service has new ones, and gives the tree view its rows (GITSTASH-026).
    fn sync_files(&mut self, context: &mut Context<'_, Self>) {
        let (state, top_folder) = {
            let service = self.service.read(context);
            (service.commit_files().clone(), service.state().snapshot().map(|snapshot| snapshot.top_folder.clone()))
        };
        let is_other_commit = self.shown_commit != state.commit;
        if is_other_commit {
            self.shown_commit.clone_from(&state.commit);
            self.collapsed.clear();
        }
        if is_other_commit || self.shown_state_number != state.state_number {
            self.shown_state_number = state.state_number;
            self.source_tree = top_folder.map(|top_folder| Arc::new(committed_files_tree(&state.files, &top_folder)));
            self.rebuild_visible();
        }
        let tree = self.source_tree.clone();
        let visible = Arc::clone(&self.visible_nodes);
        let collapsed = self.collapsed.clone();
        let row_count = visible.len();
        self.files_tree.update(context, |view, tree_context| {
            view.set_row_source(
                row_count,
                move |range, _| {
                    let Some(tree) = tree.as_deref() else { return Vec::new() };
                    file_rows(tree, &visible, range, &collapsed)
                },
                None,
                tree_context,
            );
        });
    }

    /// Rebuilds the nodes of the tree that are shown from what is collapsed (GITSTASH-026).
    fn rebuild_visible(&mut self) {
        let Some(tree) = &self.source_tree else {
            self.visible_nodes = Arc::from(Vec::new());
            return;
        };
        let mut nodes = Vec::new();
        for root in &tree.roots {
            push_visible(tree, *root, &self.collapsed, &mut nodes);
        }
        self.visible_nodes = Arc::from(nodes);
    }

    /// Reacts to what the pointer and the keys do in the tree of the files (GITSTASH-026).
    fn handle_files_event(&mut self, event: TreeViewEvent, context: &mut Context<'_, Self>) {
        match event {
            TreeViewEvent::Toggled(index) => {
                let Some(tree) = self.source_tree.clone() else { return };
                let Some(node) = self.node_at(index, &tree) else { return };
                if !node.is_folder {
                    return;
                }
                if !self.collapsed.remove(&node.path) {
                    self.collapsed.insert(node.path.clone());
                }
                self.rebuild_visible();
                self.sync_files(context);
            }
            TreeViewEvent::Activated(index) => {
                let Some(tree) = self.source_tree.clone() else { return };
                let Some(node) = self.node_at(index, &tree) else { return };
                if node.is_folder {
                    return;
                }
                let top_folder = {
                    let service = self.service.read(context);
                    let Some(snapshot) = service.state().snapshot() else { return };
                    snapshot.top_folder.clone()
                };
                let Some(commit) = self.shown_commit.clone() else { return };
                let path = absolute_path_text(&top_folder, Some(&node.path));
                let arguments = CommandArguments::default().with("path", path).with("commit", commit);
                let outcome = CommandDispatcher::run(COMPARE_WITH_PREVIOUS, &arguments, context);
                tracing::debug!(?outcome, "a file of a stash was asked to be compared");
            }
            TreeViewEvent::Selected(_)
            | TreeViewEvent::ContextMenuRequested { .. }
            | TreeViewEvent::ButtonPressed { .. }
            | TreeViewEvent::HeadingClicked(_)
            | TreeViewEvent::CheckClicked(_)
            | TreeViewEvent::SelectionChanged { .. } => {}
        }
    }

    /// Returns the node of the tree at `index` of the nodes that are shown.
    fn node_at(&self, index: usize, tree: &SectionTree) -> Option<ChangeNode> {
        let node_index = *self.visible_nodes.get(index)?;
        tree.node(node_index).cloned()
    }

    /// Handles a key pressed in the window (GITSTASH-026).
    fn key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, context: &mut Context<'_, Self>) {
        if self.files_tree.update(context, |view, tree_context| view.key_down(event, tree_context)) {
            context.stop_propagation();
        }
    }

    /// Returns the details as one drawing needs them (GITSTASH-026).
    fn summary(&self, context: &Context<'_, Self>) -> Option<StashDetailsSummary> {
        let service = self.service.read(context);
        let stash = service.viewed_stash()?.clone();
        let place = service.stash_place(&stash.id).unwrap_or_else(|| stash.place.clone());
        let files = service.commit_files().clone();
        let files = if files.commit.as_deref() == Some(stash.id.as_str()) { files } else { CommitFilesState::default() };
        let is_view_commit_implemented = CommandDispatcher::is_implemented(context, VIEW_COMMIT_DETAILS);
        Some(StashDetailsSummary { stash, place, files, is_view_commit_implemented })
    }
}

/// What one drawing of the stash details window needs (GITSTASH-026).
struct StashDetailsSummary {
    /// The stash whose details are shown.
    stash: Stash,
    /// Its place in the list of stashes, such as `stash@{0}`.
    place: String,
    /// The files of the stash, as `git.commit-files` read them.
    files: CommitFilesState,
    /// Whether the command of the link to the commit the stash is based on works (stage 6).
    is_view_commit_implemented: bool,
}

impl Focusable for StashDetailsWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for StashDetailsWindow {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let colors = &theme.colors;
        let body: AnyElement = match self.summary(context) {
            Some(summary) => render_details(&summary, &self.files_tree, &theme, context),
            None => div().into_any_element(),
        };
        div()
            .id("git-stash-details-window")
            .debug_selector(|| CONTENT.to_owned())
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .track_focus(&self.focus_handle)
            .bg(to_color(colors.tool_window_background))
            .text_color(to_color(colors.text_primary))
            .on_key_down(context.listener(Self::key_down))
            .child(body)
    }
}

/// Returns the details of `summary`, from top to bottom (GITSTASH-026).
fn render_details(summary: &StashDetailsSummary, files_tree: &Entity<TreeView>, theme: &Theme, context: &Context<'_, StashDetailsWindow>) -> AnyElement {
    let gap = to_pixels(theme.metrics.git_changes_commits_gap);
    let inset = to_pixels(theme.metrics.git_changes_side_inset);
    div()
        .flex()
        .flex_col()
        .size_full()
        .min_h_0()
        .gap(gap)
        .p(inset)
        .child(render_heading(summary, theme, context))
        .child(render_message(&summary.stash, theme))
        .child(render_actions(summary, theme, context))
        .child(render_changes(summary, files_tree, theme))
        .into_any_element()
}

/// Returns the first line of the message in a larger font, the date, the place and the commit the stash is based on (GITSTASH-026).
fn render_heading(summary: &StashDetailsSummary, theme: &Theme, context: &Context<'_, StashDetailsWindow>) -> AnyElement {
    let metrics = &theme.metrics;
    let colors = &theme.colors;
    let gap = to_pixels(metrics.git_changes_commits_gap);
    let stash = &summary.stash;
    let title = div()
        .debug_selector(|| "git-stash-details-title".to_owned())
        .text_size(to_pixels(metrics.git_stash_title_size))
        .truncate()
        .child(shown_on_one_line(stash.first_line()));
    let date = div().debug_selector(|| "git-stash-details-date".to_owned()).child(format!("Date: {}", stash.date));
    let place = div().debug_selector(|| "git-stash-details-place".to_owned()).child(format!("Place: {}", summary.place));
    let base_commit = stash.base_commit.clone();
    let base_color = if summary.is_view_commit_implemented { colors.link_text } else { colors.not_implemented_text };
    let based_on = div().debug_selector(|| "git-stash-details-based-on".to_owned()).flex().flex_row().items_center().gap(gap).child("Based on:").child(
        div()
            .id("git-stash-details-base-link")
            .debug_selector(|| "git-stash-details-base-link".to_owned())
            .text_color(to_color(base_color))
            .underline()
            .child(stash.base_commit.chars().take(8).collect::<String>())
            .on_click(context.listener(move |_: &mut StashDetailsWindow, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, StashDetailsWindow>| {
                let arguments = CommandArguments::default().with("commit", base_commit.clone());
                let outcome = CommandDispatcher::run(VIEW_COMMIT_DETAILS, &arguments, context);
                tracing::debug!(?outcome, "the base commit of a stash was asked for");
            })),
    );
    div().flex().flex_col().gap(gap).child(title).child(date).child(place).child(based_on).into_any_element()
}

/// Returns the whole message of the stash in a box that cannot be edited (GITSTASH-026).
fn render_message(stash: &Stash, theme: &Theme) -> AnyElement {
    let metrics = &theme.metrics;
    let colors = &theme.colors;
    div()
        .debug_selector(|| "git-stash-details-message".to_owned())
        .w_full()
        .border_1()
        .border_color(to_color(colors.git_box_border))
        .bg(to_color(colors.git_box_fill))
        .p(to_pixels(metrics.git_changes_side_inset))
        .text_color(to_color(colors.git_box_text))
        .whitespace_normal()
        .child(stash.message.clone())
        .into_any_element()
}

/// Returns the links that apply, pop and drop the stash (GITSTASH-026).
fn render_actions(summary: &StashDetailsSummary, theme: &Theme, context: &Context<'_, StashDetailsWindow>) -> AnyElement {
    let metrics = &theme.metrics;
    let colors = &theme.colors;
    let stash_id = summary.stash.id.clone();
    let action = |selector: &'static str, label: &'static str, command: CommandId, target: String| {
        div().id(selector).debug_selector(move || selector.to_owned()).text_color(to_color(colors.link_text)).underline().child(label).on_click(
            context.listener(move |_: &mut StashDetailsWindow, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, StashDetailsWindow>| {
                let arguments = CommandArguments::default().with("stash", target.clone());
                let outcome = CommandDispatcher::run(command, &arguments, context);
                tracing::debug!(%command, ?outcome, "stash details action");
            }),
        )
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(to_pixels(metrics.git_changes_section_spacing))
        .child(action("git-stash-details-apply", "Apply", APPLY_STASH, stash_id.clone()))
        .child(action("git-stash-details-pop", "Pop", POP_STASH, stash_id.clone()))
        .child(action("git-stash-details-drop", "Drop", DROP_STASH, stash_id))
        .into_any_element()
}

/// Returns the count of changed files and the tree of the files of the stash (GITSTASH-026).
fn render_changes(summary: &StashDetailsSummary, files_tree: &Entity<TreeView>, theme: &Theme) -> AnyElement {
    let colors = &theme.colors;
    let files = &summary.files;
    let count = if files.is_loading || (files.files.is_empty() && files.commit.is_none()) {
        summary.stash.file_count
    } else {
        u64::try_from(files.files.len()).unwrap_or(u64::MAX)
    };
    let changes_title = div().debug_selector(|| "git-stash-details-changes".to_owned()).child(format!("Changes ({count})"));
    let files_body: AnyElement = if files.is_loading {
        div()
            .debug_selector(|| "git-stash-details-loading".to_owned())
            .text_color(to_color(colors.git_empty_section_text))
            .child("Reading changes...")
            .into_any_element()
    } else if let Some(problem) = &files.problem {
        div().debug_selector(|| "git-stash-details-problem".to_owned()).whitespace_normal().child(problem.clone()).into_any_element()
    } else {
        div()
            .debug_selector(|| "git-stash-details-tree".to_owned())
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .border_1()
            .border_color(to_color(colors.git_box_border))
            .child(div().flex_1().min_h_0().flex().flex_col().child(files_tree.clone()))
            .into_any_element()
    };
    div().flex().flex_col().flex_1().min_h_0().gap(to_pixels(theme.metrics.git_changes_commits_gap)).child(changes_title).child(files_body).into_any_element()
}

/// Pushes the node `index` of `tree` and, while it is an expanded folder, its children into `nodes` (GITSTASH-026).
fn push_visible(tree: &SectionTree, index: usize, collapsed: &BTreeSet<RepositoryPath>, nodes: &mut Vec<usize>) {
    let Some(node) = tree.node(index) else { return };
    nodes.push(index);
    if node.is_folder && !collapsed.contains(&node.path) {
        for child in &node.children {
            push_visible(tree, *child, collapsed, nodes);
        }
    }
}

/// Returns the rows of the tree of files for `range` (GITSTASH-026).
fn file_rows(tree: &SectionTree, visible: &[usize], range: Range<usize>, collapsed: &BTreeSet<RepositoryPath>) -> Vec<TreeRow> {
    range
        .filter_map(|position| {
            let node_index = *visible.get(position)?;
            let node = tree.node(node_index)?;
            let is_expanded = node.is_folder && !collapsed.contains(&node.path);
            let expansion = if !node.is_folder {
                RowExpansion::None
            } else if is_expanded {
                RowExpansion::Expanded
            } else {
                RowExpansion::Collapsed
            };
            let icon_name =
                if node.is_folder { if is_expanded { "folder-open" } else { "folder-closed" } } else { file_icon(FileKind::of_path(Path::new(&node.name))) };
            let mut row = TreeRow { expansion, ..TreeRow::new(node.depth, shown_on_one_line(&node.name), icon_name) };
            row = row.with_tooltip(node.tooltip.clone());
            if node.is_folder {
                return Some(row.with_dimmed_text());
            }
            if let Some(letter) = node.letter {
                row = row.with_letter(letter);
            }
            Some(row)
        })
        .collect()
}

/// Registers the tool window of the stash details with the Git Changes window's tabs (GITSTASH-026).
///
/// # Errors
///
/// Returns a [`RegistrationError`] when the placeholder command of the link to the commit is registered already.
pub(crate) fn register_stash_details_window(app: &mut App, service: &Entity<GitService>, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    CommandDispatcher::register_placeholder(app, Command::new(VIEW_COMMIT_DETAILS, "View Commit Details"))?;
    let window = app.new(|context| StashDetailsWindow::new(service, context));
    let entry = ToolWindowEntry::new("Stash", &window, app);
    let registered = tool_window(entry, DefaultPlace::TabAfter(GIT_CHANGES_WINDOW)).closed_at_first();
    add_tool_window(app, docking, STASH_DETAILS_WINDOW, registered);
    window.update(app, StashDetailsWindow::sync_files);
    Ok(())
}
