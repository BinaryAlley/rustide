//! The [`PackageListView`] type: draws the list of a NuGet window (NUGET-008 to NUGET-015).

use std::ops::Range;

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render,
    ScrollHandle, StatefulInteractiveElement as _, Styled, Subscription, Window, canvas, div, point, prelude::FluentBuilder as _, px,
};
use rustide_commands::CommandArguments;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ActiveTheme, CommandDispatcher, ListScrollBar, SettingsRegistry, check_box, icon, moving_line, to_color, to_pixels};

use crate::{
    harmless_text::{harmless_line, short_count},
    package_page::PackagePage,
    package_rows::{PackageGroup, PackageRow},
    package_search::PackageSearch,
    packages_commands::{CHECK_ALL_UPDATES, CHECK_UPDATE, LOAD_MORE, MOST_ROWS_IN_VIEW, SEARCH, SELECT_PACKAGE, SHOW_PAGE, SHOW_ROWS, TOGGLE_GROUP},
    packages_view_commands::{HIDE_LICENSE_NOTE, INSTALL, SHOW_LICENSE_NOTE, UNINSTALL, UPDATE, UPDATE_CHECKED, is_window_in_front},
    packages_window::PackagesWindow,
    row_places::RowPlaces,
    shown_pictures::ShownPictures,
    shown_row::{RowChange, ShownRow, installed_list, obstacle_text, weakness_text},
    view_parts::{action_link, bold, change_button, icon_button, labelled_check_box, line, on_click, run, web_link, with_argument},
};

/// The note about licenses (NUGET-009).
const LICENSE_NOTE: &str = "Each package comes with a license from its owner. Rustide is not responsible for packages of others, and gives no license to them.";

/// How many projects whose packages are not known are named above the list, so that the list keeps its room.
const MOST_PROJECT_TROUBLES: usize = 3;

/// Draws the list, only the rows that are in view.
pub(crate) struct PackageListView {
    /// The window whose list it is.
    shown: Entity<PackagesWindow>,
    /// Where the rows stand.
    places: RowPlaces,
    /// How far the list is scrolled.
    scroll: ScrollHandle,
    /// The scroll bar.
    bar: ListScrollBar,
    /// How tall the list was when it was laid out last.
    viewport_height: Pixels,
    /// The rows of which the window was told that they are in view.
    told: Range<usize>,
    /// The page that was drawn last. Another one begins at its top.
    page: PackagePage,
    /// The pictures of the packages.
    pictures: ShownPictures,
    /// The keyboard focus of the list.
    focus: FocusHandle,
    /// That of the button Update above the updates.
    update_focus: FocusHandle,
    /// The subscriptions to the window and to the settings.
    _subscriptions: [Subscription; 2],
}

impl PackageListView {
    /// Creates the list of `shown`.
    pub(crate) fn new(shown: &Entity<PackagesWindow>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = [
            context.observe(shown, |this, _, observer_context| this.arrange(observer_context)),
            context.observe_global::<SettingsRegistry>(|_, observer_context| observer_context.notify()),
        ];
        let mut view = Self {
            shown: shown.clone(),
            places: RowPlaces::default(),
            scroll: ScrollHandle::new(),
            bar: ListScrollBar::default(),
            viewport_height: px(0.0),
            told: 0..0,
            page: shown.read(context).page(),
            pictures: ShownPictures::default(),
            focus: context.focus_handle(),
            update_focus: context.focus_handle(),
            _subscriptions: subscriptions,
        };
        view.arrange(context);
        view
    }

    /// Finds the places of the rows again, because they may have changed.
    fn arrange(&mut self, context: &mut Context<'_, Self>) {
        let theme = ActiveTheme::of(context);
        let shown = self.shown.read(context);
        let height = |row: &PackageRow| match row {
            PackageRow::Group(..) => theme.metrics.packages_group_height.get(),
            PackageRow::Found(_) | PackageRow::Installed(_) => theme.metrics.packages_row_height.get(),
        };
        let has_groups = matches!(shown.rows().first(), Some(PackageRow::Group(..)));
        let start = if has_groups { theme.metrics.packages_group_height.get() } else { 0.0 };
        self.places = RowPlaces::new(start, shown.rows().iter().map(height));
        if shown.page() != self.page {
            self.page = shown.page();
            self.scroll.set_offset(point(px(0.0), px(0.0)));
        }
        context.notify();
    }

