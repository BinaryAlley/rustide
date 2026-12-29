//! The [`PackageDetailsView`] type: draws the selected package (NUGET-020 to NUGET-027).

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    ScrollHandle, StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div, point, px,
};
use rustide_commands::{CommandArguments, ReadingNeeds};
use rustide_host_protocol::{DeprecationReason, PackageDetails, PackageLicense};
use rustide_user_interface::{
    ActiveTheme, ListScrollBar, MenuChoice, MenuPopup, MenuPopupEvent, SettingsRegistry, TextField, TextFieldEvent, ToolbarButtonBounds, dialog_text_box,
    dialog_text_field_style, group_digits, icon, moving_line, to_color, to_pixels,
};

use crate::{
    harmless_text::harmless_line,
    installed_packages::InstalledEntry,
    package_list_view::alternative_link,
    package_page::DetailsPage,
    package_selection::{Loaded, PackageSelection, VersionChoice},
    package_text_view::PackageTextView,
    packages_commands::{CHOOSE_VERSION, SHOW_DETAILS, TOGGLE_OPTIONS},
    packages_permission::ASK_PACKAGE_SOURCES,
    packages_view_commands::{INSTALL, SHOW_PREVIEW, TOGGLE_PREVIEW, UNINSTALL, UPDATE},
    packages_window::PackagesWindow,
    planned_change::ChangeKind,
    project_table_view::ProjectTableView,
    shown_pictures::ShownPictures,
    shown_row::{RowChange, change_of, installed_list, obstacle_text, weakness_text},
    solution_change::solution_changes,
    solution_packages::version_count,
    view_parts::{action_link, bold, change_button, icon_button_when, labelled_check_box, line, on_click, run, web_link, with_argument},
};

/// Draws what is known about the selected package.
pub(crate) struct PackageDetailsView {
    /// The window whose selected package it is.
    shown: Entity<PackagesWindow>,
    /// The box with the version, in which one can be typed.
    version_field: Entity<TextField>,
    /// The version with which the box was filled last.
    filled_version: String,
    /// Where that box is drawn, so that its list can hang from it.
    version_box: ToolbarButtonBounds,
    /// The open list of the versions, and the subscription to its events.
    version_list: Option<(Entity<MenuPopup>, Subscription)>,
    /// The README or the license.
    text: Entity<PackageTextView>,
    /// The table of the projects in the window of the solution.
    projects: Entity<ProjectTableView>,
    /// How far the page Package Details is scrolled.
    scroll: ScrollHandle,
    /// Its scroll bar.
    bar: ListScrollBar,
    /// The picture of the package.
    pictures: ShownPictures,
    /// The keyboard focus of the buttons Uninstall and Install or Update.
    button_focus: [FocusHandle; 2],
    /// The subscriptions to the window, to the box with the version and to the settings.
    _subscriptions: [Subscription; 3],
}

