//! The comparison in the details of a commit in the Git Repository window (GITHISTORY-050, COMPARE-072).

use std::mem;

use gpui::{
    AnyElement, AsyncApp, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString, Styled as _, Task,
    WeakEntity, Window, div,
};
use rustide_editor_view::{ComparisonDocument, ComparisonOfVersions};
use rustide_theme::Theme;
use rustide_user_interface::{DocumentView as _, DocumentVisibility, to_color, to_pixels};

use crate::{GitRepositoryWindow, RepositoryPath};

/// The comparison of the file that is selected in the details of a commit.
pub(crate) struct DetailsComparison {
    /// The commit and the file in it that are shown, or are being read.
    wanted: Option<(String, RepositoryPath)>,
    /// What is shown.
    shown: ShownComparison,
    /// The comparison that was replaced, until it is known whether it had the keyboard.
    replaced: Option<Entity<ComparisonDocument>>,
    /// Where the window's tab is, which the comparison is told.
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
    /// Creates it for a window that shows no details, whose tab is not open yet.
    pub(crate) const fn new() -> Self {
        Self { wanted: None, shown: ShownComparison::Nothing, replaced: None, visibility: DocumentVisibility::Hidden, reading: None }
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

impl GitRepositoryWindow {
    /// Shows the comparison of the file that is selected in the details, once its versions are read. Until then the one before stays. Without details there is
    /// none.
    pub(crate) fn follow_selected_file(&mut self, context: &mut Context<'_, Self>) {
        let wanted = self.selected_file_of_details();
        if wanted == self.details_comparison.wanted {
            return;
        }
        self.details_comparison.wanted.clone_from(&wanted);
        let Some((commit, file)) = wanted else {
            self.details_comparison.reading = None;
            self.replace_comparison(ShownComparison::Nothing);
            context.notify();
            return;
        };
        let reading = self.service.read(context).read_with_previous(&file, &commit, context);
        self.details_comparison.reading = Some(context.spawn(async move |window: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let versions = reading.await;
            let shown = window.update(task_context, |this, update_context| this.show_details_comparison(versions, update_context));
            tracing::trace!(is_there = shown.is_ok(), "a file of a commit was read");
        }));
    }

    /// Shows `versions`, or why they could not be read. An agent may read of them what it may read of any comparison that is open (COMPARE-105).
    fn show_details_comparison(&mut self, versions: Result<ComparisonOfVersions, String>, context: &mut Context<'_, Self>) {
        let shown = match versions.and_then(|both| both.create(context)) {
            Ok(view) => {
                let visibility = self.details_comparison.visibility;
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
        if let ShownComparison::Comparison(before) = mem::replace(&mut self.details_comparison.shown, shown) {
            // One that was never drawn cannot have the keyboard.
            self.details_comparison.replaced.get_or_insert(before);
        }
    }

    /// Gives the keyboard to what stands in the place of a comparison that had it, or to the window when nothing does.
    pub(crate) fn keep_keyboard_of_comparison(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let had_keyboard = self.details_comparison.replaced.take().is_some_and(|before| before.focus_handle(context).contains_focused(window, context));
        if had_keyboard {
            let handle = self.details_comparison.view().map_or_else(|| self.focus_handle(context), |view| view.focus_handle(context));
            window.defer(context, move |deferred_window, app| deferred_window.focus(&handle, app));
        }
    }

    /// Tells the comparison where the window's tab is.
    pub(crate) fn set_comparison_visibility(&mut self, visibility: DocumentVisibility, context: &mut Context<'_, Self>) {
        self.details_comparison.visibility = visibility;
        if let Some(view) = self.details_comparison.view().cloned() {
            view.update(context, |shown, view_context| shown.set_visibility(visibility, view_context));
        }
    }
}