    /// Returns the rows in view.
    fn rows_in_view(&self) -> Range<usize> {
        let top = -f32::from(self.scroll.offset().y);
        self.places.between(top, top + f32::from(self.viewport_height), MOST_ROWS_IN_VIEW)
    }

    /// Tells the window which rows are in view, so that their pictures are loaded, on behalf of whoever used it last (NUGET-089).
    fn tell_rows(&mut self, rows: &Range<usize>, context: &mut Context<'_, Self>) {
        if self.told == *rows || rows.is_empty() {
            return;
        }
        self.told = rows.clone();
        let origin = self.shown.read(context).origin();
        let arguments = CommandArguments::default().with("first", rows.start.to_string()).with("count", rows.len().to_string());
        let (shown, view) = (self.shown.clone(), context.weak_entity());
        context.defer(move |app| {
            // The command acts on the window in front. A window that is behind another one is told when it is in front again.
            if !is_window_in_front(&shown, app) {
                if view.update(app, |this, _| this.told = 0..0).is_err() {
                    tracing::debug!("the list was closed before its rows were told");
                }
                return;
            }
            CommandDispatcher::run_for(app, origin, |origin_app| run(SHOW_ROWS, &arguments, origin_app));
        });
    }

    /// Selects another package with a key (NUGET-085).
    fn key_down(&mut self, event: &KeyDownEvent, window: &Window, context: &mut Context<'_, Self>) {
        if event.keystroke.modifiers.modified() || !self.focus.is_focused(window) {
            return;
        }
        let shown = self.shown.read(context);
        let packages: Vec<usize> = shown.rows().iter().enumerate().filter(|(_, row)| !matches!(row, PackageRow::Group(..))).map(|(place, _)| place).collect();
        let selected = shown.selection().map(|selection| selection.name.as_str());
        let present = packages.iter().position(|place| selected.is_some() && package_name(shown, *place) == selected);
        let page = self.rows_in_view().len().saturating_sub(2).max(1);
        let last = packages.len().saturating_sub(1);
        let next = match event.keystroke.key.as_str() {
            "down" => present.map_or(0, |place| place.saturating_add(1)),
            "up" => present.map_or(0, |place| place.saturating_sub(1)),
            "pagedown" => present.map_or(0, |place| place.saturating_add(page)),
            "pageup" => present.map_or(0, |place| place.saturating_sub(page)),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        let wanted = packages.get(next.min(last)).and_then(|row| Some((*row, package_name(shown, *row)?.to_owned())));
        context.stop_propagation();
        let Some((row, name)) = wanted else { return };
        self.scroll_to(row);
        context.defer(move |app| run(SELECT_PACKAGE, &with_argument("package", &name), app));
        context.notify();
    }

    /// Scrolls just so far that the row `row` is wholly in view.
    fn scroll_to(&self, row: usize) {
        let Some((start, end)) = self.places.edges(row) else { return };
        let (top, height) = (-f32::from(self.scroll.offset().y), f32::from(self.viewport_height));
        // The heading above the first row comes into view with it.
        let start = if row <= 1 { 0.0 } else { start };
        let new_top = if start < top { start } else { top.max(end - height) };
        self.scroll.set_offset(point(px(0.0), px(-new_top)));
    }

    /// Draws the row `row`.
    fn render_row(&mut self, row: usize, window: &Window, context: &mut Context<'_, Self>) -> Option<AnyElement> {
        let (start, end) = self.places.edges(row)?;
        let place = div().absolute().left_0().right_0().top(px(start)).h(px(end - start));
        let window_entity = self.shown.clone();
        let shown = window_entity.read(context);
        let drawn = match *shown.rows().get(row)? {
            PackageRow::Group(group, count) => render_group(shown, group, count, window, context),
            PackageRow::Found(found) => {
                let name = shown.search_results()?.found().get(found)?.package.name.clone();
                self.render_package((row, &name), window, context)?
            }
            PackageRow::Installed(installed) => {
                let name = installed_list(shown)?.entries().get(installed)?.package.name.clone();
                self.render_package((row, &name), window, context)?
            }
        };
        Some(place.child(drawn).into_any_element())
    }

    /// Draws the package `name` in the row `row` (NUGET-010 to NUGET-015).
    fn render_package(&mut self, (row, name): (usize, &str), window: &Window, context: &mut Context<'_, Self>) -> Option<AnyElement> {
        let window_entity = self.shown.clone();
        let version = shown_row(window_entity.read(context), row)?.version.to_owned();
        let picture = window_entity.update(context, |shown, window_context| self.pictures.render(shown, (name, &version), window, window_context));
        let shown = window_entity.read(context);
        let said = shown_row(shown, row)?;
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let is_selected = shown.selection().is_some_and(|selection| selection.name == name);
        let group = format!("packages-row-{row}");
        let selector = group.clone();
        let fill = to_color(colors.packages_row_fill);
        let mark = if said.update.is_some() { Some("package-update") } else { said.is_installed.then_some("package-installed") };
        let mark = mark.map(|mark_icon| div().absolute().right(px(-4.0)).bottom(px(-4.0)).child(icon(mark_icon, window)));
        let check = (shown.page() == PackagePage::Updates).then(|| render_update_check(shown, (row, name), window, context));
        let pressed_focus = self.focus.clone();
        let select = on_click((SELECT_PACKAGE, with_argument("package", name)));
        Some(
            div()
                .id(group.clone())
                .debug_selector(move || selector)
                .group(group.clone())
                .relative()
                .size_full()
                .overflow_hidden()
                .when(is_selected, |selected| selected.bg(fill))
                .hover(move |style| style.bg(fill))
                .on_click(move |event, click_window, app| {
                    click_window.focus(&pressed_focus, app);
                    select(event, click_window, app);
                })
                .children(check)
                .child(div().absolute().left(to_pixels(metrics.packages_icon_left)).top(to_pixels(metrics.packages_control_gap)).child(picture).children(mark))
                .child(
                    div()
                        .absolute()
                        .left(to_pixels(metrics.packages_text_left))
                        .right_0()
                        .top(to_pixels(metrics.packages_control_gap))
                        .bottom_0()
                        .flex()
                        .child(render_words(&said, row, metrics, window, context))
                        .child(render_versions(&said, (row, &group, is_selected), metrics, window, context)),
                )
                .into_any_element(),
        )
    }

    /// Draws what stands in the place of the rows when there are none: that the list is empty, or what makes it impossible (NUGET-084).
    fn render_message(&self, context: &App) -> Option<AnyElement> {
        let shown = self.shown.read(context);
        if !shown.rows().is_empty() {
            return None;
        }
        let host_trouble = match shown.host().read(context).sources() {
            Some(Err(trouble)) if !shown.page().is_local() => Some(trouble),
            Some(_) | None => None,
        };
        let list_trouble = shown.installed().and_then(|known| known.as_ref().err()).filter(|_| shown.page() != PackagePage::Browse);
        let metrics = &ActiveTheme::of(context).metrics;
        let around = div().absolute().inset_0().p(to_pixels(metrics.packages_inset)).text_center();
        let trouble = host_trouble.or(list_trouble);
        if let Some(trouble) = trouble {
            let text = harmless_line(&trouble.to_string());
            return Some(around.debug_selector(|| "packages-trouble".to_owned()).child(text).into_any_element());
        }
        let is_empty = !shown.is_loading_list(context);
        let empty = || around.debug_selector(|| "packages-empty".to_owned()).italic().child("No packages found").into_any_element();
        is_empty.then(empty)
    }

    /// Draws the rows in view and the scroll bar.
    fn render_rows(&mut self, window: &Window, context: &mut Context<'_, Self>) -> AnyElement {
        let rows = self.rows_in_view();
        self.tell_rows(&rows, context);
        let drawn: Vec<AnyElement> = rows.filter_map(|row| self.render_row(row, window, context)).collect();
        let theme = ActiveTheme::of(context);
        let view = context.weak_entity();
        // The rows in view depend on the height, which is known only when the list was laid out.
        let measure = canvas(
            move |bounds, _, app| {
                let measured = view.update(app, |this, view_context| {
                    if this.viewport_height != bounds.size.height {
                        this.viewport_height = bounds.size.height;
                        let laid_out = view_context.entity();
                        view_context.defer(move |later_app| laid_out.update(later_app, |_, later_context| later_context.notify()));
                    }
                });
                if measured.is_err() {
                    tracing::debug!("the list was closed while it was laid out");
                }
            },
            |_, (), _, _| {},
        );
        let bar = self.bar.render(&self.scroll, "packages-scroll-bar", |this: &mut Self| &mut this.bar, &theme, context);
        let all_rows = div().relative().w_full().h(px(self.places.height())).children(drawn);
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(measure.absolute().size_full())
            .child(div().id("packages-rows").size_full().pr(px(ListScrollBar::WIDTH)).overflow_y_scroll().track_scroll(&self.scroll).child(all_rows))
            .children(self.render_message(context))
            .child(bar)
            .into_any_element()
    }

    /// Draws the line above the updates, with the check box for all of them (NUGET-014).
    fn render_strip(&self, window: &Window, context: &App) -> Option<AnyElement> {
        let shown = self.shown.read(context);
        if shown.page() != PackagePage::Updates || shown.update_count() == 0 {
            return None;
        }
        let metrics = &ActiveTheme::of(context).metrics;
        let is_all = shown.checked().len() >= shown.update_count();
        let all = labelled_check_box("packages-check-all", ("Select all packages", is_all), (CHECK_ALL_UPDATES, CommandArguments::default()), window, context);
        let has_checked = !shown.checked().is_empty();
        let update = (UPDATE_CHECKED, CommandArguments::default());
        let button = change_button(("Update", "packages-update-checked"), update, has_checked, &self.update_focus, context);
        let strip = div()
            .debug_selector(|| "packages-strip".to_owned())
            .flex_none()
            .h(to_pixels(metrics.packages_strip_height))
            .px(to_pixels(metrics.packages_check_box_left))
            .flex()
            .items_center()
            .justify_between()
            .child(all)
            .child(button);
        Some(div().flex_none().child(strip).child(line(context)).into_any_element())
    }

    /// Draws what went wrong with single sources, each in a line (NUGET-038, NUGET-084).
    fn render_troubles(&self, window: &Window, context: &App) -> Vec<AnyElement> {
        let shown = self.shown.read(context);
        let gap = to_pixels(ActiveTheme::of(context).metrics.packages_control_gap);
        let of_projects = shown.project_troubles().iter().take(MOST_PROJECT_TROUBLES).map(|project| (project.name.clone(), project.trouble.to_string()));
        let troubles: Vec<(String, String)> = match shown.page() {
            PackagePage::Browse => {
                shown.search_results().map_or_default(|search| search.troubles().map(|(source, trouble)| (source.to_owned(), trouble.to_string())).collect())
            }
            PackagePage::Installed | PackagePage::Updates | PackagePage::Consolidate => {
                of_projects.chain(shown.news_troubles().map(|(source, trouble)| (source.to_owned(), trouble.to_string()))).collect()
            }
        };
        let row = |(place, (source, trouble)): (usize, (String, String))| {
            let text = harmless_line(&format!("{source}: {trouble}"));
            let words = div().flex_1().min_w_0().line_clamp(2).child(text);
            let drawn = div().debug_selector(move || format!("packages-source-trouble-{place}")).flex_none().flex().gap(gap).p(gap);
            drawn.child(div().flex_none().child(icon("warning", window))).child(words).into_any_element()
        };
        troubles.into_iter().enumerate().map(row).collect()
    }

    /// Draws the note about licenses (NUGET-009, NUGET-083).
    fn render_note(window: &Window, context: &App) -> Option<AnyElement> {
        if !SettingsRegistry::get(context, &SHOW_LICENSE_NOTE) {
            return None;
        }
        let metrics = &ActiveTheme::of(context).metrics;
        let gap = to_pixels(metrics.packages_control_gap);
        let hide =
            labelled_check_box("packages-hide-note", ("Don't show this again", false), (HIDE_LICENSE_NOTE, CommandArguments::default()), window, context);
        let note = div().debug_selector(|| "packages-license-note".to_owned()).p(gap).flex().flex_col().gap(gap).child(LICENSE_NOTE);
        Some(div().flex_none().child(line(context)).child(note.child(div().flex().child(hide))).into_any_element())
    }
}

impl Focusable for PackageListView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PackageListView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let shown = self.shown.read(context);
        let loading = shown.is_loading_list(context).then(|| moving_line("packages-loading", context));
        let may_have_more = shown.page() == PackagePage::Browse && !shown.is_loading_list(context);
        let more = (may_have_more && shown.search_results().is_some_and(PackageSearch::may_have_more)).then(|| {
            let gap = to_pixels(ActiveTheme::of(context).metrics.packages_control_gap);
            let load = (LOAD_MORE, CommandArguments::default());
            div().flex_none().flex().p(gap).child(action_link("packages-load-more", "Load more results", "Ask the package sources for more", load, context))
        });
        let height = to_pixels(ActiveTheme::of(context).metrics.search_progress_height);
        let (strip, troubles, note) = (self.render_strip(window, context), self.render_troubles(window, context), Self::render_note(window, context));
        div()
            .id("packages-list")
            .debug_selector(|| "packages-list".to_owned())
            .track_focus(&self.focus)
            .on_key_down(context.listener(|this, event, key_window, key_context| this.key_down(event, key_window, key_context)))
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_none().h(height).children(loading))
            .children(strip)
            .children(troubles)
            .child(self.render_rows(window, context))
            .children(more)
            .children(note)
    }
}