impl PackageDetailsView {
    /// Creates the details of what is selected in `shown`.
    pub(crate) fn new(shown: &Entity<PackagesWindow>, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let version_field = context.new(|field_context| {
            let mut field = TextField::new("", style, field_context).keeping_focus();
            field.set_reading_needs(&ReadingNeeds::from(Some(&ASK_PACKAGE_SOURCES)));
            field
        });
        let subscriptions = [
            context.observe(shown, |this, _, observer_context| this.refresh(observer_context)),
            context.subscribe(&version_field, |this, _, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Submitted(_) => {
                    let version = this.version_field.read(field_context).text().trim().to_owned();
                    field_context.defer(move |app| run(CHOOSE_VERSION, &with_argument("version", &version), app));
                }
                TextFieldEvent::Cancelled => {
                    // What was typed is given up for the version that counts.
                    this.filled_version.clear();
                    this.refresh(field_context);
                }
                TextFieldEvent::Changed => {}
            }),
            context.observe_global::<SettingsRegistry>(|_, observer_context| observer_context.notify()),
        ];
        let text = context.new(|text_context| PackageTextView::new(text_context));
        let mut view = Self {
            shown: shown.clone(),
            version_field,
            filled_version: String::new(),
            version_box: ToolbarButtonBounds::default(),
            version_list: None,
            text,
            projects: context.new(|table_context| ProjectTableView::new(shown, table_context)),
            scroll: ScrollHandle::new(),
            bar: ListScrollBar::default(),
            pictures: ShownPictures::default(),
            button_focus: [context.focus_handle(), context.focus_handle()],
            _subscriptions: subscriptions,
        };
        view.refresh(context);
        view
    }

    /// Returns the keyboard focus of the box with the version, if a package is selected.
    pub(crate) fn version_focus(&self, app: &App) -> Option<FocusHandle> {
        self.shown.read(app).selection().map(|_| self.version_field.focus_handle(app))
    }

    /// Shows the version and the text as they are now.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let shown = self.shown.clone();
        let version = shown.read(context).selection().and_then(PackageSelection::chosen_text).unwrap_or_default().to_owned();
        if self.filled_version != version {
            self.version_field.update(context, |field, field_context| field.set_text(&version, field_context));
            self.filled_version = version;
        }
        let text = self.text.clone();
        text.update(context, |view, text_context| {
            // The window is read while the text is changed, so what is known of it is taken first.
            let page = shown.read(text_context).details_page();
            let known = shown.read(text_context).selection().and_then(|selection| {
                let words = selection.words(page)?.known()?.as_ref()?;
                Some((selection.name.clone(), selection.chosen_version.clone().unwrap_or_default(), words.clone()))
            });
            if let Some((name, chosen, words)) = known {
                view.show((&name, &chosen, page.name()), &words, page == DetailsPage::Readme, text_context);
            }
        });
        context.notify();
    }

    /// Opens the list of the versions below their box, with what the project has and the latest ones above a line (NUGET-022).
    fn open_versions(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(selection) = self.shown.read(context).selection() else { return };
        let choice = |entry: VersionChoice| MenuChoice {
            label: harmless_line(&entry.label),
            is_checked: entry.is_marked,
            command: CHOOSE_VERSION,
            arguments: with_argument("version", &entry.version),
        };
        let (first, all) = (selection.first_choices(), selection.all_choices());
        let line_above = Some(first.len()).filter(|count| *count > 0 && !all.is_empty());
        let choices: Vec<MenuChoice> = first.into_iter().chain(all).map(choice).collect();
        if choices.is_empty() {
            return;
        }
        let bounds = self.version_box.get().unwrap_or_default();
        let origin = point(bounds.left(), bounds.bottom());
        let popup = context.new(|popup_context| {
            MenuPopup::with_choices(choices, origin, window, popup_context).of_box(bounds.size.width, "packages-version-").with_line_above(line_above)
        });
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.version_list = None;
                popup_context.notify();
            }
        });
        self.version_list = Some((popup, subscription));
        context.notify();
    }

    /// Draws the picture, the name and where the package is from (NUGET-020).
    fn render_heading(&mut self, window: &Window, context: &mut Context<'_, Self>) -> Option<AnyElement> {
        let shown = self.shown.clone();
        let selected = shown.read(context).selection()?;
        let (name, version) = (selected.name.clone(), selected.chosen_version.clone().unwrap_or_default());
        let picture = shown.update(context, |read, picture_context| self.pictures.render(read, (&name, &version), window, picture_context));
        let selection = shown.read(context).selection()?;
        let metrics = &ActiveTheme::of(context).metrics;
        let gap = to_pixels(metrics.packages_control_gap);
        let details = selection.details.known();
        let reserved = details.is_some_and(|known| known.is_name_reserved).then(|| div().flex_none().child(icon("package-reserved", window)));
        let place = selection.place.as_deref().map(|place| {
            let link = web_link("packages-source-page", place, details.and_then(|known| known.source_page_address.as_deref()), context);
            div().flex_none().max_w(gpui::relative(0.4)).flex().items_center().gap(gap).child(icon("browser-window", window)).child(link)
        });
        let title = bold(harmless_line(&name)).text_size(to_pixels(metrics.packages_heading_size));
        let named = div().flex_1().min_w_0().flex().items_center().gap(gap).child(title).children(reserved);
        Some(
            div()
                .debug_selector(|| "packages-details-heading".to_owned())
                .flex()
                .items_center()
                .gap(gap)
                .child(picture)
                .child(named)
                .children(place)
                .into_any_element(),
        )
    }

    /// Draws the installed version and the chosen one, with the buttons that change them (NUGET-021, NUGET-022, NUGET-036).
    fn render_versions(&self, selection: &PackageSelection, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let entry = installed_list(self.shown.read(context)).and_then(|installed| installed.find(&selection.name));
        let change = entry.map_or(RowChange::Install, change_of);
        let [uninstall_focus, change_focus] = &self.button_focus;
        let row = |label: &'static str| {
            let label = bold(label).flex_none().w(to_pixels(metrics.packages_label_width));
            div().flex().items_center().gap(to_pixels(metrics.packages_control_gap)).child(label)
        };
        let package = with_argument("package", &selection.name);
        let installed = selection.installed_version.as_deref().map(|version| {
            let shown = div()
                .debug_selector(|| "packages-installed-version".to_owned())
                .flex_1()
                .min_w_0()
                .truncate()
                .px(px(metrics.dialog_text_box_text_inset.get()))
                .border_1()
                .border_color(to_color(theme.colors.dialog_text_box_border))
                .child(harmless_line(version));
            let can_uninstall = change == RowChange::UninstallOrUpdate;
            let button =
                can_uninstall.then(|| change_button(("Uninstall", "packages-uninstall"), (UNINSTALL, package.clone()), true, uninstall_focus, context));
            row("Installed:").child(shown).children(button)
        });
        let chosen = selection.chosen_version.as_deref().unwrap_or_default();
        let with_version = package.with("version", chosen);
        let button = match change {
            RowChange::Install => Some(change_button(("Install", "packages-install"), (INSTALL, with_version), !chosen.is_empty(), change_focus, context)),
            RowChange::UninstallOrUpdate => {
                Some(change_button(("Update", "packages-update"), (UPDATE, with_version), selection.is_other_version_chosen(), change_focus, context))
            }
            RowChange::None => None,
        };
        let obstacle =
            entry.and_then(InstalledEntry::obstacle).map(|obstacle| div().debug_selector(|| "packages-obstacle".to_owned()).child(obstacle_text(obstacle)));
        let trouble = selection.versions_trouble.as_ref().map(|trouble| div().line_clamp(3).child(harmless_line(&trouble.to_string())));
        div()
            .flex()
            .flex_col()
            .gap(to_pixels(metrics.packages_control_gap))
            .children(installed)
            .child(row("Version:").child(self.render_version_box(window, context)).children(button))
            .children(obstacle)
            .children(trouble)
            .into_any_element()
    }

    /// Draws the table of the projects, and below it the version in use and the chosen one with the buttons for the checked projects (NUGET-023, NUGET-096).
    fn render_solution_versions(&self, selection: &PackageSelection, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let shown = self.shown.read(context);
        let uses = shown.solution_packages().map_or_default(|packages| packages.uses_of(&selection.name));
        let installed = match version_count(uses) {
            0 => "Not installed".into(),
            1 => harmless_line(selection.installed_version.as_deref().unwrap_or_default()),
            _ => "Several versions".into(),
        };
        let can_change = |kind| solution_changes(shown, kind, &CommandArguments::default()).is_ok();
        let [uninstall_focus, install_focus] = &self.button_focus;
        let package = with_argument("package", &selection.name);
        let with_version = package.with("version", selection.chosen_version.as_deref().unwrap_or_default());
        let uninstall_action = (UNINSTALL, with_argument("package", &selection.name));
        let uninstall = change_button(("Uninstall", "packages-uninstall"), uninstall_action, can_change(ChangeKind::Uninstall), uninstall_focus, context);
        let install = change_button(("Install", "packages-install"), (INSTALL, with_version), can_change(ChangeKind::Install), install_focus, context);
        let row = |label: &'static str| {
            let label = bold(label).flex_none().w(to_pixels(metrics.packages_label_width));
            div().flex().items_center().gap(to_pixels(metrics.packages_control_gap)).child(label)
        };
        let in_use = div()
            .debug_selector(|| "packages-installed-version".to_owned())
            .flex_1()
            .min_w_0()
            .truncate()
            .px(px(metrics.dialog_text_box_text_inset.get()))
            .border_1()
            .border_color(to_color(theme.colors.dialog_text_box_border))
            .child(installed);
        let trouble = selection.versions_trouble.as_ref().map(|trouble| div().line_clamp(3).child(harmless_line(&trouble.to_string())));
        div()
            .flex()
            .flex_col()
            .gap(to_pixels(metrics.packages_control_gap))
            .child(self.projects.clone())
            .child(row("Installed:").child(in_use).child(uninstall))
            .child(row("Version:").child(self.render_version_box(window, context)).child(install))
            .children(trouble)
            .into_any_element()
    }

    /// Draws the box in which a version is typed or chosen (NUGET-022).
    fn render_version_box(&self, window: &Window, context: &Context<'_, Self>) -> Div {
        let bounds_cell = Rc::clone(&self.version_box);
        let place = canvas(move |bounds, _, _| bounds_cell.set(Some(bounds)), |_, (), _, _| {}).absolute().size_full();
        let press = context.listener(|this, _, press_window, press_context| this.open_versions(press_window, press_context));
        let arrow = icon_button_when("packages-versions", ("dropdown-arrow", "Choose a version"), true, press, window, context);
        dialog_text_box(&self.version_field, "Version".into(), window, context).flex_1().min_w_0().child(arrow).child(place)
    }

    /// Draws the options, which can be folded (NUGET-025).
    fn render_options(&self, window: &Window, context: &App) -> AnyElement {
        let is_open = self.shown.read(context).is_options_open();
        let gap = to_pixels(ActiveTheme::of(context).metrics.packages_control_gap);
        let arrow = if is_open { "chevron-up" } else { "chevron-down" };
        let heading = div().id("packages-options").debug_selector(|| "packages-options".to_owned()).flex().items_center().gap(gap);
        let heading = heading.on_click(on_click((TOGGLE_OPTIONS, CommandArguments::default()))).child(icon(arrow, window)).child(bold("Options"));
        let is_shown = SettingsRegistry::get(context, &SHOW_PREVIEW);
        let preview =
            || labelled_check_box("packages-preview", ("Show preview window", is_shown), (TOGGLE_PREVIEW, CommandArguments::default()), window, context);
        div().flex().flex_col().gap(gap).child(heading).children(is_open.then(preview)).into_any_element()
    }

    /// Draws the names of the pages below the versions, and the page in view (NUGET-026).
    fn render_page(&self, selection: &PackageSelection, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let theme = ActiveTheme::of(context);
        let page = self.shown.read(context).details_page();
        let mut pages = vec![(DetailsPage::Readme, "README"), (DetailsPage::Details, "Package Details")];
        // The license is a page only while it is asked for.
        if page == DetailsPage::License {
            pages.push((DetailsPage::License, "License"));
        }
        let accent = to_color(theme.colors.accent);
        let names = pages.into_iter().map(|(named, label)| {
            let id = format!("packages-details-{}", named.name());
            let selector = id.clone();
            let tab = div().id(id).debug_selector(move || selector).text_size(to_pixels(theme.metrics.packages_page_name_size)).border_b_2();
            let tab = tab.border_color(if named == page { accent } else { gpui::transparent_black() });
            tab.on_click(on_click((SHOW_DETAILS, with_argument("page", named.name())))).child(label)
        });
        let names = div().flex_none().flex().gap(to_pixels(theme.metrics.packages_details_inset)).children(names);
        let shown_page = match page {
            DetailsPage::Details => self.render_facts(selection, window, context),
            DetailsPage::Readme | DetailsPage::License => self.render_text(selection, page),
        };
        let loading = selection.is_loading().then(|| moving_line("packages-details-loading", context));
        let height = to_pixels(theme.metrics.search_progress_height);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(to_pixels(theme.metrics.packages_control_gap))
            .child(names)
            .child(div().flex_none().h(height).children(loading))
            .child(div().flex_1().min_h_0().child(shown_page))
            .into_any_element()
    }

    /// Draws the README or the license, or says why there is none.
    fn render_text(&self, selection: &PackageSelection, page: DetailsPage) -> AnyElement {
        let note = |text: &str| div().debug_selector(|| "packages-no-text".to_owned()).child(harmless_line(text)).into_any_element();
        match selection.words(page) {
            Some(Loaded::Known(Some(_))) => self.text.clone().into_any_element(),
            Some(Loaded::Known(None)) if page == DetailsPage::License => note("The package brings no text of its license."),
            Some(Loaded::Known(None)) => note("The package has no README."),
            Some(Loaded::Failed(trouble)) => note(&trouble.to_string()),
            Some(Loaded::Loading(_) | Loaded::NotAsked) | None => div().into_any_element(),
        }
    }

    /// Draws the page Package Details (NUGET-026).
    fn render_facts(&self, selection: &PackageSelection, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let theme = ActiveTheme::of(context);
        let facts = match &selection.details {
            Loaded::Known(details) => facts(details, window, context),
            Loaded::Failed(trouble) => vec![div().child(harmless_line(&trouble.to_string())).into_any_element()],
            Loaded::Loading(_) | Loaded::NotAsked => Vec::new(),
        };
        let bar = self.bar.render(&self.scroll, "packages-facts-scroll-bar", |this: &mut Self| &mut this.bar, &theme, context);
        let listed = div().flex().flex_col().gap(to_pixels(theme.metrics.packages_control_gap)).children(facts);
        let scrolled = div().id("packages-facts").debug_selector(|| "packages-facts".to_owned()).size_full().pr(px(ListScrollBar::WIDTH));
        div().relative().size_full().child(scrolled.overflow_y_scroll().track_scroll(&self.scroll).child(listed)).child(bar).into_any_element()
    }
}

