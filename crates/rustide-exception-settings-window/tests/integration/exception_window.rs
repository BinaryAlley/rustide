//! Integration tests for the window at an exception: what it says, its commands, its state and its setting (DEBUGRUN-060 to DEBUGRUN-062, DEBUGRUN-125 to
//! DEBUGRUN-128, OPTDEBUG-031), with a debugger that the tests play. Where it stands in the text is tested with the text editor.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, Context, IntoElement, Modifiers, MouseButton, ParentElement as _, Render, VisualTestContext, Window, div, point, px};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::{
    LaunchRequest,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_user_interface::{CommandDispatcher, DebugService, DebugStart, MarkNote, READ_PROGRAM_OUTPUT, StateRegistry, fixtures::expect_other_threads};
use serde_json::{Value, json};

use crate::exception_settings_shell::{ExceptionShell, click};

/// How long a test waits for the fake debugger, which answers on a thread of its own. It only guards against a test hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The type that the program of these tests throws.
const CART: &str = "Shop.App.CartException";

/// The commands that need the window to be open, with their arguments.
const FOR_THE_OPEN_WINDOW: [(&str, &[(&str, &str)]); 5] = [
    ("exception-window.close", &[]),
    ("exception-window.toggle-pin", &[]),
    ("exception-window.show-part", &[("part", "1")]),
    ("exception-window.set-size", &[("width", "600"), ("height", "300")]),
    ("exception-window.toggle-settings", &[]),
];

/// The commands that tell something of the program.
const TELLING: [&str; 5] = [
    "exception-window.show-part",
    "exception-window.copy-details",
    "exception-window.view-details",
    "exception-window.toggle-settings",
    "exception-window.toggle-break-when-thrown",
];

/// Returns what the debugger tells of an exception of the type `full_type_name` with the text `message`, at which it paused because of `break_mode`.
fn exception(break_mode: &str, full_type_name: &str, message: &str) -> Value {
    json!({
        "breakMode": break_mode, "description": "An exception", "exceptionId": "CLR/exception",
        "details": {
            "evaluateName": "$exception", "formattedDescription": "", "fullTypeName": full_type_name, "message": message,
            "source": "Shop.App", "stackTrace": "   at Shop.App.Program.Main()", "typeName": ""
        },
    })
}

/// The shell with a program that is debugged.
struct ThrowingShell {
    /// The shell.
    shell: ExceptionShell,
    /// The debugger.
    adapter: FakeDebugAdapter,
    /// The program.
    program: FakeDebuggedProgram,
}

