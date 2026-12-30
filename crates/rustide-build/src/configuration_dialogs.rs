//! The Configuration Manager dialog and its New and Edit dialogs (BUILDCONFIG-030 to BUILDCONFIG-047).

use std::{ops::Range, path::Path, rc::Rc, time::Instant};

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, ElementId, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render, SharedString, Size, StatefulInteractiveElement as _,
    Styled as _, Subscription, UniformListScrollHandle, Window, div, prelude::FluentBuilder as _, px, size, uniform_list,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, DialogError, DialogGiveUp, DialogKey, ListScrollBar, MenuChoice, MenuPopup, MenuPopupEvent,
    ModalDialog, Scrolled as _, SortDirection, TextField, TextFieldEvent, dialog_frame, dialog_text_box, dialog_text_field_style, move_focus, pointer_capture,
    to_color, to_pixels, triangle,
};

use crate::{
    configuration_service::{
        COLUMN_BUILD, COLUMN_CONFIGURATION, COLUMN_DEPLOY, COLUMN_PLATFORM, COLUMN_PROJECT, COPY_EMPTY, ConfigurationService, EditKind, EditState,
        GRID_COLUMNS, KNOWN_PLATFORMS, MANAGER_TITLE, ManagerOpenList, NewConfigurationState, NewPlatformState,
    },
    debug_commands::{
        CLOSE_CONFIGURATION_MANAGER, EDIT_APPLY_RENAME, EDIT_CANCEL_RENAME, EDIT_CLOSE, EDIT_REMOVE, EDIT_SELECT, EDIT_SET_NAME, EDIT_SET_REMOVE_FROM_PROJECTS,
        EDIT_START_RENAME, MANAGER_CHOOSE_PROJECT_CONFIGURATION, MANAGER_CHOOSE_PROJECT_PLATFORM, MANAGER_CHOOSE_SOLUTION_CONFIGURATION,
        MANAGER_CHOOSE_SOLUTION_PLATFORM, MANAGER_CLOSE_LIST, MANAGER_OPEN_PROJECT_CONFIGURATION_LIST, MANAGER_OPEN_PROJECT_PLATFORM_LIST,
        MANAGER_OPEN_SOLUTION_CONFIGURATION_LIST, MANAGER_OPEN_SOLUTION_PLATFORM_LIST, MANAGER_SELECT_PROJECT, MANAGER_SET_COLUMN_WIDTH, MANAGER_SORT_COLUMN,
        MANAGER_TOGGLE_BUILD, NEW_CONFIGURATION_CANCEL, NEW_CONFIGURATION_CONFIRM, NEW_CONFIGURATION_SET_COPY_FROM, NEW_CONFIGURATION_SET_CREATE,
        NEW_CONFIGURATION_SET_NAME, NEW_PLATFORM_CANCEL, NEW_PLATFORM_CONFIRM, NEW_PLATFORM_SET_COPY_FROM, NEW_PLATFORM_SET_CREATE, NEW_PLATFORM_SET_NAME,
    },
};

/// The time within which a second click on the selected row starts renaming (BUILDCONFIG-045).
const SLOW_CLICK_LIMIT_MILLIS: u128 = 600;

/// Runs `command` with `arguments` and notes the outcome.
pub(crate) fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "configuration dialog command");
}

/// Returns a handler that runs `command` when the service is still there.
pub(crate) fn service_command(service: &Entity<ConfigurationService>, command: CommandId) -> DialogGiveUp {
    let weak = service.downgrade();
    Rc::new(move |app| {
        if weak.upgrade().is_some() {
            run(command, &CommandArguments::default(), app);
        }
    })
}

/// Opens the Configuration Manager dialog for `service`.
///
/// # Errors
///
/// Returns why no dialog may open now (OPTIONS-005).
pub(crate) fn open_manager(service: &Entity<ConfigurationService>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
    let service_for_dialog = service.clone();
    let smallest = {
        let metrics = &ActiveTheme::of(app).metrics;
        size(to_pixels(metrics.new_configuration_dialog_width), to_pixels(metrics.new_configuration_dialog_height))
    };
    ModalDialog::open_resizable(
        app,
        MANAGER_TITLE.into(),
        service_command(service, CLOSE_CONFIGURATION_MANAGER),
        smallest,
        |_, app| {
            let metrics = &ActiveTheme::of(app).metrics;
            size(to_pixels(metrics.configuration_manager_width), to_pixels(metrics.configuration_manager_height))
        },
        move |window, context| ConfigurationManagerDialog::new(service_for_dialog, window, context),
    )
}

/// Opens the New Configuration dialog for `service` with `state`.
///
/// # Errors
///
/// Returns why no dialog may open now (OPTIONS-005).
pub(crate) fn open_new_configuration(
    service: &Entity<ConfigurationService>,
    state: &NewConfigurationState,
    app: &mut App,
) -> Result<Option<ModalDialog>, DialogError> {
    let title = if state.target.is_none() { "New Solution Configuration" } else { "New Project Configuration" };
    let service_for_dialog = service.clone();
    ModalDialog::open(
        app,
        title.into(),
        service_command(service, NEW_CONFIGURATION_CANCEL),
        |_, app| new_dialog_size(app, false),
        move |window, context| NewConfigurationDialog::new(service_for_dialog, window, context),
    )
}

/// Opens the New Platform dialog for `service` with `state`.
///
/// # Errors
///
/// Returns why no dialog may open now (OPTIONS-005).
pub(crate) fn open_new_platform(service: &Entity<ConfigurationService>, state: &NewPlatformState, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
    let title = if state.target.is_none() { "New Solution Platform" } else { "New Project Platform" };
    let service_for_dialog = service.clone();
    ModalDialog::open(
        app,
        title.into(),
        service_command(service, NEW_PLATFORM_CANCEL),
        |_, app| new_dialog_size(app, true),
        move |window, context| NewPlatformDialog::new(service_for_dialog, window, context),
    )
}

/// Opens the Edit dialog for `service` with `state`.
///
/// # Errors
///
/// Returns why no dialog may open now (OPTIONS-005).
pub(crate) fn open_edit(service: &Entity<ConfigurationService>, state: &EditState, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
    let title = edit_title(state);
    let service_for_dialog = service.clone();
    ModalDialog::open(
        app,
        title,
        service_command(service, EDIT_CLOSE),
        |_, app| {
            let metrics = &ActiveTheme::of(app).metrics;
            size(to_pixels(metrics.edit_configurations_dialog_width), to_pixels(metrics.edit_configurations_dialog_height))
        },
        move |window, context| EditDialog::new(service_for_dialog, window, context),
    )
}

/// Returns the title of an Edit dialog.
fn edit_title(state: &EditState) -> SharedString {
    let solution = state.target.is_none();
    match (solution, state.kind) {
        (true, EditKind::Configurations) => "Edit Solution Configurations",
        (true, EditKind::Platforms) => "Edit Solution Platforms",
        (false, EditKind::Configurations) => "Edit Project Configurations",
        (false, EditKind::Platforms) => "Edit Project Platforms",
    }
    .into()
}

/// Returns the size of a New dialog.
fn new_dialog_size(app: &App, is_platform: bool) -> Size<Pixels> {
    let metrics = &ActiveTheme::of(app).metrics;
    if is_platform {
        size(to_pixels(metrics.new_platform_dialog_width), to_pixels(metrics.new_platform_dialog_height))
    } else {
        size(to_pixels(metrics.new_configuration_dialog_width), to_pixels(metrics.new_configuration_dialog_height))
    }
}

/// Returns a drop-down box of a configuration dialog: the look of a toolbar box (THEMEDARK-205).
pub(crate) fn dialog_box(text: impl Into<SharedString>, is_open: bool, is_enabled: bool, window: &Window, app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let text: SharedString = text.into();
    let is_empty_disabled = !is_enabled && text.is_empty();
    let (fill, border) = if is_open {
        (colors.toolbar_box_hover_fill, colors.toolbar_box_open_border)
    } else if is_empty_disabled {
        (colors.toolbar_box_empty_fill, colors.toolbar_box_empty_border)
    } else {
        (colors.toolbar_box_fill, colors.toolbar_box_border)
    };
    let text_color = if is_enabled { colors.text_primary } else { colors.text_disabled };
    div()
        .relative()
        .h(to_pixels(metrics.configuration_grid_box_height))
        .flex()
        .items_center()
        .bg(to_color(fill))
        .border_1()
        .border_color(to_color(border))
        .pl(px(metrics.dialog_text_box_text_inset.get()))
        .text_color(to_color(text_color))
        .child(div().flex_1().min_w_0().truncate().child(text))
        .child(div().flex_none().pr(to_pixels(metrics.configuration_dialog_arrow_inset)).child(rustide_user_interface::icon("dropdown-arrow", window)))
}

