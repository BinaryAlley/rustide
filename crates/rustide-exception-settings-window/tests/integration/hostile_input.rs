//! Hostile-input tests for the window at an exception ([`rustide_exception_settings_window::register_exception_settings_window`]): what a debugger tells of an
//! exception that no well-behaved program throws (specs/debugger/running-and-stepping.md, DEBUGRUN-026, DEBUGRUN-061, DEBUGRUN-083, DEBUGRUN-125, DEBUGRUN-127
//! and DEBUGRUN-128), written from the specification by a session that knows no implementation.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::{Context, IntoElement, ParentElement as _, Pixels, Render, Size, Window, div};
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::{
    LaunchRequest,
    fixtures::{FakeAdapterProcess, FakeDebugAdapter, FakeDebuggedProgram, ReceivedMessage},
};
use rustide_user_interface::{DebugService, DebugStart, StateRegistry, fixtures::expect_other_threads};
use serde_json::{Value, json};

use crate::exception_settings_shell::{ExceptionShell, text_in};

/// How long a test waits for the fake debugger, which answers on a thread of its own. It only guards against a test hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The most characters that a part of the text has, and one line of a debugger (DEBUGRUN-083, DEBUGRUN-125).
const PART_LENGTH: usize = 4_096;

/// The most bytes that the state of the window may have as JSON, whatever was thrown: a part of the text, and the few lines beside it.
const STATE_LIMIT: usize = 32 * 1_024;

/// The command that copies everything.
const COPY: &str = "exception-window.copy-details";

/// The command that shows a part of the text.
const SHOW_PART: &str = "exception-window.show-part";

/// The marks that change the direction of a text.
const DIRECTION_MARKS: [char; 12] =
    ['\u{61c}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}'];

/// Characters that nothing may show: control characters other than line breaks, and every mark of direction.
const UNSEEN: &str =
    "\0\u{7}\u{8}\t\u{b}\u{c}\u{1b}[31m\u{7f}\u{85}\u{9b}\u{61c}\u{200e}\u{200f}\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\u{2066}\u{2067}\u{2068}\u{2069}";

/// Returns the details of an exception as the protocol writes them, with the inner exceptions `inner`.
fn details(full_type_name: &str, message: &str, module: &str, stack_trace: &str, inner: &[Value]) -> Value {
    json!({
        "evaluateName": "$exception", "formattedDescription": "", "fullTypeName": full_type_name, "message": message, "source": module,
        "stackTrace": stack_trace, "typeName": "", "innerException": inner
    })
}

/// Returns an exception that nothing handles as the protocol writes it, with `details`.
fn unhandled(details: &Value) -> Value {
    json!({"breakMode": "unhandled", "description": "", "exceptionId": "CLR/exception", "details": details})
}

/// Returns an exception that nothing handles with `count` inner ones side by side, as one that gathers those of several tasks has them.
fn gathering(count: usize) -> Value {
    let inner: Vec<Value> = (1..=count).map(|number| details(&format!("Shop.Inner{number}"), &format!("m{number}"), "Shop.App", "", &[])).collect();
    unhandled(&details("Shop.Outer", "many", "Shop.App", "", &inner))
}

