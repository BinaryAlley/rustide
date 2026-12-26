//! Integration tests for the contract of [`ToolWindowEditCommands`] (MENUBAR-030).

use std::{cell::Cell, rc::Rc};

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, TestAppContext, Window, div};
use rustide_commands::{Command, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, CommandHandler, DockArea, DockSide, DockingService, DocumentWell, EditTarget, StatusMessage, ToolWindowEditCommands,
    ToolWindowEntry, ToolWindowId, register_docking_commands, register_tool_window, tool_window,
};

/// Edit > Select All, which the tool window has a command for.
const SELECT_ALL: CommandId = CommandId::new("edit.select-all");
/// Edit > Copy, for which the tool window has a placeholder.
const COPY: CommandId = CommandId::new("edit.copy");
/// Edit > Delete, for which its command is disabled.
const DELETE: CommandId = CommandId::new("edit.delete");
/// Edit > Paste, for which its command fails.
const PASTE: CommandId = CommandId::new("edit.paste");
/// Edit > Duplicate, for which the named command is not registered.
const DUPLICATE: CommandId = CommandId::new("edit.duplicate");
/// Edit > Cut, for which it has none.
const CUT: CommandId = CommandId::new("edit.cut");

/// What the tool window answers.
const ANSWERS: &[(CommandId, CommandId)] = &[
    (SELECT_ALL, CommandId::new("test.select-all")),
    (COPY, CommandId::new("test.copy")),
    (DELETE, CommandId::new("test.delete")),
    (PASTE, CommandId::new("test.paste")),
    (DUPLICATE, CommandId::new("test.missing")),
];

/// A tool window with nothing in it.
struct BlankToolWindow {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for BlankToolWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for BlankToolWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().track_focus(&self.focus_handle)
    }
}

/// Registers a tool window that answers with [`ANSWERS`] and returns the docking service, and how often it selected all.
fn answering_tool_window(app: &mut App) -> Result<(Entity<DockingService>, Rc<Cell<usize>>), rustide_commands::CommandError> {
    app.set_global(ActiveTheme(Theme::dark()));
    app.set_global(StatusMessage::default());
    let docking = app.new(|_| DockingService::new(0.25));
    register_docking_commands(app, &docking)?;
    let count = Rc::new(Cell::new(0));
    let counted = Rc::clone(&count);
    let selecting: CommandHandler = Rc::new(move |_, _| {
        counted.set(counted.get() + 1);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CommandId::new("test.select-all"), "Select All"), Some(Rc::clone(&selecting)))?;
    CommandDispatcher::register(app, Command::new(CommandId::new("test.copy"), "Copy").not_implemented(), None)?;
    CommandDispatcher::register(app, Command::new(CommandId::new("test.delete"), "Delete"), Some(selecting))?;
    CommandDispatcher::set_enablement(app, CommandId::new("test.delete"), Rc::new(|_| false));
    let failing: CommandHandler = Rc::new(|_, _| Err("Nothing can be pasted here.".to_owned()));
    CommandDispatcher::register(app, Command::new(CommandId::new("test.paste"), "Paste"), Some(failing))?;
    let view = app.new(|context| BlankToolWindow { focus_handle: context.focus_handle() });
    let registered = tool_window(ToolWindowEntry::new("Answering", &view, app), DockSide::Right).with_edit_commands(ANSWERS);
    let show = Command::new(CommandId::new("test.show"), "Answering");
    register_tool_window(app, &docking, ToolWindowId::new("answering"), registered, show)?;
    Ok((docking, count))
}

/// Returns the commands of the tool window in use, if one is what an editing command acts on.
fn commands_in_use(app: &App) -> Option<ToolWindowEditCommands> {
    match EditTarget::current(app)? {
        EditTarget::ToolWindow(commands) => Some(commands),
        EditTarget::TextField(_) | EditTarget::Document(_) | EditTarget::ToolWindowHistory(_) => None,
    }
}

#[test]
fn run_when_the_tool_window_is_in_use_should_run_its_own_command() {
    // Arrange
    let mut context = TestAppContext::single();
    let (docking, count) = context.update(answering_tool_window).expect("the commands are new");
    let area_docking = docking.clone();
    let window = context.add_window(move |drawn, area_context| DockArea::new(area_docking, area_context.new(|_| DocumentWell::new()), drawn, area_context));
    let before = context.read(|app| commands_in_use(app).is_some());

    // Act
    context
        .update(|app| docking.update(app, |service, service_context| service.show(ToolWindowId::new("answering"), service_context)))
        .expect("it is registered");
    window.update(&mut context, |_, drawn, _| drawn.activate_window()).expect("the window is open");
    context.run_until_parked();

    // Assert
    assert!(!before, "nothing is in use yet");
    let commands = context.read(commands_in_use).expect("the tool window is in use");
    let outcomes = context
        .update(|app| [SELECT_ALL, COPY, DELETE, PASTE, DUPLICATE, CUT].map(|command| (commands.is_enabled(command, app), commands.run(command, app).is_ok())));
    assert_eq!(outcomes, [(true, true), (false, false), (false, false), (true, false), (false, false), (false, false)]);
    assert_eq!(count.get(), 1, "a disabled command does not run");
}