impl ThrowingShell {
    /// Sets up the shell with a program that runs.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    fn running() -> Result<Self, String> {
        let shell = ExceptionShell::new()?;
        expect_other_threads(&shell.context);
        let adapter = FakeDebugAdapter::answering();
        let launch = LaunchRequest {
            program: "Shop.App.dll".to_owned(),
            arguments: Vec::new(),
            working_directory: "shop".to_owned(),
            environment: BTreeMap::new(),
            should_stop_at_entry: false,
            is_limited_to_user_code: true,
            should_step_over_properties: true,
        };
        let start = DebugStart { number: 1, project: PathBuf::from("Shop.csproj"), name: "Shop".to_owned(), launch, connect: Box::new(adapter.connector()) };
        let begun = shell.context.update(|app| DebugService::global(app).update(app, |service, context| service.begin(start, context)));
        begun.map_err(|error| error.to_string())?;
        let program = adapter.next_program().ok_or("the debugger was not started")?;
        let throwing = Self { shell, adapter, program };
        let runs = throwing.wait_until(|waiting| waiting.read("debug.session").get("state") == Some(&json!("running")));
        if runs { Ok(throwing) } else { Err("the program does not run".to_owned()) }
    }

    /// Sets up the shell with a program that is paused at `thrown`.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    fn paused_at(thrown: Value) -> Result<Self, String> {
        let throwing = Self::running()?;
        throwing.pause_at(thrown)?;
        Ok(throwing)
    }

    /// Pauses the program at `thrown` and waits until the state tells it.
    ///
    /// # Errors
    ///
    /// Returns that it does not.
    fn pause_at(&self, thrown: Value) -> Result<(), String> {
        self.adapter.set_exception(thrown);
        self.program.pause("exception");
        if self.wait_until(|waiting| waiting.state().get("heading").is_some()) { Ok(()) } else { Err("the exception is not told".to_owned()) }
    }

    /// Lets the application work until `is_met` holds, and returns whether that happened in time.
    fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        while Instant::now() < deadline {
            self.shell.context.run_until_parked();
            if is_met(self) {
                return true;
            }
            thread::park_timeout(Duration::from_millis(5));
        }
        false
    }

    /// Lets the program run on.
    fn resume(&self) -> bool {
        let resumed = self.shell.context.update(|app| DebugService::global(app).update(app, DebugService::resume));
        resumed.is_ok() && self.wait_until(|waiting| waiting.read("debug.session").get("state") == Some(&json!("running")))
    }

    /// Returns the state `state`.
    fn read(&self, state: &str) -> Value {
        self.shell.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the state of the window.
    fn state(&self) -> Value {
        self.read("debug.exception")
    }

    /// Returns the fields `fields` of the state of the window, null for those that are not there.
    fn fields<const COUNT: usize>(&self, fields: [&str; COUNT]) -> [Value; COUNT] {
        let state = self.state();
        fields.map(|field| state.get(field).cloned().unwrap_or_default())
    }

    /// Does `work` for an agent that has the permission Read Program Output when `is_permitted` says so.
    fn as_agent<Output>(&self, is_permitted: bool, work: impl FnOnce(&mut App) -> Output) -> Output {
        let names_on = if is_permitted { BTreeSet::from([READ_PROGRAM_OUTPUT.name]) } else { BTreeSet::new() };
        let done = self.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, work));
        self.shell.context.run_until_parked();
        done
    }

    /// Returns the text on the clipboard.
    fn clipboard(&self) -> String {
        self.shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
    }

    /// Returns the note of the pause.
    fn note(&self) -> Option<MarkNote> {
        self.shell.context.update(|app| DebugService::global(app).read(app).pause_note().cloned())
    }
}

/// Covers DEBUGRUN-060, DEBUGRUN-061 and DEBUGRUN-128: at a pause at an exception the window opens by itself with the heading, the type and the message, the
/// pause gets the red mark for it, and nothing of either is left when the program runs on. A pause of another kind has neither.
#[test]
fn pause_at_an_exception_when_the_debugger_tells_it_should_open_the_window_until_the_program_runs_on() {
    // Arrange
    let throwing = ThrowingShell::running().expect("the program runs");
    throwing.program.pause("breakpoint");
    let is_paused = throwing.wait_until(|waiting| waiting.read("debug.session").get("state") == Some(&json!("paused")));
    let at_breakpoint = (throwing.state(), throwing.note().is_some(), throwing.shell.is_enabled("exception-window.show"));
    let runs = throwing.resume();

    // Act
    throwing.pause_at(exception("unhandled", CART, "the cart is empty")).expect("the exception is told");
    let state = throwing.state();
    let note = throwing.note().expect("the pause has a note");
    let runs_on = throwing.resume();

    // Assert
    assert_eq!((is_paused, at_breakpoint, runs, runs_on), (true, (json!({}), false, false), true, true));
    let expected = json!({
        "isWindowOpen": true, "isPinned": false, "areSettingsOpen": false, "heading": "Exception Unhandled", "type": CART,
        "text": "Shop.App.CartException: 'the cart is empty'", "part": 1, "partCount": 1, "module": "Shop.App", "breaksWhenThrown": false
    });
    assert_eq!(state, expected);
    assert_eq!((note.icon, note.command.as_str(), note.popup.is_some()), ("error", "exception-window.show", true));
    assert_eq!((throwing.state(), throwing.note(), throwing.shell.is_enabled("exception-window.show")), (json!({}), None, false));
    assert!(!throwing.shell.status().contains("cart"), "{}", throwing.shell.status());
}

