//! The [`RepositoryPicker`] view and the commands of the repository picker (GITBAR-013, GITBAR-021, GITMENU-005).

use std::{ops::Range, rc::Rc};

use gpui::{
    Anchor, AnyElement, App, AppContext as _, ClickEvent, Context, Div, ElementId, Entity, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, ScrollStrategy, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Subscription, UniformListScrollHandle,
    WeakEntity, Window, anchored, deferred, div, point, px, transparent_black, uniform_list,
};
use rustide_commands::{Command, CommandArguments, CommandError, CommandParameter, ParameterKind};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, GroupPlace, KeptScrollBar, ListScrollBar, MainWindowOverlay, PopupFocus, RowHighlight, icon_of_size, popup_backdrop,
    popup_panel, register_main_window_overlay, shorten_in_middle, text_width, to_color, to_pixels,
};

use crate::{
    GitService,
    git_commands::{CLOSE_REPOSITORY_PICKER, LOCAL_REPOSITORIES_LABEL, SHOW_LOCAL_REPOSITORIES, SHOW_REPOSITORY_PICKER, SWITCH_REPOSITORY},
    git_service::handler,
    git_status_bar::REPOSITORY_ICON,
};

/// The identifier of the picker among the overlays of the main window.
const OVERLAY_ID: &str = "git.repository-picker";

/// Where the picker stands among the overlays of the main window: the same place as the branch picker, ordered after it by its identifier.
const OVERLAY_PLACE: GroupPlace = GroupPlace::new(200);

/// The debug selector of the picker's panel.
const PICKER: &str = "git-repository-picker";

/// The debug selector of a row of the picker, with the row's index behind it.
const ROW_PREFIX: &str = "git-repository-picker-row";

/// The glyph of the active repository (GITBAR-013): the check mark of menus.
const CHECK_ICON: &str = "menu-check";

/// The input of [`SWITCH_REPOSITORY`].
const SWITCH_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The absolute path of the repository's top folder, as the state git.repositories gives it.",
    kind: ParameterKind::Path,
    is_required: true,
}];

/// Registers the commands of the repository picker and the view over the main window (GITBAR-013, GITBAR-021, GITMENU-005). It does not keep `service` alive.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands is registered already.
pub(crate) fn register_repository_picker(service: &Entity<GitService>, app: &mut App) -> Result<(), CommandError> {
    let show = Command::new(SHOW_REPOSITORY_PICKER, "Show Repository Picker").with_shortcut("Ctrl+Alt+F4");
    CommandDispatcher::register(
        app,
        show,
        Some(handler(service, |this, _, context| {
            this.show_repository_picker(context);
            Ok(())
        })),
    )?;
    let close = Command::new(CLOSE_REPOSITORY_PICKER, "Close Repository Picker");
    CommandDispatcher::register(app, close, Some(handler(service, |this, _, context| this.close_repository_picker(context))))?;
    let switch = Command::new(SWITCH_REPOSITORY, "Switch Repository").with_parameters(SWITCH_PARAMETERS);
    let switch_repository = handler(service, |this, arguments, context| this.switch_repository(arguments.get("path").unwrap_or_default(), context));
    CommandDispatcher::register(app, switch, Some(switch_repository))?;
    let local = Command::new(SHOW_LOCAL_REPOSITORIES, LOCAL_REPOSITORIES_LABEL);
    CommandDispatcher::register(
        app,
        local,
        Some(handler(service, |this, _, context| {
            this.show_repository_picker(context);
            Ok(())
        })),
    )?;
    let picker = app.new(|context| RepositoryPicker::new(service, context));
    let drawn = picker;
    let draw = Rc::new(move |_window: &mut Window, _overlay_app: &App| -> Option<AnyElement> { Some(drawn.clone().into_any_element()) });
    if let Err(error) = register_main_window_overlay(app, MainWindowOverlay { id: OVERLAY_ID, place: OVERLAY_PLACE, draw }) {
        tracing::warn!(%error, "the repository picker cannot be shown");
    }
    Ok(())
}