/// Returns the label above a control in a configuration dialog.
pub(crate) fn field_label(text: impl Into<SharedString>, app: &App) -> Div {
    let colors = &ActiveTheme::of(app).colors;
    div().flex_none().whitespace_nowrap().text_color(to_color(colors.text_primary)).child(text.into())
}

/// Returns a clickable check box with its label, `13 × 13 px` (THEMEDARK-206), for a configuration dialog.
pub(crate) fn dialog_check_box(is_checked: bool, label: impl Into<SharedString>, is_enabled: bool, name: &'static str, app: &App) -> gpui::Stateful<Div> {
    let theme = ActiveTheme::of(app);
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let (outline, mark) = if is_enabled {
        (colors.dialog_check_box_outline, colors.dialog_check_box_mark)
    } else {
        (colors.dialog_check_box_disabled, colors.dialog_check_box_disabled)
    };
    let box_size = metrics.configuration_grid_check_box_size;
    div()
        .id(ElementId::Name(name.into()))
        .debug_selector(move || name.to_owned())
        .flex()
        .flex_row()
        .items_center()
        .gap(to_pixels(metrics.dialog_list_gap))
        .text_color(to_color(if is_enabled { colors.text_primary } else { colors.text_disabled }))
        .child(rustide_user_interface::outlined_check_box(is_checked, name, (box_size, box_size), outline, mark))
        .child(div().min_w_0().whitespace_normal().child(label.into()))
}

/// Returns a dialog's row of buttons at the bottom right.
pub(crate) fn bottom_buttons(buttons: Vec<AnyElement>, app: &App) -> Div {
    let metrics = &ActiveTheme::of(app).metrics;
    div()
        .flex_none()
        .flex()
        .flex_row()
        .justify_end()
        .items_center()
        .gap(to_pixels(metrics.configuration_dialog_button_gap))
        .pt(to_pixels(metrics.dialog_button_top))
        .pb(to_pixels(metrics.configuration_dialog_inset))
        .children(buttons)
}

/// Opens `choices` as a list at `position`, stored in `slot`, and clears it from there when dismissed.
fn open_dialog_choices<V: 'static>(
    choices: Vec<MenuChoice>,
    position: Point<Pixels>,
    window: &mut Window,
    context: &mut Context<'_, V>,
    slot: &mut Option<(Entity<MenuPopup>, Subscription)>,
    clear: fn(&mut V, &mut Context<'_, V>),
) {
    let popup = context.new(|popup_context| MenuPopup::with_choices(choices, position, window, popup_context));
    let subscription = context.subscribe(&popup, move |this, _, event: &MenuPopupEvent, popup_context| {
        if matches!(event, MenuPopupEvent::Dismissed) {
            clear(this, popup_context);
            popup_context.notify();
        }
    });
    *slot = Some((popup, subscription));
}

/// Returns the configuration of the manager dialog's grid.
struct ManagerGrid {
    /// The scroll position of the rows.
    scroll: UniformListScrollHandle,
    /// The scroll bar.
    scroll_bar: ListScrollBar,
}

/// The line between two headings of the grid while the user drags it (BUILDCONFIG-031).
#[derive(Debug, Clone, Copy)]
struct GridLineDrag {
    /// The id of the column at its left.
    column: &'static str,
    /// How wide that column was when the drag began.
    width: f32,
    /// Where the pointer was then.
    start: Pixels,
}

/// The Configuration Manager dialog's view.
pub(crate) struct ConfigurationManagerDialog {
    /// The service.
    service: Entity<ConfigurationService>,
    /// The grid's scrolling.
    grid: ManagerGrid,
    /// The focus of the grid.
    grid_focus: FocusHandle,
    /// The focus of the Close button.
    close_focus: FocusHandle,
    /// The open list of one of the dialog's boxes.
    popup: Option<(Entity<MenuPopup>, Subscription)>,
    /// The line the user drags between two headings, if one is being dragged.
    line_drag: Option<GridLineDrag>,
    /// The subscriptions to the service and the theme.
    _subscriptions: [Subscription; 2],
}

impl ConfigurationManagerDialog {
    /// Creates the dialog's content.
    fn new(service: Entity<ConfigurationService>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let grid_focus = context.focus_handle();
        window.focus(&grid_focus, context);
        let subscriptions = [context.observe(&service, |_, _, context| context.notify()), context.observe_global::<ActiveTheme>(|_, context| context.notify())];
        Self {
            service,
            grid: ManagerGrid { scroll: UniformListScrollHandle::new(), scroll_bar: ListScrollBar::default() },
            grid_focus,
            close_focus: context.focus_handle(),
            popup: None,
            line_drag: None,
            _subscriptions: subscriptions,
        }
    }

    /// Opens a list at `position` for the box `choices` that runs `command` with the project path when it has one.
    #[expect(clippy::too_many_arguments, reason = "a box list needs its choices, command arguments, command, place, window and context")]
    fn open_box_list(
        &mut self,
        choices: Vec<String>,
        arguments: &CommandArguments,
        command: CommandId,
        position: Point<Pixels>,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) {
        let rows: Vec<MenuChoice> = choices
            .into_iter()
            .map(|label| {
                let row_arguments = CommandArguments::clone(arguments).with("name", label.as_str());
                MenuChoice { label: label.into(), is_checked: false, command, arguments: row_arguments }
            })
            .collect();
        open_dialog_choices(rows, position, window, context, &mut self.popup, |this: &mut Self, context| {
            this.popup = None;
            run(MANAGER_CLOSE_LIST, &CommandArguments::default(), context);
        });
    }

    /// Opens the solution configuration or platform box list.
    fn open_solution_list(&mut self, is_configuration: bool, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let open = if is_configuration { MANAGER_OPEN_SOLUTION_CONFIGURATION_LIST } else { MANAGER_OPEN_SOLUTION_PLATFORM_LIST };
        run(open, &CommandArguments::default(), context);
        let service = self.service.read(context);
        let (choices, command) = if is_configuration {
            (service.configuration_choices(), MANAGER_CHOOSE_SOLUTION_CONFIGURATION)
        } else {
            (service.platform_choices(), MANAGER_CHOOSE_SOLUTION_PLATFORM)
        };
        self.open_box_list(choices, &CommandArguments::default(), command, position, window, context);
    }

    /// Opens a project row's configuration or platform box list.
    fn open_project_list(&mut self, path: &Path, is_configuration: bool, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let arguments = CommandArguments::default().with("project", path.to_string_lossy());
        let open = if is_configuration { MANAGER_OPEN_PROJECT_CONFIGURATION_LIST } else { MANAGER_OPEN_PROJECT_PLATFORM_LIST };
        run(open, &arguments, context);
        let service = self.service.read(context);
        let (choices, command) = if is_configuration {
            (service.project_configuration_choices(path), MANAGER_CHOOSE_PROJECT_CONFIGURATION)
        } else {
            (service.project_platform_choices(path), MANAGER_CHOOSE_PROJECT_PLATFORM)
        };
        self.open_box_list(choices, &arguments, command, position, window, context);
    }

