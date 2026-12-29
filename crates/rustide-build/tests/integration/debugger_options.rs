//! Behavior tests for what the options of the debugger do to a session, each with each of its values (specs/options/pages/debugging.md, OPTDEBUG-021 to
//! OPTDEBUG-026). The debugger is one that the test plays; `real_debugger_options.rs` has the same options with the real one.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use gpui::VisualTestContext;
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_editor_view::register_text_editor;
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{Setting, SettingsRegistry, active_document, to_color};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::{
    debugging_shell::{CONTINUE, DebuggingShell, START, STOP_DEBUGGING, launch_of},
    symbol_file::{SHA_256, SymbolFile},
};

/// The text of the file in which the program pauses. Its fifth line is a statement that begins at the ninth column.
const CART: &str = "class Cart\n{\n    decimal Total()\n    {\n        return total;\n    }\n}\n";

/// The arrow in the margin beside the statement.
const ARROW: &str = "editor-mark-icon-5";

/// Returns the setting `name`, as the test changes it, which is `default` at first.
const fn setting(name: &'static str, default: bool) -> Setting<bool> {
    Setting { name, default, description: "The test's own view of it." }
}

/// Whether only the user's own code counts.
const MY_CODE_ONLY: Setting<bool> = setting("debug.my-code-only", true);

/// Whether Rustide warns of a program without the user's own code.
const WARN_WITHOUT_MY_CODE: Setting<bool> = setting("debug.warn-without-my-code", true);

/// Whether no code is optimized.
const SUPPRESS_OPTIMIZATION: Setting<bool> = setting("debug.suppress-optimization", false);

/// Whether no code runs that was compiled before.
const PREVENT_PRECOMPILED_CODE: Setting<bool> = setting("debug.prevent-precompiled-code", false);

/// Whether steps go over properties and operators.
const STEP_OVER_PROPERTIES: Setting<bool> = setting("debug.step-over-properties", true);

/// Whether all debugged programs pause together.
const BREAK_ALL_PROGRAMS: Setting<bool> = setting("debug.break-all-programs", true);

/// Whether a source file must be the one that the program was built from.
const REQUIRE_MATCHING_SOURCE: Setting<bool> = setting("debug.require-matching-source", true);

/// Whether the next statement has a fill.
const HIGHLIGHT_STATEMENTS: Setting<bool> = setting("debug.highlight-statements", true);

/// A start with options: its description, the options that the user has chosen, whether only the user's own code counts and steps go over properties, and the
/// environment variables.
type StartCase<'case> = (&'case str, &'case [(&'case Setting<bool>, bool)], (bool, bool), &'case [(&'case str, &'case str)]);

/// A module that is loaded: the description, the options that are off, the name of the module, what the debugger says of its symbols, and how many warnings
/// that makes.
type ModuleCase<'case> = (&'case str, &'case [&'case Setting<bool>], &'case str, &'case str, usize);

/// Gives `setting` the value `is_on`.
fn choose(debugging: &DebuggingShell, setting: &Setting<bool>, is_on: bool) {
    debugging.shell.context.update(|app| SettingsRegistry::set(app, setting, is_on));
}

/// Makes the debugger of `program` tell that the module at `path` was loaded, with `status` as what it says about the symbols.
fn load_module(program: &FakeDebuggedProgram, path: &Path, status: &str) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    program.report("module", json!({"reason": "new", "module": {"id": 1, "name": name, "path": path.to_string_lossy(), "symbolStatus": status}}));
}

/// Covers OPTDEBUG-021 to OPTDEBUG-029: the settings are registered with a description, so that they are in the settings file and on the page.
#[test]
fn register_build_when_called_should_register_the_settings_of_the_debugger() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");

    // Act
    let settings = debugging.shell.context.read(SettingsRegistry::settings);

    // Assert
    let expected = [
        MY_CODE_ONLY,
        WARN_WITHOUT_MY_CODE,
        SUPPRESS_OPTIMIZATION,
        PREVENT_PRECOMPILED_CODE,
        STEP_OVER_PROPERTIES,
        BREAK_ALL_PROGRAMS,
        REQUIRE_MATCHING_SOURCE,
        HIGHLIGHT_STATEMENTS,
    ];
    for wanted in expected {
        assert!(settings.iter().any(|(name, text)| *name == wanted.name && !text.is_empty()), "{} is not registered: {settings:?}", wanted.name);
    }
    let told = debugging.shell.state("options.settings");
    let defaults: Vec<Value> = expected
        .iter()
        .map(|wanted| told.as_array().into_iter().flatten().find(|entry| entry["name"] == wanted.name).map_or_default(|entry| entry["default"].clone()))
        .collect();
    assert_eq!(defaults, expected.map(|wanted| json!(wanted.default)));
}

