//! Drawing a tool window group: its title bar, content and tab strip (DOCK-001 to DOCK-010, DOCK-018), the same
//! docked, slid out or floating.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Entity, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div, prelude::FluentBuilder as _, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;

use crate::{
    AUTO_HIDE, CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK, DockingService, DotGripOrientation, FLOAT, FloatingHost, GO_TO_ACTIVE_DOCUMENT, NavigationService,
    POSITION_MENU, RETURN_TO_MAIN_WINDOW, SHOW_TOOL_WINDOW, SettingsRegistry, ToolWindowGroup, ToolWindowId, ToolWindowInUse, TooltipMemory, UNDOCK_TO_WINDOW,
    active_document, docking_commands::CLOSE_BUTTON_AFFECTS_ACTIVE_TOOL_WINDOW_ONLY, dot_grip, icon, pin::Pin, tab_drag::TabDrag, to_color,
};

/// What gpui calls the kind of desktop that moves a window only when the program asks for it at a press.
const X11: &str = "X11";

/// The tooltip of the button that makes a panel again of a window. It says why the window cannot be docked by dragging (DOCK-071).
const RETURN_TOOLTIP: &str = "Return to Main Window, where it can be docked by dragging";

/// The width of the title bar buttons of a tool window.
const TITLE_BUTTON_WIDTH: f32 = 16.0;

/// What a press on a title bar or on a tab does beyond the shell's own handling: the dock area and whoever draws a floating group start a drag from it. The
/// title bar of a group that has a window of the desktop moves that window instead.
pub(crate) type HandlePress = Rc<dyn Fn(ToolWindowId, DragHandle, &MouseDownEvent, &mut Window, &mut App)>;

/// Hears where the tabs of a group were drawn, in the order that they show in, and the whole row of them, both in window coordinates.
pub(crate) type TabsDrawn = Rc<dyn Fn(Vec<(ToolWindowId, Bounds<Pixels>)>, Bounds<Pixels>)>;

/// What whoever has a group frame drawn wants to hear of it.
pub(crate) struct FrameHooks {
    /// What a press on the title bar or on a tab does.
    pub(crate) on_press: HandlePress,
    /// Hears where the tabs are, each time that they are drawn. It hears nothing of a group without a row of tabs.
    pub(crate) on_tabs_drawn: TabsDrawn,
    /// The tab that is dragged along the row, which is drawn where it stands now (DOCK-077).
    pub(crate) dragged_tab: Option<TabDrag<ToolWindowId>>,
}

/// What a tool window is dragged by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DragHandle {
    /// The title bar (DOCK-026).
    TitleBar,
    /// Its tab in a tab group (DOCK-063, DOCK-077).
    Tab,
}

/// Where a group frame is drawn, which decides its title bar buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FramePlace {
    /// Docked in the dock area: position menu, pin, close, and the tabs of its group (DOCK-002, DOCK-005).
    Docked,
    /// Slid out from an auto-hide tab: the same buttons, the pin lying down, and no tabs (DOCK-034, DOCK-048).
    SlidOut,
    /// In its own window: position menu, maximize, close; the title bar moves it (DOCK-010).
    Floating,
    /// As a panel inside the main window: the same buttons, and one that makes a window of it (DOCK-070, DOCK-071).
    Panel,
    /// In a window that the user made of a panel: the same buttons, and one that makes a panel of it again (DOCK-071).
    Undocked,
}

impl FramePlace {
    /// Returns whether the group floats, in whatever.
    const fn is_floating(self) -> bool {
        match self {
            Self::Floating | Self::Panel | Self::Undocked => true,
            Self::Docked | Self::SlidOut => false,
        }
    }

    /// Returns whether the group has a window of the desktop, which its title bar moves.
    const fn is_own_window(self) -> bool {
        match self {
            Self::Floating | Self::Undocked => true,
            Self::Docked | Self::SlidOut | Self::Panel => false,
        }
    }
}

/// Runs `command` for the tool window `id`, as a click on one of its controls does.
pub(crate) fn run_for(command: CommandId, id: ToolWindowId, app: &mut App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default().with("toolWindow", id.as_str()), app);
    tracing::debug!(%command, %id, ?outcome, "tool window control used");
}

/// Closes what the close button of the title bar of `id` closes at `place`: the window alone, or every open window of its tab group when the user has
/// chosen that (OPTENV-022). A window that is slid into view is alone in its pane, so it closes alone.
fn press_close_button(id: ToolWindowId, place: FramePlace, app: &mut App) {
    let is_alone = place == FramePlace::SlidOut || SettingsRegistry::get(app, &CLOSE_BUTTON_AFFECTS_ACTIVE_TOOL_WINDOW_ONLY);
    let arguments = CommandArguments::default().with("toolWindow", id.as_str()).with("wholeGroup", (!is_alone).to_string());
    let outcome = CommandDispatcher::run(CLOSE_TOOL_WINDOW, &arguments, app);
    tracing::debug!(%id, ?outcome, "close button of a tool window used");
}

