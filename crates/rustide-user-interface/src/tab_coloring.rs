//! The [`TabColoring`] type: what decides the colors of the document tabs (DOCWELL-013).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Subscription, Task, WeakEntity};
use rustide_workspace::SolutionTree;

use crate::{
    DocumentEntry, DocumentWell, SettingsRegistry, SolutionService, color_tabs_by::ColorTabsBy, document_well_settings::COLOR_TABS_BY, tab_color::TabColor,
};

/// The color of each document in a list, by its path.
pub(crate) type ColorsByPath = HashMap<PathBuf, Option<TabColor>>;

/// What decides the colors of a document well's tabs, and the work to find them again when that changes.
///
/// Each open document keeps its color, so drawing the tabs looks nothing up. The colors are found when a document opens and when the setting or the solution's
/// tree changes. By project that takes a look at every project for every document, so for all documents at once it is done in the background.
#[derive(Debug, Default)]
pub(crate) struct TabColoring {
    /// What decides the colors, as the setting said last.
    choice: ColorTabsBy,
    /// The solution whose projects have colors; `None` until the shell says which it is.
    solution: Option<Entity<SolutionService>>,
    /// The version of the solution's tree that the colors are from, or are being found for.
    tree_version: Option<u64>,
    /// Finds the colors of all documents by project; dropping it stops that.
    search: Option<Task<()>>,
    /// Follow the setting and the solution.
    _subscriptions: Vec<Subscription>,
}

impl TabColoring {
    /// Colors the tabs of the document well that `context` updates as the setting says, from now on, by the projects of `solution`.
    pub(crate) fn new(solution: &Entity<SolutionService>, context: &mut Context<'_, DocumentWell>) -> Self {
        let subscriptions = vec![
            context.observe_global::<SettingsRegistry>(|well, context| {
                let choice = SettingsRegistry::get(context, &COLOR_TABS_BY);
                if choice != well.coloring().choice {
                    well.coloring_mut().choice = choice;
                    well.color_again(context);
                }
            }),
            context.observe(solution, |well, changed_solution, context| {
                let version = changed_solution.read(context).tree().map(|tree| tree.version());
                if well.coloring().choice == ColorTabsBy::Project && version != well.coloring().tree_version {
                    well.color_again(context);
                }
            }),
        ];
        Self {
            choice: SettingsRegistry::get(context, &COLOR_TABS_BY),
            solution: Some(solution.clone()),
            tree_version: None,
            search: None,
            _subscriptions: subscriptions,
        }
    }

    /// Returns the path that decides the color of the tab of `entry`: the one of its file, or of the project that it is about when the tabs are colored by
    /// project (DOCWELL-040). It is `None` for a tab that has no color.
    pub(crate) fn colored_path<'entry>(&self, entry: &'entry DocumentEntry) -> Option<&'entry Path> {
        if entry.is_file_document() { Some(entry.path()) } else { entry.colored_project().filter(|_| self.choice == ColorTabsBy::Project) }
    }

    /// Returns the color of the tab of `entry` as things are now, or `None` when it has none.
    pub(crate) fn color_of(&self, entry: &DocumentEntry, app: &App) -> Option<TabColor> {
        self.color_of_path(self.colored_path(entry)?, app)
    }

    /// Returns the color that `path` gives a tab as things are now, or `None` when it gives none.
    fn color_of_path(&self, path: &Path, app: &App) -> Option<TabColor> {
        match self.choice {
            ColorTabsBy::FileExtension => Some(TabColor::of_file(path)),
            ColorTabsBy::Project => self.tree(app).and_then(|tree| tree.project_position(path)).map(TabColor::of_project),
            ColorTabsBy::None => None,
        }
    }

    /// Finds the colors of the documents at `paths` again. Returns them when that is quick; by project it is not, and they are given to the document well when
    /// they are found.
    pub(crate) fn find_colors(&mut self, paths: Vec<PathBuf>, context: &Context<'_, DocumentWell>) -> Option<ColorsByPath> {
        self.search = None;
        let tree = (self.choice == ColorTabsBy::Project).then(|| self.tree(context)).flatten();
        self.tree_version = tree.as_ref().map(|tree| tree.version());
        let Some(tree) = tree else {
            return Some(paths.into_iter().map(|path| (path.clone(), self.color_of_path(&path, context))).collect());
        };
        // The tree moves into the background, so that when it was replaced meanwhile, its nodes are not dropped on the UI thread.
        let found = context.background_spawn(async move {
            paths.into_iter().map(|path| (path.clone(), tree.project_position(&path).map(TabColor::of_project))).collect::<ColorsByPath>()
        });
        self.search = Some(context.spawn(async move |well: WeakEntity<DocumentWell>, task_context: &mut AsyncApp| {
            let colors = found.await;
            if well.update(task_context, |this, well_context| this.set_tab_colors(&colors, well_context)).is_err() {
                tracing::debug!("the colors of the document tabs were found after their document well was gone");
            }
        }));
        None
    }

    /// Returns the latest tree of the solution, while one is open.
    fn tree(&self, app: &App) -> Option<Arc<SolutionTree>> {
        self.solution.as_ref().and_then(|solution| solution.read(app).tree())
    }
}