impl Focusable for PackageDetailsView {
    fn focus_handle(&self, app: &App) -> FocusHandle {
        self.text.focus_handle(app)
    }
}

impl Render for PackageDetailsView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let inset = to_pixels(theme.metrics.packages_details_inset);
        let heading = self.render_heading(window, context);
        let whole = div().id("packages-details").debug_selector(|| "packages-details".to_owned()).size_full().overflow_hidden();
        let Some(selection) = self.shown.read(context).selection() else { return whole };
        let is_solution = self.shown.read(context).is_solution();
        let versions = if is_solution { self.render_solution_versions(selection, window, context) } else { self.render_versions(selection, window, context) };
        whole
            .px(inset)
            .pt(to_pixels(theme.metrics.packages_control_gap))
            .flex()
            .flex_col()
            .gap(to_pixels(theme.metrics.packages_control_gap))
            .children(heading)
            .child(versions)
            .child(line(context))
            .child(self.render_options(window, context))
            .child(line(context))
            .child(self.render_page(selection, window, context))
            .children(self.version_list.as_ref().map(|(popup, _)| popup.clone()))
    }
}

/// Returns the lines of the page Package Details for `details`.
fn facts(details: &PackageDetails, window: &Window, app: &App) -> Vec<AnyElement> {
    let text = |words: &str| div().min_w_0().child(harmless_line(words)).into_any_element();
    let mut facts: Vec<AnyElement> = details.description.as_deref().map(text).into_iter().collect();
    facts.extend(warnings(details, window, app));
    let owners = (!details.owners.is_empty()).then(|| {
        let owner = |(place, owner): (usize, &rustide_host_protocol::PackageOwner)| {
            web_link(format!("packages-owner-{place}"), &owner.name, owner.address.as_deref(), app)
        };
        div()
            .flex()
            .flex_wrap()
            .gap(to_pixels(ActiveTheme::of(app).metrics.packages_control_gap))
            .children(details.owners.iter().enumerate().map(owner))
            .into_any_element()
    });
    let address = |name: &'static str, address: &Option<String>| address.as_deref().map(|address| web_link(name, address, Some(address), app));
    let lines = [
        ("Version:", Some(text(&details.package.version))),
        ("Owner(s):", owners),
        ("Author(s):", details.authors.as_deref().map(text)),
        ("License:", details.license.as_ref().map(|license| license_link(license, app))),
        ("Downloads:", details.download_count.map(|count| text(&group_digits(&count.to_string())))),
        ("Date published:", details.published_date.as_deref().map(text)),
        ("Project URL:", address("packages-project-page", &details.project_address)),
        ("Report Abuse:", address("packages-report-page", &details.report_address)),
    ];
    facts.extend(lines.into_iter().filter_map(|(label, value)| Some(fact(label, value?, app))));
    facts.extend(dependencies(details, app));
    facts
}

