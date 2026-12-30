//! The docking commands (DOCK-002, DOCK-004, DOCK-021 to DOCK-036, DOCK-060, DOCK-070, DOCK-071), the `shell.docking` state, and registering a
//! tool window, which gives it a command that shows it (MENUBAR-026).

use std::{cell::Cell, rc::Rc};

use gpui::{App, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};

use crate::{
    CommandDispatcher, CommandHandler, DefaultPlace, DockTarget, DockingEvent, DockingService, FloatingBounds, FloatingHost, ModalDialog, Monitor, MonitorId,
    NavigationService, RegisteredToolWindow, SelectedKind, Setting, SettingsRegistry, StateRegistry, ToolWindowEditCommands, ToolWindowEntry,
    ToolWindowHistory, ToolWindowId, ToolWindowText, WindowActivation,
    dock_layout::LEAST_PANE_SHARE,
    dock_node::FLOATING_ORIGIN,
    document_commands::activating,
    document_editors::{activate_again, main_document_well},
    save_service::SaveService,
    shown_toolbars::ShownToolbars,
    splitter_share::share_argument_from,
    tool_window_in_use::ToolWindowInUse,
    window_menu::register_window_menu,
};

/// Float: the active tool window floats in its own window (DOCK-021, DOCK-023).
pub const FLOAT: CommandId = CommandId::new("window.float");
/// Dock: a floating tool window docks back where it was (DOCK-021, DOCK-023).
pub const DOCK: CommandId = CommandId::new("window.dock");
/// Dock as Tabbed Document (DOCK-024); there are no document tabs yet.
pub const DOCK_AS_TABBED_DOCUMENT: CommandId = CommandId::new("window.dock-as-tabbed-document");
/// Auto Hide: the pin (DOCK-002, DOCK-032, DOCK-034).
pub const AUTO_HIDE: CommandId = CommandId::new("window.auto-hide");
/// Close: Shift+Esc, the close button (DOCK-025).
pub const CLOSE_TOOL_WINDOW: CommandId = CommandId::new("window.close-tool-window");
/// The window position menu: Alt+- (DOCK-004, DOCK-020).
pub const POSITION_MENU: CommandId = CommandId::new("window.position-menu");
/// Reset Window Layout (DOCK-036).
pub const RESET_WINDOW_LAYOUT: CommandId = CommandId::new("window.reset-window-layout");
/// Shows a tool window by identifier: a click on its tab or its auto-hide tab.
pub const SHOW_TOOL_WINDOW: CommandId = CommandId::new("window.show-tool-window");
/// Moves a tool window to a dock target: a drop on a dock guide (DOCK-026).
pub const DOCK_TOOL_WINDOW: CommandId = CommandId::new("window.dock-tool-window");
/// Moves a splitter (DOCK-019).
pub const RESIZE_PANE: CommandId = CommandId::new("window.resize-pane");
/// Slides an auto-hidden window back in: a press where the documents and the docked tool windows are, or a click on its tab (DOCK-033, DOCK-061).
pub const SLIDE_IN: CommandId = CommandId::new("window.slide-in");
/// Resizes the auto-hidden window that is slid into view: a drag of the splitter beside it (DOCK-060).
pub const RESIZE_SLID_OUT_WINDOW: CommandId = CommandId::new("window.resize-slid-out-window");

/// Moves and resizes a floating tool window inside the main window: a drag of its title bar or of its edges (DOCK-070).
pub const PLACE_FLOATING_TOOL_WINDOW: CommandId = CommandId::new("window.place-floating-tool-window");

/// Undock to Window: the panel of a tool window becomes a window of the desktop, for example for a second screen (DOCK-071).
pub const UNDOCK_TO_WINDOW: CommandId = CommandId::new("window.undock-to-window");
/// Return to Main Window: a window that was a panel becomes one again (DOCK-071).
pub const RETURN_TO_MAIN_WINDOW: CommandId = CommandId::new("window.return-to-main-window");

