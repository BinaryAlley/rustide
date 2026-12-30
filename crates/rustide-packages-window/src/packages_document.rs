//! The [`PackagesDocument`] type.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, canvas, div, point, transparent_black,
};
use rustide_commands::{CommandArguments, ReadingNeeds};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, DocumentView, MenuChoice, MenuPopup, MenuPopupEvent, SHOW_OPTIONS, SplitAxis, TextField, TextFieldEvent, ToolbarButtonBounds,
    ToolbarDropDownBox, ToolbarSearchBox, ViewSplit, ViewSplitBorder, ViewSplitLayout, ViewSplitStyle, dialog_text_field_style, icon,
    is_options_page_implemented, to_color, to_pixels,
};
use serde_json::{Value, json};

use crate::{
    harmless_text::harmless_line,
    package_details_view::PackageDetailsView,
    package_list_view::PackageListView,
    package_news::PackageNews,
    package_page::PackagePage,
    packages_commands::{CHOOSE_SOURCE, INCLUDE_PRERELEASE, PACKAGES_ICON, REFRESH, SEARCH, SHOW_PAGE},
    packages_permission::ASK_PACKAGE_SOURCES,
    packages_view_commands::{MOVE_SPLITTER, PACKAGES_KEY_CONTEXT},
    packages_window::PackagesWindow,
    view_parts::{icon_button, icon_button_when, labelled_check_box, line, on_click, run, with_argument},
};

/// The page of the options window with the package sources.
const SOURCES_PAGE: &str = "nuget-package-manager.package-sources";

/// What the box of the sources says when all are asked.
const ALL_SOURCES: &str = "All";

/// How the list and the details divide the width (NUGET-006).
const SPLIT: ViewSplitStyle = ViewSplitStyle {
    selector: "packages-splitter",
    command: MOVE_SPLITTER,
    layout: ViewSplitLayout::Fixed(SplitAxis::Row),
    border: |theme| ViewSplitBorder { thickness: theme.metrics.packages_splitter_width, color: theme.colors.packages_line, upper_line: None },
};

/// The document of a NuGet window in the tabs of the editor (NUGET-002). What it shows belongs to its [`PackagesWindow`].
pub(crate) struct PackagesDocument {
    /// The identifier under which the document well keeps its tab.
    path: PathBuf,
    /// The file of the project, whose color the tab takes, unless it is about the solution.
    project: Option<PathBuf>,
    /// What the tab says.
    title: SharedString,
    /// What is shown.
    shown: Entity<PackagesWindow>,
    /// The list at the left.
    list: Entity<PackageListView>,
    /// The selected package at the right.
    details: Entity<PackageDetailsView>,
    /// The border between both. The share that it has is the one of the window.
    split: ViewSplit,
    /// The search box.
    search_field: Entity<TextField>,
    /// The text with which the search box was filled last.
    filled_text: String,
    /// Where the search box and the box of the sources are drawn, so that their lists can hang from them.
    boxes: [ToolbarButtonBounds; 2],
    /// The open list of one of these boxes, and the subscription to its events.
    open_list: Option<(Entity<MenuPopup>, Subscription)>,
    /// The subscriptions to the window and to the search box.
    _subscriptions: [Subscription; 2],
}

