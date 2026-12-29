//! The arrangement of tool windows that debugging sessions have (DEBUGRUN-003).

use gpui::{App, Entity};
use rustide_user_interface::{DebugService, DockingService, ToolWindowArrangement, ToolWindowId};

use crate::build_windows::OUTPUT_WINDOW;

/// The window Autos, which another feature brings.
const AUTOS_WINDOW: ToolWindowId = ToolWindowId::new("autos");

/// The window Locals, which another feature brings.
const LOCALS_WINDOW: ToolWindowId = ToolWindowId::new("locals");

/// The window Watch 1, which another feature brings.
const WATCH_WINDOW: ToolWindowId = ToolWindowId::new("watch-1");

/// The window Call Stack, which another feature brings.
const CALL_STACK_WINDOW: ToolWindowId = ToolWindowId::new("call-stack");

/// The window Exception Settings, which another feature brings.
const EXCEPTION_SETTINGS_WINDOW: ToolWindowId = ToolWindowId::new("exception-settings");

/// The window Diagnostic Tools, which another feature brings (DIAGTOOLS-001).
const DIAGNOSTIC_TOOLS_WINDOW: ToolWindowId = ToolWindowId::new("diagnostic-tools");

/// The arrangement of debugging sessions. It names each window that DEBUGRUN-003 has open at first and that exists.
static SESSION_ARRANGEMENT: ToolWindowArrangement = ToolWindowArrangement {
    name: "debugging",
    opens: &[AUTOS_WINDOW, LOCALS_WINDOW, WATCH_WINDOW, CALL_STACK_WINDOW, EXCEPTION_SETTINGS_WINDOW, OUTPUT_WINDOW, DIAGNOSTIC_TOOLS_WINDOW],
};

/// Lets the tool windows of `docking` be in the arrangement of debugging sessions from the beginning of each session to its end. A pause changes nothing, and
/// neither does a start that is given up before there is a session (DEBUGRUN-076, DEBUGRUN-085).
pub(crate) fn follow_sessions(app: &mut App, docking: &Entity<DockingService>) {
    let docking = docking.clone();
    let debug = DebugService::global(app);
    let mut was_there = DebugService::phase(app).is_session();
    app.observe(&debug, move |_, observer_app| {
        let is_there = DebugService::phase(observer_app).is_session();
        if was_there == is_there {
            return;
        }
        was_there = is_there;
        docking.update(observer_app, |service, context| {
            if is_there {
                service.use_arrangement(SESSION_ARRANGEMENT, context);
            } else {
                service.leave_arrangement(SESSION_ARRANGEMENT, context);
            }
        });
    })
    .detach();
}