/// Covers OPTDEBUG-021, OPTDEBUG-023 and OPTDEBUG-024: the debugger gets the values that the options have when it is started.
#[test]
fn start_when_an_option_has_a_value_should_hand_it_to_the_debugger() {
    let no_optimization = ("DOTNET_JITMinOpts", "1");
    let no_precompiled_code = ("DOTNET_ReadyToRun", "0");
    let cases: [StartCase<'_>; 7] = [
        ("nothing chosen", &[], (true, true), &[]),
        ("My Code Only off", &[(&MY_CODE_ONLY, false)], (false, true), &[]),
        ("steps into properties", &[(&STEP_OVER_PROPERTIES, false)], (true, false), &[]),
        ("no optimization", &[(&SUPPRESS_OPTIMIZATION, true)], (true, true), &[no_optimization]),
        ("no precompiled code", &[(&PREVENT_PRECOMPILED_CODE, true)], (true, true), &[no_precompiled_code]),
        ("both", &[(&SUPPRESS_OPTIMIZATION, true), (&PREVENT_PRECOMPILED_CODE, true)], (true, true), &[no_optimization, no_precompiled_code]),
        ("everything as at first", &[(&MY_CODE_ONLY, true), (&STEP_OVER_PROPERTIES, true), (&SUPPRESS_OPTIMIZATION, false)], (true, true), &[]),
    ];
    for (case, chosen, expected, variables) in cases {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        for (option, is_on) in chosen {
            choose(&debugging, option, *is_on);
        }

        // Act
        let program = debugging.start_running().expect("the program runs");

        // Assert
        let launch = launch_of(&program).expect("the debugger was asked to launch the program");
        assert_eq!((launch.is_limited_to_user_code, launch.should_step_over_properties), expected, "case: {case}");
        let environment: BTreeMap<String, String> = variables.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        assert_eq!(launch.environment, environment, "case: {case}");
    }
}

/// Covers OPTDEBUG-021: a change while a program is debugged counts from the next start of the debugger on.
#[test]
fn start_when_an_option_changed_during_the_last_session_should_hand_on_the_new_value() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let first = debugging.start_running().expect("the program runs");

    // Act
    choose(&debugging, &MY_CODE_ONLY, false);
    debugging.shell.run(STOP_DEBUGGING);
    let has_ended = debugging.wait_for_session("stopped");
    let second = debugging.start_running().expect("the program runs again");

    // Assert
    assert!(has_ended, "session: {}", debugging.session());
    let limits = [&first, &second].map(|program| launch_of(program).map(|launch| launch.is_limited_to_user_code));
    assert_eq!(limits, [Some(true), Some(false)]);
}