/// Goes to the active document with the focus: Esc in a tool window, after everything in it that has Esc first (DOCK-059).
pub const GO_TO_ACTIVE_DOCUMENT: CommandId = CommandId::new("window.go-to-active-document");

/// The size a tool window gets when it floats from a menu or command that gives none.
pub(crate) const FLOATING_SIZE: (f32, f32) = (360.0, 520.0);

/// Where a tool window floats when nothing says where.
pub(crate) const USUAL_FLOATING_BOUNDS: FloatingBounds =
    FloatingBounds { x: FLOATING_ORIGIN.0, y: FLOATING_ORIGIN.1, width: FLOATING_SIZE.0, height: FLOATING_SIZE.1 };

/// The optional tool window argument of the commands that act on the active tool window by default.
const TOOL_WINDOW_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "toolWindow",
    description: "The identifier of the tool window, as the state shell.docking lists it; the active tool window when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The arguments of Close: the tool window, and whether the other windows of its tab group close with it.
const CLOSE_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "toolWindow",
        description: "The identifier of the tool window, as the state shell.docking lists it; the active tool window when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "wholeGroup",
        description: "true to close every open window of the tab group that the tool window is in, as its close button does when the user has chosen that; false, as without it, to close only the tool window.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The arguments of Float: the tool window, and where and how big its window is; what is left out takes the default.