impl PackagesDocument {
    /// Creates the document that shows `window`.
    pub(crate) fn new(window: &Entity<PackagesWindow>, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let search_field = context.new(|field_context| {
            let mut field = TextField::new("", style, field_context).keeping_focus();
            // What a person looks for is not for every agent (NUGET-043).
            field.set_reading_needs(&ReadingNeeds::from(Some(&ASK_PACKAGE_SOURCES)));
            field
        });
        let subscriptions = [
            context.observe(window, |this, _, observer_context| this.refresh(observer_context)),
            context.subscribe(&search_field, |this, field, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => this.search(field.read(field_context).text().to_owned(), field_context),
                // What is typed is searched for by itself, after a short pause.
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
        ];
        let list = context.new(|list_context| PackageListView::new(window, list_context));
        let details = context.new(|details_context| PackageDetailsView::new(window, details_context));
        let shown = window.read(context);
        Self {
            path: shown.path().to_path_buf(),
            project: shown.project().map(Path::to_path_buf),
            title: shown.project_name().map_or_else(|| "NuGet - Solution".into(), |name| format!("NuGet: {name}").into()),
            split: ViewSplit::new(SPLIT, shown.drawing().list_share),
            shown: window.clone(),
            list,
            details,
            search_field,
            filled_text: String::new(),
            boxes: [ToolbarButtonBounds::default(), ToolbarButtonBounds::default()],
            open_list: None,
            _subscriptions: subscriptions,
        }
    }

    /// Shows the text that is searched for and the share of the list as they are now.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let shown = self.shown.read(context);
        let text = shown.search_text().to_owned();
        self.split.set_share(shown.drawing().list_share);
        if self.filled_text != text {
            self.search_field.update(context, |field, field_context| {
                if field.text() != text {
                    field.set_text(&text, field_context);
                }
            });
            self.filled_text = text;
        }
        context.notify();
    }

    /// Searches for `text`, by the command for it. It runs after the current update.
    fn search(&self, text: String, context: &mut Context<'_, Self>) {
        // The box is filled with what a command searched for, and that needs no command of the user.
        if self.shown.read(context).search_text() == text {
            return;
        }
        context.defer(move |app| run(SEARCH, &with_argument("text", &text), app));
    }

