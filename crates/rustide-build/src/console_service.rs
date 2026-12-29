//! The [`ConsoleService`] type: the console windows of debugged programs (DEBUGRUN-140 to DEBUGRUN-149), and the setting that closes them (OPTDEBUG-033).

use std::{collections::BTreeMap, io, rc::Rc, time::Duration};

use async_channel::Sender;
use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use rustide_commands::Guarded;
use rustide_debug_adapter::DebugAdapterError;
use rustide_debug_console::{ConsoleEvent, ConsoleScreen, ConsoleWindow, HOOK_SEPARATOR, HookStep, MessageToConsoleHost, STARTUP_HOOKS_VARIABLE};
use rustide_user_interface::{
    AgentPermissions, DebugProgress, DebugService, DebugStart, ExitWork, READ_PROGRAM_OUTPUT, RegistrationError, Setting, SettingsRegistry, StateRegistry,
    register_exit_work,
};
use rustide_workspace::LateEnvironment;
use serde_json::{Map, Value, json};

use crate::{
    build_options::ConsoleOpener,
    followed_console::{ConsoleProgram, FollowedConsole},
};

/// Whether the console window of a debugged program closes when the session ends (OPTDEBUG-033).
pub(crate) const CLOSE_CONSOLE: Setting<bool> = Setting {
    name: "debug.close-console-when-stopped",
    default: false,
    description: "Whether the console window of a debugged program closes as soon as debugging stops, instead of waiting until you press a key in it. The value counts that it has when debugging stops.",
};

/// How long the startup hook may stay silent once the program runs (DEBUGRUN-145).
const HOOK_LIMIT: Duration = Duration::from_secs(10);

/// How long a program gets to end when its console host has gone. When the user closes the window both end, and nothing has failed then.
const HOST_END_PATIENCE: Duration = Duration::from_secs(2);

/// The longest time that an exiting Rustide gives the windows, which takes none of it.
const EXIT_LIMIT: Duration = Duration::from_secs(1);

/// A start under the debugger that belongs to the last session.
#[derive(Debug)]
struct SessionStart {
    /// Its number.
    number: u64,
    /// The name of its project.
    name: String,
    /// What went wrong with its window, as a sentence.
    failure: Option<String>,
}

/// The console windows of the programs that are and were debugged: those of the last session, those before it while they wait for a key and the next one is not
/// open yet, and those of programs that the debugger has let go of.
///
/// A window is opened by what starts the debugger, on its thread and before the debugger, so Stop Debugging gives both up in the same way (DEBUGRUN-085).
/// What becomes of the window follows from the debugging session, which the service observes.
pub(crate) struct ConsoleService {
    /// What opens the windows, or `None` when programs get none.
    open: Option<ConsoleOpener>,
    /// The debugging session.
    debug: Entity<DebugService>,
    /// The numbers of the starts whose windows are being opened, each with what takes the window.
    opening: Vec<(u64, Task<()>)>,
    /// The starts that belong to the last session, the last one last (DEBUGRUN-152).
    of_session: Vec<SessionStart>,
    /// The open windows.
    consoles: Vec<FollowedConsole>,
    /// The subscription to the debugging session.
    _following: Subscription,
}

impl ConsoleService {
    /// Creates the service whose windows `open` opens.
    fn new(open: Option<ConsoleOpener>, context: &mut Context<'_, Self>) -> Self {
        let debug = DebugService::global(context);
        let following = context.observe(&debug, |this, _, observer_context| this.follow_session(observer_context));
        Self { open, debug, opening: Vec::new(), of_session: Vec::new(), consoles: Vec::new(), _following: following }
    }

