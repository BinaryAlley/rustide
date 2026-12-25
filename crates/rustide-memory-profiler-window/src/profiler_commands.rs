//! The commands of the Memory Profiler (MEMPROF-140). All of them work without a window. None of their arguments is declared as required: a command that misses
//! one refuses with its own message, so that a tool which an agent calls without it answers as the command does.

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandId, MenuItem};
use rustide_user_interface::{CommandDispatcher, CommandHandler, GroupPlace, MenuGroup, RegistrationError, register_menu_group};

use crate::memory_profiler_service::MemoryProfilerService;

/// Debug > Memory Profiler: shows the document (MEMPROF-004).
const SHOW_MEMORY_PROFILER: CommandId = CommandId::new("debug.memory-profiler");

/// Where the row stands in the Debug menu: behind the group about starting and attaching.
const MENU_PLACE: GroupPlace = GroupPlace::new(250);

/// Registers the commands, which act on `service`, and the row in the Debug menu.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_commands(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), RegistrationError> {
    let shown = service.clone();
    let show: CommandHandler = Rc::new(move |_, handler_app| shown.update(handler_app, MemoryProfilerService::show));
    CommandDispatcher::register(app, Command::new(SHOW_MEMORY_PROFILER, "Memory Profiler").with_icon("diagnostic-analysis"), Some(show))?;
    let items = vec![MenuItem::Command(SHOW_MEMORY_PROFILER)];
    register_menu_group(app, MenuGroup { id: "memory-profiler.menu", menu: &["Debug"], place: MENU_PLACE, items })
}
