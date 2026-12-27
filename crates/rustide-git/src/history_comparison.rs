//! The comparison in the details of a commit, in the Git Repository window and in a tab (GITHISTORY-050, COMPARE-072).

use std::{mem, path::PathBuf};

use gpui::{
    AnyElement, AsyncApp, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString,
    Styled as _, Task, WeakEntity, Window, div,
};
use rustide_editor_view::{ComparisonDocument, ComparisonOfVersions};
use rustide_theme::Theme;
use rustide_user_interface::{DocumentView as _, DocumentVisibility, to_color, to_pixels};

use crate::{GitService, RepositoryPath, commit_details_files::CommitDetailsFiles};

/// The comparison of the file that is selected in the details of a commit.
pub(crate) struct DetailsComparison {
    /// The commit and the file in it that are shown, or are being read.
    wanted: Option<(String, RepositoryPath)>,
    /// The top folder of the repository that the commit is of. A copy has the same commits (GITBASE-104).
    top_folder: Option<PathBuf>,
    /// What is shown.
    shown: ShownComparison,
    /// The comparison that was replaced, until it is known whether it had the keyboard.
    replaced: Option<Entity<ComparisonDocument>>,
    /// Where the tab with the details is, which the comparison is told.
    visibility: DocumentVisibility,
    /// The reading of the versions, which ends when it is dropped.
    reading: Option<Task<()>>,
}

/// What stands where the comparison is.
enum ShownComparison {
    /// Nothing: no file is selected, or the first one is being read.
    Nothing,
    /// The comparison.
    Comparison(Entity<ComparisonDocument>),
    /// Why there is none.
    Sentence(SharedString),
}

impl DetailsComparison {
    /// Creates it for a tab that shows no details and is not open yet.
    pub(crate) const fn new() -> Self {
        Self { wanted: None, top_folder: None, shown: ShownComparison::Nothing, replaced: None, visibility: DocumentVisibility::Hidden, reading: None }
    }

    /// Returns the comparison that is shown.
    pub(crate) const fn view(&self) -> Option<&Entity<ComparisonDocument>> {
        if let ShownComparison::Comparison(view) = &self.shown { Some(view) } else { None }
    }

    /// Draws the comparison, or why there is none, in the part of the details that is left for it.
    pub(crate) fn render(&self, theme: &Theme) -> AnyElement {
        let part = div().debug_selector(|| "git-details-comparison".to_owned()).flex_1().min_w_0().h_full().overflow_hidden();
        match &self.shown {
            ShownComparison::Nothing => part.into_any_element(),
            ShownComparison::Comparison(view) => {
                part.child(div().debug_selector(|| "git-details-comparison-view".to_owned()).size_full().child(view.clone())).into_any_element()
            }
            ShownComparison::Sentence(sentence) => part
                .p(to_pixels(theme.metrics.git_history_gap_medium))
                .text_color(to_color(theme.colors.text_secondary))
                .child(sentence.clone())
                .into_any_element(),
        }
    }
}

impl CommitDetailsFiles {
    /// Shows the comparison of `wanted`, a commit and a file in it, once its versions are read. Until then the one before stays. Without a file there is none.
    pub(crate) fn follow_chosen_file(&mut self, wanted: Option<(String, RepositoryPath)>, service: &Entity<GitService>, context: &mut Context<'_, Self>) {
        let top_folder = self.repository().ok().map(|repository| repository.top_folder.clone()).filter(|_| wanted.is_some());
        if wanted == self.comparison.wanted && top_folder == self.comparison.top_folder {
            return;
        }
        self.comparison.wanted.clone_from(&wanted);
        self.comparison.top_folder = top_folder;
        let Some((commit, file)) = wanted else {
            self.comparison.reading = None;
            self.replace_comparison(ShownComparison::Nothing);
            context.notify();
            return;
        };
        let reading = match self.repository() {
            Ok(repository) => service.read(context).read_with_previous(repository.clone(), &file, &commit, context),
            Err(sentence) => Task::ready(Err(sentence)),
        };
        self.comparison.reading = Some(context.spawn(async move |details: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let versions = reading.await;
            let shown = details.update(task_context, |this, update_context| this.show_details_comparison(versions, update_context));
            tracing::trace!(is_there = shown.is_ok(), "a file of a commit was read");
        }));
    }

    /// Shows `versions`, or why they could not be read. An agent may read of them what it may read of any comparison that is open (COMPARE-105).
    fn show_details_comparison(&mut self, versions: Result<ComparisonOfVersions, String>, context: &mut Context<'_, Self>) {
        let shown = match versions.and_then(|both| both.create(context)) {
            Ok(view) => {
                let visibility = self.comparison.visibility;
                view.update(context, |created, view_context| created.set_visibility(visibility, view_context));
                ShownComparison::Comparison(view)
            }
            Err(sentence) => ShownComparison::Sentence(sentence.into()),
        };
        self.replace_comparison(shown);
        context.notify();
    }

    /// Puts `shown` in the place of what is there.
    fn replace_comparison(&mut self, shown: ShownComparison) {
        if let ShownComparison::Comparison(before) = mem::replace(&mut self.comparison.shown, shown) {
            // One that was never drawn cannot have the keyboard.
            self.comparison.replaced.get_or_insert(before);
        }
    }

    /// Gives the keyboard to what stands in the place of a comparison that had it, or to `tab`, which shows the details, when nothing does.
    pub(crate) fn keep_keyboard_of_comparison(&mut self, tab: &FocusHandle, window: &mut Window, context: &mut Context<'_, Self>) {
        let had_keyboard = self.comparison.replaced.take().is_some_and(|before| before.focus_handle(context).contains_focused(window, context));
        if had_keyboard {
            let handle = self.comparison.view().map_or_else(|| tab.clone(), |view| view.focus_handle(context));
            window.defer(context, move |deferred_window, app| deferred_window.focus(&handle, app));
        }
    }

    /// Tells the comparison where the tab with the details is.
    pub(crate) fn set_comparison_visibility(&mut self, visibility: DocumentVisibility, context: &mut Context<'_, Self>) {
        self.comparison.visibility = visibility;
        if let Some(view) = self.comparison.view().cloned() {
            view.update(context, |shown, view_context| shown.set_visibility(visibility, view_context));
        }
    }
}