    /// Takes note of `start`, and returns it so that it opens a window before its debugger starts when `is_console_program` says that the program needs one
    /// (DEBUGRUN-140). The variables that the program needs for that are in the second value once the debugger was started. A window of an earlier session
    /// stays until that window is open. `is_beside_others` says that the start belongs to the session of the one before it.
    pub(crate) fn prepare(
        &mut self,
        start: DebugStart,
        is_console_program: bool,
        is_beside_others: bool,
        context: &mut Context<'_, Self>,
    ) -> (DebugStart, LateEnvironment) {
        let environment = LateEnvironment::default();
        if !is_beside_others {
            self.of_session.clear();
            self.opening.clear();
        }
        self.of_session.push(SessionStart { number: start.number, name: start.name.clone(), failure: None });
        context.notify();
        let Some(open) = self.open.clone().filter(|_| is_console_program) else { return (start, environment) };
        let DebugStart { number, project, name, launch, connect } = start;
        let (opened, arriving) = async_channel::bounded(1);
        let (title, project_name) = (launch.program.clone(), name.clone());
        let taking = context.spawn(async move |service, task_context| {
            let Ok(window) = arriving.recv().await else { return };
            if service.update(task_context, |this, update_context| this.take_opened(number, project_name, window, update_context)).is_err() {
                tracing::debug!("a console window was opened after Rustide had let go of its start");
            }
        });
        self.opening.push((number, taking));
        let late_environment = LateEnvironment::clone(&environment);
        // The hook of the window would take the place of those that the launch settings name (DEBUGRUN-182).
        let own_hooks = launch.environment.get(STARTUP_HOOKS_VARIABLE).cloned();
        let connect_with_window = Box::new(move || {
            let is_wanted = open_window(&open, &title, (&late_environment, own_hooks.as_deref()), &opened);
            if is_wanted { connect() } else { Err(given_up()) }
        });
        (DebugStart { number, project, name, launch, connect: connect_with_window }, environment)
    }

    /// Lets go of the window of the start `number`, which closes at once, also when it comes only later.
    pub(crate) fn let_go(&mut self, number: u64, context: &mut Context<'_, Self>) {
        self.opening.retain(|(opening, _)| *opening != number);
        self.consoles.retain(|console| console.number != number);
        context.notify();
    }

    /// Lets go of every window.
    fn let_go_of_all(&mut self, context: &mut Context<'_, Self>) {
        self.opening.clear();
        self.consoles.clear();
        context.notify();
    }

    /// Takes the window of the start `number`, of the project called `name`, or why there is none.
    fn take_opened(&mut self, number: u64, name: String, opened: Result<ConsoleWindow, String>, context: &mut Context<'_, Self>) {
        self.opening.retain(|(opening, _)| *opening != number);
        match opened {
            Ok(window) => {
                // One of an earlier session that still waits for a key would be one more that the user has to close (DEBUGRUN-143).
                let of_session = &self.of_session;
                self.consoles.retain(|console| console.program == ConsoleProgram::Detached || of_session.iter().any(|start| start.number == console.number));
                self.follow(number, name, window, context);
                // The program can run by now, and even have ended.
                self.follow_session(context);
            }
            Err(reason) => self.tell_missing(number, &name, &reason, context),
        }
    }

    /// Follows `window`, which belongs to the start `number` of the project called `name`.
    fn follow(&mut self, number: u64, name: String, window: ConsoleWindow, context: &mut Context<'_, Self>) {
        let events = window.events.clone();
        let following = context.spawn(async move |service, task_context| {
            while let Ok(event) = events.recv().await {
                if service.update(task_context, |this, update_context| this.take_event(number, event, update_context)).is_err() {
                    return;
                }
            }
            if service.update(task_context, |this, update_context| this.take_host_end(number, update_context)).is_err() {
                tracing::debug!("a console host ended after Rustide had let go of its window");
            }
        });
        self.consoles.push(FollowedConsole {
            _following: following,
            number,
            name,
            window,
            screen: ConsoleScreen::default(),
            is_process_told: false,
            has_moved: false,
            hook_limit: None,
            program: ConsoleProgram::Followed,
        });
        context.notify();
    }

