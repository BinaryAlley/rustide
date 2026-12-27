//! The [`CommitDetailsTab`] type: the details of a commit in a tab of their own (GITHISTORY-050).

use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div,
};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, DocumentEntry, DocumentView, DocumentVisibility, DocumentWell, SecondView, TextPart, to_color, to_pixels};

use crate::{GitService, HistoryCommit, commit_details_files::CommitDetailsFiles};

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
    /// Draws the tab again when something about the files changes.
    _subscription: Subscription,
}

impl CommitDetailsTab {
    /// Creates the tab of `commit`.
    fn new(service: &Entity<GitService>, commit: HistoryCommit, path: PathBuf, context: &mut Context<'_, Self>) -> Self {
        let title = SharedString::from(format!("Commit {}", commit.short_id()));
        let files = context.new(|files_context| {
            let mut files = CommitDetailsFiles::new(service, files_context);
            files.show(Some(&commit.id), files_context);
            files
        });
        let subscription = context.observe(&files, |_, _, observe_context| observe_context.notify());
        Self { commit, files, path, title, focus_handle: context.focus_handle(), _subscription: subscription }
    }

    /// Returns the files of the commit.
    pub(crate) const fn files(&self) -> &Entity<CommitDetailsFiles> {
        &self.files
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
            (None, None) => tree.child(files.tree().clone()),
        };
        let person = format!("{} <{}>  {}", self.commit.author.name, self.commit.author.email, self.commit.author_date);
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
            .child(self.commit.message.clone());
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

    fn state(&self, app: &App) -> serde_json::Value {
        let files = self.files.read(app);
        serde_json::json!({
            "kind": "commit-details",
            "commit": self.commit.id,
            "message": self.commit.message,
            "fileCount": files.files().len(),
            "problem": files.problem(),
        })
    }

    fn held_view(&self, app: &App) -> Option<AnyView> {
        self.files.read(app).comparison.view().map(|comparison| comparison.clone().into())
    }

    fn text_parts(&self, app: &App) -> Vec<TextPart> {
        self.files.read(app).comparison.view().map_or_else(Vec::new, |comparison| comparison.read(app).text_parts(app))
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
        let own_focus = self.focus_handle.clone();
        self.files.update(context, |files, files_context| files.keep_keyboard_of_comparison(&own_focus, window, files_context));
        let theme = ActiveTheme::of(context);
        div()
            .debug_selector(|| "git-commit-details-tab".to_owned())
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_row()
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .child(self.files.read(context).comparison.render(&theme))
            .child(self.render_right(&theme, context))
    }
}