    /// Handles a key: Esc or Enter closes, Space switches Build in the selected row, Up and Down move the selection.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let key = event.keystroke.key.as_str();
        match DialogKey::of(event) {
            Some(DialogKey::GiveUp | DialogKey::Confirm) => run(CLOSE_CONFIGURATION_MANAGER, &CommandArguments::default(), context),
            Some(DialogKey::NextControl | DialogKey::PreviousControl) => {
                move_focus(&[self.grid_focus.clone(), self.close_focus.clone()], matches!(DialogKey::of(event), Some(DialogKey::NextControl)), window, context);
            }
            Some(DialogKey::Press) if self.grid_focus.is_focused(window) => self.toggle_selected(context),
            _ if self.grid_focus.is_focused(window) => match key {
                "space" => self.toggle_selected(context),
                "up" | "down" => self.move_selection(key == "down", context),
                _ => {}
            },
            _ => {}
        }
        context.stop_propagation();
    }

    /// Switches the Build check of the selected row (BUILDCONFIG-035).
    fn toggle_selected(&self, context: &mut Context<'_, Self>) {
        let selected = self.service.read(context).manager.as_ref().and_then(|manager| manager.selected_project.clone());
        if let Some(project) = selected {
            run(MANAGER_TOGGLE_BUILD, &CommandArguments::default().with("project", project.to_string_lossy()), context);
        }
    }

    /// Moves the selected row by one, if there is one.
    fn move_selection(&self, is_down: bool, context: &mut Context<'_, Self>) {
        let service = self.service.read(context);
        let order = service.manager_project_order();
        let current =
            service.manager.as_ref().and_then(|manager| manager.selected_project.as_ref()).and_then(|selected| order.iter().position(|path| path == selected));
        let next = match (current, is_down) {
            (Some(index), true) => index.saturating_add(1).min(order.len().saturating_sub(1)),
            (Some(index), false) => index.saturating_sub(1),
            (None, _) => 0,
        };
        if let Some(project) = order.get(next) {
            run(MANAGER_SELECT_PROJECT, &CommandArguments::default().with("project", project.to_string_lossy()), context);
        }
    }

    /// Drags the line between two headings to the pointer, changing the width of the column at its left (BUILDCONFIG-031).
    fn drag_to(&mut self, event: &MouseMoveEvent, context: &mut Context<'_, Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.stop_dragging(context);
            return;
        }
        let Some(drag) = self.line_drag else { return };
        let width = (drag.width + f32::from(event.position.x - drag.start)).max(0.0);
        run(MANAGER_SET_COLUMN_WIDTH, &CommandArguments::default().with("column", drag.column).with("width", width.to_string()), context);
    }

    /// Leaves the line where it is when the pointer is released.
    fn stop_dragging(&mut self, context: &mut Context<'_, Self>) {
        if self.line_drag.take().is_some() {
            context.notify();
        }
    }

    /// Returns the top row with the two active boxes.
    fn render_top(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let service = self.service.read(context);
        let Some(model) = &service.model else {
            return div();
        };
        let (configuration, platform) = (model.active_configuration.clone(), model.active_platform.clone());
        let is_enabled = service.can_use_debug_toolbar(context);
        let open_list = service.manager.as_ref().and_then(|manager| manager.open_list.clone());
        let metrics = &theme.metrics;
        let gap = to_pixels(metrics.configuration_dialog_gap);
        let configuration_box = dialog_box(configuration, open_list == Some(ManagerOpenList::SolutionConfiguration), is_enabled, window, context)
            .debug_selector(|| "manager-solution-configuration-box".to_owned())
            .on_mouse_down(
                MouseButton::Left,
                context.listener(|this, event: &MouseDownEvent, dialog_window, context| {
                    this.open_solution_list(true, event.position, dialog_window, context);
                }),
            );
        let platform_box = dialog_box(platform, open_list == Some(ManagerOpenList::SolutionPlatform), is_enabled, window, context)
            .debug_selector(|| "manager-solution-platform-box".to_owned())
            .on_mouse_down(
                MouseButton::Left,
                context.listener(|this, event: &MouseDownEvent, dialog_window, context| {
                    this.open_solution_list(false, event.position, dialog_window, context);
                }),
            );
        div()
            .flex_none()
            .flex()
            .flex_row()
            .gap(gap)
            .pb(to_pixels(metrics.configuration_dialog_gap))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(to_pixels(metrics.configuration_dialog_label_gap))
                    .child(field_label("Active solution configuration:", context))
                    .child(configuration_box),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(to_pixels(metrics.configuration_dialog_label_gap))
                    .child(field_label("Active solution platform:", context))
                    .child(platform_box),
            )
    }

    /// Returns the grid's heading row (BUILDCONFIG-031): clicking a heading sorts by it, and dragging the line at a heading's right edge changes the width of
    /// the column at its left.
    #[expect(clippy::too_many_lines, reason = "every heading of the grid is drawn in one place with its label, sort mark, click and resize line")]
    fn render_headings(&self, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let service = self.service.read(context);
        let widths = service.manager_column_widths(context);
        let sorting = service.manager.as_ref().and_then(|manager| manager.sort);
        let colors_line = to_color(colors.grid_line);
        let reach = metrics.column_line_reach.get();
        let cells: Vec<AnyElement> = GRID_COLUMNS
            .iter()
            .enumerate()
            .map(|(index, known)| {
                let column: &'static str = known;
                let label = match column {
                    COLUMN_PROJECT => "Project",
                    COLUMN_CONFIGURATION => "Configuration",
                    COLUMN_PLATFORM => "Platform",
                    COLUMN_BUILD => "Build",
                    _ => "Deploy",
                };
                let is_red = column == COLUMN_DEPLOY;
                let width = widths.get(index).copied().unwrap_or(metrics.configuration_grid_project_width);
                let heading = div()
                    .relative()
                    .debug_selector(move || format!("manager-heading-{column}"))
                    .w(to_pixels(width))
                    .h_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(to_pixels(metrics.list_cell_inset))
                    .border_r_1()
                    .border_color(colors_line)
                    .text_color(to_color(if is_red { colors.not_implemented_text } else { colors.grid_heading_text }))
                    .child(div().min_w_0().truncate().child(label))
                    .children(sorting.filter(|sort| sort.column == column).map(|sort| render_sort_mark(sort.direction, theme)))
                    .when(!is_red, |heading| {
                        heading.on_mouse_down(
                            MouseButton::Left,
                            context.listener(move |_, _, _, click_context| {
                                run(MANAGER_SORT_COLUMN, &CommandArguments::default().with("column", column), click_context);
                            }),
                        )
                    })
                    .child(
                        div()
                            .id(ElementId::Name(format!("manager-line-{column}").into()))
                            .debug_selector(move || format!("manager-line-{column}"))
                            .absolute()
                            .top_0()
                            .h_full()
                            .right(px(-reach))
                            .w(px(reach * 2.0))
                            .cursor_col_resize()
                            .on_mouse_down(
                                MouseButton::Left,
                                context.listener(move |this, event: &MouseDownEvent, _, drag_context| {
                                    this.line_drag = Some(GridLineDrag { column, width: width.get(), start: event.position.x });
                                    drag_context.stop_propagation();
                                    drag_context.notify();
                                }),
                            ),
                    );
                heading.into_any_element()
            })
            .collect();
        div()
            .flex_none()
            .flex()
            .flex_row()
            .h(to_pixels(metrics.configuration_grid_heading_height))
            .bg(to_color(colors.grid_heading_fill))
            .border_b_1()
            .border_color(colors_line)
            .children(cells)
            .child(div().w(px(ListScrollBar::WIDTH)).h_full().flex_none())
    }

    /// Returns one grid row.
    #[expect(clippy::too_many_lines, reason = "one grid row is drawn in one place from its project name through its boxes and checks")]
    fn render_row(&self, index: usize, selected: bool, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let service = self.service.read(context);
        let Some(model) = &service.model else {
            return div().into_any_element();
        };
        let Some(project_path) = service.manager_project_at(index) else {
            return div().into_any_element();
        };
        let Some(project) = model.project(&project_path) else {
            return div().into_any_element();
        };
        let selection = model.selection_for(&project.path);
        let is_usable = project.is_usable && service.can_use_debug_toolbar(context);
        let height = to_pixels(metrics.configuration_grid_row_height);
        let line = to_color(colors.grid_line);
        let open_list = service.manager.as_ref().and_then(|manager| manager.open_list.clone());
        let configuration_target = project.path.clone();
        let configuration_open = open_list == Some(ManagerOpenList::ProjectConfiguration(configuration_target.clone()));
        let platform_open = open_list == Some(ManagerOpenList::ProjectPlatform(configuration_target.clone()));
        let configuration_box = dialog_box(selection.configuration.clone(), configuration_open, is_usable, window, context);
        let configuration_box = if is_usable {
            configuration_box.on_mouse_down(
                MouseButton::Left,
                context.listener(move |this, event: &MouseDownEvent, dialog_window, context| {
                    this.open_project_list(&configuration_target, true, event.position, dialog_window, context);
                }),
            )
        } else {
            configuration_box
        };
        let platform_target = project.path.clone();
        let platform_box = dialog_box(selection.platform.clone(), platform_open, is_usable, window, context);
        let platform_box = if is_usable {
            platform_box.on_mouse_down(
                MouseButton::Left,
                context.listener(move |this, event: &MouseDownEvent, dialog_window, context| {
                    this.open_project_list(&platform_target, false, event.position, dialog_window, context);
                }),
            )
        } else {
            platform_box
        };
        let build_check = dialog_check_box_from_theme(selection.is_built, is_usable, "manager-build", &theme);
        let deploy_check = dialog_check_box_from_theme(false, false, "manager-deploy", &theme);
        let cell = |child: AnyElement, width: rustide_theme::LogicalPixels, padding: bool| -> AnyElement {
            let mut cell = div().w(to_pixels(width)).h_full().flex_none().flex().items_center().border_r_1().border_color(line);
            if padding {
                cell = cell.px(to_pixels(metrics.list_cell_inset));
            } else {
                cell = cell.px(to_pixels(metrics.configuration_grid_check_cell_padding));
            }
            cell.child(child).into_any_element()
        };
        let row_bg = if selected { colors.highlight_fill } else { colors.grid_fill };
        let row_border = if selected { colors.highlight_border } else { colors.grid_line };
        let project_name = project.name.clone();
        div()
            .id(("manager-row", index))
            .debug_selector(move || format!("manager-row-{index}"))
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .h(height)
            .bg(to_color(row_bg))
            .border_b_1()
            .border_color(to_color(row_border))
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |this, _: &MouseDownEvent, _, context| {
                    if let Some(selected_path) = this.service.read(context).manager_project_at(index) {
                        run(MANAGER_SELECT_PROJECT, &CommandArguments::default().with("project", selected_path.to_string_lossy()), context);
                    }
                }),
            )
            .child(cell(
                div().min_w_0().truncate().text_color(to_color(colors.grid_cell_text)).child(project_name).into_any_element(),
                metrics.configuration_grid_project_width,
                true,
            ))
            .child(cell(configuration_box.into_any_element(), metrics.configuration_grid_configuration_width, false))
            .child(cell(platform_box.into_any_element(), metrics.configuration_grid_platform_width, false))
            .child(cell(
                {
                    let click_target = div()
                        .id(ElementId::Name(format!("manager-build-cell-{index}").into()))
                        .debug_selector(move || format!("manager-build-cell-{index}"))
                        .flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .child(build_check);
                    if is_usable {
                        click_target
                            .on_mouse_down(
                                MouseButton::Left,
                                context.listener(move |this, _: &MouseDownEvent, _, context| {
                                    if let Some(selected_path) = this.service.read(context).manager_project_at(index) {
                                        run(MANAGER_TOGGLE_BUILD, &CommandArguments::default().with("project", selected_path.to_string_lossy()), context);
                                    }
                                    context.stop_propagation();
                                }),
                            )
                            .into_any_element()
                    } else {
                        click_target.into_any_element()
                    }
                },
                metrics.configuration_grid_build_width,
                false,
            ))
            .child(cell(
                div().flex().size_full().items_center().justify_center().child(deploy_check).into_any_element(),
                metrics.configuration_grid_deploy_width,
                false,
            ))
            .child(div().w(px(ListScrollBar::WIDTH)).h_full().flex_none())
            .into_any_element()
    }
}

