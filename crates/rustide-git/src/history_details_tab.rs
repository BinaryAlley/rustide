//! The [`CommitDetailsTab`] type: the details of a commit in a tab of their own (GITHISTORY-050).

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{
    App, AppContext as _, AsyncApp, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Task, Window, div,
};
use rustide_user_interface::{ActiveTheme, DocumentEntry, DocumentView, DocumentWell, to_color, to_pixels};

use crate::{CommitFile, GitService, HistoryCommit, RepositoryReader};

/// The details of a commit shown in a tab of their own (GITHISTORY-050).
pub(crate) struct CommitDetailsTab {
    /// The commit whose details are shown.
    commit: HistoryCommit,
    /// The files that the commit changed, once they were read.
    files: Vec<CommitFile>,
    /// Whether the files are still being read.
    is_loading: bool,
    /// The identifier under which the document well keeps the tab.
    path: PathBuf,
    /// The title that the tab shows.
    title: SharedString,
    /// The focus handle of the view.
    focus_handle: FocusHandle,
}

impl CommitDetailsTab {
    /// Creates the tab of `commit`.
    fn new(service: &Entity<GitService>, commit: HistoryCommit, path: PathBuf, context: &mut Context<'_, Self>) -> Self {
        let title = SharedString::from(format!("Commit {}", commit.short_id()));
        let focus_handle = context.focus_handle();
        let reader: Arc<dyn RepositoryReader> = service.read(context).repository_reader();
        let top_folder = service.read(context).state().snapshot().map(|snapshot| snapshot.top_folder.clone());
        let commit_id = commit.id.clone();
        let tab = context.entity();
        let is_loading = top_folder.is_some();
        if let Some(top_folder) = top_folder {
            context
                .spawn(async move |_, task_context: &mut AsyncApp| {
                    let reading = task_context.background_spawn(async move { reader.read_commit_files(&top_folder, &commit_id) }).await;
                    tab.update(task_context, |this, update_context| {
                        this.is_loading = false;
                        if let Ok(files) = reading {
                            this.files = files;
                        }
                        update_context.notify();
                    });
                })
                .detach();
        }
        Self { commit, files: Vec::new(), is_loading, path, title, focus_handle }
    }
}

/// Opens the details of `commit` in a tab of its own, or brings its tab to the front when it is open (GITHISTORY-050).
///
/// # Errors
///
/// Returns why the tab could not be opened.
pub(crate) fn open_commit_details_tab(
    service: &Entity<GitService>,
    documents: &Entity<DocumentWell>,
    commit: HistoryCommit,
    app: &mut App,
) -> Result<(), String> {
    let path = PathBuf::from(format!("commit-details:{}", commit.id));
    if documents.read(app).find(&path).is_some() {
        return documents.update(app, |well, context| well.activate(&path, context)).map_err(|error| error.to_string());
    }
    let entry = {
        let view = app.new(|context| CommitDetailsTab::new(service, commit, path, context));
        DocumentEntry::new(&view, app)
    };
    documents.update(app, |well, context| well.open(entry, context));
    Ok(())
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

    fn state(&self, _app: &App) -> serde_json::Value {
        serde_json::json!({ "kind": "commit-details", "commit": self.commit.id, "message": self.commit.message, "fileCount": self.files.len() })
    }
}

impl Render for CommitDetailsTab {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let inset = to_pixels(metrics.git_history_details_inset);
        let mut list = div().flex().flex_col().flex_1().min_h_0();
        if self.is_loading {
            list = list.child(div().text_color(to_color(theme.colors.text_secondary)).child("Reading the files of the commit..."));
        } else if self.files.is_empty() {
            list = list.child(div().text_color(to_color(theme.colors.text_secondary)).child("This commit changes no files."));
        } else {
            for file in &self.files {
                list = list.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(to_pixels(metrics.git_history_gap_small))
                        .h(to_pixels(metrics.git_history_row_height))
                        .child(div().flex_none().text_color(to_color(theme.colors.git_history_message_text)).child(file.letter()))
                        .child(div().min_w_0().truncate().child(file.path.to_shown_text())),
                );
            }
        }
        div()
            .debug_selector(|| "git-commit-details-tab".to_owned())
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .p(inset)
            .gap(to_pixels(metrics.git_history_gap_medium))
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .child(div().debug_selector(|| "git-commit-details-tab-title".to_owned()).font_weight(gpui::FontWeight::BOLD).child(self.title.clone()))
            .child(
                div()
                    .text_color(to_color(theme.colors.git_history_meta_text))
                    .child(format!("{} <{}>  {}", self.commit.author.name, self.commit.author.email, self.commit.author_date)),
            )
            .child(
                div()
                    .w_full()
                    .border_1()
                    .border_color(to_color(theme.colors.git_box_border))
                    .bg(to_color(theme.colors.git_box_fill))
                    .p(to_pixels(metrics.git_history_gap_medium))
                    .whitespace_normal()
                    .child(self.commit.message.clone()),
            )
            .child(list)
    }
}