/// The view of the repository picker: it draws nothing while the picker is closed, and while it is open, the repositories Rustide knows about above the
/// status bar at the main window's right edge (GITBAR-013). It holds the keyboard focus while opening: Up and Down move the highlight, Enter switches to the
/// highlighted repository, Esc and a click outside close the picker, and a click on a row switches to that repository.
#[derive(Debug)]
pub(crate) struct RepositoryPicker {
    /// The service whose repositories it lists, which tells it when to draw again.
    service: WeakEntity<GitService>,
    /// The focus while it is open, and what held the focus before.
    focus: Option<PopupFocus>,
    /// The highlighted row.
    highlight: RowHighlight,
    /// How far the rows are scrolled.
    scroll: UniformListScrollHandle,
    /// Whether the picker was drawn open the last time, so that opening it begins anew.
    is_shown: bool,
    /// Redraws the picker when the service changes.
    _subscription: Subscription,
}

/// One repository as a row of the picker.
#[derive(Debug, Clone)]
struct PickerRow {
    /// The repository's name.
    name: SharedString,
    /// The path of its top folder, as shown and as the command takes it.
    path: SharedString,
    /// Whether it is the repository the Git parts show.
    is_active: bool,
}

/// Where a row of the picker is drawn: across what width, with which theme, and in which window.
struct RowLayout<'a> {
    /// The width of the list that holds the rows, in pixels.
    width: f32,
    /// The theme the row is measured and colored by.
    theme: &'a Theme,
    /// The window the row's text is measured in.
    window: &'a Window,
}

impl RepositoryPicker {
    /// Creates the picker of `service`, which draws nothing until the service says that it is open.
    pub(crate) fn new(service: &Entity<GitService>, context: &mut Context<'_, Self>) -> Self {
        let subscription = context.observe(service, |_, _, context| context.notify());
        Self {
            service: service.downgrade(),
            focus: None,
            highlight: RowHighlight::default(),
            scroll: UniformListScrollHandle::new(),
            is_shown: false,
            _subscription: subscription,
        }
    }

    /// Returns the repositories as the rows of the picker, or `None` while the picker is closed.
    fn rows(&self, context: &Context<'_, Self>) -> Option<Rc<[PickerRow]>> {
        let service = self.service.upgrade()?;
        let service = service.read(context);
        if !service.is_repository_picker_open() {
            return None;
        }
        let rows: Vec<PickerRow> = service
            .known_repositories()
            .iter()
            .map(|known| PickerRow {
                name: known.name.clone().into(),
                path: known.top_folder.to_string_lossy().into_owned().into(),
                is_active: service.is_active_repository(&known.top_folder),
            })
            .collect();
        Some(rows.into())
    }

    /// Runs `git.switch-repository` for the repository at `path`.
    fn choose(path: &str, context: &mut Context<'_, Self>) {
        let arguments = CommandArguments::default().with("path", path);
        let outcome = CommandDispatcher::run(SWITCH_REPOSITORY, &arguments, context);
        tracing::debug!(?outcome, "a repository was chosen in the repository picker");
    }

