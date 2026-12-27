//! The [`CommitDetailsTab`] type: the details of a commit in a tab of their own (GITHISTORY-050).

use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Point, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div,
};
use rustide_commands::MenuItem;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, DocumentEntry, DocumentView, DocumentVisibility, DocumentWell, MenuPopup, MenuPopupEvent, SecondView, TextPart, menu_rows_state, to_color,
    to_pixels,
};
use rustide_workspace::TabWords;

use crate::{
    GitService, HistoryCommit, RepositoryPath,
    changes_model::{shown_in_lines, shown_on_one_line},
    commit_details_files::{CommitDetailsFiles, CommitDetailsFilesEvent},
    commit_files_state::told_problem,
    returning_tabs::words_of_commit_details,
    tab_repository::{TabRepository, tab_identifier},
};

/// The details of a commit shown in a tab of their own (GITHISTORY-050).
pub(crate) struct CommitDetailsTab {
    /// The commit whose details are shown.
    commit: HistoryCommit,
    /// The files that the commit changed, with the comparison of the chosen one (COMPARE-072).
    files: Entity<CommitDetailsFiles>,
    /// The identifier under which the document well keeps the tab.
    path: PathBuf,

    /// The title that the tab shows.
    title: SharedString,
    /// The focus handle of the view.
    focus_handle: FocusHandle,
    /// The file whose context menu was asked for, and where. The menu opens at the next drawing.
    wanted_menu: Option<(PathBuf, Point<Pixels>)>,
    /// The context menu of a file, while it is open.
    menu: Option<OpenMenu>,
    /// Draws the tab again when something about the files changes, and opens their context menu.
    _subscriptions: [Subscription; 2],
}

/// A context menu that is open.
struct OpenMenu {
    /// The menu.
    popup: Entity<MenuPopup>,
    /// Its rows.
    rows: Vec<MenuItem>,
    /// Follows the menu until it ends.
    _closing: Subscription,
}

impl CommitDetailsTab {
    /// Creates the tab of `commit` in `repository`, which is kept as `path`.
    fn new(service: &Entity<GitService>, repository: TabRepository, commit: HistoryCommit, path: PathBuf, context: &mut Context<'_, Self>) -> Self {
        let title = SharedString::from(format!("Commit {}", commit.short_id()));

        let files = context.new(|files_context| {
            let mut files = CommitDetailsFiles::new(service, files_context);
            files.show_in(Ok(repository), Some(&commit.id), files_context);
            files
        });
        let subscriptions = [
            context.observe(&files, |_, _, observe_context| observe_context.notify()),
            context.subscribe(&files, |this, _, event, event_context| match event {
                CommitDetailsFilesEvent::MenuRequested(file, position) => {
                    this.wanted_menu = Some((file.clone(), *position));
                    event_context.notify();
                }
                CommitDetailsFilesEvent::Began | CommitDetailsFilesEvent::Arrived => {}
            }),
        ];
        Self { commit, files, path, title, focus_handle: context.focus_handle(), wanted_menu: None, menu: None, _subscriptions: subscriptions }
    }

    /// Returns the files of the commit.
    pub(crate) const fn files(&self) -> &Entity<CommitDetailsFiles> {
        &self.files
    }

    /// Opens the context menu that was asked for, which is that of the details in the window (GITHISTORY-050).
    fn open_wanted_menu(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some((file, position)) = self.wanted_menu.take() else { return };
        let rows = self.files.read(context).context_menu(&file, context);
        let shown = rows.clone();
        let popup = context.new(|popup_context| MenuPopup::new(shown, position, window, popup_context));
        let closing = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, event_context| match event {
            MenuPopupEvent::Dismissed => {
                this.menu = None;
                event_context.notify();
            }
        });
        self.menu = Some(OpenMenu { popup, rows, _closing: closing });
    }

    /// Draws the part at the right: what the commit is, and the tree of its files.
    fn render_right(&self, theme: &Theme, app: &App) -> AnyElement {
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let files = self.files.read(app);
        let sentence = if files.is_reading() {
            Some("Reading the files of the commit...")
        } else if files.files().is_empty() {
            Some("This commit changes no files.")
        } else {
            None
        };
        let tree = div().debug_selector(|| "git-details-changes-tree".to_owned()).relative().flex_1().min_h_0();
        let tree = tree.border_1().border_color(to_color(colors.git_box_border));
        let tree = match (files.render_problem(theme), sentence) {
            (Some(problem), _) => tree.child(problem),
            (None, Some(told)) => tree.p(to_pixels(metrics.git_history_gap_medium)).text_color(to_color(colors.text_secondary)).child(told),
            (None, None) => tree.child(CommitDetailsFiles::render_tree(&self.files, app)),
        };
        let person = shown_on_one_line(&format!("{} <{}>  {}", self.commit.author.name, self.commit.author.email, self.commit.author_date));
        let message = div()
            .id("git-commit-details-tab-message")
            .w_full()
            .flex_none()
            .max_h(to_pixels(metrics.git_history_message_max_height))
            .overflow_y_scroll()
            .border_1()
            .border_color(to_color(colors.git_box_border))
            .bg(to_color(colors.git_box_fill))
            .p(to_pixels(metrics.git_history_gap_medium))
            .whitespace_normal()
            .child(shown_in_lines(&self.commit.message));
        div()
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
            .child(div().debug_selector(|| "git-commit-details-tab-title".to_owned()).font_weight(gpui::FontWeight::BOLD).child(self.title.clone()))
            .child(div().text_color(to_color(colors.git_history_meta_text)).child(person))
            .child(message)
            .child(div().font_weight(gpui::FontWeight::BOLD).child(files.heading()))
            .child(tree)
            .into_any_element()
    }
}