/// Returns what the row `row` of `shown` says, if it is one of a package.
fn shown_row(shown: &PackagesWindow, row: usize) -> Option<ShownRow<'_>> {
    match *shown.rows().get(row)? {
        PackageRow::Group(..) => None,
        PackageRow::Found(found) => Some(ShownRow::found(shown.search_results()?.found().get(found)?, shown)),
        PackageRow::Installed(installed) => Some(ShownRow::installed(installed_list(shown)?.entries().get(installed)?, shown)),
    }
}

/// Returns the name of the package in the row `row` of `shown`.
fn package_name(shown: &PackagesWindow, row: usize) -> Option<&str> {
    shown_row(shown, row).map(|said| said.name)
}

/// Draws the heading of a group (NUGET-012).
fn render_group(shown: &PackagesWindow, group: PackageGroup, count: usize, window: &Window, app: &App) -> AnyElement {
    let metrics = &ActiveTheme::of(app).metrics;
    let title = match group {
        PackageGroup::TopLevel => "Top-level packages",
        PackageGroup::Transitive => "Transitive packages",
    };
    let arrow = if shown.is_open(group) { "chevron-up" } else { "chevron-down" };
    let name = format!("packages-group-{}", group.name());
    let selector = name.clone();
    div()
        .id(name)
        .debug_selector(move || selector)
        .size_full()
        .flex()
        .items_center()
        .gap(to_pixels(metrics.packages_control_gap))
        .px(to_pixels(metrics.packages_check_box_left))
        .on_click(on_click((TOGGLE_GROUP, with_argument("group", group.name()))))
        .child(icon(arrow, window))
        .child(bold(format!("{title} ({count})")))
        .into_any_element()
}