/// Covers DEBUGRUN-061 and DEBUGRUN-127: closing leaves the mark, which opens the window again; a pin and the unfolded part hold for one pause, and a size
/// until Rustide ends.
#[test]
fn commands_when_the_window_is_closed_pinned_and_sized_should_keep_only_the_size_for_the_next_pause() {
    // Arrange
    let throwing = ThrowingShell::paused_at(exception("unhandled", CART, "empty")).expect("the exception is told");
    let look = || throwing.fields(["isWindowOpen", "isPinned", "areSettingsOpen", "size"]);
    let pinned = || throwing.note().and_then(|note| note.popup).map(|popup| popup.is_pinned);
    let run = |id, pairs: &[(&str, &str)]| throwing.shell.run(id, pairs);

    // Act
    let outcomes = [
        run("exception-window.toggle-pin", &[]),
        run("exception-window.toggle-settings", &[]),
        run("exception-window.set-size", &[("width", "600"), ("height", "300.5")]),
    ];
    let changed = (look(), pinned());
    let closing = run("exception-window.close", &[]);
    let closed = (look()[0].clone(), pinned());
    let refused = FOR_THE_OPEN_WINDOW.map(|(id, pairs)| throwing.shell.refusal(id, pairs));
    let showing = run("exception-window.show", &[]);
    let shown = look()[0].clone();
    let runs = throwing.resume();
    throwing.pause_at(exception("unhandled", CART, "empty")).expect("the exception is told");

    // Assert
    let size = json!({"width": 600.0, "height": 300.5});
    assert_eq!(outcomes, [const { CommandOutcome::Completed }; 3]);
    assert_eq!(changed, ([json!(true), json!(true), json!(true), size.clone()], Some(true)));
    assert_eq!((closing, closed), (CommandOutcome::Completed, (json!(false), None)));
    assert!(refused.iter().all(|message| message.contains("not open")), "{refused:?}");
    assert_eq!((showing, shown, runs), (CommandOutcome::Completed, json!(true), true));
    assert_eq!(look(), [json!(true), json!(false), json!(false), size]);
}

/// Covers DEBUGRUN-127: a size that is none is refused, and one that is too small becomes the smallest (THEMEDARK-760).
#[test]
fn set_size_when_the_size_is_too_small_or_none_should_take_the_smallest_or_refuse() {
    // Arrange
    let throwing = ThrowingShell::paused_at(exception("unhandled", CART, "empty")).expect("the exception is told");

    // Act
    let refusals = [("NaN", "100"), ("wide", "100"), ("300", "inf"), ("300", "-1")]
        .map(|(width, height)| throwing.shell.refusal("exception-window.set-size", &[("width", width), ("height", height)]));
    let missing = throwing.shell.refusal("exception-window.set-size", &[("width", "300")]);
    let untouched = throwing.fields(["size"]);
    throwing.shell.run("exception-window.set-size", &[("width", "1"), ("height", "1")]);
    let [size] = throwing.fields(["size"]);

    // Assert
    assert!(refusals.iter().all(|message| message.contains("pixels")), "{refusals:?}");
    assert!(missing.contains("height"), "{missing}");
    assert_eq!(untouched, [Value::Null]);
    assert!(["width", "height"].iter().all(|side| size.get(side).and_then(Value::as_f64).is_some_and(|length| length > 1.0)), "{size}");
}

/// Covers DEBUGRUN-125 and DEBUGRUN-127: all of a long text can be read in parts, and Copy Details copies all of it, whatever part is shown.
#[test]
fn show_part_when_the_text_is_long_should_show_it_and_copy_details_should_copy_everything() {
    // Arrange
    let message = "0123456789".repeat(1_000);
    let throwing = ThrowingShell::paused_at(exception("unhandled", CART, &message)).expect("the exception is told");
    let [count] = throwing.fields(["partCount"]);
    let read_part = |part: u64| {
        let outcome = throwing.shell.run("exception-window.show-part", &[("part", &part.to_string())]);
        let [text, shown] = throwing.fields(["text", "part"]);
        (outcome == CommandOutcome::Completed && shown == json!(part)).then(|| text.as_str().map(ToOwned::to_owned)).flatten()
    };

    // Act
    let all: Option<String> = (1..=count.as_u64().unwrap_or_default()).map(read_part).collect();
    let refusals = ["0", "9", "last"].map(|part| throwing.shell.refusal("exception-window.show-part", &[("part", part)]));
    throwing.shell.run("exception-window.close", &[]);
    let copying = throwing.shell.run("exception-window.copy-details", &[]);

    // Assert
    let expected = format!("{CART}: '{message}'");
    assert_eq!((count, all.as_deref()), (json!(3), Some(expected.as_str())));
    assert!(refusals.iter().all(|refusal| refusal.contains("1 to 3")), "{refusals:?}");
    assert_eq!(copying, CommandOutcome::Completed);
    let copied = throwing.clipboard();
    assert!(copied.contains(&expected) && copied.contains("Shop.App.Program.Main()"), "{} characters", copied.len());
}