/// Returns the triangle that shows how the grid is sorted by a column (BUILDCONFIG-031).
fn render_sort_mark(direction: SortDirection, theme: &Theme) -> Div {
    let metrics = &theme.metrics;
    let corners = move |bounds: gpui::Bounds<Pixels>| {
        let middle = bounds.center().x;
        match direction {
            SortDirection::Up => [gpui::point(middle, bounds.top()), bounds.bottom_right(), bounds.bottom_left()],
            SortDirection::Down => [gpui::point(middle, bounds.bottom()), bounds.origin, bounds.top_right()],
        }
    };
    div()
        .flex_none()
        .ml(px(metrics.list_cell_inset.get()))
        .w(px(metrics.column_sort_mark_width.get()))
        .h(px(metrics.column_sort_mark_height.get()))
        .child(triangle(corners, to_color(theme.colors.column_heading_text)).size_full())
}

/// Returns a check box of the grid, drawn from `theme`.
fn dialog_check_box_from_theme(is_checked: bool, is_enabled: bool, name: &'static str, theme: &Theme) -> Div {
    let colors = &theme.colors;
    let (outline, mark) = if is_enabled {
        (colors.dialog_check_box_outline, colors.dialog_check_box_mark)
    } else {
        (colors.dialog_check_box_disabled, colors.dialog_check_box_disabled)
    };
    let size = theme.metrics.configuration_grid_check_box_size;
    rustide_user_interface::outlined_check_box(is_checked, name, (size, size), outline, mark)
}

impl Render for ConfigurationManagerDialog {
    #[expect(clippy::too_many_lines, reason = "the grid dialog is one layout of its active boxes, headings, rows, buttons and popup")]
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let (row_count, service_open) = {
            let service = self.service.read(context);
            let Some(model) = &service.model else {
                return dialog_frame(MANAGER_TITLE.into(), &service_command(&self.service, CLOSE_CONFIGURATION_MANAGER), div(), window, context)
                    .into_any_element();
            };
            (model.projects.len(), service.manager.is_some())
        };
        let selected = self.service.read(context).manager.as_ref().and_then(|manager| manager.selected_project.clone());
        let selection_index =
            selected.as_ref().and_then(|selected| self.service.read(context).manager_project_order().iter().position(|path| path == selected));
        let rows = uniform_list(
            "manager-rows",
            row_count,
            context.processor(move |this, range: Range<usize>, row_window, context| {
                range
                    .map(|index| {
                        let is_selected = selection_index == Some(index);
                        this.render_row(index, is_selected, row_window, context)
                    })
                    .collect::<Vec<AnyElement>>()
            }),
        )
        .track_scroll(&self.grid.scroll)
        .flex_1()
        .min_h_0();
        let top = self.render_top(&theme, window, context);
        let headings = self.render_headings(&theme, context);
        let grid = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .border_1()
            .border_color(to_color(theme.colors.grid_border))
            .bg(to_color(theme.colors.grid_fill))
            .child(headings)
            .child({
                let base = self.grid.scroll.0.borrow().base_handle.with_rows_of(to_pixels(metrics.configuration_grid_row_height));
                let bar = self.grid.scroll_bar.render(&base, "manager-grid-scroll", |dialog: &mut Self| &mut dialog.grid.scroll_bar, &theme, context);
                div().relative().flex_1().min_h_0().flex().child(rows).child(bar)
            });
        let close_button =
            DialogButton::new("Close".into(), CLOSE_CONFIGURATION_MANAGER, CommandArguments::default(), DialogButtonRole::Default, self.close_focus.clone())
                .with_size(metrics.configuration_dialog_button_width, metrics.dialog_button_height);
        let body = div()
            .flex()
            .flex_col()
            .size_full()
            .track_focus(&self.grid_focus)
            .px(to_pixels(metrics.configuration_dialog_inset))
            .pt(to_pixels(metrics.configuration_dialog_inset))
            .when(!service_open, |content| content.opacity(0.0))
            .child(top)
            .child(field_label("Project contexts (check the project configurations to build or deploy):", context))
            .child(div().h(to_pixels(metrics.configuration_dialog_gap)))
            .child(grid)
            .child(bottom_buttons(vec![close_button.into_any_element()], context));
        let capture = self.line_drag.map(|_| {
            pointer_capture(
                context.listener(|this, event: &MouseMoveEvent, _, drag_context| this.drag_to(event, drag_context)),
                context.listener(|this, _: &MouseUpEvent, _, drag_context| this.stop_dragging(drag_context)),
            )
        });
        let frame = dialog_frame(MANAGER_TITLE.into(), &service_command(&self.service, CLOSE_CONFIGURATION_MANAGER), body, window, context)
            .capture_key_down(context.listener(Self::press_key))
            .children(capture);
        frame.children(self.popup.as_ref().map(|(popup, _)| popup.clone())).into_any_element()
    }
}