    /// Takes `event` of the window of the start `number`.
    fn take_event(&mut self, number: u64, event: ConsoleEvent, context: &mut Context<'_, Self>) {
        let Some(console) = self.consoles.iter_mut().find(|console| console.number == number) else { return };
        match event {
            ConsoleEvent::HostGreeted | ConsoleEvent::HookGreeted => {}
            ConsoleEvent::ScreenChanged(screen) => {
                console.screen = screen;
                context.notify();
            }
            ConsoleEvent::ProgramMoved => {
                console.has_moved = true;
                console.hook_limit = None;
            }
            ConsoleEvent::ProgramNotMoved { step, system_error } => self.give_up(number, &reason_not_moved(step, system_error), context),
        }
    }

    /// Takes that the host of the window of the start `number` is gone (DEBUGRUN-143). That is said when the program goes on without it.
    fn take_host_end(&mut self, number: u64, context: &mut Context<'_, Self>) {
        let Some(index) = self.consoles.iter().position(|console| console.number == number) else { return };
        let console = self.consoles.remove(index);
        context.notify();
        if console.program == ConsoleProgram::Ended {
            return;
        }
        let line = if console.has_moved {
            format!("Rustide cannot follow the console window of {} any more, because the console host has ended.", console.name)
        } else {
            line_of_missing(&console.name, "the console host has ended")
        };
        context
            .spawn(async move |service, task_context| {
                task_context.background_executor().timer(HOST_END_PATIENCE).await;
                let telling = service.update(task_context, |this, update_context| {
                    if matches!(this.debug.read(update_context).progress_of(number), Some(DebugProgress::Starting | DebugProgress::Running { .. })) {
                        this.tell(number, line, update_context);
                    }
                });
                if telling.is_err() {
                    tracing::debug!("a console host ended just before Rustide did");
                }
            })
            .detach();
    }

    /// Lets go of the window of the start `number`, whose program runs without it because of `reason`, and says so (DEBUGRUN-145).
    fn give_up(&mut self, number: u64, reason: &str, context: &mut Context<'_, Self>) {
        let Some(index) = self.consoles.iter().position(|console| console.number == number) else { return };
        let console = self.consoles.remove(index);
        // What the hook says of a program that has ended helps nobody any more.
        if console.program == ConsoleProgram::Ended {
            context.notify();
        } else {
            self.tell_missing(number, &console.name, reason, context);
        }
    }

    /// Says that the program of the start `number`, of the project called `name`, runs without a window because of `reason`.
    fn tell_missing(&mut self, number: u64, name: &str, reason: &str, context: &mut Context<'_, Self>) {
        self.tell(number, line_of_missing(name, reason), context);
    }

    /// Writes `line` about the window of the start `number` to the output, and keeps it for the state.
    fn tell(&mut self, number: u64, line: String, context: &mut Context<'_, Self>) {
        self.debug.read(context).write_warning(line.clone());
        if let Some(start) = self.of_session.iter_mut().find(|start| start.number == number) {
            start.failure = Some(line);
        }
        context.notify();
    }

    /// Does with the windows what follows from how far the session is.
    fn follow_session(&mut self, context: &mut Context<'_, Self>) {
        let debug = self.debug.read(context);
        let is_given_up = |number| matches!(debug.progress_of(number), Some(DebugProgress::NotStarted { .. }) | None);
        self.opening.retain(|(number, _)| !is_given_up(*number));
        let running = self.consoles.iter().filter(|console| console.program == ConsoleProgram::Followed);
        let news: Vec<(u64, Option<DebugProgress>)> = running.map(|console| (console.number, debug.progress_of(console.number))).collect();
        for (number, progress) in news {
            match progress {
                Some(DebugProgress::Starting) => {}
                Some(DebugProgress::Running { process_id }) => {
                    self.tell_process(number, process_id);
                    self.wait_for_hook(number, context);
                }
                Some(DebugProgress::Ended { process_id, exit_code }) => {
                    self.tell_process(number, process_id);
                    self.end(number, exit_code, context);
                }
                Some(DebugProgress::Detached { process_id }) => {
                    self.tell_process(number, process_id);
                    if let Some(console) = self.consoles.iter_mut().find(|console| console.number == number) {
                        console.program = ConsoleProgram::Detached;
                        console.hook_limit = None;
                    }
                }
                Some(DebugProgress::NotStarted { .. }) | None => self.let_go(number, context),
            }
        }
    }