/// Returns the window position menu of `id` (DOCK-021): what does not apply where the window is, is disabled. Where floating windows are panels, there is a row
/// that makes a window of the desktop of this one, or a panel again (DOCK-071).
pub(crate) fn position_menu_items(service: &DockingService, id: ToolWindowId) -> Vec<rustide_commands::MenuItem> {
    use rustide_commands::MenuItem;
    let is_floating = service.layout().is_floating(id);
    let enabled_when = |is_enabled: bool, command: CommandId| if is_enabled { MenuItem::Command(command) } else { MenuItem::DisabledCommand(command) };
    let change = match service.floating_host() {
        FloatingHost::MainWindow => Some(if service.is_in_own_window(id) { RETURN_TO_MAIN_WINDOW } else { UNDOCK_TO_WINDOW }),
        FloatingHost::OwnWindow => None,
    };
    let first = [enabled_when(!is_floating, FLOAT), enabled_when(is_floating, DOCK)];
    let last = [MenuItem::Command(crate::DOCK_AS_TABBED_DOCUMENT), enabled_when(!is_floating, AUTO_HIDE), MenuItem::Command(CLOSE_TOOL_WINDOW)];
    first.into_iter().chain(change.map(MenuItem::Command)).chain(last).collect()
}

/// Returns the open windows of `group` with the titles of their tabs, in the order in which the tabs are drawn, also while one is dragged (DOCK-077).
fn tab_titles(group: &ToolWindowGroup, service: &DockingService, hooks: Option<&FrameHooks>) -> Vec<(ToolWindowId, gpui::SharedString)> {
    let open_windows = service.layout().open_windows(group);
    let mut titles: Vec<(ToolWindowId, gpui::SharedString)> =
        open_windows.iter().filter_map(|id| service.tool_window(*id).map(|registered| (*id, registered.entry.tab_title().clone()))).collect();
    if let Some(drag) = hooks.and_then(|given| given.dragged_tab.as_ref()) {
        drag.arrange(&mut titles, |(id, _), dragged| id == dragged);
    }
    titles
}

/// Returns the frame of `group`, or `None` when none of its windows is open or registered.
pub(crate) fn render_group_frame(
    group: &ToolWindowGroup,
    docking: &Entity<DockingService>,
    place: FramePlace,
    hooks: Option<&FrameHooks>,
    window: &mut Window,
    app: &mut App,
) -> Option<AnyElement> {
    let service = docking.read(app);
    let shown = service.layout().shown_window(group)?;
    let entry = service.tool_window(shown)?.entry.clone();
    let titles = tab_titles(group, service, hooks);
    // The names of a hidden group are on the window's edge, right beside the one slid into view (DOCK-048).
    let has_tabs = titles.len() > 1 && place != FramePlace::SlidOut;
    let theme = crate::ActiveTheme::of(app);
    let colors = &theme.colors;
    // Not whoever has the focus: a menu or a list takes that while it is open, and the user still works in the tool window (DOCK-072).
    let is_active = ToolWindowInUse::current(app) == Some(shown);
    let active_docking = docking.clone();
    let content_focus = entry.focus_handle().clone();
    let enter_after_left = entering_after_press(shown, docking, &content_focus);
    let enter_by_right = entering_by_right(shown, docking, &content_focus);
    let border_width = px(theme.metrics.pane_border_width.get());
    let border_color = to_color(if place.is_floating() { colors.accent } else { colors.pane_border });
    // A floating window's accent border goes around its tab strip too; a docked pane's side borders end at the strip, which has no frame of its own.
    let border_around_strip = has_tabs && place.is_floating();
    let content = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .when(!border_around_strip, |content| {
            content.border(border_width).border_color(border_color).when(has_tabs && place == FramePlace::Docked, gpui::Styled::border_b_0)
        })
        .child(render_title_bar(
            TitleBar { id: shown, title: entry.title().clone(), is_active, place },
            hooks.filter(|_| !place.is_own_window()).map(|hooks| Rc::clone(&hooks.on_press)),
            &theme,
            window,
            app,
        ))
        .child(
            div()
                .debug_selector(|| format!("tool-window-content-{shown}"))
                .flex_1()
                .min_h_0()
                .capture_any_mouse_down(enter_after_left)
                .child(entry.view().clone()),
        );
    let frame = div()
        .id(gpui::ElementId::Name(format!("tool-window-group-{}", group.id.0).into()))
        .flex()
        .flex_col()
        .size_full()
        .when(border_around_strip, |frame| frame.border(border_width).border_color(border_color))
        .bg(to_color(colors.tool_window_background))
        .on_mouse_down(MouseButton::Left, move |_, mouse_window, mouse_app| {
            activate(shown, &active_docking, mouse_app);
            // A press on the title bar or the tab strip, where nothing takes the focus itself, focuses the content.
            if !mouse_window.default_prevented() {
                mouse_window.focus(&content_focus, mouse_app);
                mouse_window.prevent_default();
            }
        })
        // The right button opens a menu, which gives the focus back to what had it before: the window has to have it first.
        .capture_any_mouse_down(enter_by_right)
        // Otherwise the main window around the frame takes the focus from it at the same press.
        .on_mouse_down(MouseButton::Right, |_, mouse_window, _| mouse_window.prevent_default())
        .on_key_down(|event, _, key_app| press_key(event, key_app))
        .child(content)
        .when(has_tabs, |frame| frame.child(render_tab_strip(&titles, shown, hooks, &theme)));
    Some(frame.into_any_element())
}

