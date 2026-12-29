//! The boxes Process, Thread and Stack Frame on the second row of the toolbar during a session, with the lists under them (DEBUGRUN-011, DEBUGRUN-168).

use std::{path::Path, rc::Rc};

use gpui::{App, Entity};
use rustide_commands::{Command, CommandArguments, CommandId};
use rustide_debug_adapter::CallFrame;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DebugService, FileAccess, GroupPlace, PausedThread, RegistrationError, ToolbarDropDownBox, ToolbarGroup, ToolbarItem,
    register_second_row_group,
};
use rustide_workspace::{PausedFrames, in_one_line};

use crate::{
    configuration_service::{ConfigurationService, ToolbarListKind, ToolbarListRow, open_list_command},
    debug_toolbar_overlay,
    thread_commands::{CHOOSE_THREAD, thread_buttons},
};

/// The identifier of the group with the boxes, which is part of the toolbar Debug.
pub(crate) const BOXES_GROUP: &str = "build.session-boxes";

/// Opens the list of the box Process, or closes it when it is open.
const PROCESS_LIST: CommandId = CommandId::new("debug.process-list");
/// Closes the list of the box Process without a choice.
pub(crate) const CLOSE_PROCESS_LIST: CommandId = CommandId::new("debug.close-process-list");
/// Opens the list of the box Thread, or closes it when it is open.
const THREAD_LIST: CommandId = CommandId::new("debug.thread-list");
/// Closes the list of the box Thread without a choice.
pub(crate) const CLOSE_THREAD_LIST: CommandId = CommandId::new("debug.close-thread-list");
/// Opens the list of the box Stack Frame, or closes it when it is open.
const FRAME_LIST: CommandId = CommandId::new("debug.stack-frame-list");
/// Closes the list of the box Stack Frame without a choice.
pub(crate) const CLOSE_FRAME_LIST: CommandId = CommandId::new("debug.close-stack-frame-list");

/// Makes a program the current one, as a row of the box Process does (DEBUGRUN-163).
const CHOOSE_PROGRAM: CommandId = CommandId::new("debug.choose-program");
/// Makes a call the current one, as a row of the box Stack Frame does. The window Call Stack brings it (DEBUGRUN-112).
const SET_CURRENT_FRAME: CommandId = CommandId::new("debug.set-current-frame");

/// Registers the boxes with the commands that open and close their lists, which `service` draws under them.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_session_boxes(app: &mut App, service: &Entity<ConfigurationService>) -> Result<(), RegistrationError> {
    let debug = DebugService::global(app);
    let lists = [
        (Command::new(PROCESS_LIST, "Process"), Command::new(CLOSE_PROCESS_LIST, "Close Process List"), ToolbarListKind::Process),
        (Command::new(THREAD_LIST, "Thread"), Command::new(CLOSE_THREAD_LIST, "Close Thread List"), ToolbarListKind::Thread),
        (Command::new(FRAME_LIST, "Stack Frame"), Command::new(CLOSE_FRAME_LIST, "Close Stack Frame List"), ToolbarListKind::Frame),
    ];
    for (opening, closing, kind) in lists {
        let id = opening.id;
        let (toggled, closed) = (service.clone(), service.clone());
        let toggle = move |_: &CommandArguments, handler_app: &mut App| {
            if !has_list(kind, handler_app) {
                return Err(format!("{} has no list now.", CommandDispatcher::label(handler_app, id)));
            }
            set_open_list(&toggled, |open| if open == Some(kind) { None } else { Some(kind) }, handler_app);
            Ok(())
        };
        let close = move |_: &CommandArguments, handler_app: &mut App| {
            set_open_list(&closed, |open| open.filter(|shown| *shown != kind), handler_app);
            Ok(())
        };
        CommandDispatcher::register(app, opening, Some(Rc::new(toggle)))?;
        CommandDispatcher::register(app, closing, Some(Rc::new(close)))?;
        CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| has_list(kind, enabled_app)));
    }
    // The box names the current thread, so the threads are listed at each pause and not only when the list opens.
    app.observe(&debug, |service, observer_app| service.update(observer_app, DebugService::list_threads)).detach();
    // A list goes away with what it lists, so that it does not open by itself at the next pause.
    let listing = service.clone();
    app.observe(&debug, move |_, observer_app| {
        let is_left = listing
            .read(observer_app)
            .open_list
            .is_some_and(|kind| matches!(kind, ToolbarListKind::Process | ToolbarListKind::Thread | ToolbarListKind::Frame) && !has_list(kind, observer_app));
        if is_left {
            set_open_list(&listing, |_| None, observer_app);
        }
    })
    .detach();
    let shown = service.clone();
    let items = Rc::new(move |drawn_app: &App| boxes(&shown, drawn_app));
    register_second_row_group(app, ToolbarGroup { id: BOXES_GROUP, place: GroupPlace::new(100), items })
}