/// Draws the check box of an update (NUGET-014).
fn render_update_check(shown: &PackagesWindow, (row, name): (usize, &str), window: &Window, app: &App) -> AnyElement {
    let metrics = &ActiveTheme::of(app).metrics;
    let is_checked = installed_list(shown).and_then(|installed| installed.find(name)).is_some_and(|entry| shown.checked().contains(&entry.key));
    let group = format!("packages-row-{row}-check-box");
    let selector = group.clone();
    div()
        .id(group.clone())
        .debug_selector(move || selector)
        .group(group.clone())
        .absolute()
        .left(to_pixels(metrics.packages_check_box_left))
        .top(to_pixels(metrics.packages_control_gap))
        .on_click(on_click((CHECK_UPDATE, with_argument("package", name))))
        .child(check_box(is_checked, group, (metrics.check_box_width, metrics.check_box_height), window, app))
        .into_any_element()
}

/// Draws the name, who made it and what it does (NUGET-010, NUGET-011, NUGET-013).
fn render_words(said: &ShownRow<'_>, row: usize, metrics: &ThemeMetrics, window: &Window, app: &App) -> AnyElement {
    let gap = to_pixels(metrics.packages_control_gap) / 2.0;
    let reserved = said.is_name_reserved.then(|| div().flex_none().child(icon("package-reserved", window)));
    let by = if said.owners.is_empty() {
        said.authors.map(|authors| div().min_w_0().truncate().child(harmless_line(&format!("by {authors}"))).into_any_element())
    } else {
        let owner = |(place, owner): (usize, &rustide_host_protocol::PackageOwner)| {
            web_link(format!("packages-row-{row}-owner-{place}"), &owner.name, owner.address.as_deref(), app)
        };
        let owners = div().min_w_0().overflow_hidden().flex().gap(gap).child("by").children(said.owners.iter().take(3).enumerate().map(owner));
        Some(owners.into_any_element())
    };
    let downloads = said.download_count.map(|count| {
        let line = div().debug_selector(move || format!("packages-row-{row}-downloads")).flex_none().flex().gap(gap);
        line.child(bold(short_count(count))).child("downloads")
    });
    let first = div().flex().items_center().gap(gap);
    let name = bold(harmless_line(said.name)).text_size(to_pixels(metrics.packages_package_name_size));
    let warning = render_warning(said, row, app);
    let description_lines = if warning.is_some() { 1 } else { 2 };
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .child(first.child(name).children(reserved).children(by).children(downloads))
        .children(said.description.map(|description| div().line_clamp(description_lines).child(harmless_line(description))))
        .children(warning)
        .into_any_element()
}