const FLOAT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "toolWindow",
        description: "The identifier of the tool window, as the state shell.docking lists it; the active tool window when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "x",
        description: "The left edge of the floating window on the screen, in logical pixels; in the main window where the state shell.docking says that floating windows are in it.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "y",
        description: "The top edge of the floating window on the screen, in logical pixels; in the main window where the state shell.docking says that floating windows are in it.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter { name: "width", description: "The width of the floating window, in logical pixels.", kind: ParameterKind::Text, is_required: false },
    CommandParameter { name: "height", description: "The height of the floating window, in logical pixels.", kind: ParameterKind::Text, is_required: false },
    CommandParameter {
        name: "monitor",
        description: "The monitor that the window opens on, as the state shell.docking names it for a floating window. x and y count in the logical pixels of this monitor. The monitor that the place is on when left out. Not where floating windows are in the main window.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The arguments of the command that moves and resizes a floating tool window inside the main window.
const PLACE_FLOATING_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "toolWindow",
        description: "The identifier of the tool window, as the state shell.docking lists it; the active tool window when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "x",
        description: "The left edge in the main window, in logical pixels; as it is when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "y",
        description: "The top edge in the main window, in logical pixels; as it is when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "width",
        description: "The width in logical pixels; as it is when left out. Less than the least one gives it that.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "height",
        description: "The height in logical pixels; as it is when left out. Less than the title bar needs gives it that.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The argument of the command that shows a tool window.
const SHOW_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "toolWindow",
    description: "The identifier of the tool window, as the state shell.docking lists it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The arguments of the command that docks a tool window to a target.
const DOCK_PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "toolWindow", description: "The identifier of the tool window.", kind: ParameterKind::Text, is_required: true },
    CommandParameter {
        name: "target",
        description: "Where to dock it: edge:<side>, group:<number>:center, group:<number>:tab:<place>, group:<number>:inside:<side>, group:<number>:outside:<side>, documents:center, documents:inside:<side> or documents:outside:<side>, with sides left, top, right or bottom, the place that the tab has afterwards among the open tabs of the group, counted from 0 and the last one when there are fewer, and group numbers from the state shell.docking, which also says which of the documents' targets are implemented.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "wholeGroup",
        description: "true to dock all windows of the tab group that the tool window is in, as dragging a floating window does, with closed ones staying closed; false, as without it, to dock only the tool window.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The arguments of the command that moves a splitter.
const RESIZE_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "split",
        description: "The path of the split from the root of the docked layout: child indexes separated by /, empty for the root.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter { name: "index", description: "The index of the child before the splitter.", kind: ParameterKind::Text, is_required: true },
    CommandParameter {
        name: "share",
        description: "The share, between 0.001 and 0.999, of the space of the two children next to the splitter that the first one gets.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The argument of the command that resizes the auto-hidden window that is slid into view.
const RESIZE_SLID_OUT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "size",
    description: "How large the window is while it is slid into view, in logical pixels with its border: its width at the left or right edge of the main window, its height at the top or bottom edge. Less than its title bar needs gives it that size; more than the main window has room for is kept, and the window shows as large as there is room.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Whether the pointer on the tab of an auto-hidden tool window shows the window, as a click does (DOCK-033).
pub(crate) const SHOW_AUTO_HIDDEN_WINDOWS_ON_HOVER: Setting<bool> = Setting {
    name: "docking.show-auto-hidden-windows-on-hover",
    default: false,
    description: "Whether moving the pointer onto the tab of an auto-hidden tool window shows the window, as a click does.",
};

/// Whether the close button of a tool window's title bar closes the window in front only, rather than every open window of its tab group (OPTENV-022).
pub(crate) const CLOSE_BUTTON_AFFECTS_ACTIVE_TOOL_WINDOW_ONLY: Setting<bool> = Setting {
    name: "docking.close-button-affects-active-tool-window-only",
    default: true,
    description: "Whether the close button in the title bar of a tool window closes only the window in front. When this is off it closes every open window of the tab group.",
};

/// Registers the docking commands acting on `docking`, the settings of the auto-hidden tool windows and of the close button, the `shell.docking` state, and
/// the rows of the Window menu (DOCK-037).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when a command is already registered, and the same error for a setting and the state.
pub fn register_docking_commands(app: &mut App, docking: &Entity<DockingService>) -> Result<(), CommandError> {
    let duplicate = |name| CommandError::DuplicateId { id: CommandId::new(name) };
    SettingsRegistry::register(app, &SHOW_AUTO_HIDDEN_WINDOWS_ON_HOVER).map_err(duplicate)?;
    SettingsRegistry::register(app, &CLOSE_BUTTON_AFFECTS_ACTIVE_TOOL_WINDOW_ONLY).map_err(duplicate)?;
    let on_window = |action: fn(&mut DockingService, ToolWindowId, &mut gpui::Context<'_, DockingService>) -> Result<(), crate::DockingError>| {
        let docking = docking.clone();
        let handler: CommandHandler = Rc::new(move |arguments, handler_app| {
            let id = resolve_tool_window(&docking, arguments, handler_app)?;
            docking.update(handler_app, |service, context| action(service, id, context)).map_err(|error| error.to_string())
        });
        handler
    };
    slide_in_without_focus(app, docking);
    let float_docking = docking.clone();
    let float: CommandHandler = Rc::new(move |arguments, handler_app| {
        let id = resolve_tool_window(&float_docking, arguments, handler_app)?;
        if arguments.get("monitor").is_some() && float_docking.read(handler_app).floating_host() == FloatingHost::MainWindow {
            return Err("monitor cannot be chosen here, because floating tool windows are inside the main window".to_owned());
        }
        let monitor = named_monitor(arguments, handler_app)?;
        let bounds = floating_bounds_on(arguments, monitor.as_ref())?;
        let floated = float_docking.update(handler_app, |service, context| match monitor {
            Some(Monitor { id: on_monitor, .. }) => service.float_on(id, bounds, on_monitor, context),
            None => service.float(id, bounds, context),
        });
        floated.map_err(|error| error.to_string())
    });
    CommandDispatcher::register(app, Command::new(FLOAT, "Float").with_parameters(FLOAT_PARAMETERS), Some(float))?;
    CommandDispatcher::register(app, Command::new(DOCK, "Dock").with_parameters(TOOL_WINDOW_PARAMETERS), Some(on_window(DockingService::dock_back)))?;
    CommandDispatcher::register_placeholder(app, Command::new(DOCK_AS_TABBED_DOCUMENT, "Dock as Tabbed Document"))?;
    CommandDispatcher::register(
        app,
        Command::new(AUTO_HIDE, "Auto Hide").with_parameters(TOOL_WINDOW_PARAMETERS),
        Some(on_window(DockingService::toggle_auto_hide)),
    )?;
    let close_docking = docking.clone();
    let close: CommandHandler = Rc::new(move |arguments, handler_app| {
        let id = resolve_tool_window(&close_docking, arguments, handler_app)?;
        let is_whole_group = is_whole_group(arguments)?;
        let closed =
            close_docking.update(handler_app, |service, context| if is_whole_group { service.close_group_of(id, context) } else { service.close(id, context) });
        closed.map_err(|error| error.to_string())
    });
    CommandDispatcher::register(
        app,
        Command::new(CLOSE_TOOL_WINDOW, "Close").with_shortcut("Shift+Esc").with_icon("close").with_parameters(CLOSE_PARAMETERS),
        Some(close),
    )?;
    CommandDispatcher::register(
        app,
        Command::new(POSITION_MENU, "Window Position").with_shortcut("Alt+-").with_parameters(TOOL_WINDOW_PARAMETERS),
        Some(on_window(DockingService::request_position_menu)),
    )?;
    let show_docking = docking.clone();
    let show: CommandHandler = Rc::new(move |arguments, handler_app| {
        let id = resolve_tool_window(&show_docking, arguments, handler_app)?;
        show_tool_window(&show_docking, id, handler_app)
    });
    CommandDispatcher::register(app, Command::new(SHOW_TOOL_WINDOW, "Show Tool Window").with_parameters(SHOW_PARAMETERS), Some(show))?;
    register_layout_commands(app, docking)?;
    register_window_menu(app, docking)
}

/// Returns whether `arguments` ask for all windows of a tab group, with `wholeGroup`, which they do not when they leave it out.
///
/// # Errors
///
/// Returns what is wrong when `wholeGroup` is neither `true` nor `false`.
fn is_whole_group(arguments: &CommandArguments) -> Result<bool, String> {
    match arguments.get("wholeGroup") {
        Some(text) => text.parse::<bool>().map_err(|_| "wholeGroup must be true or false".to_owned()),
        None => Ok(false),
    }
}

/// Registers the docking commands that change the layout as a whole, and the `shell.docking` state.
fn register_layout_commands(app: &mut App, docking: &Entity<DockingService>) -> Result<(), CommandError> {
    let reset_docking = docking.clone();
    let reset: CommandHandler = Rc::new(move |_, handler_app| {
        reset_docking.update(handler_app, DockingService::reset);
        ShownToolbars::show_all(handler_app);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(RESET_WINDOW_LAYOUT, "Reset Window Layout"), Some(reset))?;
    let slide_docking = docking.clone();
    let slide_in: CommandHandler = Rc::new(move |_, handler_app| {
        slide_docking.update(handler_app, DockingService::slide_in);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SLIDE_IN, "Slide In Tool Window"), Some(slide_in))?;
    let left_docking = docking.clone();
    let go: CommandHandler = Rc::new(move |_, handler_app| go_to_active_document(&left_docking, handler_app));
    CommandDispatcher::register(app, Command::new(GO_TO_ACTIVE_DOCUMENT, "Go to Active Document"), Some(go))?;
    let dock_docking = docking.clone();
    let dock_to: CommandHandler = Rc::new(move |arguments, handler_app| {
        let id = resolve_tool_window(&dock_docking, arguments, handler_app)?;
        let target = DockTarget::parse(arguments.get("target").unwrap_or_default()).map_err(|error| error.to_string())?;
        let is_whole_group = is_whole_group(arguments)?;
        let docked =
            dock_docking.update(
                handler_app,
                |service, context| {
                    if is_whole_group { service.dock_group_of(id, target, context) } else { service.dock(id, target, context) }
                },
            );
        docked.map_err(|error| error.to_string())
    });
    CommandDispatcher::register(app, Command::new(DOCK_TOOL_WINDOW, "Dock Tool Window").with_parameters(DOCK_PARAMETERS), Some(dock_to))?;
    register_resize_commands(app, docking)?;
    register_place_command(app, docking)?;
    register_own_window_commands(app, docking)?;
    let state_docking = docking.clone();
    StateRegistry::register(
        app,
        "shell.docking",
        "The tool windows, each with the title of its title bar and that of its tab, and where each one is: the docked layout with its groups and splits, the floating, auto-hidden and closed windows, the active one, and the one that is slid into view with the width or height in pixels that it was resized to. floatingIn says whether floating windows are own-windows of the desktop or panels in the main-window, whose places count from its corner and of which the last one lies in front. Where they are panels, the user can make a window of the desktop of one: shownIn says for each floating group whether it is in its own-window or in the main-window, and windowSize how large a window is that was a panel, whose bounds are the place that it has again as a panel. Also the arrangement in force: the name of the one that a feature has switched to, such as debugging during a debugging session, and null for the usual one. drag is what shows while the user drags tool windows, and null otherwise: which toolWindows, the target that they would dock to if they were let go now, as window.dock-tool-window takes it, and the preview of that in logical pixels of the main window, with the page and, where they would get tabs at a place among others, the tab.",
        Rc::new(move |reader_app| state_docking.read(reader_app).to_json()),
    )
    .map_err(|_| CommandError::DuplicateId { id: CommandId::new("shell.docking") })
}

/// Registers the commands that the splitters run: the one between panes (DOCK-019) and the one beside the window that is slid into view (DOCK-060).
fn register_resize_commands(app: &mut App, docking: &Entity<DockingService>) -> Result<(), CommandError> {
    let resize_docking = docking.clone();
    let resize: CommandHandler = Rc::new(move |arguments, handler_app| {
        let path = parse_split_path(arguments.get("split").unwrap_or_default())?;
        let index = arguments.get("index").unwrap_or_default().parse::<usize>().map_err(|_| "index must be a whole number".to_owned())?;
        let share = share_argument_from(arguments, LEAST_PANE_SHARE)?;
        resize_docking.update(handler_app, |service, context| service.resize(&path, index, share, context)).map_err(|error| error.to_string())
    });
    CommandDispatcher::register(app, Command::new(RESIZE_PANE, "Resize Pane").with_parameters(RESIZE_PARAMETERS), Some(resize))?;
    let slid_out_docking = docking.clone();
    let resize_slid_out: CommandHandler = Rc::new(move |arguments, handler_app| {
        let size = arguments.get("size").unwrap_or_default().parse::<f32>().ok().filter(|size| size.is_finite());
        let size = size.ok_or_else(|| "size must be a number of pixels".to_owned())?;
        slid_out_docking.update(handler_app, |service, context| service.resize_slid_out(size, context)).map_err(|error| error.to_string())
    });
    let command = Command::new(RESIZE_SLID_OUT_WINDOW, "Resize Slid-Out Tool Window").with_parameters(RESIZE_SLID_OUT_PARAMETERS);
    CommandDispatcher::register(app, command, Some(resize_slid_out))
}

/// Registers the command that moves and resizes a floating tool window inside the main window (DOCK-070).
fn register_place_command(app: &mut App, docking: &Entity<DockingService>) -> Result<(), CommandError> {
    let place_docking = docking.clone();
    let place: CommandHandler = Rc::new(move |arguments, handler_app| {
        let id = resolve_tool_window(&place_docking, arguments, handler_app)?;
        let own = place_docking.read(handler_app).layout().floating().iter().find(|floating| floating.group.windows.contains(&id));
        // Where it does not float, the service says so, whatever the place would be.
        let now = own.map_or(FloatingBounds { x: 0.0, y: 0.0, width: 1.0, height: 1.0 }, |floating| floating.bounds);
        let place = bounds_from(arguments, now)?;
        place_docking.update(handler_app, |service, context| service.place_floating(id, place, context)).map_err(|error| error.to_string())
    });
    let command = Command::new(PLACE_FLOATING_TOOL_WINDOW, "Move Floating Tool Window").with_parameters(PLACE_FLOATING_PARAMETERS);
    CommandDispatcher::register(app, command, Some(place))
}

/// Registers the commands that make a window of the desktop of a panel inside the main window, and a panel of that window again (DOCK-071).
fn register_own_window_commands(app: &mut App, docking: &Entity<DockingService>) -> Result<(), CommandError> {
    let undock_docking = docking.clone();
    let undock: CommandHandler = Rc::new(move |arguments, handler_app| {
        let id = resolve_tool_window(&undock_docking, arguments, handler_app)?;
        undock_docking.update(handler_app, |service, context| service.undock_to_window(id, context)).map_err(|error| error.to_string())
    });
    CommandDispatcher::register(app, Command::new(UNDOCK_TO_WINDOW, "Undock to Window").with_parameters(TOOL_WINDOW_PARAMETERS), Some(undock))?;
    let return_docking = docking.clone();
    let return_to_main: CommandHandler = Rc::new(move |arguments, handler_app| {
        let id = resolve_tool_window(&return_docking, arguments, handler_app)?;
        return_docking.update(handler_app, |service, context| service.return_to_main_window(id, context)).map_err(|error| error.to_string())
    });
    let command = Command::new(RETURN_TO_MAIN_WINDOW, "Return to Main Window").with_parameters(TOOL_WINDOW_PARAMETERS);
    CommandDispatcher::register(app, command, Some(return_to_main))
}

/// Registers the tool window `id` with `docking` at its default place, shown at once unless it floats there, and registers `show_command`,
/// which shows it, also after it was closed (MENUBAR-026).
///
/// This is the whole tool window extension point. A feature gives a stable `id`, a [`ToolWindowEntry`] (its title,
/// view and focus handle), the place it has at first, docked at an edge, below the documents or as a tab after another tool window, or floating
/// ([`DefaultPlace`], which says what each does), and the command for its menu row.
/// In return the shell draws it in a group frame with the title bar, tabs and buttons, and every docking command works on it: float, dock,
/// auto hide, close, drag to the dock guides, resize, reset. A closed or floating window keeps its place in the
/// layout, so showing or docking it again puts it back where it was. A feature whose title says what the window shows at the moment changes it with
/// [`DockingService::set_title`]; its tab keeps the title of the entry. The feature never sees the layout; it shows up in
/// the `shell.docking` state for automation like every other window. A tool window registered
/// [`RegisteredToolWindow::with_navigation`] also takes part in the navigation history (see
/// [`NavigationService`]): showing it or clicking into it records it as a place. While the user works in a tool window
/// registered [`RegisteredToolWindow::with_saving`], Save Selected Items applies to what is selected in it (see
/// [`crate::ToolWindowSaving`]). With [`RegisteredToolWindow::with_edit_commands`], rows of the Edit menu run commands of the tool window in the same way,
/// and with [`RegisteredToolWindow::with_text`] its text can be searched. One whose items are files and projects says with
/// [`RegisteredToolWindow::with_selected_kind`] which are selected, and the rows of the menus that are about such an item go by it.
///
/// Esc in a tool window goes to the active document ([`GO_TO_ACTIVE_DOCUMENT`]), and the window does nothing for that. What has Esc first in it, such as an
/// open list or the text of a search box, handles the key and stops its propagation. A drag that [`crate::pointer_capture`] follows does so by itself.
///
/// A window that is of no use until there is something in it is registered [`RegisteredToolWindow::closed_at_first`], and one without a command of its own with
/// [`add_tool_window`]. One that begins with something from where the user is, such as the selected text, gets it ready in
/// [`RegisteredToolWindow::with_preparation`].
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the show command is already registered.
pub fn register_tool_window(
    app: &mut App,
    docking: &Entity<DockingService>,
    id: ToolWindowId,
    tool_window: RegisteredToolWindow,
    show_command: Command,
) -> Result<(), CommandError> {
    let show_docking = docking.clone();
    let preparation = tool_window.preparation.clone();
    let show: CommandHandler = Rc::new(move |_, show_app| {
        if let Some(prepare) = &preparation {
            prepare(show_app);
        }
        show_tool_window(&show_docking, id, show_app)
    });
    CommandDispatcher::register(app, show_command, Some(show))?;
    add_tool_window(app, docking, id, tool_window);
    Ok(())
}

/// Adds `tool_window` to the tool windows of `docking` as `id`, like [`register_tool_window`] but without a command that shows it: for a window that only comes
/// with what is in it, such as the results of a search (FINDFILES-034). The feature shows it itself.
pub fn add_tool_window(app: &mut App, docking: &Entity<DockingService>, id: ToolWindowId, tool_window: RegisteredToolWindow) {
    if let Some(navigation) = tool_window.navigation.clone() {
        NavigationService::add_tool_window(app, id, tool_window.entry.told_tab_title().clone(), navigation);
    }
    SaveService::add_tool_window(app, id, &tool_window);
    ToolWindowEditCommands::add_tool_window(app, id, tool_window.edit_commands, tool_window.project_edit_commands);
    if let Some(reader) = tool_window.selected_kind.clone() {
        SelectedKind::add_tool_window(app, id, reader);
    }
    if let Some(text) = tool_window.text.clone() {
        ToolWindowText::add_tool_window(app, id, text);
    }
    if let Some(history) = tool_window.history.clone() {
        ToolWindowHistory::add_tool_window(app, id, history);
    }
    docking.update(app, |service, context| service.register(id, tool_window, context));
}

/// Shows the tool window `id` as its command does, without preparing it: records that the user goes there, for the navigation history (NAVHIST-024), and moves
/// the focus to it. A command that fills the window itself before it shows it ends with this.
///
/// # Errors
///
/// Returns that no such tool window is registered.
pub fn show_tool_window(docking: &Entity<DockingService>, id: ToolWindowId, app: &mut App) -> Result<(), String> {
    NavigationService::record_tool_window_activation(app, id);
    docking.update(app, |service, context| service.show(id, context)).map_err(|error| error.to_string())
}

/// Gives the focus to the active document, whose caret and selection stay as they are, and brings the main window to the front (DOCK-059). Another program that
/// the user works in and an open dialog stay in front: an agent can run this at any time.
///
/// # Errors
///
/// Returns that no document is open.
fn go_to_active_document(docking: &Entity<DockingService>, app: &mut App) -> Result<(), String> {
    activating(app, activate_again)?;
    // The window of a floating document comes forward with the focus (DOCWELL-072).
    let is_floating = main_document_well(app).is_some_and(|well| well.read(app).active().is_some_and(|active| well.read(app).is_floating(active.path())));
    if !is_floating && WindowActivation::is_any_active(app) && !ModalDialog::is_any_open(app) {
        docking.update(app, |_, context| context.emit(DockingEvent::WorkGoesOnInMainWindow));
    }
    Ok(())
}

/// Returns a registration for a tool window showing `entry`, which is at `default_place` at first.
pub fn tool_window(entry: ToolWindowEntry, default_place: impl Into<DefaultPlace>) -> RegisteredToolWindow {
    RegisteredToolWindow {
        entry,
        default_place: default_place.into(),
        edit_commands: &[],
        project_edit_commands: None,
        selected_kind: None,
        navigation: None,
        saving: None,
        savable_check: None,
        text: None,
        history: None,
        is_closed_at_first: false,
        preparation: None,
    }
}

/// Makes a tool window of `docking` that is slid out over its edge slide in when the user goes on elsewhere than in a tool window, such as in a document
/// (DOCK-033). One that came out by itself while the user worked elsewhere has not lost the focus by that, so it stays.
fn slide_in_without_focus(app: &mut App, docking: &Entity<DockingService>) {
    let (docking, last_in_use) = (docking.clone(), Cell::new(None));
    app.observe_global::<ToolWindowInUse>(move |observer_app| {
        let in_use = ToolWindowInUse::current(observer_app);
        let left = last_in_use.replace(in_use);
        if in_use.is_none() && left.is_some() && docking.read(observer_app).slid_out() == left {
            docking.update(observer_app, DockingService::slide_in);
        }
    })
    .detach();
}

/// Returns the monitor that the `monitor` argument names, or `None` when it is left out.
pub(crate) fn named_monitor(arguments: &CommandArguments, app: &App) -> Result<Option<Monitor>, String> {
    let Some(name) = arguments.get("monitor") else { return Ok(None) };
    let monitors = Monitor::all(app);
    let names = monitors.iter().map(|monitor| monitor.id.as_str()).collect::<Vec<_>>().join(", ");
    let found = monitors.into_iter().find(|monitor| monitor.id == MonitorId::new(name));
    found.map(Some).ok_or_else(|| format!("no monitor is called {name}; there are: {names}"))
}

/// Returns the floating window's bounds from the `x`, `y`, `width` and `height` arguments, each defaulting when left
/// out.
fn floating_bounds(arguments: &CommandArguments) -> Result<FloatingBounds, String> {
    bounds_from(arguments, USUAL_FLOATING_BOUNDS)
}

/// Returns the bounds that the `x`, `y`, `width` and `height` arguments say, each as in `otherwise` when left out.
///
/// # Errors
///
/// Returns what is wrong when one is no number, or a size is not above zero.
pub(crate) fn bounds_from(arguments: &CommandArguments, otherwise: FloatingBounds) -> Result<FloatingBounds, String> {
    let read = |name: &str, default: f32| match arguments.get(name) {
        None => Ok(default),
        Some(text) => text.parse::<f32>().ok().filter(|value| value.is_finite()).ok_or_else(|| format!("{name} must be a number")),
    };
    let width = read("width", otherwise.width)?;
    let height = read("height", otherwise.height)?;
    if width <= 0.0 || height <= 0.0 {
        return Err("width and height must be more than 0".to_owned());
    }
    Ok(FloatingBounds { x: read("x", otherwise.x)?, y: read("y", otherwise.y)?, width, height })
}

/// Returns [`floating_bounds`] for a window on `monitor`, where what is left out of the place is counted from the corner of that monitor.
fn floating_bounds_on(arguments: &CommandArguments, monitor: Option<&Monitor>) -> Result<FloatingBounds, String> {
    let mut bounds = floating_bounds(arguments)?;
    if let Some(Monitor { usable, .. }) = monitor {
        if arguments.get("x").is_none() {
            bounds.x += f32::from(usable.left());
        }
        if arguments.get("y").is_none() {
            bounds.y += f32::from(usable.top());
        }
    }
    Ok(bounds)
}

/// Returns the tool window the `toolWindow` argument names, or the active one when it is left out.
fn resolve_tool_window(docking: &Entity<DockingService>, arguments: &CommandArguments, app: &App) -> Result<ToolWindowId, String> {
    let service = docking.read(app);
    match arguments.get("toolWindow") {
        Some(text) => service.find(text).ok_or_else(|| format!("no tool window is called {text}")),
        None => service.active().ok_or_else(|| "no tool window is active".to_owned()),
    }
}

/// Reads a split path: child indexes separated by `/`, empty for the root.
fn parse_split_path(text: &str) -> Result<Vec<usize>, String> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    text.split('/').map(|part| part.parse::<usize>().map_err(|_| format!("{text} is not a split path"))).collect()
}

#[cfg(test)]
#[path = "../tests/unit/docking_commands.rs"]
mod tests;