    /// Handles a key while the picker has the focus: Up and Down move the highlight, Enter switches to the highlighted repository, and Esc closes the picker
    /// (GITBAR-013).
    fn key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(rows) = self.rows(context) else { return };
        match event.keystroke.key.as_str() {
            "escape" => {
                context.stop_propagation();
                let outcome = CommandDispatcher::run(CLOSE_REPOSITORY_PICKER, &CommandArguments::default(), context);
                tracing::debug!(?outcome, "repository picker closed with Esc");
            }
            "enter" => {
                context.stop_propagation();
                if let Some(row) = self.highlight.row().and_then(|index| rows.get(index)) {
                    Self::choose(&row.path, context);
                }
            }
            key @ ("up" | "down") => {
                context.stop_propagation();
                if self.highlight.press(key, rows.len(), |_| true) {
                    if let Some(index) = self.highlight.row() {
                        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
                    }
                    context.notify();
                }
            }
            _ => {}
        }
    }

    /// Returns the row `index` of `row`, drawn as the highlight says.
    fn render_row(&self, index: usize, row: &PickerRow, layout: &RowLayout<'_>, context: &Context<'_, Self>) -> AnyElement {
        let colors = &layout.theme.colors;
        let (fill, highlight_border) = (to_color(colors.highlight_fill), to_color(colors.highlight_border));
        let chosen_path = row.path.clone();
        let mut element = Self::row_body(index, row, layout);
        if self.highlight.is_of_keys(index) {
            element = element.bg(fill).border_color(highlight_border);
        } else if self.highlight.follows_pointer() {
            element = element.hover(move |style| style.bg(fill).border_color(highlight_border));
        }
        element
            .on_hover(context.listener(move |this, is_inside: &bool, _, hover_context| {
                this.highlight.point_to(index, *is_inside);
                hover_context.notify();
            }))
            .on_click(context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, Self>| {
                Self::choose(&chosen_path, click_context);
            }))
            .into_any_element()
    }

    /// Returns the row `index` of `row` with its glyph, name, shortened path and mark placed, before the highlight marks it.
    fn row_body(index: usize, row: &PickerRow, layout: &RowLayout<'_>) -> Stateful<Div> {
        let metrics = &layout.theme.metrics;
        let colors = &layout.theme.colors;
        let spacing = metrics.git_repository_picker_spacing.get();
        let row_selector = format!("{ROW_PREFIX}-{index}");
        let name_selector = format!("{ROW_PREFIX}-{index}-name");
        let path_selector = format!("{ROW_PREFIX}-{index}-path");
        div()
            .id(ElementId::Name(SharedString::from(row_selector.clone())))
            .debug_selector(move || row_selector)
            .relative()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(px(spacing))
            .px(px(spacing))
            .h(px(metrics.menu_row_height.get()))
            .border_1()
            .border_color(transparent_black())
            .overflow_hidden()
            .child(Self::row_glyph(index, layout))
            .child(
                div().debug_selector(move || name_selector).flex_none().whitespace_nowrap().text_color(to_color(colors.text_primary)).child(row.name.clone()),
            )
            .child(
                div()
                    .debug_selector(move || path_selector)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(to_color(colors.text_dim))
                    .child(SharedString::from(Self::shown_path(row, layout))),
            )
            .child(Self::row_mark(index, row.is_active, layout))
    }

    /// Returns the glyph at the start of row `index` (GITBAR-013).
    fn row_glyph(index: usize, layout: &RowLayout<'_>) -> AnyElement {
        let glyph_selector = format!("{ROW_PREFIX}-{index}-glyph");
        let metrics = &layout.theme.metrics;
        div()
            .debug_selector(move || glyph_selector)
            .flex_none()
            .size(to_pixels(metrics.icon_size))
            .child(icon_of_size(REPOSITORY_ICON, metrics.icon_size, layout.window))
            .into_any_element()
    }

    /// Returns the glyph at the end of row `index`: the check mark while the row is active, and an empty space as wide as it otherwise (GITBAR-013).
    fn row_mark(index: usize, is_active: bool, layout: &RowLayout<'_>) -> AnyElement {
        let icon_size = layout.theme.metrics.icon_size;
        if is_active {
            let mark_selector = format!("{ROW_PREFIX}-{index}-mark");
            div()
                .debug_selector(move || mark_selector)
                .flex_none()
                .size(to_pixels(icon_size))
                .child(icon_of_size(CHECK_ICON, icon_size, layout.window))
                .into_any_element()
        } else {
            div().flex_none().size(to_pixels(icon_size)).into_any_element()
        }
    }

    /// Returns the path of `row`, shortened in the middle so that it fits beside the name (GITBAR-013).
    fn shown_path(row: &PickerRow, layout: &RowLayout<'_>) -> String {
        let theme = layout.theme;
        let metrics = &theme.metrics;
        let spacing = metrics.git_repository_picker_spacing.get();
        let border = metrics.git_changes_border.get();
        let icon_size = metrics.icon_size.get();
        let inner = layout.width - 2.0 * border - 4.0 * spacing;
        let name_width = f32::from(text_width(layout.window, theme, &row.name));
        let room_for_path = inner - 2.0 * icon_size - 3.0 * spacing - name_width;
        if room_for_path > 0.0 { shorten_in_middle(&row.path, room_for_path, |text| f32::from(text_width(layout.window, theme, text))) } else { String::new() }
    }

    /// Returns the height of the panel and of the list of rows inside it, in pixels, for `row_count` rows above the status bar (GITBAR-013).
    fn panel_heights(row_count: usize, theme: &Theme, window: &Window) -> (f32, f32) {
        let metrics = &theme.metrics;
        let spacing = metrics.git_repository_picker_spacing.get();
        let border = metrics.git_changes_border.get();
        let bar_height = px(metrics.status_bar_height.get());
        let chrome = 2.0 * spacing + 2.0 * border;
        let rows = f32::from(u16::try_from(row_count).unwrap_or(u16::MAX));
        let room = f32::from(window.viewport_size().height - bar_height).max(chrome);
        let wanted = chrome + metrics.menu_row_height.get() * rows;
        let panel = wanted.min(metrics.git_repository_picker_maximum_height.get()).min(room);
        (panel, (panel - chrome).max(0.0))
    }
}

