//! The [`ProjectTableView`] type: draws the table of the projects in the window of the solution (NUGET-023, NUGET-096).

use std::ops::Range;

use gpui::{
    AnyElement, App, Context, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use rustide_commands::CommandArguments;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ActiveTheme, ListScrollBar, check_box, to_color, to_pixels};

use crate::{
    harmless_text::harmless_line,
    packages_commands::{CHECK_ALL_PROJECTS, CHECK_PROJECT},
    packages_window::PackagesWindow,
    row_places::RowPlaces,
    solution_change::use_in,
    solution_packages::{SolutionPackages, version_count},
    view_parts::{bold, on_click, with_argument},
};

/// The most rows that are drawn at once. The table is never as tall as that.
const MOST_ROWS: usize = 100;

/// Draws the projects of the solution with the versions of the selected package, only those that are in view.
pub(crate) struct ProjectTableView {
    /// The window whose projects they are.
    shown: Entity<PackagesWindow>,
    /// How far the table is scrolled.
    scroll: ScrollHandle,
    /// The scroll bar.
    bar: ListScrollBar,
    /// The subscription to the window.
    _subscription: Subscription,
}

/// What a row of the table says.
struct TableRow {
    /// The project file.
    path: String,
    /// Whether the row is checked.
    is_checked: bool,
    /// What the columns say: Project, Version, Installed and Package Level.
    texts: [SharedString; 4],
}

impl ProjectTableView {
    /// Creates the table of `shown`.
    pub(crate) fn new(shown: &Entity<PackagesWindow>, context: &mut Context<'_, Self>) -> Self {
        let subscription = context.observe(shown, |_, _, observer_context| observer_context.notify());
        Self { shown: shown.clone(), scroll: ScrollHandle::new(), bar: ListScrollBar::default(), _subscription: subscription }
    }

    /// Returns the rows in view, of `count` rows that are `row_height` tall each in a room of the height `room`.
    fn rows_in_view(&self, count: usize, row_height: f32, room: f32) -> Range<usize> {
        let top = -f32::from(self.scroll.offset().y);
        RowPlaces::new(0.0, (0..count).map(|_| row_height)).between(top, top + room, MOST_ROWS)
    }

    /// Returns what the row `row` says.
    fn row(&self, row: usize, app: &App) -> Option<TableRow> {
        let shown = self.shown.read(app);
        let packages = shown.solution_packages()?;
        let project = packages.projects().get(row)?;
        let used = use_in(packages.uses_of(&shown.selection()?.name), row);
        let text = |version: Option<&String>| version.map_or_default(|version| harmless_line(version));
        Some(TableRow {
            path: project.path.to_string_lossy().into_owned(),
            is_checked: shown.checked_projects().contains(&row),
            texts: [
                harmless_line(&project.name),
                text(used.and_then(|found| found.named_version.as_ref())),
                text(used.and_then(|found| found.installed_version.as_ref())),
                used.map_or("", |found| if found.is_top_level { "Top-level" } else { "Transitive" }).into(),
            ],
        })
    }

    /// Draws the row `row` at its place.
    fn render_row(&self, row: usize, window: &Window, app: &App) -> Option<AnyElement> {
        let said = self.row(row, app)?;
        let theme = ActiveTheme::of(app);
        let height = to_pixels(theme.metrics.packages_project_row_height);
        let name = format!("packages-project-{row}");
        let selector = name.clone();
        let check = check_box(said.is_checked, name.clone(), (theme.metrics.check_box_width, theme.metrics.check_box_height), window, app);
        let fill = to_color(theme.colors.packages_row_fill);
        Some(
            div()
                .id(name.clone())
                .debug_selector(move || selector)
                .group(name)
                .absolute()
                .left_0()
                .right_0()
                .top(height * row)
                .hover(move |style| style.bg(fill))
                .on_click(on_click((CHECK_PROJECT, with_argument("project", &said.path))))
                .child(columns(check.into_any_element(), said.texts, &theme.metrics))
                .into_any_element(),
        )
    }
}

impl Render for ProjectTableView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let shown = self.shown.read(context);
        let projects = shown.solution_packages().map_or_default(SolutionPackages::projects);
        let count = projects.len();
        let versions = shown.solution_packages().zip(shown.selection()).map_or(0, |(packages, selection)| version_count(packages.uses_of(&selection.name)));
        let is_all = count > 0 && shown.checked_projects().len() == count;
        let (row_height, table_height) = (metrics.packages_project_row_height.get(), metrics.packages_projects_height.get());
        let rows = self.rows_in_view(count, row_height, table_height - row_height);
        let drawn: Vec<AnyElement> = rows.filter_map(|row| self.render_row(row, window, context)).collect();
        let check = check_box(is_all, "packages-all-projects".to_owned(), (metrics.check_box_width, metrics.check_box_height), window, context);
        let heading = div()
            .id("packages-all-projects")
            .debug_selector(|| "packages-all-projects".to_owned())
            .group("packages-all-projects")
            .flex_none()
            .font_weight(FontWeight::BOLD)
            .border_b_1()
            .border_color(to_color(theme.colors.packages_line))
            .on_click(on_click((CHECK_ALL_PROJECTS, CommandArguments::default())))
            .child(columns(check.into_any_element(), ["Project", "Version", "Installed", "Package Level"].map(Into::into), metrics));
        let all_rows = div().relative().w_full().h(to_pixels(metrics.packages_project_row_height) * count).children(drawn);
        let scrolled = div().id("packages-projects-rows").size_full().pr(px(ListScrollBar::WIDTH)).overflow_y_scroll().track_scroll(&self.scroll);
        let bar = self.bar.render(&self.scroll, "packages-projects-scroll-bar", |this: &mut Self| &mut this.bar, &theme, context);
        let table = div()
            .debug_selector(|| "packages-projects".to_owned())
            .h(to_pixels(metrics.packages_projects_height))
            .flex()
            .flex_col()
            .overflow_hidden()
            .border_1()
            .border_color(to_color(theme.colors.packages_line))
            .child(heading)
            .child(div().relative().flex_1().min_h_0().child(scrolled.child(all_rows)).child(bar));
        let count_line = div().debug_selector(|| "packages-version-count".to_owned()).flex().gap(to_pixels(metrics.packages_control_gap));
        div().flex().flex_col().gap(to_pixels(metrics.packages_control_gap)).child(count_line.child(bold("Versions:")).child(versions.to_string())).child(table)
    }
}

/// Draws a row of the table: its check box and the texts of the columns. A text that is too long is cut off.
fn columns(check: AnyElement, texts: [SharedString; 4], metrics: &ThemeMetrics) -> AnyElement {
    let gap = to_pixels(metrics.packages_control_gap) / 2.0;
    let [project, version, installed, level] = texts;
    let cell = |text: SharedString| div().px(gap).whitespace_nowrap().overflow_hidden().child(text);
    let narrow = |text: SharedString| cell(text).flex_none().w(to_pixels(metrics.packages_project_version_width));
    div()
        .h(to_pixels(metrics.packages_project_row_height))
        .px(gap)
        .flex()
        .items_center()
        .child(div().flex_none().child(check))
        .child(cell(project).flex_1().min_w_0())
        .child(narrow(version))
        .child(narrow(installed))
        .child(cell(level).flex_none().w(to_pixels(metrics.packages_project_level_width)))
        .into_any_element()
}