/// Draws the bold line about a deprecated or vulnerable version, or about why the package cannot be changed (NUGET-013, NUGET-036, NUGET-087).
fn render_warning(said: &ShownRow<'_>, row: usize, app: &App) -> Option<AnyElement> {
    let gap = to_pixels(ActiveTheme::of(app).metrics.packages_control_gap) / 2.0;
    let line = div().debug_selector(move || format!("packages-row-{row}-warning")).min_w_0().flex().gap(gap);
    if let Some(severity) = said.worst_weakness {
        return Some(line.child(bold(weakness_text(severity))).into_any_element());
    }
    if let Some(deprecation) = said.deprecation {
        let alternative = deprecation.alternative.as_ref().map(|other| alternative_link(format!("packages-row-{row}-alternative"), &other.name, app));
        let text = if alternative.is_some() { "This version is deprecated. Use instead:" } else { "This version is deprecated." };
        return Some(line.child(bold(text).flex_none()).children(alternative).into_any_element());
    }
    said.obstacle.map(|obstacle| line.child(bold(obstacle_text(obstacle))).into_any_element())
}

/// Returns the link that finds the package `name`, which is to be used instead of a deprecated one (NUGET-087).
pub(crate) fn alternative_link(id: String, name: &str, app: &App) -> AnyElement {
    let (selector, searched) = (id.clone(), name.to_owned());
    let color = to_color(ActiveTheme::of(app).colors.link_text);
    div()
        .id(id)
        .debug_selector(move || selector)
        .min_w_0()
        .truncate()
        .text_color(color)
        .cursor_pointer()
        .on_click(move |_, _, click_app| {
            click_app.stop_propagation();
            run(SHOW_PAGE, &with_argument("page", PackagePage::Browse.name()), click_app);
            run(SEARCH, &with_argument("text", &searched), click_app);
        })
        .child(harmless_line(name))
        .into_any_element()
}