/// The New Configuration dialog's view.
pub(crate) struct NewConfigurationDialog {
    /// The service.
    service: Entity<ConfigurationService>,
    /// The name box.
    name_field: Entity<TextField>,
    /// The focus of the copy-from box.
    copy_focus: FocusHandle,
    /// The focus of the Create check box.
    create_focus: FocusHandle,
    /// The focus of OK.
    ok_focus: FocusHandle,
    /// The focus of Cancel.
    cancel_focus: FocusHandle,
    /// The open copy-from list.
    popup: Option<(Entity<MenuPopup>, Subscription)>,
    /// The subscriptions to the name box and the service.
    _subscriptions: [Subscription; 2],
}

impl NewConfigurationDialog {
    /// Creates the dialog's content.
    fn new(service: Entity<ConfigurationService>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let name_field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        window.focus(&name_field.focus_handle(context), context);
        let subscriptions = [
            context.subscribe(&name_field, |this, _, event: &TextFieldEvent, context| match event {
                TextFieldEvent::Changed => this.name_changed(context),
                TextFieldEvent::Submitted(_) => Self::confirm(context),
                TextFieldEvent::Cancelled => run(NEW_CONFIGURATION_CANCEL, &CommandArguments::default(), context),
            }),
            context.observe(&service, |this, _, context| this.follow(context)),
        ];
        Self {
            service,
            name_field,
            copy_focus: context.focus_handle(),
            create_focus: context.focus_handle(),
            ok_focus: context.focus_handle(),
            cancel_focus: context.focus_handle(),
            popup: None,
            _subscriptions: subscriptions,
        }
    }

    /// Puts what was typed into the service.
    fn name_changed(&self, context: &mut Context<'_, Self>) {
        let text = self.name_field.read(context).text().to_owned();
        let current = self.service.read(context).new_configuration.as_ref().map(|state| state.name.clone());
        if current.as_deref() != Some(text.as_str()) {
            run(NEW_CONFIGURATION_SET_NAME, &CommandArguments::default().with("value", text), context);
        }
    }

    /// Follows the service: keeps the box in step and focuses it when the dialog opens.
    fn follow(&self, context: &mut Context<'_, Self>) {
        context.notify();
        let name = self.service.read(context).new_configuration.as_ref().map_or_else(String::new, |dialog_state| dialog_state.name.clone());
        if self.name_field.read(context).text() != name {
            self.name_field.update(context, |field, field_context| field.set_text(&name, field_context));
        }
    }

    /// Confirms the dialog when OK is enabled.
    fn confirm(context: &mut Context<'_, Self>) {
        run(NEW_CONFIGURATION_CONFIRM, &CommandArguments::default(), context);
    }

    /// Handles keys that move between controls.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        match DialogKey::of(event) {
            Some(DialogKey::GiveUp) => run(NEW_CONFIGURATION_CANCEL, &CommandArguments::default(), context),
            Some(DialogKey::NextControl | DialogKey::PreviousControl) => {
                let is_forward = matches!(DialogKey::of(event), Some(DialogKey::NextControl));
                move_focus(
                    &[
                        self.name_field.focus_handle(context),
                        self.copy_focus.clone(),
                        self.create_focus.clone(),
                        self.ok_focus.clone(),
                        self.cancel_focus.clone(),
                    ],
                    is_forward,
                    window,
                    context,
                );
                context.stop_propagation();
            }
            Some(DialogKey::Confirm) if !self.name_field.focus_handle(context).is_focused(window) => {
                Self::confirm(context);
                context.stop_propagation();
            }
            _ => {}
        }
    }

    /// Opens the Copy settings from list.
    fn open_copy_list(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let (choices, current) = {
            let service = self.service.read(context);
            let Some(state) = &service.new_configuration else { return };
            let names = match &state.target {
                None => service.model.as_ref().map_or_else(Vec::new, |model| model.configurations.clone()),
                Some(path) => {
                    service.model.as_ref().and_then(|model| model.project(path)).map_or_else(Vec::new, |project| project.own.configurations().to_vec())
                }
            };
            let mut choices = vec![COPY_EMPTY.to_owned()];
            choices.extend(names);
            (choices, state.copy_from.clone())
        };
        let rows: Vec<MenuChoice> = choices
            .into_iter()
            .map(|label| MenuChoice {
                is_checked: label == current,
                command: NEW_CONFIGURATION_SET_COPY_FROM,
                arguments: CommandArguments::default().with("value", label.as_str()),
                label: label.into(),
            })
            .collect();
        open_dialog_choices(rows, position, window, context, &mut self.popup, |this: &mut Self, _| this.popup = None);
    }
}

impl Render for NewConfigurationDialog {
    #[expect(clippy::too_many_lines, reason = "the New Configuration dialog is one layout of its name box, copy box, check box, message and buttons")]
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let service = self.service.read(context);
        let Some(state) = service.new_configuration.clone() else {
            return dialog_frame("New Configuration".into(), &service_command(&self.service, NEW_CONFIGURATION_CANCEL), div(), window, context);
        };
        let state_json = service.new_configuration_state_for(&state);
        let is_ok_enabled = state_json.get("isOkEnabled").and_then(serde_json::Value::as_bool).unwrap_or(false);
        let message = state_json.get("nameMessage").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
        let copy_choices = state_json.get("copyChoices").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
        let has_copy = copy_choices.len() > 1;
        let create_label = state_json.get("createLabel").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
        let title: SharedString = if state.target.is_none() { "New Solution Configuration".into() } else { "New Project Configuration".into() };
        let box_width = if state.target.is_none() { metrics.new_configuration_box_width } else { metrics.new_platform_box_width };
        let copy_box = dialog_box(state.copy_from.clone(), self.popup.is_some(), has_copy, window, context)
            .debug_selector(|| "new-configuration-copy-box".to_owned())
            .track_focus(&self.copy_focus)
            .w(to_pixels(box_width))
            .when(has_copy, |clickable| {
                clickable.on_mouse_down(
                    MouseButton::Left,
                    context.listener(|this, event: &MouseDownEvent, dialog_window, context| this.open_copy_list(event.position, dialog_window, context)),
                )
            });
        let create_row = dialog_check_box(state.create_in_projects, create_label, true, "new-configuration-create", context)
            .track_focus(&self.create_focus)
            .on_click(context.listener(move |this, _, _, context| {
                let is_checked = this.service.read(context).new_configuration.as_ref().is_some_and(|dialog_state| dialog_state.create_in_projects);
                run(NEW_CONFIGURATION_SET_CREATE, &CommandArguments::default().with("value", (!is_checked).to_string()), context);
            }));
        let message_line = div()
            .debug_selector(|| "new-configuration-message".to_owned())
            .flex_none()
            .h(to_pixels(metrics.dialog_question_line_height))
            .text_color(to_color(theme.colors.wrong_field))
            .child(message);
        let buttons = vec![
            DialogButton::new("OK".into(), NEW_CONFIGURATION_CONFIRM, CommandArguments::default(), DialogButtonRole::Default, self.ok_focus.clone())
                .with_size(metrics.configuration_dialog_button_width, metrics.dialog_button_height)
                .enabled_when(is_ok_enabled)
                .into_any_element(),
            DialogButton::new("Cancel".into(), NEW_CONFIGURATION_CANCEL, CommandArguments::default(), DialogButtonRole::Plain, self.cancel_focus.clone())
                .with_size(metrics.configuration_dialog_button_width, metrics.dialog_button_height)
                .into_any_element(),
        ];
        let body = div()
            .flex()
            .flex_col()
            .size_full()
            .px(to_pixels(metrics.configuration_dialog_inset))
            .pt(to_pixels(metrics.configuration_dialog_inset))
            .gap(to_pixels(metrics.configuration_dialog_inner_gap))
            .child(field_label("Name:", context))
            .child(dialog_text_box(&self.name_field, "".into(), window, context).w(to_pixels(box_width)).flex_none())
            .child(div().h(to_pixels(metrics.configuration_dialog_gap)))
            .child(field_label("Copy settings from:", context))
            .child(copy_box)
            .child(div().h(to_pixels(metrics.configuration_dialog_gap)))
            .child(create_row)
            .child(message_line)
            .child(div().flex_1())
            .child(bottom_buttons(buttons, context));
        dialog_frame(title, &service_command(&self.service, NEW_CONFIGURATION_CANCEL), body, window, context)
            .capture_key_down(context.listener(Self::press_key))
            .children(self.popup.as_ref().map(|(popup, _)| popup.clone()))
    }
}