/// Returns a line with a bold label and what it is about.
fn fact(label: &'static str, value: AnyElement, app: &App) -> AnyElement {
    let label = bold(label).flex_none().w(to_pixels(ActiveTheme::of(app).metrics.packages_label_width));
    div().flex().items_start().child(label).child(div().flex_1().min_w_0().child(value)).into_any_element()
}

/// Returns the license as a link to its text (NUGET-026).
fn license_link(license: &PackageLicense, app: &App) -> AnyElement {
    match license {
        PackageLicense::Expression { expression, address } => web_link("packages-license", expression, address.as_deref(), app),
        PackageLicense::File { .. } => {
            let show = (SHOW_DETAILS, with_argument("page", DetailsPage::License.name()));
            action_link("packages-license", "View License", "Shows the text of the license that the package brings", show, app)
        }
        PackageLicense::Address { address } => web_link("packages-license", "View License", Some(address), app),
    }
}

/// Returns what is said about a deprecated version and about known weaknesses (NUGET-013, NUGET-087).
fn warnings(details: &PackageDetails, window: &Window, app: &App) -> Vec<AnyElement> {
    let gap = to_pixels(ActiveTheme::of(app).metrics.packages_control_gap);
    let marked =
        |words: AnyElement| div().flex().items_start().gap(gap).child(div().flex_none().child(icon("warning", window))).child(words).into_any_element();
    let mut warnings = Vec::new();
    if let Some(deprecation) = &details.deprecation {
        let reasons = deprecation.reasons.iter().map(|reason| match reason {
            DeprecationReason::Legacy => "It is no longer maintained.",
            DeprecationReason::CriticalBugs => "It has critical bugs.",
            DeprecationReason::Other => "The author gives another reason.",
        });
        let alternative = deprecation
            .alternative
            .as_ref()
            .map(|other| div().flex().gap(gap).child("Use instead:").child(alternative_link("packages-alternative".to_owned(), &other.name, app)));
        let words = div().debug_selector(|| "packages-deprecation".to_owned()).flex_1().min_w_0().child(bold("This version is deprecated.")).children(reasons);
        warnings.push(marked(words.children(deprecation.message.as_deref().map(harmless_line)).children(alternative).into_any_element()));
    }
    warnings.extend(details.vulnerabilities.iter().enumerate().map(|(place, vulnerability)| {
        marked(web_link(format!("packages-vulnerability-{place}"), weakness_text(vulnerability.severity), vulnerability.address.as_deref(), app))
    }));
    warnings
}