/// Covers OPTDEBUG-022: Rustide warns once in a session when the program itself has no symbols, unless one of the two options is off. Other modules without
/// symbols, such as those of the framework, are no reason, and neither are words of the debugger that Rustide does not know. The status bar, which agents
/// read, names the project and no path (DEBUGRUN-082).
#[test]
fn module_loaded_when_the_program_has_no_symbols_should_warn_as_the_options_say() {
    let missing = "Symbols not found.";
    let cases: [ModuleCase<'_>; 6] = [
        ("the program without symbols", &[], "Zeta.dll", missing, 1),
        ("the warning is off", &[&WARN_WITHOUT_MY_CODE], "Zeta.dll", missing, 0),
        ("all code counts", &[&MY_CODE_ONLY], "Zeta.dll", missing, 0),
        ("the program with symbols", &[], "Zeta.dll", "Symbols loaded.", 0),
        ("another module", &[], "System.Runtime.dll", missing, 0),
        ("words that nobody knows", &[], "Zeta.dll", "Perhaps.", 0),
    ];
    for (case, switched_off, module, status, expected) in cases {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        for option in switched_off {
            choose(&debugging, option, false);
        }
        let program = debugging.start_running().expect("the program runs");
        let path = debugging.shell.path_of(module);

        // Act
        load_module(&program, &path, status);
        load_module(&program, &path, status);
        program.write("stdout", "both were loaded\n");
        let has_loaded = debugging.shell.wait_until(|waiting| waiting.lines().iter().any(|line| line.contains("both were loaded")));

        // Assert
        assert!(has_loaded, "case: {case}: {:?}", debugging.shell.lines());
        let state = debugging.shell.state("output.text");
        let warning_count = state["lines"].as_array().into_iter().flatten().filter(|line| line["kind"] == "warning").count();
        assert_eq!(warning_count, expected, "case: {case}: {state}");
        let status_bar = debugging.shell.status_bar();
        assert_eq!(status_bar.contains("Zeta") && status_bar.contains("without symbols"), expected == 1, "case: {case}: {status_bar}");
        assert!(!status_bar.contains(&*debugging.shell.path_of("").to_string_lossy()), "case: {case}: {status_bar}");
        assert_eq!(debugging.session()["state"], "running", "case: {case}");
    }
}

/// Covers OPTDEBUG-022: the next session warns again.
#[test]
fn module_loaded_when_a_new_session_has_no_symbols_either_should_warn_again() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let count = |shown: &DebuggingShell| shown.shell.lines().iter().filter(|line| line.contains("without symbols")).count();
    let path = debugging.shell.path_of("Zeta.dll");
    let first = debugging.start_running().expect("the program runs");
    load_module(&first, &path, "Symbols not found.");
    let has_warned = debugging.shell.wait_until(|_| count(&debugging) == 1);
    debugging.shell.run(STOP_DEBUGGING);
    let has_ended = debugging.wait_for_session("stopped");

    // Act
    let second = debugging.start_running().expect("the program runs again");
    load_module(&second, &path, "Symbols not found.");
    let warns_again = debugging.shell.wait_until(|_| count(&debugging) == 2);

    // Assert
    assert!(has_warned && has_ended && warns_again, "lines: {:?}", debugging.shell.lines());
}

/// The debugging shell with the text editor and a program that pauses in `Cart.cs`.
struct CartShell {
    /// The shell.
    debugging: DebuggingShell,
    /// The path of `Cart.cs`.
    cart: PathBuf,
}

impl CartShell {
    /// Sets up the shell, with a symbol file beside `Zeta.dll` that `symbols` makes for the path of `Cart.cs`.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    fn new(symbols: impl FnOnce(&Path) -> Vec<u8>) -> Result<Self, String> {
        let debugging = DebuggingShell::new()?;
        debugging.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
        let cart = debugging.shell.path_of("Cart.cs");
        fs::write(&cart, CART).map_err(|error| error.to_string())?;
        fs::write(debugging.shell.path_of("Zeta.pdb"), symbols(&cart)).map_err(|error| error.to_string())?;
        let frame = json!({
            "id": 10, "name": "Shop.Cart.Total()", "line": 5, "column": 9, "endLine": 5, "endColumn": 22, "moduleId": "m",
            "source": {"name": "Cart.cs", "path": cart.to_string_lossy()},
        });
        debugging.fake_adapter.set_frames(vec![frame]);
        Ok(Self { debugging, cart })
    }

    /// Starts the program, tells that `Zeta.dll` was loaded with symbols, and pauses.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    fn pause(&self) -> Result<FakeDebuggedProgram, String> {
        let program = self.debugging.start_running()?;
        load_module(&program, &self.debugging.shell.path_of("Zeta.dll"), "Symbols loaded.");
        program.pause("breakpoint");
        if self.debugging.wait_for_pause(1) { Ok(program) } else { Err(format!("the program does not pause: {}", self.debugging.session())) }
    }

    /// Returns the state of the next statement.
    fn statement(&self) -> Value {
        self.debugging.shell.state("debug.next-statement")
    }

    /// Waits until the statement is marked or there is a reason why it is not, and returns which of the two it is: whether it is marked, and the reason.
    fn wait_for_mark(&self) -> (bool, String) {
        let told = || {
            let state = self.statement();
            let reason = state.get("reason").and_then(Value::as_str).unwrap_or_default().to_owned();
            (state.get("isMarked") == Some(&json!(true)), reason)
        };
        self.debugging.shell.wait_until_shown(|_| told() != (false, String::new()));
        self.debugging.shell.settle();
        told()
    }
}