/// Covers DEBUGRUN-125: when the debugger does not tell the exception, the window opens all the same and says why, with what it said of the pause. It has no
/// check box then.
#[test]
fn pause_at_an_exception_when_the_debugger_refuses_to_tell_it_should_say_so_in_the_window() {
    // Arrange
    let throwing = ThrowingShell::running().expect("the program runs");

    // Act
    throwing.program.pause_saying("exception", "Exception thrown: 'Shop.App.CartException'");
    let is_told = throwing.wait_until(|waiting| waiting.state().get("reason").is_some());
    let [is_open, reason, text, kind, settings] = throwing.fields(["isWindowOpen", "reason", "text", "type", "areSettingsOpen"]);
    let toggling = throwing.shell.refusal("exception-window.toggle-break-when-thrown", &[]);

    // Assert
    assert_eq!((is_told, is_open, kind, settings), (true, json!(true), Value::Null, Value::Null));
    assert!(reason.as_str().is_some_and(|words| words.starts_with("The debugger did not tell the exception")), "{reason}");
    assert!(text.as_str().is_some_and(|words| words.ends_with("\nException thrown: 'Shop.App.CartException'")), "{text}");
    assert!(toggling.contains("did not tell"), "{toggling}");
}

/// Covers OPTDEBUG-031: with the option off the window does not open by itself, but the mark is there and opens it; a change counts from the next pause on.
#[test]
fn setting_when_it_is_off_should_leave_the_window_closed_until_the_mark_is_clicked() {
    // Arrange
    let throwing = ThrowingShell::paused_at(exception("unhandled", CART, "empty")).expect("the exception is told");
    let look = || (throwing.fields(["isWindowOpen"]), throwing.note().map(|note| note.popup.is_some()));

    // Act
    throwing.shell.choose_setting("debug.show-exception-window", json!(false));
    let in_this_pause = look();
    let runs = throwing.resume();
    throwing.pause_at(exception("unhandled", CART, "empty")).expect("the exception is told");
    let in_the_next = look();
    throwing.shell.run("exception-window.show", &[]);

    // Assert
    assert_eq!((in_this_pause, runs), (([json!(true)], Some(true)), true));
    assert_eq!(in_the_next, ([json!(false)], Some(false)));
    assert_eq!(look(), ([json!(true)], Some(true)));
}

/// Covers DEBUGRUN-062: the part with the settings is open when the program paused because the type is checked, and its box is that of the type in Exception
/// Settings: turned here it is turned there, and the other way round.
#[test]
fn toggle_break_when_the_type_is_listed_should_turn_its_box_in_exception_settings() {
    // Arrange
    let throwing = ThrowingShell::running().expect("the program runs");
    let listed = "System.FormatException";
    throwing.shell.run("debug.set-exception-break", &[("type", listed), ("on", "true")]);
    throwing.pause_at(exception("always", listed, "no number")).expect("the exception is told");
    let look = || throwing.fields(["heading", "areSettingsOpen", "breaksWhenThrown"]);

    // Act
    let at_first = look();
    let toggling = throwing.shell.run("exception-window.toggle-break-when-thrown", &[]);
    let (off, types_off) = (look(), throwing.shell.types_with("breaks"));
    throwing.shell.run("debug.set-exception-break", &[("type", listed), ("on", "true")]);
    let on_again = look();

    // Assert
    assert_eq!(at_first, [json!("Exception Thrown"), json!(true), json!(true)]);
    assert_eq!((toggling, off[2].clone(), types_off), (CommandOutcome::Completed, json!(false), Vec::new()));
    assert_eq!(on_again, at_first);
}