/// Returns what the tab with the details of the commit `id` of the repository at `top_folder` is kept as.
pub(crate) fn commit_details_identifier(top_folder: &Path, id: &str, app: &mut App) -> PathBuf {
    tab_identifier("commit-details", top_folder, id, app)
}

/// Opens the details of `commit` of `repository` in a tab of its own, or brings its tab to the front when it is open (GITHISTORY-050). With a `file` they show
/// that one, on behalf of whoever runs the command.
///
/// # Errors
///
/// Returns why the tab could not be opened, or why it does not show the file.
pub(crate) fn open_commit_details_tab(
    service: &Entity<GitService>,
    documents: &Entity<DocumentWell>,
    repository: TabRepository,
    commit: HistoryCommit,
    file: Option<RepositoryPath>,
    app: &mut App,
) -> Result<(), String> {
    let path = commit_details_identifier(&repository.top_folder, &commit.id, app);
    // One that came back with its solution and was not opened yet has the same identifier, and is replaced.
    let existing = documents.read(app).find(&path).and_then(|entry| entry.view().clone().downcast::<CommitDetailsTab>().ok());
    let tab = if let Some(view) = existing {
        documents.update(app, |well, context| well.activate(&path, context)).map_err(|error| error.to_string())?;
        Some(view)
    } else {
        let view = app.new(|context| CommitDetailsTab::new(service, repository, commit, path, context));
        let entry = DocumentEntry::new(&view, app);
        documents.update(app, |well, context| well.open(entry, context));
        Some(view)
    };
    let Some((shown, wanted)) = tab.zip(file) else { return Ok(()) };
    let files = shown.read(app).files().clone();
    files.update(app, |details, context| details.choose_when_read(wanted, context))
}

impl Focusable for CommitDetailsTab {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl DocumentView for CommitDetailsTab {
    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn path(&self) -> &Path {
        &self.path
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

    fn state(&self, app: &App) -> serde_json::Value {
        let files = self.files.read(app);
        serde_json::json!({
            "kind": "commit-details",
            "commit": self.commit.id,
            "message": self.commit.message,
            "author": { "name": self.commit.author.name, "email": self.commit.author.email },
            "committer": { "name": self.commit.committer.name, "email": self.commit.committer.email },
            "date": self.commit.author_date,
            "fileCount": files.files().len(),
            "problem": told_problem(files.problem(), app),
            "contextMenu": menu_rows_state(self.menu.as_ref().map_or(&[][..], |menu| &menu.rows), app),
        })
    }

    fn words(&self, app: &App) -> Option<TabWords> {
        Some(words_of_commit_details(&self.files.read(app).repository().ok()?.top_folder, &self.commit.id))
    }

    fn held_view(&self, app: &App) -> Option<AnyView> {
        self.files.read(app).comparison.view().map(|comparison| comparison.clone().into())
    }

    fn text_parts(&self, app: &App) -> Result<Vec<TextPart>, String> {
        self.files.read(app).comparison.view().map_or_else(|| Ok(Vec::new()), |comparison| comparison.read(app).text_parts(app))
    }

    fn second_view(&self, app: &App) -> Option<SecondView> {
        self.files.read(app).comparison.view()?.read(app).second_view(app)
    }

    fn set_visibility(&mut self, visibility: DocumentVisibility, context: &mut Context<'_, Self>) {
        self.files.update(context, |files, files_context| files.set_comparison_visibility(visibility, files_context));
    }
}

impl Render for CommitDetailsTab {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.open_wanted_menu(window, context);
        let own_focus = self.focus_handle.clone();
        self.files.update(context, |files, files_context| files.keep_keyboard_of_comparison(&own_focus, window, files_context));
        let theme = ActiveTheme::of(context);
        div()
            .debug_selector(|| "git-commit-details-tab".to_owned())
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .flex()
            .flex_row()
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .child(self.files.read(context).comparison.render(&theme))
            .child(self.render_right(&theme, context))
            .children(self.menu.as_ref().map(|menu| menu.popup.clone()))
    }
}