/// Opens the list that `next` returns for the one that is open, or closes it, and draws the toolbar anew when that is another one.
fn set_open_list(service: &Entity<ConfigurationService>, next: impl FnOnce(Option<ToolbarListKind>) -> Option<ToolbarListKind>, app: &mut App) {
    let is_changed = service.update(app, |this, context| {
        let open = next(this.open_list);
        let is_changed = open != this.open_list;
        this.open_list = open;
        if is_changed {
            context.notify();
        }
        is_changed
    });
    if is_changed {
        debug_toolbar_overlay::refresh(app);
    }
}

/// Returns whether the box with the list `kind` has something to list.
fn has_list(kind: ToolbarListKind, app: &App) -> bool {
    match kind {
        ToolbarListKind::Process => DebugService::phase(app).is_session(),
        ToolbarListKind::Thread => DebugService::main(app).is_some_and(|debug| debug.read(app).threads().len() > 0),
        ToolbarListKind::Frame => DebugService::main(app).is_some_and(|debug| !listed_frames(debug.read(app)).is_empty()),
        ToolbarListKind::Configuration
        | ToolbarListKind::Platform
        | ToolbarListKind::StartupItem
        | ToolbarListKind::Start
        | ToolbarListKind::LinkedBrowsers => false,
    }
}

/// Returns the calls of the current thread, the newest first; none while the current program runs or the debugger has not listed them.
fn listed_frames(debug: &DebugService) -> &[CallFrame] {
    match debug.paused_frames() {
        Some((_, PausedFrames::Listed { frames, .. })) => frames,
        Some((_, PausedFrames::Unknown | PausedFrames::Refused { .. })) | None => &[],
    }
}

/// Returns the rows of the box Process: the debugged programs in the order of their start. One whose process is not known yet cannot be chosen.
pub(crate) fn process_rows(app: &App) -> Vec<ToolbarListRow> {
    let programs = DebugService::main(app).map_or_default(|debug| debug.read(app).programs());
    let rows = programs.iter().map(|program| {
        let arguments = CommandArguments::default().with("processId", program.process_id.map_or_default(|process_id| process_id.to_string()));
        choice_row(program.process_label(), program.is_current, CHOOSE_PROGRAM, arguments)
    });
    rows.collect()
}

/// Returns the rows of the box Thread: the threads of the paused program in the order in which the debugger lists them. The current one has a mark before its
/// number, and so has the one in which the program stopped when that is another one. The marks have no column of their own (DEBUGRUN-168).
pub(crate) fn thread_rows(app: &App) -> Vec<ToolbarListRow> {
    let Some(main) = DebugService::main(app) else { return Vec::new() };
    let rows = main.read(app).threads().map(|thread| {
        let mark = match (thread.is_current, thread.is_stopped) {
            (true, _) => "> ",
            (false, true) => "* ",
            (false, false) => "",
        };
        let arguments = CommandArguments::default().with("thread", thread.id.to_string());
        choice_row(format!("{mark}{}", thread.label_for_reader(app)), false, CHOOSE_THREAD, arguments)
    });
    rows.collect()
}

/// Returns the place of the current thread among [`thread_rows`].
pub(crate) fn current_thread_row(app: &App) -> Option<usize> {
    DebugService::main(app)?.read(app).threads().position(|thread| thread.is_current)
}