/// Covers DEBUGRUN-062: for a type that is not in the list the box is that of all such types. Switched on, it adds the type. While all such types are checked,
/// it cannot be switched off here. A type that no list can have is refused, and no message names it.
#[test]
fn toggle_break_when_the_type_is_not_listed_should_add_it_or_say_why_not() {
    // Arrange
    let throwing = ThrowingShell::paused_at(exception("unhandled", CART, "empty")).expect("the exception is told");
    let breaks = || throwing.fields(["breaksWhenThrown"]);
    let toggle = "exception-window.toggle-break-when-thrown";

    // Act
    let at_first = breaks();
    throwing.shell.run("debug.set-exception-break", &[("type", "*"), ("on", "true")]);
    let with_others = breaks();
    let refusal = throwing.shell.refusal(toggle, &[]);
    let still_checked = throwing.shell.types_with("breaks");
    throwing.shell.run("debug.set-exception-break", &[("type", "*"), ("on", "false")]);
    let adding = throwing.shell.run(toggle, &[]);
    let (added, checked) = (throwing.shell.types_with("isAdded"), throwing.shell.types_with("breaks"));
    let after_adding = breaks();
    let runs = throwing.resume();
    throwing.pause_at(exception("unhandled", "Shop.App.Cart<int>", "empty")).expect("the exception is told");
    let unlisted = throwing.shell.refusal(toggle, &[]);

    // Assert
    assert_eq!((at_first, with_others), ([json!(false)], [json!(true)]));
    assert!(refusal.contains("Exception Settings") && !refusal.contains(CART), "{refusal}");
    assert_eq!(still_checked, ["*"]);
    assert_eq!((adding, added, checked), (CommandOutcome::Completed, vec![CART.to_owned()], vec![CART.to_owned()]));
    assert_eq!((after_adding, runs), ([json!(true)], true));
    assert!(!unlisted.is_empty() && !unlisted.contains("Cart"), "{unlisted}");
}

/// Covers DEBUGRUN-061, DEBUGRUN-062 and DEBUGRUN-127: what is not implemented says so, without a pause at an exception no command is enabled, and exactly
/// those that tell something of the program need a permission.
#[test]
fn commands_when_they_are_not_implemented_or_nothing_was_thrown_should_say_so() {
    // Arrange
    let throwing = ThrowingShell::running().expect("the program runs");
    let commands: Vec<Command> = throwing.shell.context.read(CommandDispatcher::commands);
    let all: Vec<Command> = commands.into_iter().filter(|command| command.id.as_str().starts_with("exception-window.")).collect();
    let is_any_enabled = || all.iter().any(|command| throwing.shell.is_enabled(command.id.as_str()));
    let mut needing: Vec<&str> = all.iter().filter(|command| command.agent_access != AgentAccess::Harmless).map(|command| command.id.as_str()).collect();
    needing.sort_unstable();

    // Act
    let while_running = is_any_enabled();
    throwing.pause_at(exception("unhandled", CART, "empty")).expect("the exception is told");
    let planned = ["exception-window.view-details", "exception-window.toggle-module"];
    let implemented = planned.map(|id| throwing.shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id))));

    let while_paused = all.iter().all(|command| throwing.shell.is_enabled(command.id.as_str()) || planned.contains(&command.id.as_str()));

    // Assert
    let mut telling = TELLING;
    telling.sort_unstable();
    assert_eq!((all.len(), needing.as_slice()), (10, telling.as_slice()));
    assert_eq!((while_running, while_paused), (false, true));
    assert_eq!(implemented, [false, false]);
}

/// Covers DEBUGRUN-127 and DEBUGRUN-128: an agent without Read Program Output gets neither the type nor the message nor anything that hints at them, and the
/// commands that tell something of them refuse and change nothing. With the permission it gets what a person sees.
#[test]
fn state_when_an_agent_reads_it_should_withhold_what_the_program_holds_without_the_permission() {
    // Arrange
    let throwing = ThrowingShell::paused_at(exception("always", CART, "the secret")).expect("the exception is told");
    let of_person = throwing.state();
    let read = |app: &mut App| StateRegistry::read(app, "debug.exception").unwrap_or_default();

    // Act
    let withheld = throwing.as_agent(false, read);
    let permitted = throwing.as_agent(true, read);
    let refused =
        TELLING.map(|id| throwing.as_agent(false, |app| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default().with("part", "7"), app)));
    let hiding = throwing.as_agent(false, |app| CommandDispatcher::run(CommandId::new("exception-window.close"), &CommandArguments::default(), app));

    // Assert
    let mut fields: Vec<String> = withheld.as_object().map_or_default(|state| state.keys().cloned().collect());
    fields.sort_unstable();
    assert_eq!(fields, ["isPinned", "isWindowOpen", "withheld"]);
    assert_eq!(permitted, of_person);
    for (id, outcome) in TELLING.iter().zip(&refused) {
        assert!(matches!(outcome, CommandOutcome::Failed { message } if message.contains(READ_PROGRAM_OUTPUT.name)), "{id}: {outcome:?}");
    }
    assert_eq!((throwing.clipboard(), throwing.shell.types_with("isAdded")), (String::new(), Vec::new()));
    assert_eq!(hiding, CommandOutcome::Completed);
}