/// The New Platform dialog's view.
pub(crate) struct NewPlatformDialog {
    /// The service.
    service: Entity<ConfigurationService>,
    /// The name box, which also takes typed platforms.
    name_field: Entity<TextField>,
    /// The focus of the copy-from box.
    copy_focus: FocusHandle,
    /// The focus of the Create check box.
    create_focus: FocusHandle,
    /// The focus of OK.
    ok_focus: FocusHandle,
    /// The focus of Cancel.
    cancel_focus: FocusHandle,
    /// The open list.
    popup: Option<(Entity<MenuPopup>, Subscription)>,
    /// The subscriptions to the name box and the service.
    _subscriptions: [Subscription; 2],
}

impl NewPlatformDialog {
    /// Creates the dialog's content, with the offered platform's text selected (BUILDCONFIG-042).
    fn new(service: Entity<ConfigurationService>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let initial = service.read(context).new_platform.as_ref().map_or_else(String::new, |dialog_state| dialog_state.name.clone());
        let name_field = context.new(|field_context| TextField::new(&initial, style, field_context).keeping_focus());
        let handle = name_field.read(context).focus_handle(context);
        window.focus(&handle, context);
        name_field.update(context, |field, field_context| field.select_range(0..initial.len(), field_context));
        let subscriptions = [
            context.subscribe(&name_field, |this, _, event: &TextFieldEvent, context| match event {
                TextFieldEvent::Changed => this.name_changed(context),
                TextFieldEvent::Submitted(_) => run(NEW_PLATFORM_CONFIRM, &CommandArguments::default(), context),
                TextFieldEvent::Cancelled => run(NEW_PLATFORM_CANCEL, &CommandArguments::default(), context),
            }),
            context.observe(&service, |this, _, context| this.follow(context)),
        ];
        Self {
            service,
            name_field,
            copy_focus: context.focus_handle(),
            create_focus: context.focus_handle(),
            ok_focus: context.focus_handle(),
            cancel_focus: context.focus_handle(),
            popup: None,
            _subscriptions: subscriptions,
        }
    }

    /// Puts what was typed into the service.
    fn name_changed(&self, context: &mut Context<'_, Self>) {
        let text = self.name_field.read(context).text().to_owned();
        let current = self.service.read(context).new_platform.as_ref().map(|state| state.name.clone());
        if current.as_deref() != Some(text.as_str()) {
            run(NEW_PLATFORM_SET_NAME, &CommandArguments::default().with("value", text), context);
        }
    }

    /// Follows the service: keeps the box in step.
    fn follow(&self, context: &mut Context<'_, Self>) {
        context.notify();
        let name = self.service.read(context).new_platform.as_ref().map_or_else(String::new, |dialog_state| dialog_state.name.clone());
        if self.name_field.read(context).text() != name {
            self.name_field.update(context, |field, field_context| field.set_text(&name, field_context));
        }
    }

    /// Handles Esc, Tab and Enter outside the box.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        match DialogKey::of(event) {
            Some(DialogKey::GiveUp) => run(NEW_PLATFORM_CANCEL, &CommandArguments::default(), context),
            Some(DialogKey::NextControl | DialogKey::PreviousControl) => {
                let is_forward = matches!(DialogKey::of(event), Some(DialogKey::NextControl));
                move_focus(
                    &[
                        self.name_field.focus_handle(context),
                        self.copy_focus.clone(),
                        self.create_focus.clone(),
                        self.ok_focus.clone(),
                        self.cancel_focus.clone(),
                    ],
                    is_forward,
                    window,
                    context,
                );
                context.stop_propagation();
            }
            Some(DialogKey::Confirm) if !self.name_field.focus_handle(context).is_focused(window) => {
                run(NEW_PLATFORM_CONFIRM, &CommandArguments::default(), context);
                context.stop_propagation();
            }
            _ => {}
        }
    }

    /// Opens the list of the name box: known platforms, then the copy-from choices are elsewhere.
    fn open_name_list(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let choices = self.service.read(context).new_platform.as_ref().map_or_else(Vec::new, |dialog_state| {
            let names = match &dialog_state.target {
                None => self.service.read(context).model.as_ref().map_or_else(Vec::new, |model| model.platforms.clone()),
                Some(path) => self
                    .service
                    .read(context)
                    .model
                    .as_ref()
                    .and_then(|model| model.project(path))
                    .map_or_else(Vec::new, |project| project.own.platforms().to_vec()),
            };
            KNOWN_PLATFORMS
                .iter()
                .filter(|known| !names.iter().any(|name| name.eq_ignore_ascii_case(known)))
                .map(|known| (*known).to_owned())
                .collect::<Vec<_>>()
        });
        let rows: Vec<MenuChoice> = choices
            .into_iter()
            .map(|label| MenuChoice {
                is_checked: false,
                command: NEW_PLATFORM_SET_NAME,
                arguments: CommandArguments::default().with("value", label.as_str()),
                label: label.into(),
            })
            .collect();
        open_dialog_choices(rows, position, window, context, &mut self.popup, |this: &mut Self, _| this.popup = None);
    }

    /// Opens the Copy settings from list.
    fn open_copy_list(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let (choices, current) = {
            let service = self.service.read(context);
            let Some(state) = &service.new_platform else { return };
            let names = match &state.target {
                None => service.model.as_ref().map_or_else(Vec::new, |model| model.platforms.clone()),
                Some(path) => service.model.as_ref().and_then(|model| model.project(path)).map_or_else(Vec::new, |project| project.own.platforms().to_vec()),
            };
            let mut choices = vec![COPY_EMPTY.to_owned()];
            choices.extend(names);
            (choices, state.copy_from.clone())
        };
        let rows: Vec<MenuChoice> = choices
            .into_iter()
            .map(|label| MenuChoice {
                is_checked: label == current,
                command: NEW_PLATFORM_SET_COPY_FROM,
                arguments: CommandArguments::default().with("value", label.as_str()),
                label: label.into(),
            })
            .collect();
        open_dialog_choices(rows, position, window, context, &mut self.popup, |this: &mut Self, _| this.popup = None);
    }
}