/// Returns a symbol file that names `cart` with the checksum of `text`.
fn symbols_of(cart: &Path, text: &str) -> Vec<u8> {
    SymbolFile::new(false).with_source(&cart.to_string_lossy(), SHA_256, &Sha256::digest(text)).to_bytes()
}

/// Covers OPTDEBUG-025: with the option on, a file that is not the one that the program was built from is shown with the caret at the line, is not marked, and
/// the state and the status bar say why. With the option off, and for a file that is the same or cannot be compared, the statement is marked.
#[test]
fn pause_when_the_source_file_was_changed_after_the_build_should_do_what_the_option_says() {
    type Symbols = fn(&Path) -> Vec<u8>;
    let changed: Symbols = |cart| symbols_of(cart, "class Cart;");
    let cases: [(&str, bool, Symbols, bool); 6] = [
        ("on, the file was changed", true, changed, false),
        ("off, the file was changed", false, changed, true),
        ("on, the file is the same", true, |cart| symbols_of(cart, CART), true),
        ("on, the symbols name another file", true, |cart| symbols_of(&cart.with_file_name("Order.cs"), "class Order;"), true),
        ("on, another kind of checksum", true, |cart| SymbolFile::new(false).with_source(&cart.to_string_lossy(), [7; 16], &[1; 20]).to_bytes(), true),
        ("on, the symbols cannot be read", true, |_| b"no symbols at all".to_vec(), true),
    ];
    for (case, is_required, symbols, is_marked) in cases {
        // Arrange
        let shell = CartShell::new(symbols).expect("the shell can be set up");
        choose(&shell.debugging, &REQUIRE_MATCHING_SOURCE, is_required);

        // Act
        shell.pause().expect("the program pauses");
        let (marked, reason) = shell.wait_for_mark();

        // Assert
        assert_eq!(marked, is_marked, "case: {case}: {}", shell.statement());
        assert_eq!(reason.is_empty(), is_marked, "case: {case}: {reason}");
        let caret = shell.debugging.shell.context.read(|app| {
            let entry = active_document(app)?;
            Some((entry.path().to_path_buf(), entry.caret_position(app)?.line.get()))
        });
        assert_eq!(caret, Some((shell.cart.clone(), 4)), "case: {case}");
        if !is_marked {
            assert!(reason.contains("Cart.cs") && shell.debugging.shell.status_bar() == reason, "case: {case}: {reason}");
        }
    }
}

/// Covers OPTDEBUG-025: a file is compared once in a session, so one that the user changes while the program is paused keeps its marks. The next session
/// compares it again.
#[test]
fn pause_when_the_source_file_was_changed_during_the_session_should_go_on_marking_it() {
    // Arrange
    let shell = CartShell::new(|cart| symbols_of(cart, CART)).expect("the shell can be set up");
    let program = shell.pause().expect("the program pauses");
    let at_first = shell.wait_for_mark();

    // Act
    fs::write(&shell.cart, format!("\n{CART}")).expect("the file can be changed");
    shell.debugging.shell.run(CONTINUE);
    let has_run_on = shell.debugging.wait_for_session("running");
    program.pause("breakpoint");
    let has_paused = shell.debugging.wait_for_pause(2);
    let in_the_same_session = shell.wait_for_mark();
    shell.debugging.shell.run(STOP_DEBUGGING);
    let has_ended = shell.debugging.wait_for_session("stopped");
    shell.pause().expect("the program pauses again");
    let in_the_next_session = shell.wait_for_mark();

    // Assert
    assert!(has_run_on && has_paused && has_ended, "session: {}", shell.debugging.session());
    assert_eq!((at_first.0, in_the_same_session.0, in_the_next_session.0), (true, true, false), "{}", in_the_next_session.1);
}