/// Returns the text of an exception as the protocol writes it with `depth` inner exceptions, each inside the one before. The text is put together by hand,
/// because a value of that depth cannot be written or dropped on the stack of a thread.
fn nested(depth: usize) -> String {
    let beginning = |level: usize| {
        format!(
            r#"{{"evaluateName":"$exception","formattedDescription":"","fullTypeName":"Nest.Level{level}","message":"m{level}","source":"Nest","stackTrace":"","typeName":""#
        )
    };
    let mut body = format!(r#"{{"breakMode":"unhandled","description":"","exceptionId":"CLR/Nest.Level0","details":{}""#, beginning(0));
    for level in 1..=depth {
        body.push_str(r#","innerException":["#);
        body.push_str(&beginning(level));
        body.push('"');
    }
    body.push_str(&"}]".repeat(depth));
    body.push_str("}}");
    body
}

/// Returns the first of the characters in `text` that may not be shown: a mark of direction, or a control character that is no line break.
fn first_unseen(text: &str) -> Option<char> {
    text.chars().find(|character| DIRECTION_MARKS.contains(character) || (character.is_control() && !['\r', '\n'].contains(character)))
}

/// The shell with a program that is debugged.
struct HostileShell {
    /// The shell.
    shell: ExceptionShell,
    /// The debugger.
    adapter: FakeDebugAdapter,
    /// The program.
    program: FakeDebuggedProgram,
}

impl HostileShell {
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
        let hostile = Self { shell, adapter, program };
        if hostile.wait_until(|waiting| waiting.session_state() == "running") { Ok(hostile) } else { Err("the program does not run".to_owned()) }
    }

    /// Sets up the shell with a program that is paused at `exception`, and waits until the window is told of it.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    fn paused_at(exception: Value) -> Result<Self, String> {
        let hostile = Self::running()?;
        hostile.adapter.set_exception(exception);
        hostile.program.pause("exception");
        if hostile.wait_until(|waiting| waiting.state().get("heading").is_some()) {
            Ok(hostile)
        } else {
            Err(format!("the exception is not told: {}", hostile.read("debug.session")))
        }
    }

    /// Sets up the shell with a program that is paused at an exception with `depth` inner ones, each inside the one before, and returns it with the debugger,
    /// which answers nothing more. Waits until the window is told of the exception or the session has ended.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    fn paused_at_nested(depth: usize) -> Result<(Self, FakeAdapterProcess), String> {
        let hostile = Self::running()?;
        hostile.adapter.leave_unanswered("exceptionInfo");
        hostile.program.pause("exception");
        if !hostile.wait_until(|waiting| waiting.program.requests().iter().any(|request| request.command() == "exceptionInfo")) {
            return Err("the exception is not asked for".to_owned());
        }
        let mut debugger = hostile.program.take_over().ok_or("the debugger is gone")?;
        let sequence = debugger.received().iter().rev().find_map(|message| match message {
            ReceivedMessage::Request { sequence, request } => (request.command() == "exceptionInfo").then_some(*sequence),
            ReceivedMessage::Refusal { .. } => None,
        });
        let number = sequence.ok_or("the request has no number")?;
        let body = nested(depth);
        let message = format!(r#"{{"seq":9999,"type":"response","request_seq":{number},"success":true,"command":"exceptionInfo","body":{body}}}"#);
        let framed = format!("Content-Length: {}\r\n\r\n{message}", message.len());
        debugger.send_bytes(framed.as_bytes()).map_err(|error| error.to_string())?;
        let is_over = hostile.wait_until(|waiting| waiting.state().get("heading").is_some() || waiting.session_state() == "stopped");
        if is_over { Ok((hostile, debugger)) } else { Err("nothing comes of the exception".to_owned()) }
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

    /// Returns the state `state`.
    fn read(&self, state: &str) -> Value {
        self.shell.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the state of the window.
    fn state(&self) -> Value {
        self.read("debug.exception")
    }

    /// Returns in which state the session is.
    fn session_state(&self) -> String {
        text_in(&self.read("debug.session"), "state")
    }

    /// Returns how many parts the text has.
    fn part_count(&self) -> usize {
        self.state().get("partCount").and_then(Value::as_u64).and_then(|count| usize::try_from(count).ok()).unwrap_or_default()
    }

    /// Shows the part `part` and returns its text.
    ///
    /// # Errors
    ///
    /// Returns what the command ended with, when it did not show the part.
    fn part(&self, part: usize) -> Result<String, CommandOutcome> {
        let outcome = self.shell.run(SHOW_PART, &[("part", &part.to_string())]);
        let state = self.state();
        if outcome == CommandOutcome::Completed && state.get("part") == Some(&json!(part)) { Ok(text_in(&state, "text")) } else { Err(outcome) }
    }

    /// Runs Copy Details and returns what is on the clipboard then.
    ///
    /// # Errors
    ///
    /// Returns what the command ended with, when it did not copy.
    fn copied(&self) -> Result<String, CommandOutcome> {
        let outcome = self.shell.run(COPY, &[]);
        let text = self.shell.context.read_from_clipboard().and_then(|item| item.text());
        if outcome == CommandOutcome::Completed { text.ok_or(outcome) } else { Err(outcome) }
    }

    /// Draws the window as the text editor does and returns its size, or `None` when it is not drawn.
    fn drawn_size(&mut self) -> Option<Size<Pixels>> {
        let (_, window) = self.shell.context.add_window_view(|_, _| NoteHost);
        window.run_until_parked();
        window.debug_bounds("exception-window").map(|bounds| bounds.size)
    }

    /// Lets the program run on, and returns whether it does and the window has nothing to say any more.
    fn runs_on(&self) -> bool {
        let resumed = self.shell.context.update(|app| DebugService::global(app).update(app, DebugService::resume));
        resumed.is_ok() && self.wait_until(|waiting| waiting.session_state() == "running" && waiting.state() == json!({}))
    }
}

/// Draws the window of the note of the pause.
struct NoteHost;

impl Render for NoteHost {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let debug = DebugService::global(context);
        let view = debug.read(context).pause_note().and_then(|note| note.popup.as_ref()).map(|popup| popup.view.clone());
        div().children(view)
    }
}

/// Covers DEBUGRUN-125 with DEBUGRUN-083: the type, the message, the module and the stack trace of an exception and of its inner one hold control characters
/// and marks that change the direction of the text. None of them is in the state or on the clipboard; the words around them and the line breaks of the message
/// are.
#[test]
fn run_when_every_text_holds_control_characters_and_marks_of_direction_should_show_and_copy_none() {
    // Arrange
    let strange = |name: &str| format!("{name}{UNSEEN}End");
    let message = format!("first{UNSEEN}line\r\nsecond line\nthird{UNSEEN}line");
    let trace = format!("   at Shop.Upper{UNSEEN}()\r\n   at Shop.Lower()");
    let inner = details(&strange("Shop.Inner"), &message, &strange("InnerModule"), &trace, &[]);
    let outer = details(&strange("Shop.Outer"), &message, &strange("OuterModule"), &trace, &[inner]);
    let mut hostile = HostileShell::paused_at(unhandled(&outer)).expect("the exception is told");

    // Act
    let copied = hostile.copied();

    // Assert
    let state = hostile.state();
    let copied = copied.expect("everything can be copied");
    for (name, text) in
        ["heading", "text", "type", "module"].map(|field| (field, text_in(&state, field))).into_iter().chain([("the clipboard", copied.clone())])
    {
        assert!(!text.is_empty(), "{name} is empty: {state}");
        assert_eq!(first_unseen(&text), None, "{name}: {text:?}");
    }
    for field in ["type", "module"] {
        assert!(!text_in(&state, field).contains(['\r', '\n']), "{field} takes more than one line: {state}");
    }
    let shown = text_in(&state, "text");
    assert!(["Shop.Outer", "Shop.Inner", "Inner exception:"].iter().all(|word| shown.contains(word)), "{shown:?}");
    assert!(shown.lines().any(|line| line.trim_start() == "second line"), "the line breaks are gone: {shown:?}");
    assert!(["OuterModule", "InnerModule", "Shop.Upper", "Shop.Lower()"].iter().all(|word| copied.contains(word)), "{copied:?}");
    assert!(hostile.drawn_size().is_some(), "the window is not drawn");
    assert!(hostile.runs_on());
}

/// Covers DEBUGRUN-125 with DEBUGRUN-083: the debugger refuses to tell the exception with a long text of many lines, control characters and marks of
/// direction. The window says so in one line that is no longer than a line of a debugger can be, and below it what the debugger said of the pause.
#[test]
fn run_when_the_reason_of_a_refusal_is_long_and_strange_should_show_one_short_line() {
    // Arrange
    let strange = format!("no{UNSEEN}\r\nexception\r{}", "0123456789".repeat(100_000));
    let mut hostile = HostileShell::running().expect("the program runs");
    hostile.adapter.refuse("exceptionInfo", &strange);
    hostile.program.pause_saying("exception", &format!("thrown{UNSEEN}\r\nin{UNSEEN}\rShop"));
    let is_told = hostile.wait_until(|waiting| waiting.state().get("reason").is_some());

    // Act
    let copied = hostile.copied();

    // Assert
    let (state, copied) = (hostile.state(), copied.expect("what is shown can be copied"));
    let reason = text_in(&state, "reason");
    assert!(is_told && !reason.contains(['\r', '\n']), "{} characters of a reason", reason.chars().count());
    assert_eq!((first_unseen(&reason), first_unseen(&text_in(&state, "text")), first_unseen(&copied)), (None, None, None));
    let lengths: Vec<usize> = copied.lines().map(|line| line.chars().count()).collect();
    assert!(lengths.len() == 2 && lengths.iter().all(|length| *length < 2 * PART_LENGTH), "lines with these numbers of characters: {lengths:?}");
    assert!(state.to_string().len() < STATE_LIMIT, "{} bytes", state.to_string().len());
    assert!(hostile.drawn_size().is_some(), "the window is not drawn");
    assert!(hostile.runs_on());
}

/// Covers DEBUGRUN-125 and DEBUGRUN-128 with DEBUGRUN-083: a type with 100,000 characters. The window opens, all of the name can be read in its parts and
/// copied, and the state stays small. The type can be added to no list, and the refusal does not repeat it.
#[test]
fn run_when_the_type_has_a_hundred_thousand_characters_should_keep_the_state_small() {
    // Arrange
    let long_type = format!("Shop.{}", "Abcdefghij".repeat(10_000));
    let mut hostile = HostileShell::paused_at(unhandled(&details(&long_type, "empty", "Shop.App", "", &[]))).expect("the exception is told");
    let state = hostile.state();

    // Act
    let parts: Result<String, CommandOutcome> = (1..=hostile.part_count()).map(|part| hostile.part(part)).collect();
    let copied = hostile.copied();
    let refusal = hostile.shell.refusal("exception-window.toggle-break-when-thrown", &[]);

    // Assert
    assert_eq!(state.get("isWindowOpen"), Some(&json!(true)));
    assert!(parts.is_ok_and(|text| text.contains(&long_type)), "the parts do not hold the type");
    assert!(copied.is_ok_and(|text| text.contains(&long_type)), "the type is not copied");
    assert!(!refusal.is_empty() && refusal.len() < PART_LENGTH, "{} bytes of a refusal", refusal.len());
    assert!(hostile.drawn_size().is_some(), "the window is not drawn");
    assert!(hostile.runs_on());
    let size = state.to_string().len();
    assert!(size < STATE_LIMIT, "{size} bytes, of them {} in the type", text_in(&state, "type").len());
}

/// Covers DEBUGRUN-125 and DEBUGRUN-128 with DEBUGRUN-083: a module with 100,000 characters. The state stays small.
#[test]
fn run_when_the_module_has_a_hundred_thousand_characters_should_keep_the_state_small() {
    // Arrange
    let module = "Shop.App.".repeat(11_112);
    let mut hostile = HostileShell::paused_at(unhandled(&details("Shop.CartException", "empty", &module, "", &[]))).expect("the exception is told");

    // Act
    let toggling = hostile.shell.run("exception-window.toggle-settings", &[]);

    // Assert
    assert_eq!(toggling, CommandOutcome::Completed);
    assert!(hostile.drawn_size().is_some(), "the window is not drawn");
    let state = hostile.state();
    let size = state.to_string().len();
    assert!(size < STATE_LIMIT, "{size} bytes, of them {} in the module", text_in(&state, "module").len());
}

/// Covers DEBUGRUN-061, DEBUGRUN-125 and DEBUGRUN-128: a message of 10 MB, which is shorter than what Rustide takes. The window opens as large as with a
/// message of a few parts, the state stays small whatever part is shown, the first and the last part can be read, and everything is copied.
#[test]
fn run_when_the_message_has_ten_megabytes_should_show_it_in_parts() {
    // Arrange
    let message = "0123456789".repeat(1_000_000);
    let of = |text: &str| unhandled(&details("Shop.CartException", text, "Shop.App", "   at Shop.App.Main()", &[]));
    let mut ordinary = HostileShell::paused_at(of(&"0123456789".repeat(2_000))).expect("the exception is told");
    let mut hostile = HostileShell::paused_at(of(&message)).expect("the exception is told");
    let at_first = hostile.state();
    let count = hostile.part_count();

    // Act
    let shown = [1, 2, count / 2, count].map(|part| (hostile.part(part), hostile.state().to_string().len()));
    let refusal = hostile.shell.refusal(SHOW_PART, &[("part", &(count + 1).to_string())]);
    let copied = hostile.copied();

    // Assert
    assert_eq!(at_first.get("isWindowOpen"), Some(&json!(true)));
    assert!(count >= message.len() / PART_LENGTH, "{count} parts");
    for (part, size) in shown {
        let text = part.expect("the part can be shown");
        assert!(text.contains("0123456789") && text.chars().count() <= PART_LENGTH && size < STATE_LIMIT, "{} characters, {size} bytes", text.chars().count());
    }
    assert!(!refusal.is_empty(), "a part behind the last one is shown");
    assert!(copied.is_ok_and(|text| text.contains(&message) && text.contains("Shop.App.Main()")), "not everything is copied");
    let sizes = (hostile.drawn_size(), ordinary.drawn_size());
    assert!(sizes.0.is_some() && sizes.0 == sizes.1, "{sizes:?}");
    assert!(hostile.runs_on());
}

/// Covers DEBUGRUN-061 and DEBUGRUN-128: an exception that gathers 10,000 others side by side. The window opens, the state stays small, and the program can run
/// on.
#[test]
fn run_when_an_exception_has_ten_thousand_inner_ones_should_open_the_window_and_keep_the_state_small() {
    // Arrange
    let mut hostile = HostileShell::paused_at(gathering(10_000)).expect("the exception is told");

    // Act
    let last = hostile.part(hostile.part_count());

    // Assert
    let state = hostile.state();
    assert_eq!((state.get("isWindowOpen"), last.is_ok()), (Some(&json!(true)), true));
    assert!(state.to_string().len() < STATE_LIMIT, "{} bytes", state.to_string().len());
    assert!(hostile.drawn_size().is_some(), "the window is not drawn");
    assert!(hostile.runs_on());
}

/// Returns what is wrong with how the window says an exception with `depth` inner ones, each inside the one before, or nothing.
///
/// # Errors
///
/// Returns that the program did not pause or that nothing came of it.
fn wrong_with_nested(depth: usize) -> Result<Option<String>, String> {
    let (hostile, _debugger) = HostileShell::paused_at_nested(depth)?;
    let state = hostile.state();
    if state.get("isWindowOpen") != Some(&json!(true)) {
        return Ok(Some(format!("no window: {}", hostile.read("debug.session"))));
    }
    let copied = hostile.copied().map_err(|outcome| format!("{outcome:?}"))?;
    let named = copied.lines().filter(|line| line.starts_with("Inner exception:")).count();
    let has_last = copied.contains(&format!("Nest.Level{depth}"));
    let size = state.to_string().len();
    let is_right = named == depth && has_last && size < STATE_LIMIT;
    Ok((!is_right).then(|| format!("{named} lines for inner ones, the innermost: {has_last}, a state of {size} bytes, reason: {}", text_in(&state, "reason"))))
}

/// Covers DEBUGRUN-125 with DEBUGRUN-026: 20 exceptions, each inside the one before, have a line each, from the outermost to the innermost.
#[test]
fn run_when_exceptions_are_nested_twenty_deep_should_say_a_line_for_each() {
    // Act
    let wrong = wrong_with_nested(20);

    // Assert
    assert_eq!(wrong, Ok(None));
}

/// Covers DEBUGRUN-026: only lists and objects count, not brackets in a text. A message with thousands of them is told as every other.
#[test]
fn run_when_the_message_is_full_of_brackets_should_show_it() {
    // Arrange
    let message = r#"[{"\"#.repeat(5_000);
    let hostile = HostileShell::paused_at(unhandled(&details("Shop.CartException", &message, "Shop.App", "", &[]))).expect("the exception is told");

    // Act
    let copied = hostile.copied();

    // Assert
    assert!(copied.is_ok_and(|text| text.contains(&message)), "{}", text_in(&hostile.state(), "reason"));
}

/// Returns the lines of `text` that begin at the edge with what only Rustide writes there, whatever ends a line.
fn lines_at_the_edge(text: &str) -> Vec<&str> {
    text.split(['\r', '\n']).filter(|line| ["Inner exception:", "Module:", "Stack trace:"].iter().any(|words| line.starts_with(words))).collect()
}

/// Covers DEBUGRUN-125 with DEBUGRUN-083: what the debugger says of a pause whose exception it does not tell has a million characters. The window has it in one
/// line that is no longer than a line of a debugger can be.
#[test]
fn run_when_the_debugger_says_a_million_characters_of_the_pause_should_cut_the_line() {
    // Arrange
    let hostile = HostileShell::running().expect("the program runs");
    hostile.adapter.refuse("exceptionInfo", "not now");
    hostile.program.pause_saying("exception", &"0123456789".repeat(100_000));
    let is_told = hostile.wait_until(|waiting| waiting.state().get("reason").is_some());

    // Act
    let copied = hostile.copied();

    // Assert
    let lengths: Vec<usize> = copied.expect("what is shown can be copied").lines().map(|line| line.chars().count()).collect();
    assert!(is_told && lengths.len() == 2, "lines with these numbers of characters: {lengths:?}");
    assert!(lengths.iter().all(|length| *length <= PART_LENGTH), "lines with these numbers of characters: {lengths:?}");
}

/// Covers DEBUGRUN-125: an exception that gathers others side by side has a line for each of them, in their order.
#[test]
fn run_when_an_exception_has_several_inner_ones_should_say_a_line_for_each() {
    for count in [1, 3, 10_000] {
        // Arrange
        let hostile = HostileShell::paused_at(gathering(count)).expect("the exception is told");

        // Act
        let copied = hostile.copied();

        // Assert
        let text = copied.expect("everything can be copied");
        let named: Vec<&str> = text.lines().filter(|line| line.starts_with("Inner exception:")).collect();
        assert_eq!(named.len(), count, "lines for {count} inner exceptions: {:?} ... {:?}", named.first(), named.last());
        assert!(named.iter().zip(1..).all(|(line, number)| line.contains(&format!("Shop.Inner{number}:"))), "{:?} ... {:?}", named.first(), named.last());
    }
}

/// Covers DEBUGRUN-125: inner exceptions side by side have others inside them. Each is told with those inside it before the next one, and Copy Details has the
/// module and the stack trace of all.
#[test]
fn run_when_inner_exceptions_hold_others_should_tell_each_with_its_own_before_the_next() {
    // Arrange
    let of = |name: &str, inner: &[Value]| details(&format!("Shop.{name}"), "failed", &format!("{name}Module"), &format!("   at {name}.Run()"), inner);
    let first = of("First", &[of("FirstA", &[of("FirstDeep", &[])]), of("FirstB", &[])]);
    let outer = of("Outer", &[first, of("Second", &[of("SecondA", &[])]), of("Third", &[])]);
    let hostile = HostileShell::paused_at(unhandled(&outer)).expect("the exception is told");
    let expected = ["First", "FirstA", "FirstDeep", "FirstB", "Second", "SecondA", "Third"];

    // Act
    let copied = hostile.copied();

    // Assert
    let copied = copied.expect("everything can be copied");
    for text in [&copied, &text_in(&hostile.state(), "text")] {
        let named: Vec<&str> = text.lines().filter(|line| line.starts_with("Inner exception:")).collect();
        let is_in_order = named.len() == expected.len() && named.iter().zip(expected).all(|(line, name)| line.contains(&format!("Shop.{name}:")));
        assert!(is_in_order, "{named:?}");
    }
    assert!(expected.iter().all(|name| copied.contains(&format!("{name}Module")) && copied.contains(&format!("at {name}.Run()"))), "{copied}");
}

/// Covers DEBUGRUN-125 (no text can pose as something else): the message, the stack trace, the type and the module of an exception and of its inner one have
/// lines that look like those of Rustide. In the window and in what is copied none of them stands at the edge. The lines of a message but its first, and all of
/// a stack trace, have four spaces more than they came with.
#[test]
fn run_when_lines_of_the_program_look_like_those_of_rustide_should_indent_them() {
    // Arrange
    let forged = "Inner exception: Forged.Type: 'no'\r\nModule: Forged\nStack trace: Forged\nplain\rModule: Forged\n  two spaces";
    let message = format!("honest\n{forged}");
    let name = |honest: &str| format!("{honest}\n{forged}");
    let inner = details(&name("Shop.Inner"), &message, &name("InnerModule"), forged, &[]);
    let outer = details(&name("Shop.Outer"), &message, &name("OuterModule"), forged, &[inner]);
    let hostile = HostileShell::paused_at(unhandled(&outer)).expect("the exception is told");

    // Act
    let copied = hostile.copied();

    // Assert
    let (shown, copied) = (text_in(&hostile.state(), "text"), copied.expect("everything can be copied"));
    for (place, text, forged_count) in [("the window", &shown, 2), ("the clipboard", &copied, 4)] {
        let posing: Vec<&str> = lines_at_the_edge(text).into_iter().filter(|line| line.split(':').nth(1).is_some_and(|rest| rest.contains("Forged"))).collect();
        assert!(posing.is_empty(), "{place}: {posing:?}");
        assert_eq!(text.lines().filter(|line| line.starts_with("Inner exception:")).count(), 1, "{place}: {text}");
        for line in ["    Inner exception: Forged.Type: 'no'", "    Module: Forged", "    Stack trace: Forged", "      two spaces"] {
            let count = text.split(['\r', '\n']).filter(|one| one.trim_end_matches('\'') == line.trim_end_matches('\'')).count();
            assert!(count >= forged_count, "{place}: {count} lines {line:?}: {text}");
        }
    }
}

/// Covers DEBUGRUN-125 with DEBUGRUN-026: 100 exceptions, each inside the one before, are a message of the protocol as every other. The window opens and says a
/// line for each, and the session goes on.
#[test]
fn run_when_exceptions_are_nested_a_hundred_deep_should_say_a_line_for_each() {
    // Act
    let wrong = wrong_with_nested(100);

    // Assert
    assert_eq!(wrong, Ok(None));
}

/// Covers DEBUGRUN-125 with DEBUGRUN-026: 10,000 exceptions, each inside the one before, in a message of less than 2 MB. The window opens and says a line for
/// each, and the session goes on.
#[test]
fn run_when_exceptions_are_nested_ten_thousand_deep_should_say_a_line_for_each() {
    // Act
    let wrong = wrong_with_nested(10_000);

    // Assert
    assert_eq!(wrong, Ok(None));
}
