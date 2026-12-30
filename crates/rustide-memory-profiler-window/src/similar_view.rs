//! The [`SimilarView`] type.

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, ViewSplit, ViewSplitStyle, to_color, to_pixels};

use crate::{
    dominator_view::view_split_style,
    holding_view::{DrawnObject, HoldingView},
    memory_analysis::MemoryAnalysis,
    shown_examples::ShownExamples,
    table_kind::TableKind,
    table_view::TableView,
};

/// What stands at the right before a group is selected.
const NOTHING_SELECTED: &str = "Select a group to see two ways in which its objects are held.";

/// How the groups and the paths beside them divide the width, or the height in a narrow document (MEMPROF-075).
const GROUPS_SPLIT: ViewSplitStyle = view_split_style("memory-profiler-groups-splitter");

/// The groups of similar objects at the left, and two paths of the selected one at the right, or below them (MEMPROF-075). What they show belongs to the
/// [`MemoryAnalysis`].
pub(crate) struct SimilarView {
    /// What the document shows.
    analysis: Entity<MemoryAnalysis>,
    /// The groups, in the table that the document has for all of them.
    table: Entity<TableView>,
    /// The drawings of the two paths.
    paths: [Entity<HoldingView>; 2],
    /// The border between both.
    split: ViewSplit,
    /// The subscription that draws it again when the analysis changes.
    _observation: Subscription,
}

impl SimilarView {
    /// Creates the view of the similar objects that `analysis` shows, with the groups in `table`.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, table: &Entity<TableView>, context: &mut Context<'_, Self>) -> Self {
        let share = analysis.read(context).view_share(TableKind::Similar);
        let observation = context.observe(analysis, |this, observed, observer_context| {
            this.split.set_share(observed.read(observer_context).view_share(TableKind::Similar));
            observer_context.notify();
        });
        let paths = [0, 1].map(|place| context.new(|path_context| HoldingView::new(analysis, DrawnObject::Example(place), path_context)));
        Self { analysis: analysis.clone(), table: table.clone(), paths, split: ViewSplit::new(GROUPS_SPLIT, share), _observation: observation }
    }

    /// Returns the focus handles of the two drawings.
    pub(crate) fn path_focus(&self, app: &App) -> Vec<FocusHandle> {
        self.paths.iter().map(|path| path.focus_handle(app)).collect()
    }

    /// Returns the paths of the selected group beside each other, or the text in place of them.
    fn render_paths(&self, theme: &Theme, app: &App) -> Div {
        let examples = self.analysis.read(app).examples();
        let message = examples.map_or(Some(NOTHING_SELECTED), ShownExamples::message).map(|text| {
            let line = div().debug_selector(|| "memory-profiler-paths-message".to_owned()).flex_none().p(to_pixels(theme.metrics.list_cell_inset));
            line.child(text.to_owned())
        });
        let count = examples.map_or(0, |known| known.paths().len());
        let shown = self.paths.iter().take(count).enumerate().map(|(place, path)| -> AnyElement {
            let part = div().flex_1().min_w_0().h_full().child(path.clone());
            let border = to_color(theme.colors.pane_border);
            if place > 0 { part.border_l_1().border_color(border).into_any_element() } else { part.into_any_element() }
        });
        let drawings = div().flex_1().min_h_0().flex().children(shown);
        div().size_full().flex().flex_col().children(message).child(drawings)
    }
}

impl Render for SimilarView {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let parts = (self.table.clone().into_any_element(), self.render_paths(&theme, context).into_any_element());
        div().size_full().flex().flex_col().child(self.split.render(parts, |this: &mut Self| &mut this.split, &theme, context))
    }
}