/// Draws the window of the note of the pause, as the text editor does.
struct NoteHost;

impl Render for NoteHost {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let debug = DebugService::global(context);
        let view = debug.read(context).pause_note().and_then(|note| note.popup.as_ref()).map(|popup| popup.view.clone());
        div().children(view)
    }
}

/// Opens a window that draws that of the exception.
fn open_host(throwing: &mut ThrowingShell) -> VisualTestContext {
    let (_, window) = throwing.shell.context.add_window_view(|_, context| {
        let debug = DebugService::global(context);
        context.observe(&debug, |_, _, observer_context| observer_context.notify()).detach();
        NoteHost
    });
    window.run_until_parked();
    window.clone()
}

/// Covers DEBUGRUN-061, DEBUGRUN-062 and DEBUGRUN-125: the buttons, the links and the boxes of the window run their commands, and the part with the settings
/// shows its boxes only while it is unfolded.
#[test]
fn window_when_its_parts_are_clicked_should_run_their_commands() {
    // Arrange
    let mut throwing = ThrowingShell::paused_at(exception("unhandled", CART, &"many words ".repeat(1_000))).expect("the exception is told");
    let mut window = open_host(&mut throwing);

    // Act
    let folded = window.debug_bounds("exception-window.toggle-break-when-thrown-box").is_some();
    click(&mut window, "exception-window.toggle-settings-link");
    let unfolded = window.debug_bounds("exception-window.toggle-module-box").is_some();
    click(&mut window, "exception-window.toggle-break-when-thrown-box");
    click(&mut window, "exception-window-next-part");
    let changed = throwing.fields(["areSettingsOpen", "breaksWhenThrown", "part"]);
    click(&mut window, "exception-window-previous-part");
    let back = throwing.fields(["part"]);
    click(&mut window, "exception-window.copy-details-link");
    let copied = throwing.clipboard();
    click(&mut window, "exception-window.toggle-pin-button");
    let pinned = throwing.fields(["isPinned"]);
    click(&mut window, "exception-window.close-button");

    // Assert
    assert_eq!((folded, unfolded), (false, true));
    assert_eq!((changed, back), ([json!(true), json!(true), json!(2)], [json!(1)]));
    assert!(copied.starts_with(CART), "{} characters", copied.len());
    assert_eq!((pinned, throwing.fields(["isWindowOpen"])), ([json!(true)], [json!(false)]));
    assert!(window.debug_bounds("exception-window").is_none());
}

/// Covers DEBUGRUN-061: dragging the corner changes the size of the window, which is drawn in that size and keeps it.
#[test]
fn window_when_its_corner_is_dragged_should_take_the_new_size() {
    // Arrange
    let mut throwing = ThrowingShell::paused_at(exception("unhandled", CART, "empty")).expect("the exception is told");
    let mut window = open_host(&mut throwing);
    let before = window.debug_bounds("exception-window").expect("the window is drawn");
    let corner = window.debug_bounds("exception-window-corner").expect("the corner is drawn").center();

    // Act
    window.simulate_mouse_down(corner, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_move(corner + point(px(50.0), px(70.0)), MouseButton::Left, Modifiers::none());
    window.simulate_mouse_up(corner + point(px(50.0), px(70.0)), MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(corner, None, Modifiers::none());
    window.run_until_parked();
    let after = window.debug_bounds("exception-window").expect("the window is drawn");

    // Assert
    assert_eq!((after.size.width - before.size.width, after.size.height - before.size.height), (px(50.0), px(70.0)));
    assert_eq!(after.origin, before.origin);
}