/// Covers OPTDEBUG-025: a change of the option counts from the next pause on.
#[test]
fn pause_when_the_option_changed_since_the_last_one_should_follow_it() {
    // Arrange
    let shell = CartShell::new(|cart| symbols_of(cart, "class Cart;")).expect("the shell can be set up");
    let program = shell.pause().expect("the program pauses");
    let while_on = shell.wait_for_mark();

    // Act
    choose(&shell.debugging, &REQUIRE_MATCHING_SOURCE, false);
    shell.debugging.shell.settle();
    let after_the_change = shell.statement()["isMarked"].clone();
    shell.debugging.shell.run(CONTINUE);
    let has_run_on = shell.debugging.wait_for_session("running");
    program.pause("breakpoint");
    let has_paused = shell.debugging.wait_for_pause(2);
    let while_off = shell.wait_for_mark();

    // Assert
    assert!(has_run_on && has_paused, "session: {}", shell.debugging.session());
    assert_eq!((while_on.0, after_the_change, while_off.0), (false, json!(false), true));
}

/// Returns how many quads `window` has painted in the fill of the next statement, and whether the arrow stands beside the statement.
fn painted(window: &mut VisualTestContext) -> (usize, bool) {
    window.run_until_parked();
    window.update(|drawn, _| drawn.refresh());
    window.run_until_parked();
    let fill: fn(&ThemeColors) -> ThemeColor = |colors| colors.next_statement_fill;
    let wanted = to_color(fill(&Theme::dark().colors));
    let count = window.update(|drawn, _| drawn.painted_quads()).iter().filter(|quad| quad.background.as_solid() == Some(wanted)).count();
    (count, window.debug_bounds(ARROW).is_some())
}

/// Covers OPTDEBUG-026: without the option the next statement has no fill and keeps its arrow. A change counts at once, also while the program is paused, and
/// a pause that begins with the option off has no fill either.
#[test]
fn highlight_statements_when_changed_while_paused_should_take_the_fill_away_and_leave_the_arrow() {
    // Arrange
    let mut shell = CartShell::new(|cart| symbols_of(cart, CART)).expect("the shell can be set up");
    let mut window = shell.debugging.shell.open_window();
    let program = shell.pause().expect("the program pauses");
    let is_marked = shell.wait_for_mark().0;
    let while_on = painted(&mut window);

    // Act
    choose(&shell.debugging, &HIGHLIGHT_STATEMENTS, false);
    let while_off = painted(&mut window);
    let is_marked_while_off = shell.statement()["isMarked"].clone();
    shell.debugging.shell.run(CONTINUE);
    let has_run_on = shell.debugging.wait_for_session("running");
    let while_running = painted(&mut window);
    program.pause("breakpoint");
    let is_marked_again = shell.debugging.wait_for_pause(2) && shell.wait_for_mark().0;
    let at_the_next_pause = painted(&mut window);
    choose(&shell.debugging, &HIGHLIGHT_STATEMENTS, true);
    let while_on_again = painted(&mut window);

    // Assert
    assert!(is_marked && has_run_on && is_marked_again, "state: {}", shell.statement());
    assert_eq!((while_on, while_off, is_marked_while_off), ((1, true), (0, true), json!(true)));
    assert_eq!((while_running, at_the_next_pause, while_on_again), ((0, false), (0, true), (1, true)));
}

/// Covers OPTDEBUG-026: a change without a session, or with the program running, marks nothing.
#[test]
fn highlight_statements_when_changed_without_a_pause_should_mark_nothing() {
    // Arrange
    let shell = CartShell::new(|cart| symbols_of(cart, CART)).expect("the shell can be set up");

    // Act
    choose(&shell.debugging, &HIGHLIGHT_STATEMENTS, false);
    let without_a_session = shell.statement();
    let started = shell.debugging.start_with(START);
    choose(&shell.debugging, &HIGHLIGHT_STATEMENTS, true);

    // Assert
    assert!(started.is_ok(), "the session does not start");
    assert_eq!((without_a_session, shell.statement()), (json!({}), json!({})));
}