    /// Tells the window of the start `number` the process of its program, once the debugger has told it, so that the window can name it at the end.
    fn tell_process(&mut self, number: u64, process_id: Option<u32>) {
        let console = self.consoles.iter_mut().find(|console| console.number == number && !console.is_process_told);
        let (Some(followed), Some(process_id)) = (console, process_id) else { return };
        followed.is_process_told = true;
        if followed.window.messages.try_send(MessageToConsoleHost::Running { process_id }).is_err() {
            tracing::debug!("the console host was gone before it heard of its program");
        }
    }

    /// Gives the startup hook in the program of the start `number`, which runs, its time, unless that has begun already.
    fn wait_for_hook(&mut self, number: u64, context: &Context<'_, Self>) {
        let is_waited_for = |console: &&mut FollowedConsole| console.number == number && !console.has_moved && console.hook_limit.is_none();
        let Some(console) = self.consoles.iter_mut().find(is_waited_for) else { return };
        console.hook_limit = Some(context.spawn(async move |service, task_context| {
            task_context.background_executor().timer(HOOK_LIMIT).await;
            let giving_up = service.update(task_context, |this, update_context| {
                this.give_up(number, "the startup hook in the program did not answer in time", update_context);
            });
            if giving_up.is_err() {
                tracing::debug!("a startup hook was waited for until Rustide ended");
            }
        }));
    }

    /// Tells the window of the start `number` that its program has ended, with `exit_code` if one is known (DEBUGRUN-142).
    fn end(&mut self, number: u64, exit_code: Option<i64>, context: &mut Context<'_, Self>) {
        let closes = SettingsRegistry::get(context, &CLOSE_CONSOLE);
        let Some(console) = self.consoles.iter_mut().find(|console| console.number == number) else { return };
        console.program = ConsoleProgram::Ended;
        console.hook_limit = None;
        if console.window.messages.try_send(MessageToConsoleHost::Ended { exit_code, closes }).is_err() {
            tracing::debug!("the console host was gone before its program had ended");
        }
        if closes {
            self.let_go(number, context);
        }
        context.notify();
    }

    /// Returns the state `debug.console` for whoever reads it now: what is told of the last start, and of a session of several programs also what is told of
    /// each (DEBUGRUN-149).
    fn state(&self, app: &App) -> Value {
        let mut state = self.of_session.last().map_or_else(closed_window, |start| self.window_state(start, app));
        if self.of_session.len() > 1 {
            let programs = self.of_session.iter().map(|start| {
                let mut told = self.window_state(start, app);
                told.insert("startNumber".to_owned(), json!(start.number));
                told.insert("name".to_owned(), json!(start.name));
                Value::Object(told)
            });
            state.insert("programs".to_owned(), programs.collect());
        }
        Value::Object(state)
    }

    /// Returns what is told of the window of `start` to whoever reads it now.
    fn window_state(&self, start: &SessionStart, app: &App) -> Map<String, Value> {
        let Some(console) = self.consoles.iter().find(|console| console.number == start.number) else {
            let mut state = closed_window();
            state.extend(start.failure.as_ref().map(|reason| ("reason".to_owned(), json!(reason))));
            return state;
        };
        let (name, value) = match AgentPermissions::read(app, &Guarded::new(console.screen.lines(), Some(&READ_PROGRAM_OUTPUT))) {
            Ok(lines) => ("lines", json!(lines)),
            Err(withheld) => ("withheld", json!(withheld)),
        };
        let mut state = Map::new();
        state.insert("isOpen".to_owned(), json!(true));
        state.insert("startNumber".to_owned(), json!(console.number));
        state.insert("hasProgramEnded".to_owned(), json!(console.program == ConsoleProgram::Ended));
        state.insert(name.to_owned(), value);
        state
    }
}

/// Returns what is told of a program without a window.
fn closed_window() -> Map<String, Value> {
    Map::from_iter([("isOpen".to_owned(), json!(false))])
}