/// Returns the text of the box Thread: the current thread, by its number alone until the debugger has told its name; nothing while the program runs.
fn current_thread_label(debug: &DebugService, app: &App) -> String {
    let listed = debug.threads().find(|thread| thread.is_current).map(|thread: PausedThread<'_>| thread.label_for_reader(app));
    let number_alone = || debug.paused_thread().and_then(|(_, thread_id)| thread_id).map(|thread_id| format!("[{thread_id}]"));
    listed.or_else(number_alone).unwrap_or_default()
}

/// Returns the rows of the box Stack Frame: the calls of the current thread, the newest first.
pub(crate) fn frame_rows(app: &App) -> Vec<ToolbarListRow> {
    let Some(main) = DebugService::main(app) else { return Vec::new() };
    let debug = main.read(app);
    let current = debug.current_frame_index();
    let rows = listed_frames(debug).iter().enumerate().map(|(index, frame)| {
        let arguments = CommandArguments::default().with("frame", index.saturating_add(1).to_string());
        choice_row(in_one_line(&frame.name), current == Some(index), SET_CURRENT_FRAME, arguments)
    });
    rows.collect()
}

/// Returns a row that says `label` and runs `command` with `arguments`, with a check mark when it is the current one.
fn choice_row(label: String, is_current: bool, command: CommandId, arguments: CommandArguments) -> ToolbarListRow {
    ToolbarListRow {
        label: label.into(),
        icon: None,
        shortcut: None,
        is_checked: is_current,
        is_separator: false,
        is_enabled: true,
        is_implemented: true,
        has_submenu_arrow: false,
        command,
        arguments,
    }
}

/// Returns the boxes as they are now, with the three buttons for threads; none without a session. Thread and Stack Frame are empty while the current program
/// runs.
fn boxes(service: &Entity<ConfigurationService>, app: &App) -> Vec<ToolbarItem> {
    if !DebugService::phase(app).is_session() {
        return Vec::new();
    }
    let Some(main) = DebugService::main(app) else { return Vec::new() };
    let (debug, state, metrics) = (main.read(app), service.read(app), ActiveTheme::of(app).metrics);
    let process = debug.programs().iter().find(|program| program.is_current).map_or_default(rustide_user_interface::DebuggedProgram::process_label);
    let process_box = ToolbarDropDownBox::new(PROCESS_LIST, process, "Process", metrics.session_box_width)
        .with_label("Process:", "debug-process-box")
        .open_when(state.open_list == Some(ToolbarListKind::Process))
        .opening(Rc::clone(&state.bounds.process), open_list_command(PROCESS_LIST));
    let thread_box = ToolbarDropDownBox::new(THREAD_LIST, current_thread_label(debug, app), "Thread", metrics.session_box_width)
        .with_label("Thread:", "debug-thread-box")
        .with_left_margin(metrics.debug_toolbar_box_gap)
        .open_when(state.open_list == Some(ToolbarListKind::Thread))
        .opening(Rc::clone(&state.bounds.thread), open_list_command(THREAD_LIST));
    let frame_box = ToolbarDropDownBox::new(FRAME_LIST, current_frame_name(debug, app), "Stack Frame", metrics.stack_frame_box_width)
        .with_label("Stack Frame:", "debug-stack-frame-box")
        .with_left_margin(metrics.debug_toolbar_box_gap)
        .open_when(state.open_list == Some(ToolbarListKind::Frame))
        .opening(Rc::clone(&state.bounds.frame), open_list_command(FRAME_LIST));
    let before = [process_box, thread_box].map(ToolbarItem::DropDownBox);
    before.into_iter().chain(thread_buttons()).chain([ToolbarItem::DropDownBox(frame_box)]).collect()
}

/// Returns the name of the current call, or nothing without one. An agent that may not be told of its file gets nothing either (DEBUGRUN-117).
fn current_frame_name(debug: &DebugService, app: &App) -> String {
    let Some(frame) = debug.current_frame_index().and_then(|index| listed_frames(debug).get(index)) else { return String::new() };
    let access = FileAccess::now(app);
    let is_told = frame.source.as_ref().is_none_or(|source| debug.check_frame_file(Path::new(&source.path), &access).is_ok());
    if is_told { in_one_line(&frame.name) } else { String::new() }
}