/// Makes the tool window `id` of `docking` the one that the user works in, with the focus on its content, `focus`. When it is that already, nothing happens, so
/// that the focus stays where it is in it.
fn enter(id: ToolWindowId, docking: &Entity<DockingService>, focus: &FocusHandle, window: &mut Window, app: &mut App) {
    if ToolWindowInUse::current(app) != Some(id) {
        activate(id, docking, app);
        window.focus(focus, app);
    }
}

/// Returns what a press of the right button does: what [`enter`] does, before anything under the pointer hears of it.
fn entering_by_right(id: ToolWindowId, docking: &Entity<DockingService>, focus: &FocusHandle) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + use<> {
    let (docking, focus) = (docking.clone(), focus.clone());
    move |event, window, app| {
        if event.button == MouseButton::Right {
            enter(id, &docking, &focus, window, app);
        }
    }
}

/// Returns what a press of the left button does: what [`enter`] does once everything under the pointer has had the press, unless something there took the focus
/// or said that the press moves it nowhere, as a button of a toolbar does, with [`Window::prevent_default`]. So it also works for a control that keeps the
/// press to itself, such as the thumb of a scroll bar (DOCK-072).
fn entering_after_press(id: ToolWindowId, docking: &Entity<DockingService>, focus: &FocusHandle) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + use<> {
    let (docking, focus) = (docking.clone(), focus.clone());
    move |event, window, app| {
        if event.button != MouseButton::Left {
            return;
        }
        let (later_docking, later_focus) = (docking.clone(), focus.clone());
        window.defer(app, move |later_window, later_app| {
            if !later_window.default_prevented() {
                enter(id, &later_docking, &later_focus, later_window, later_app);
            }
        });
    }
}

/// Makes the tool window `id` of `docking` the one that the user works in, because its frame or its content was pressed.
fn activate(id: ToolWindowId, docking: &Entity<DockingService>, app: &mut App) {
    NavigationService::record_tool_window_activation(app, id);
    docking.update(app, |docking_service, context| docking_service.set_active(id, context));
}

/// Goes to the active document when Esc is pressed in a tool window (DOCK-059). The key comes here only after everything in the window, which had it first. One
/// that is held down goes nowhere, because it was pressed for something in the window. Without a document nothing happens.
fn press_key(event: &KeyDownEvent, app: &mut App) {
    let is_escape = event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() && !event.is_held;
    if is_escape && active_document(app).is_some() {
        let outcome = CommandDispatcher::run(GO_TO_ACTIVE_DOCUMENT, &CommandArguments::default(), app);
        tracing::debug!(?outcome, "Esc in a tool window");
        app.stop_propagation();
    }
}

/// What a title bar shows.
struct TitleBar {
    /// The window shown in the group.
    id: ToolWindowId,
    /// Its title.
    title: gpui::SharedString,
    /// Whether it is the one that the user works in.
    is_active: bool,
    /// Where the group is drawn.
    place: FramePlace,
}

