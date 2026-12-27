//! The [`WaitingTab`] type.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    App, AsyncApp, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Task,
    WeakEntity, Window, div,
};
use rustide_commands::{CommandOrigin, Guarded, ReadingNeeds};
use rustide_workspace::{DocumentPlace, TabWords};
use serde_json::{Value, json};

use crate::{ActiveTheme, AgentPermissions, CommandDispatcher, DocumentView, DocumentVisibility, ReturningTab, main_document_well, to_color, to_pixels};

/// What stands in the place of a tab that came back with its solution until its feature has opened it, which begins when it is shown (SOLSTATE-035).
pub(crate) struct WaitingTab {
    /// What its feature said about it.
    tab: ReturningTab,
    /// The words that it came from, which are remembered again as long as it was not opened.
    words: TabWords,
    /// Opens it. Dropping the task gives that up.
    opening: Option<Task<()>>,
    /// Why it was not opened when that was tried last.
    problem: Option<SharedString>,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl WaitingTab {
    /// Creates what waits in the place of `tab`, which came from `words`.
    pub(crate) fn new(tab: ReturningTab, words: TabWords, context: &Context<'_, Self>) -> Self {
        Self { tab, words, opening: None, problem: None, focus_handle: context.focus_handle() }
    }

    /// Returns where the user was in the text.
    pub(crate) fn place_to_return_to(&self) -> Option<DocumentPlace> {
        self.words.place.clone()
    }

    /// Returns whether its feature opens the tab now.
    pub(crate) const fn is_opening(&self) -> bool {
        self.opening.is_some()
    }

    /// Lets the tab be kept as `identifier` from now on. The well has to be told ([`crate::DocumentWell::replace`]).
    pub(crate) fn keep_as(&mut self, identifier: PathBuf) {
        self.tab.identifier = identifier;
    }

    /// Lets the feature open the tab, once whatever happens now is over. It is done for the person, whoever has shown the tab.
    fn begin(&mut self, context: &mut Context<'_, Self>) {
        let open = Rc::clone(&self.tab.open);
        self.problem = None;
        self.opening = Some(context.spawn(async move |view: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let opened = task_context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::User, |open_app| open(open_app))).await;
            // When the tab was opened, this view and the task went with it.
            if let Err(error) = view.update(task_context, |this, update_context| this.end(opened, update_context)) {
                tracing::debug!(%error, "a tab that came back was opened or closed");
            }
        }));
        context.notify();
    }

    /// Says why the tab was not opened, or closes when what it shows was open in another tab.
    fn end(&mut self, opened: Result<(), String>, context: &mut Context<'_, Self>) {
        self.opening = None;
        match opened {
            Ok(()) => {
                let (identifier, own_id) = (self.tab.identifier.clone(), context.entity_id());
                context.defer(move |app| {
                    let Some(well) = main_document_well(app) else { return };
                    if well.read(app).find(&identifier).is_some_and(|entry| entry.view().entity_id() == own_id)
                        && let Err(error) = well.update(app, |open, well_context| open.close(&identifier, well_context))
                    {
                        tracing::debug!(%error, "a tab whose content is open elsewhere was closed already");
                    }
                });
            }
            Err(reason) => self.problem = Some(reason.into()),
        }
        context.notify();
    }
}

impl Focusable for WaitingTab {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for WaitingTab {
    fn render(&mut self, _: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let said = self.problem.clone().unwrap_or_else(|| "Opening...".into());
        div()
            .debug_selector(|| "waiting-tab".to_owned())
            .track_focus(&self.focus_handle)
            .size_full()
            .p(to_pixels(theme.metrics.git_history_gap_medium))
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .font_family(theme.fonts.user_interface_family)
            .text_size(to_pixels(theme.fonts.user_interface_size))
            .child(said)
    }
}

impl DocumentView for WaitingTab {
    fn title(&self) -> SharedString {
        self.tab.title.clone()
    }

    fn guarded_title(&self) -> Option<Guarded<SharedString>> {
        self.tab.guarded_title.clone()
    }

    fn tooltip(&self) -> SharedString {
        self.tab.tooltip.clone()
    }

    fn path(&self) -> &Path {
        &self.tab.identifier
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn icon_name(&self) -> &'static str {
        self.tab.icon_name
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, app: &App) -> Value {
        // The reason can name a file or a branch, and whether that is open to an agent is not known here.
        let problem = self.problem.clone().map(|reason| Guarded::new(reason, ReadingNeeds::of_closed_file()));
        let told = problem.map(|reason| AgentPermissions::read(app, &reason).map_or_else(|_| "It cannot be opened.".to_owned(), SharedString::to_string));
        json!({ "kind": "waiting", "isLoading": self.opening.is_some(), "problem": told })
    }

    fn is_loading(&self) -> bool {
        self.opening.is_some()
    }

    fn words(&self, _: &App) -> Option<TabWords> {
        Some(self.words.clone())
    }

    fn set_visibility(&mut self, visibility: DocumentVisibility, context: &mut Context<'_, Self>) {
        if visibility == DocumentVisibility::Shown && self.opening.is_none() {
            self.begin(context);
        }
    }
}