    /// Opens a list of `choices` below the box that is drawn at `place`.
    fn open_choices(&mut self, choices: Vec<MenuChoice>, place: &ToolbarButtonBounds, window: &mut Window, context: &mut Context<'_, Self>) {
        if choices.is_empty() {
            return;
        }
        let bounds = place.get().unwrap_or_default();
        let origin = point(bounds.left(), bounds.bottom());
        let popup = context.new(|popup_context| MenuPopup::with_choices(choices, origin, window, popup_context).of_box(bounds.size.width, "packages-choice-"));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.open_list = None;
                popup_context.notify();
            }
        });
        self.open_list = Some((popup, subscription));
        context.notify();
    }

    /// Opens the list of the texts that were searched for (NUGET-005).
    fn open_earlier_searches(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let choice = |text: &String| MenuChoice { label: harmless_line(text), is_checked: false, command: SEARCH, arguments: with_argument("text", text) };
        let choices = self.shown.read(context).earlier_searches().iter().map(choice).collect();
        let [place, _] = &self.boxes;
        self.open_choices(choices, &Rc::clone(place), window, context);
    }

    /// Opens the list of the sources, with all of them first (NUGET-005).
    fn open_sources(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let shown = self.shown.read(context);
        let chosen = shown.chosen_source();
        let all = MenuChoice { label: ALL_SOURCES.into(), is_checked: chosen.is_none(), command: CHOOSE_SOURCE, arguments: CommandArguments::default() };
        let sources = shown.host().read(context).sources().and_then(|known| known.as_ref().ok());
        let enabled = sources.into_iter().flat_map(|known| known.iter()).filter(|source| source.is_enabled);
        let single = enabled.map(|source| MenuChoice {
            label: harmless_line(&source.name),
            is_checked: chosen == Some(source.name.as_str()),
            command: CHOOSE_SOURCE,
            arguments: with_argument("source", &source.name),
        });
        let choices = [all].into_iter().chain(single).collect();
        let [_, place] = &self.boxes;
        self.open_choices(choices, &Rc::clone(place), window, context);
    }

    /// Goes on to the next part of the window with Tab, and back with Shift+Tab (NUGET-085). While packages are changed, no key does anything here.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let modifiers = event.keystroke.modifiers;
        let is_back = modifiers.shift && modifiers.number_of_modifiers() == 1;
        let is_plain = !modifiers.modified() || is_back;
        if is_plain && self.shown.read(context).is_changing() {
            context.stop_propagation();
            return;
        }
        if event.keystroke.key != "tab" || !is_plain {
            return;
        }
        let details = self.details.read(context);
        let version = details.version_focus(context);
        let text = version.as_ref().map(|_| details.focus_handle(context));
        let mut parts: Vec<FocusHandle> = vec![self.search_field.focus_handle(context), self.list.focus_handle(context)];
        parts.extend([version, text].into_iter().flatten());
        if is_back {
            parts.reverse();
        }
        let Some(present) = parts.iter().position(|part| part.is_focused(window)) else { return };
        let Some(next) = parts.iter().cycle().nth(present.saturating_add(1)) else { return };
        window.focus(next, context);
        context.stop_propagation();
    }

    /// Draws the first line: the pages and the heading (NUGET-003, NUGET-004).
    fn render_pages(&self, theme: &Theme, window: &Window, context: &App) -> AnyElement {
        let shown = self.shown.read(context);
        let metrics = &theme.metrics;
        let has_warning = shown.news().values().any(PackageNews::has_warning);
        let page = |(page, label): (PackagePage, &'static str)| {
            let mark = match page {
                PackagePage::Installed if has_warning => {
                    Some(div().debug_selector(|| "packages-installed-warning".to_owned()).child(icon("warning", window)).into_any_element())
                }
                PackagePage::Updates if shown.update_count() > 0 => Some(render_badge("packages-update-count", shown.update_count(), theme)),
                PackagePage::Consolidate if !shown.divided().is_empty() => Some(render_badge("packages-consolidate-count", shown.divided().len(), theme)),
                PackagePage::Browse | PackagePage::Installed | PackagePage::Updates | PackagePage::Consolidate => None,
            };
            let id = format!("packages-page-{}", page.name());
            let selector = id.clone();
            let underline = if page == shown.page() { to_color(theme.colors.accent) } else { transparent_black() };
            let tab = div().id(id).debug_selector(move || selector).flex_none().flex().items_center().gap(to_pixels(metrics.packages_control_gap));
            let tab = tab.text_size(to_pixels(metrics.packages_page_name_size)).border_b_2().border_color(underline);
            tab.on_click(on_click((SHOW_PAGE, with_argument("page", page.name())))).child(label).children(mark)
        };
        let pages = [(PackagePage::Browse, "Browse"), (PackagePage::Installed, "Installed"), (PackagePage::Updates, "Updates")].map(page);
        let consolidate = shown.is_solution().then(|| page((PackagePage::Consolidate, "Consolidate")));
        let heading =
            shown.project_name().map_or_else(|| "Manage Packages for Solution".into(), |name| harmless_line(&format!("NuGet Package Manager: {name}")));
        div()
            .flex_none()
            .h(to_pixels(metrics.packages_line_height))
            .px(to_pixels(metrics.packages_inset))
            .flex()
            .items_center()
            .gap(to_pixels(metrics.packages_page_gap))
            .overflow_hidden()
            .children(pages)
            .children(consolidate)
            .child(div().flex_1().min_w_0().truncate().text_right().text_size(to_pixels(metrics.packages_heading_size)).child(heading))
            .into_any_element()
    }

    /// Draws the second line: the search box, the check box for versions before a release, and the source (NUGET-005).
    fn render_controls(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let shown = self.shown.read(context);
        let metrics = &theme.metrics;
        let [search_place, source_place] = &self.boxes;
        let recorded = Rc::clone(search_place);
        let place = canvas(move |bounds, _, _| recorded.set(Some(bounds)), |_, (), _, _| {}).absolute().size_full();
        let open_earlier = context.listener(|this, _, press_window, press_context| this.open_earlier_searches(press_window, press_context));
        let has_earlier = !shown.earlier_searches().is_empty();
        let earlier =
            has_earlier.then(|| icon_button_when("packages-earlier-searches", ("dropdown-arrow", "Earlier searches"), true, open_earlier, window, context));
        let search_box = ToolbarSearchBox::new(SEARCH, "Search (Ctrl+L)", metrics.packages_search_box_width);
        let search_box = search_box.with_field(self.search_field.clone()).with_cross().in_its_place();
        let search = div().relative().flex().items_center().child(place).child(search_box).children(earlier);
        let refresh = icon_button("packages-refresh", ("refresh", "Refresh"), (REFRESH, CommandArguments::default()), window, context);
        let prerelease = (INCLUDE_PRERELEASE, CommandArguments::default());
        let prerelease = labelled_check_box("packages-prerelease", ("Include prerelease", shown.includes_prerelease()), prerelease, window, context);
        let this = context.entity();
        let open = move |open_window: &mut Window, app: &mut App| this.update(app, |view, view_context| view.open_sources(open_window, view_context));
        let chosen = shown.chosen_source().map_or_else(|| ALL_SOURCES.into(), harmless_line);
        let source = ToolbarDropDownBox::new(CHOOSE_SOURCE, chosen, "The package source that is asked", metrics.packages_source_box_width)
            .with_label("Package source:", "packages-source")
            .open_when(self.open_list.is_some())
            .opening(Rc::clone(source_place), open);
        let options = on_click((SHOW_OPTIONS, with_argument("page", SOURCES_PAGE)));
        let has_page = is_options_page_implemented(context, SOURCES_PAGE);
        let gear = icon_button_when("packages-options-page", ("gear", "Package sources"), has_page, options, window, context);
        div()
            .flex_none()
            .h(to_pixels(metrics.packages_line_height))
            .px(to_pixels(metrics.packages_inset))
            .flex()
            .items_center()
            .gap(to_pixels(metrics.packages_control_gap))
            .child(search)
            .child(refresh)
            .child(prerelease)
            .child(div().flex_1())
            .child(source)
            .child(gear)
            .into_any_element()
    }
}