impl Render for NewPlatformDialog {
    #[expect(clippy::too_many_lines, reason = "the New Platform dialog is one layout of its name box, copy box, check box, message and buttons")]
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let service = self.service.read(context);
        let Some(state) = service.new_platform.clone() else {
            return dialog_frame("New Platform".into(), &service_command(&self.service, NEW_PLATFORM_CANCEL), div(), window, context);
        };
        let state_json = service.new_platform_state_for(&state);
        let is_ok_enabled = state_json.get("isOkEnabled").and_then(serde_json::Value::as_bool).unwrap_or(false);
        let message = state_json.get("nameMessage").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
        let copy_choices = state_json.get("copyChoices").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
        let has_copy = copy_choices.len() > 1;
        let create_label = state_json.get("createLabel").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
        let title: SharedString = if state.target.is_none() { "New Solution Platform".into() } else { "New Project Platform".into() };
        let box_width = metrics.new_platform_box_width;
        let name_box =
            div().relative().w(to_pixels(box_width)).flex_none().child(dialog_text_box(&self.name_field, "".into(), window, context).w_full()).child(
                div()
                    .id("new-platform-name-arrow")
                    .debug_selector(|| "new-platform-name-arrow".to_owned())
                    .absolute()
                    .right(to_pixels(metrics.configuration_dialog_arrow_inset))
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .child(rustide_user_interface::icon("dropdown-arrow", window))
                    .on_mouse_down(
                        MouseButton::Left,
                        context.listener(|this, event: &MouseDownEvent, dialog_window, context| this.open_name_list(event.position, dialog_window, context)),
                    ),
            );
        let copy_box = dialog_box(state.copy_from.clone(), self.popup.is_some(), has_copy, window, context)
            .debug_selector(|| "new-platform-copy-box".to_owned())
            .track_focus(&self.copy_focus)
            .w(to_pixels(box_width))
            .when(has_copy, |clickable| {
                clickable.on_mouse_down(
                    MouseButton::Left,
                    context.listener(|this, event: &MouseDownEvent, dialog_window, context| this.open_copy_list(event.position, dialog_window, context)),
                )
            });
        let create_row = dialog_check_box(state.create_in_projects, create_label, true, "new-platform-create", context)
            .track_focus(&self.create_focus)
            .on_click(context.listener(move |this, _, _, context| {
                let is_checked = this.service.read(context).new_platform.as_ref().is_some_and(|dialog_state| dialog_state.create_in_projects);
                run(NEW_PLATFORM_SET_CREATE, &CommandArguments::default().with("value", (!is_checked).to_string()), context);
            }));
        let message_line = div()
            .debug_selector(|| "new-platform-message".to_owned())
            .flex_none()
            .h(to_pixels(metrics.dialog_question_line_height))
            .text_color(to_color(theme.colors.wrong_field))
            .child(message);
        let buttons = vec![
            DialogButton::new("OK".into(), NEW_PLATFORM_CONFIRM, CommandArguments::default(), DialogButtonRole::Default, self.ok_focus.clone())
                .with_size(metrics.configuration_dialog_button_width, metrics.dialog_button_height)
                .enabled_when(is_ok_enabled)
                .into_any_element(),
            DialogButton::new("Cancel".into(), NEW_PLATFORM_CANCEL, CommandArguments::default(), DialogButtonRole::Plain, self.cancel_focus.clone())
                .with_size(metrics.configuration_dialog_button_width, metrics.dialog_button_height)
                .into_any_element(),
        ];
        let body = div()
            .flex()
            .flex_col()
            .size_full()
            .px(to_pixels(metrics.configuration_dialog_inset))
            .pt(to_pixels(metrics.configuration_dialog_inset))
            .child(field_label("Type or select the new platform:", context))
            .child(name_box)
            .child(div().h(to_pixels(metrics.configuration_dialog_gap)))
            .child(field_label("Copy settings from:", context))
            .child(copy_box)
            .child(div().h(to_pixels(metrics.configuration_dialog_gap)))
            .child(create_row)
            .child(message_line)
            .child(div().flex_1())
            .child(bottom_buttons(buttons, context));
        dialog_frame(title, &service_command(&self.service, NEW_PLATFORM_CANCEL), body, window, context)
            .capture_key_down(context.listener(Self::press_key))
            .children(self.popup.as_ref().map(|(popup, _)| popup.clone()))
    }
}

/// The Edit Configurations/Platforms dialog's view.
pub(crate) struct EditDialog {
    /// The service.
    service: Entity<ConfigurationService>,
    /// The rename box, shown while a name is renamed.
    rename_field: Entity<TextField>,
    /// The focus of the list.
    list_focus: FocusHandle,
    /// The focus of Remove.
    remove_focus: FocusHandle,
    /// The focus of Rename.
    rename_focus: FocusHandle,
    /// The focus of Close.
    close_focus: FocusHandle,
    /// The scroll position of the list.
    scroll: UniformListScrollHandle,
    /// The scroll bar of the list.
    scroll_bar: ListScrollBar,
    /// The last click on the selected row, for the slow second click (BUILDCONFIG-045).
    last_click: Option<(String, Instant)>,
    /// The row whose rename box was focused last, so that the box takes the focus once.
    focused_rename: Option<String>,
    /// The subscriptions to the rename box, the service and the focus of the rename box.
    _subscriptions: Vec<Subscription>,
}

impl EditDialog {
    /// Creates the dialog's content.
    fn new(service: Entity<ConfigurationService>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let rename_field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        let list_focus = context.focus_handle();
        window.focus(&list_focus, context);
        let rename_handle = rename_field.read(context).focus_handle(context);
        let subscriptions = vec![
            context.subscribe(&rename_field, |this, _, event: &TextFieldEvent, context| match event {
                TextFieldEvent::Changed => this.rename_changed(context),
                TextFieldEvent::Submitted(_) => run(EDIT_APPLY_RENAME, &CommandArguments::default(), context),
                TextFieldEvent::Cancelled => run(EDIT_CANCEL_RENAME, &CommandArguments::default(), context),
            }),
            context.observe(&service, |this, _, context| this.follow(context)),
            // Leaving the rename box applies what was typed, as Enter does (BUILDCONFIG-045).
            context.on_blur(&rename_handle, window, |this, _, context| {
                if this.service.read(context).edit.as_ref().is_some_and(|state| state.renaming.is_some()) {
                    run(EDIT_APPLY_RENAME, &CommandArguments::default(), context);
                }
            }),
        ];
        Self {
            service,
            rename_field,
            list_focus,
            remove_focus: context.focus_handle(),
            rename_focus: context.focus_handle(),
            close_focus: context.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
            last_click: None,
            focused_rename: None,
            _subscriptions: subscriptions,
        }
    }

    /// Puts what is typed in the rename box into the service.
    fn rename_changed(&self, context: &mut Context<'_, Self>) {
        let text = self.rename_field.read(context).text().to_owned();
        let current = self.service.read(context).edit.as_ref().and_then(|state| state.renaming.as_ref().map(|renaming| renaming.text.clone()));
        if current.as_deref() != Some(text.as_str()) {
            run(EDIT_SET_NAME, &CommandArguments::default().with("value", text), context);
        }
    }

    /// Follows the service: sets up the rename box when renaming starts, and flushes its text otherwise.
    fn follow(&mut self, context: &mut Context<'_, Self>) {
        context.notify();
        let renaming = self.service.read(context).edit.as_ref().and_then(|state| state.renaming.clone());
        if let Some(renaming) = renaming
            && self.rename_field.read(context).text() != renaming.text
        {
            self.rename_field.update(context, |field, field_context| field.set_text(&renaming.text, field_context));
        }
    }

    /// Selects a name (BUILDCONFIG-044), or starts renaming it on a slow second click (BUILDCONFIG-045).
    fn select_row(&mut self, name: &str, context: &mut Context<'_, Self>) {
        let now = Instant::now();
        let is_renaming = self.service.read(context).edit.as_ref().is_some_and(|state| state.renaming.is_some());
        let is_same_selected = self.service.read(context).edit.as_ref().and_then(|state| state.selected.as_deref()) == Some(name);
        let is_slow_second = is_same_selected
            && !is_renaming
            && self.last_click.as_ref().is_some_and(|(last, at)| last == name && now.duration_since(*at).as_millis() <= SLOW_CLICK_LIMIT_MILLIS);
        if is_slow_second {
            self.last_click = None;
            run(EDIT_START_RENAME, &CommandArguments::default(), context);
            return;
        }
        self.last_click = Some((name.to_owned(), now));
        run(EDIT_SELECT, &CommandArguments::default().with("name", name), context);
    }

    /// Handles keys of the list: Up and Down select, F2 starts renaming, Delete removes, Esc closes, Enter applies a rename or closes.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let key = event.keystroke.key.as_str();
        if key == "f2" && !event.keystroke.modifiers.modified() {
            self.start_rename(context);
            context.stop_propagation();
            return;
        }
        match DialogKey::of(event) {
            Some(DialogKey::GiveUp) => {
                if self.service.read(context).edit.as_ref().is_some_and(|state| state.renaming.is_some()) {
                    run(EDIT_CANCEL_RENAME, &CommandArguments::default(), context);
                } else {
                    run(EDIT_CLOSE, &CommandArguments::default(), context);
                }
                context.stop_propagation();
            }
            Some(DialogKey::Confirm) => {
                if self.service.read(context).edit.as_ref().is_some_and(|state| state.renaming.is_some()) {
                    run(EDIT_APPLY_RENAME, &CommandArguments::default(), context);
                } else {
                    run(EDIT_CLOSE, &CommandArguments::default(), context);
                }
                context.stop_propagation();
            }
            Some(DialogKey::Press) if self.list_focus.is_focused(window) => {
                if self.service.read(context).edit.as_ref().is_some_and(|state| state.selected.is_some() && state.renaming.is_none()) {
                    run(EDIT_REMOVE, &CommandArguments::default(), context);
                }
                context.stop_propagation();
            }
            Some(DialogKey::NextControl | DialogKey::PreviousControl) => {
                let is_forward = matches!(DialogKey::of(event), Some(DialogKey::NextControl));
                let mut controls = vec![self.list_focus.clone()];
                if self.service.read(context).edit.as_ref().is_some_and(|state| state.renaming.is_some()) {
                    controls.push(self.rename_field.focus_handle(context));
                }
                controls.extend([self.remove_focus.clone(), self.rename_focus.clone(), self.close_focus.clone()]);
                move_focus(&controls, is_forward, window, context);
                context.stop_propagation();
            }
            _ if key == "up" || key == "down" => {
                let service = self.service.read(context);
                let names = service.edit.as_ref().map_or_else(Vec::new, |edit_state| service.edit_names(edit_state));
                let selected = self.service.read(context).edit.as_ref().and_then(|state| state.selected.clone());
                let current = selected.as_ref().and_then(|selected| names.iter().position(|name| name == selected));
                let next = match (current, key == "down") {
                    (Some(index), true) => index.saturating_add(1).min(names.len().saturating_sub(1)),
                    (Some(index), false) => index.saturating_sub(1),
                    (None, _) => 0,
                };
                if let Some(name) = names.get(next).cloned() {
                    run(EDIT_SELECT, &CommandArguments::default().with("name", name), context);
                }
                context.stop_propagation();
            }
            _ => {}
        }
    }

    /// Starts renaming the selected row when there is one.
    fn start_rename(&self, context: &mut Context<'_, Self>) {
        if self.service.read(context).edit.as_ref().is_some_and(|state| state.selected.is_some() && state.renaming.is_none()) {
            run(EDIT_START_RENAME, &CommandArguments::default(), context);
        }
    }
}