impl Render for RepositoryPicker {
    #[expect(clippy::too_many_lines, reason = "the picker is one layout of its rows, its scroll bar and what closes it")]
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let Some(rows) = self.rows(context) else {
            self.is_shown = false;
            if let Some(focus) = self.focus.take()
                && focus.handle().is_focused(window)
            {
                focus.give_back(window, context);
            }
            return div().into_any_element();
        };
        if !self.is_shown {
            self.is_shown = true;
            let active = rows.iter().position(|row| row.is_active);
            self.highlight = RowHighlight::starting_at(active);
            if let Some(active) = active {
                self.scroll.scroll_to_item(active, ScrollStrategy::Nearest);
            }
        }
        if self.focus.is_none() {
            self.focus = Some(PopupFocus::take(window, context));
        }
        let Some(focus) = &self.focus else { return div().into_any_element() };
        let focus_handle = focus.handle().clone();
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let spacing = metrics.git_repository_picker_spacing.get();
        let border = metrics.git_changes_border.get();
        let width = metrics.git_repository_picker_width.get();
        let (panel_height, list_height) = Self::panel_heights(rows.len(), &theme, window);
        // The bar is beside the rows while they do not all fit (SCROLLBAR-006).
        let row_height = to_pixels(metrics.menu_row_height);
        let is_scrolled = row_height * rows.len() > px(list_height + 0.5);
        let bar_width = if is_scrolled { ListScrollBar::WIDTH } else { 0.0 };
        let list_width = width - 2.0 * border - 2.0 * spacing - bar_width;
        let list_theme = theme.clone();
        let list_rows = Rc::clone(&rows);
        let list = uniform_list(
            "git-repository-picker-rows",
            rows.len(),
            context.processor(move |this, range: Range<usize>, list_window, list_context| {
                let layout = RowLayout { width: list_width, theme: &list_theme, window: list_window };
                range
                    .filter_map(|index| list_rows.get(index).map(|row| (index, row)))
                    .map(|(index, row)| this.render_row(index, row, &layout, list_context))
                    .collect::<Vec<AnyElement>>()
            }),
        )
        .track_scroll(&self.scroll)
        .pr(px(bar_width))
        .h(px(list_height));
        let scroll = self.scroll.0.borrow().base_handle.clone();
        let bar = is_scrolled.then(|| KeptScrollBar::new("git-repository-picker-scroll-bar", &scroll, row_height));
        let listed = div().relative().h(px(list_height)).child(list).children(bar);
        let panel = popup_panel(&theme).debug_selector(|| PICKER.to_owned()).w(px(width)).h(px(panel_height)).p(px(spacing)).child(listed);
        let backdrop = popup_backdrop(window, |_, _, app| {
            let outcome = CommandDispatcher::run(CLOSE_REPOSITORY_PICKER, &CommandArguments::default(), app);
            tracing::debug!(?outcome, "repository picker closed by a click outside it");
        });
        let viewport = window.viewport_size();
        let origin = point(viewport.width, viewport.height - px(metrics.status_bar_height.get()));
        div()
            .id("git-repository-picker-popup")
            .track_focus(&focus_handle)
            .on_key_down(context.listener(Self::key_down))
            .child(backdrop)
            .child(deferred(anchored().anchor(Anchor::BottomRight).position(origin).snap_to_window().child(panel)).with_priority(2))
            .into_any_element()
    }
}