/// Opens a window called `title` with `open`, puts the variables of its program into `environment`, where the hook of the window comes before `own_hooks`,
/// those that the program has already, hands the window to the service through `opened`, and returns whether the debugger is still wanted. This is called on
/// the thread that starts the debugger. A window that nobody wants any more is dropped here.
fn open_window(
    open: &ConsoleOpener,
    title: &str,
    (environment, own_hooks): (&LateEnvironment, Option<&str>),
    opened: &Sender<Result<ConsoleWindow, String>>,
) -> bool {
    let window = open(title);
    if let Ok(console) = &window
        && environment.set(with_own_hooks(console.environment.clone(), own_hooks)).is_err()
    {
        tracing::warn!("the variables of a console window were there already");
    }
    opened.send_blocking(window).is_ok()
}

/// Returns `environment`, the variables of a window, with `own_hooks` behind the startup hook of the window.
fn with_own_hooks(environment: BTreeMap<String, String>, own_hooks: Option<&str>) -> BTreeMap<String, String> {
    let mut environment = environment;
    if let Some(own_hooks) = own_hooks.filter(|hooks| !hooks.is_empty())
        && let Some(hooks) = environment.get_mut(STARTUP_HOOKS_VARIABLE)
    {
        hooks.push(HOOK_SEPARATOR);
        hooks.push_str(own_hooks);
    }
    environment
}

/// Returns why no debugger starts for a start that was given up while its window was opened. Nobody reads it, because the session has ended by then.
fn given_up() -> DebugAdapterError {
    DebugAdapterError::StartFailed { reason: "the start was given up".to_owned() }
}

/// Returns the line that says that the program of the project `name` runs without a window because of `reason`.
fn line_of_missing(name: &str, reason: &str) -> String {
    format!("{name} runs without a console window, because {}.", reason.trim_end_matches('.'))
}

/// Returns why the startup hook could not move the program, which was at `step` when the operating system said `system_error`.
fn reason_not_moved(step: HookStep, system_error: Option<u32>) -> String {
    let failed = match step {
        HookStep::LeaveConsole => "the program could not leave the console that it was started in",
        HookStep::JoinConsole => "the program could not join the console of the window",
        HookStep::OpenStreams => "the input and the output of the window could not be opened",
        HookStep::Other => "the startup hook failed in the program",
    };
    system_error.map_or_else(|| failed.to_owned(), |code| format!("{failed}: {}", io::Error::from_raw_os_error(code.cast_signed())))
}

/// Adds the console windows of debugged programs to `app`, which `open` opens: the state `debug.console`, and, where the system has such windows, the setting
/// that closes them. Every window closes when Rustide exits (DEBUGRUN-143).
///
/// # Errors
///
/// Returns a [`RegistrationError`] when the setting, the state or the work of the exit is registered already.
pub(crate) fn register_consoles(app: &mut App, open: Option<ConsoleOpener>) -> Result<Entity<ConsoleService>, RegistrationError> {
    if cfg!(windows) {
        SettingsRegistry::register(app, &CLOSE_CONSOLE).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    }
    let service = app.new(|context| ConsoleService::new(open, context));
    let (told, ended) = (service.clone(), service.clone());
    StateRegistry::register(
        app,
        "debug.console",
        "The console window of the program that was started last under the debugger: whether it is open. While it is: the number of its start in debug.starts, whether the program has ended, so that the window waits for a key, and the lines that it shows, which hold what the program writes and what the user types: while they are kept from AI agents, withheld says so instead and names the permission that the user can switch on. While it is not, although the program should have one: the reason. After a start of several programs, programs has the same for each of them, with the number of its start and the name of its project. Nobody but the user can type into the window; there is no command for it.",
        Rc::new(move |reader_app| told.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let finish = Rc::new(move |finish_app: &mut App| {
        ended.update(finish_app, ConsoleService::let_go_of_all);
        Task::ready(Ok(()))
    });
    register_exit_work(app, ExitWork { name: "Console windows", limit: EXIT_LIMIT, finish })?;
    Ok(service)
}

#[cfg(test)]
#[path = "../tests/unit/console_service.rs"]
mod tests;