/// Returns the title bar of a group (DOCK-002, DOCK-003, DOCK-010, DOCK-018, DOCK-071).
fn render_title_bar(bar: TitleBar, on_press: Option<HandlePress>, theme: &Theme, window: &mut Window, app: &mut App) -> AnyElement {
    let TitleBar { id, title, is_active, place } = bar;
    let colors = &theme.colors;
    let metrics = &theme.metrics;
    let title_color = if is_active { colors.text_primary } else { colors.text_dim };
    let buttons = render_title_buttons(id, place, window, app);
    let grip = div().flex_1().h_full().mx(px(4.0)).when(is_active, |grip| {
        grip.debug_selector(|| format!("tool-window-active-grip-{id}")).child(dot_grip(DotGripOrientation::Horizontal, to_color(colors.grip_dots)))
    });
    let row = div()
        .id("tool-window-title")
        .debug_selector(|| format!("tool-window-title-{id}"))
        .flex()
        .flex_row()
        .items_center()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .pl(px(5.0))
        .pr(px(2.0))
        .text_color(to_color(title_color))
        .when(place.is_own_window(), |row| row.window_control_area(WindowControlArea::Drag))
        .on_mouse_down(MouseButton::Left, move |event, press_window, press_app| {
            if event.click_count == 2 && event.modifiers.control {
                let command = if place.is_floating() { DOCK } else { FLOAT };
                run_for(command, id, press_app);
                return;
            }
            if let Some(on_press) = &on_press {
                on_press(id, DragHandle::TitleBar, event, press_window, press_app);
            } else if moves_by_press(place, press_app.compositor_name()) {
                press_window.start_window_move();
            }
        })
        .on_mouse_down(MouseButton::Right, move |_, _, press_app| run_for(POSITION_MENU, id, press_app))
        // A title that does not fit is cut off before the buttons.
        .child(div().debug_selector(|| "tool-window-title-text".to_owned()).min_w_0().truncate().child(title))
        .child(grip)
        .children(buttons);
    div().flex().flex_col().h(px(metrics.tool_window_title_height.get())).flex_none().pt(px(metrics.accent_line_height.get())).child(row).into_any_element()
}

/// Returns the buttons of the title bar of `id` at `place`, from left to right: position menu, making a window of a panel or a panel of that (DOCK-071), pin or
/// maximize, close.
fn render_title_buttons(id: ToolWindowId, place: FramePlace, window: &mut Window, app: &mut App) -> Vec<AnyElement> {
    let run = |command: CommandId| -> TitleButtonPress { Rc::new(move |_, press_app| run_for(command, id, press_app)) };
    let position = TitleButton { id, name: "title-position-menu", icon_name: "dropdown-arrow", tooltip: "Window Position", press: run(POSITION_MENU) };
    let change = match place {
        FramePlace::Panel => {
            let press = run(UNDOCK_TO_WINDOW);
            Some(TitleButton { id, name: "title-undock-to-window", icon_name: "undock-to-window", tooltip: "Undock to Window", press })
        }
        FramePlace::Undocked => {
            let press = run(RETURN_TO_MAIN_WINDOW);
            Some(TitleButton { id, name: "title-return-to-main-window", icon_name: "return-to-main-window", tooltip: RETURN_TOOLTIP, press })
        }
        FramePlace::Docked | FramePlace::SlidOut | FramePlace::Floating => None,
    };
    let middle = match place {
        FramePlace::Docked => TitleButton { id, name: "title-pin", icon_name: Pin::Upright.icon_name(), tooltip: "Auto Hide", press: run(AUTO_HIDE) },
        FramePlace::SlidOut => TitleButton { id, name: "title-pin", icon_name: Pin::Lying.icon_name(), tooltip: "Dock", press: run(AUTO_HIDE) },
        FramePlace::Floating | FramePlace::Panel => TitleButton { id, name: "title-maximize", icon_name: "maximize", tooltip: "Maximize", press: run(FLOAT) },
        FramePlace::Undocked => {
            let press: TitleButtonPress = Rc::new(|press_window, _| press_window.zoom_window());
            TitleButton { id, name: "title-maximize", icon_name: "maximize", tooltip: "Maximize", press }
        }
    };
    let press_close: TitleButtonPress = Rc::new(move |_, press_app| press_close_button(id, place, press_app));
    let close = TitleButton { id, name: "title-close", icon_name: "close", tooltip: "Close", press: press_close };
    let buttons = [Some(position), change, Some(middle), Some(close)];
    buttons.into_iter().flatten().map(|button| render_title_button(button, window, app).into_any_element()).collect()
}

/// What a click on a button of a title bar does.
type TitleButtonPress = Rc<dyn Fn(&mut Window, &mut App)>;

/// A button of a title bar.
struct TitleButton {
    /// The window in whose title bar it is.
    id: ToolWindowId,
    /// Its name, which no other button of the title bar has.
    name: &'static str,
    /// The name of its icon.
    icon_name: &'static str,
    /// Its tooltip.
    tooltip: &'static str,
    /// What a click on it does.
    press: TitleButtonPress,
}