/// Draws the versions at the right of a row, and what can be done with the package while the row is selected or under the pointer (NUGET-012, NUGET-015).
fn render_versions(said: &ShownRow<'_>, (row, group, is_selected): (usize, &str, bool), metrics: &ThemeMetrics, window: &Window, app: &App) -> AnyElement {
    let has_warning = said.deprecation.is_some() || said.worst_weakness.is_some();
    let warning = has_warning.then(|| div().flex_none().child(icon("warning", window)));
    let package = with_argument("package", said.name);
    let button = |kind: &str, picture, tooltip: &str, command, arguments| {
        icon_button(format!("packages-row-{row}-{kind}"), (picture, harmless_line(tooltip)), (command, arguments), window, app)
    };
    let update_to = |version: &str| button("update", "package-update", &format!("Update to {version}"), UPDATE, package.clone().with("version", version));
    let uninstall = || button("uninstall", "remove", "Uninstall this package", UNINSTALL, package.clone());
    let (first, second) = match said.change {
        RowChange::Install => {
            let install = button("install", "package-install", &format!("Install {}", said.version), INSTALL, package.clone().with("version", said.version));
            (Some(install), None)
        }
        RowChange::UninstallOrUpdate => (Some(uninstall()), said.update.map(update_to)),
        RowChange::None => (None, None),
    };
    let version_line = |version: &str, mark: Option<gpui::Div>, change: Option<AnyElement>| {
        let shown_on_hover = div().absolute().inset_0().flex().items_center().justify_center().children(change);
        let shown_on_hover = if is_selected { shown_on_hover } else { shown_on_hover.invisible().group_hover(group.to_owned(), Styled::visible) };
        let room = div().relative().flex_none().w(to_pixels(metrics.packages_version_right)).h_full().child(shown_on_hover);
        let text = div().min_w_0().truncate().child(harmless_line(version));
        div().h(to_pixels(metrics.packages_version_height)).flex().items_center().justify_end().children(mark).child(text).child(room)
    };
    let update = said.update.map(|version| version_line(version, None, second));
    div()
        .flex_none()
        .max_w(gpui::relative(0.4))
        .pl(to_pixels(metrics.packages_control_gap))
        .child(version_line(said.version, warning, first))
        .children(update)
        .into_any_element()
}