/// Draws `count` in the badge `selector` at the name of a page (NUGET-004, NUGET-095).
fn render_badge(selector: &'static str, count: usize, theme: &Theme) -> AnyElement {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    div()
        .debug_selector(move || selector.to_owned())
        .flex_none()
        .min_w(to_pixels(metrics.packages_badge_width))
        .h(to_pixels(metrics.packages_badge_height))
        .px(to_pixels(metrics.packages_control_gap) / 2.0)
        .flex()
        .items_center()
        .justify_center()
        .text_size(to_pixels(theme.fonts.line_note_size))
        .bg(to_color(colors.packages_badge_fill))
        .text_color(to_color(colors.packages_badge_text))
        .child(count.to_string())
        .into_any_element()
}

impl DocumentView for PackagesDocument {
    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn tooltip(&self) -> SharedString {
        self.title.clone()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn colored_project(&self) -> Option<&Path> {
        self.project.as_deref()
    }

    fn icon_name(&self) -> &'static str {
        PACKAGES_ICON
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        json!({ "kind": "packages" })
    }
}

impl Focusable for PackagesDocument {
    fn focus_handle(&self, app: &App) -> FocusHandle {
        self.list.focus_handle(app)
    }
}

impl Render for PackagesDocument {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let shown = self.shown.clone();
        if shown.update(context, |this, _| this.drawing_mut().take_search_focus_wish()) {
            window.focus(&self.search_field.focus_handle(context), context);
        }
        let theme = ActiveTheme::of(context);
        let parts = (self.list.clone().into_any_element(), self.details.clone().into_any_element());
        let split = self.split.render(parts, |this: &mut Self| &mut this.split, &theme, context);
        // Whatever stands below it takes no clicks while packages are changed (NUGET-030).
        let cover = shown.read(context).is_changing().then(|| {
            let cover = div().id("packages-cover").debug_selector(|| "packages-cover".to_owned()).absolute().inset_0().occlude();
            cover.bg(to_color(theme.colors.packages_cover))
        });
        div()
            .id("packages")
            .debug_selector(|| "packages".to_owned())
            .key_context(PACKAGES_KEY_CONTEXT)
            .capture_key_down(context.listener(Self::key_down))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .child(self.render_pages(&theme, window, context))
            .child(self.render_controls(&theme, window, context))
            .child(line(context))
            .child(div().flex_1().min_h_0().flex().flex_col().child(split))
            .children(self.open_list.as_ref().map(|(popup, _)| popup.clone()))
            .children(cover)
    }
}