/// Returns `title_button`.
fn render_title_button(title_button: TitleButton, window: &mut Window, app: &mut App) -> impl IntoElement + use<> {
    let TitleButton { id, name, icon_name, tooltip, press } = title_button;
    let button = div()
        .id(name)
        .debug_selector(move || format!("{name}-{id}"))
        .relative()
        .flex_none()
        .w(px(TITLE_BUTTON_WIDTH))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .child(icon(icon_name, window))
        .on_mouse_down(MouseButton::Left, |_, _, press_app| press_app.stop_propagation())
        .on_click(move |_, click_window, click_app| press(click_window, click_app));
    TooltipMemory::attach(button, &format!("{name}-{id}"), move |_| tooltip.into(), false, window, app)
}

/// Returns the debug selector of the line under the tab of `id` while that window is the one in view (DOCK-073).
pub(crate) fn shown_mark(id: ToolWindowId) -> String {
    format!("tool-window-shown-mark-{id}")
}

/// Returns the tab strip of a group showing `titles`, with `selected` selected (DOCK-005 to DOCK-007) and marked (DOCK-073). A press on a tab also does what
/// `hooks` say.
fn render_tab_strip(titles: &[(ToolWindowId, gpui::SharedString)], selected: ToolWindowId, hooks: Option<&FrameHooks>, theme: &Theme) -> AnyElement {
    let colors = &theme.colors;
    let metrics = &theme.metrics;
    let line = to_color(colors.pane_border);
    let tabs = titles.iter().map(|(id, title)| {
        let id = *id;
        let is_selected = id == selected;
        let name = gpui::SharedString::from(format!("tool-window-tab-{id}"));
        let selector = name.to_string();
        div()
            .id(name)
            .debug_selector(move || selector)
            .relative()
            .h_full()
            .flex()
            .items_center()
            .px(px(metrics.tab_padding.get()))
            .when(is_selected, |tab| {
                tab.bg(to_color(colors.tool_window_background)).border_l_1().border_r_1().border_color(line).child(
                    div()
                        .debug_selector(move || shown_mark(id))
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(px(metrics.accent_line_height.get()))
                        .bg(to_color(colors.accent)),
                )
            })
            .when(!is_selected, |tab| tab.child(div().absolute().top_0().left_0().right_0().h(px(1.0)).bg(line)))
            .text_color(to_color(if is_selected { colors.text_primary } else { colors.text_dim }))
            .child(title.clone())
            .when_some(hooks.map(|hooks| Rc::clone(&hooks.on_press)), |tab, press| {
                tab.on_mouse_down(MouseButton::Left, move |event, press_window, app| press(id, DragHandle::Tab, event, press_window, app))
            })
            .on_click(move |_, _, app| run_for(SHOW_TOOL_WINDOW, id, app))
    });
    let ids: Vec<ToolWindowId> = titles.iter().map(|(id, _)| *id).collect();
    div()
        .when_some(hooks.map(|hooks| Rc::clone(&hooks.on_tabs_drawn)), |strip, on_tabs_drawn| {
            strip.on_children_prepainted(move |children, _, _| {
                // The last child is the line behind the tabs, which has no window.
                let row = children.iter().copied().reduce(|row, child| row.union(&child)).unwrap_or_default();
                on_tabs_drawn(ids.iter().copied().zip(children).collect(), row);
            })
        })
        .flex()
        .flex_row()
        .h(px(metrics.tab_strip_height.get()))
        .flex_none()
        .bg(to_color(colors.tool_window_background))
        .children(tabs)
        .child(div().relative().flex_1().h_full().child(div().absolute().top_0().left_0().right_0().h(px(1.0)).bg(line)))
        .into_any_element()
}

/// Returns whether a press on the title bar of a group at `place` asks the desktop, which gpui calls `desktop`, to move the window. For a window that was a
/// panel it always does, because the desktops that have those never move a window by themselves (DOCK-071).
fn moves_by_press(place: FramePlace, desktop: &str) -> bool {
    match place {
        FramePlace::Undocked => true,
        FramePlace::Floating => is_move_asked_for(desktop),
        FramePlace::Panel | FramePlace::Docked | FramePlace::SlidOut => false,
    }
}

/// Returns whether a press on the title bar of a floating window has to ask the kind of desktop that gpui calls `desktop` for the move. Windows takes the area
/// of the title bar for its own and moves the window by itself.
fn is_move_asked_for(desktop: &str) -> bool {
    desktop == X11
}

#[cfg(test)]
#[path = "../tests/unit/tool_window_frame.rs"]
mod tests;