/// Returns the lines of the dependencies, below the frameworks that have them (NUGET-026).
fn dependencies(details: &PackageDetails, app: &App) -> Vec<AnyElement> {
    let indent = to_pixels(ActiveTheme::of(app).metrics.packages_text_indent);
    let mut lines = vec![bold("Dependencies").into_any_element()];
    if details.dependency_groups.is_empty() {
        lines.push(div().pl(indent).child("No dependencies").into_any_element());
    }
    for group in &details.dependency_groups {
        let framework = group.framework.as_deref().unwrap_or("Any framework");
        lines.push(div().pl(indent).child(harmless_line(framework)).into_any_element());
        if group.dependencies.is_empty() {
            lines.push(div().pl(indent * 2.0).child("No dependencies").into_any_element());
        }
        lines.extend(group.dependencies.iter().map(|dependency| {
            let range = dependency.version_range.as_deref().map_or_default(|range| format!(" ({})", readable_range(range)));
            div().pl(indent * 2.0).child(harmless_line(&format!("{}{range}", dependency.name))).into_any_element()
        }));
    }
    if details.left_out_dependency_count > 0 {
        lines.push(div().pl(indent).child(format!("{} more are not shown.", details.left_out_dependency_count)).into_any_element());
    }
    lines
}

/// Returns the range of versions `range` in the usual signs, such as `>= 6.0.0` for `[6.0.0, )`. One that these cannot say stays as it is.
pub(crate) fn readable_range(range: &str) -> String {
    let bounds =
        range.strip_prefix(['[', '(']).and_then(|rest| rest.strip_suffix([']', ')'])).filter(|bounds| !bounds.contains(['[', '('])).unwrap_or_default();
    let (from, to) = (range.starts_with('['), range.ends_with(']'));
    match bounds.split_once(',').map(|(least, most)| (least.trim(), most.trim())) {
        Some((least, most)) if !(least.is_empty() && most.is_empty()) => {
            let lower = (!least.is_empty()).then(|| format!("{} {least}", if from { ">=" } else { ">" }));
            let upper = (!most.is_empty()).then(|| format!("{} {most}", if to { "<=" } else { "<" }));
            [lower, upper].into_iter().flatten().collect::<Vec<_>>().join(" && ")
        }
        None if from && to && !bounds.is_empty() => format!("= {bounds}"),
        Some(_) | None => range.to_owned(),
    }
}

#[cfg(test)]
#[path = "../tests/unit/package_details_view.rs"]
mod tests;