impl Render for EditDialog {
    #[expect(clippy::too_many_lines, reason = "the Edit dialog is one layout of its list, rename box, side buttons, check box, message and Close")]
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let service = self.service.read(context);
        let Some(state) = service.edit.clone() else {
            return dialog_frame("Edit".into(), &service_command(&self.service, EDIT_CLOSE), div(), window, context);
        };
        let state_json = service.edit_state_for(&state);
        let names = service.edit_names(&state);
        let title = edit_title(&state);
        let is_solution = state.target.is_none();
        let label = state_json.get("label").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
        let can_remove = state_json.get("canRemove").and_then(serde_json::Value::as_bool).unwrap_or(false);
        let can_rename = state_json.get("canRename").and_then(serde_json::Value::as_bool).unwrap_or(false);
        let rename_message = state_json.get("renameMessage").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
        let remove_label = state_json.get("removeFromProjectsLabel").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
        let remove_from_projects = state.remove_from_projects;
        let is_renaming = state.renaming.as_ref().is_some_and(|renaming| renaming.original == state.selected.clone().unwrap_or_default());
        let rename_handle = self.rename_field.read(context).focus_handle(context);
        if is_renaming {
            if self.focused_rename.as_deref() != state.selected.as_deref() {
                self.focused_rename.clone_from(&state.selected);
                window.focus(&rename_handle, context);
                let length = self.rename_field.read(context).text().len();
                self.rename_field.update(context, |field, field_context| field.select_range(0..length, field_context));
            }
        } else if self.focused_rename.take().is_some() && rename_handle.is_focused(window) {
            window.focus(&self.list_focus, context);
        }
        let row_theme = theme.clone();
        let row_height = metrics.edit_configurations_row_height;
        let check_cell_padding = metrics.configuration_grid_check_cell_padding;
        let service_for_rows = self.service.clone();
        let list = uniform_list(
            "edit-dialog-names",
            names.len(),
            context.processor(move |this, range: Range<usize>, row_window, context| {
                let current_service = service_for_rows.read(context);
                let Some(edit) = current_service.edit.clone() else {
                    return Vec::new();
                };
                let row_names = current_service.edit_names(&edit);
                let selected = edit.selected;
                let renaming = edit.renaming;
                range
                    .filter_map(|index| {
                        let name = row_names.get(index)?.clone();
                        let is_selected = selected.as_deref() == Some(name.as_str());
                        let is_renaming_row = is_selected && renaming.as_ref().is_some_and(|renaming| renaming.original == name);
                        let row: AnyElement = if is_renaming_row {
                            dialog_text_box(&this.rename_field, "".into(), row_window, context).into_any_element()
                        } else {
                            div()
                                .debug_selector(|| format!("edit-row-{index}"))
                                .flex()
                                .items_center()
                                .h_full()
                                .px(to_pixels(check_cell_padding))
                                .text_color(to_color(row_theme.colors.grid_cell_text))
                                .child(name.clone())
                                .into_any_element()
                        };
                        let row_bg = if is_selected { row_theme.colors.unfocused_selection_fill } else { row_theme.colors.grid_fill };
                        Some(
                            div()
                                .id(("edit-row", index))
                                .flex()
                                .items_center()
                                .h(to_pixels(row_height))
                                .bg(to_color(row_bg))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    context.listener(move |dialog, _: &MouseDownEvent, _, context| dialog.select_row(&name, context)),
                                )
                                .child(div().flex_1().min_w_0().h_full().child(row))
                                .into_any_element(),
                        )
                    })
                    .collect::<Vec<AnyElement>>()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0();
        let list_box = div()
            .relative()
            .track_focus(&self.list_focus)
            .w(to_pixels(metrics.edit_configurations_list_width))
            .h(to_pixels(metrics.edit_configurations_list_height))
            .flex()
            .border_1()
            .border_color(to_color(theme.colors.grid_border))
            .bg(to_color(theme.colors.grid_fill))
            .child(list)
            .child({
                let base = self.scroll.0.borrow().base_handle.with_rows_of(to_pixels(row_height));
                self.scroll_bar.render(&base, "edit-dialog-scroll", |dialog: &mut Self| &mut dialog.scroll_bar, &theme, context)
            });
        let side_buttons = div()
            .flex()
            .flex_col()
            .gap(to_pixels(metrics.edit_configurations_button_gap))
            .child(
                DialogButton::new("Remove".into(), EDIT_REMOVE, CommandArguments::default(), DialogButtonRole::Plain, self.remove_focus.clone())
                    .with_size(metrics.edit_configurations_button_width, metrics.dialog_button_height)
                    .enabled_when(can_remove)
                    .with_selector("edit-remove"),
            )
            .child(
                DialogButton::new("Rename".into(), EDIT_START_RENAME, CommandArguments::default(), DialogButtonRole::Plain, self.rename_focus.clone())
                    .with_size(metrics.edit_configurations_button_width, metrics.dialog_button_height)
                    .enabled_when(can_rename)
                    .with_selector("edit-rename"),
            );
        let check_box_row = dialog_check_box(remove_from_projects, remove_label, true, "edit-remove-from-projects", context).on_click(context.listener(
            move |this, _, _, context| {
                let is_checked = this.service.read(context).edit.as_ref().is_some_and(|edit_state| edit_state.remove_from_projects);
                run(EDIT_SET_REMOVE_FROM_PROJECTS, &CommandArguments::default().with("value", (!is_checked).to_string()), context);
            },
        ));
        let message_line = div()
            .debug_selector(|| "edit-rename-message".to_owned())
            .flex_none()
            .h(to_pixels(metrics.dialog_question_line_height))
            .text_color(to_color(theme.colors.wrong_field))
            .child(rename_message);
        let close_button = DialogButton::new("Close".into(), EDIT_CLOSE, CommandArguments::default(), DialogButtonRole::Default, self.close_focus.clone())
            .with_size(metrics.configuration_dialog_button_width, metrics.dialog_button_height);
        let body = div()
            .flex()
            .flex_col()
            .size_full()
            .px(to_pixels(metrics.configuration_dialog_inset))
            .pt(to_pixels(metrics.configuration_dialog_inset))
            .child(field_label(label, context))
            .child(div().h(to_pixels(metrics.list_cell_inset)))
            .child(div().flex().flex_row().gap(to_pixels(metrics.edit_configurations_button_gap)).child(list_box).child(side_buttons))
            .child(div().h(to_pixels(metrics.configuration_dialog_gap)))
            .when(is_solution, |content| content.child(check_box_row))
            .child(message_line)
            .child(div().flex_1())
            .child(bottom_buttons(vec![close_button.into_any_element()], context));
        dialog_frame(title, &service_command(&self.service, EDIT_CLOSE), body, window, context)
            .capture_key_down(context.listener(Self::press_key))
            .children(None::<AnyElement>)
    }
}
