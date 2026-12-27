//! Behavior tests for errors that appear and go while a person types (specs/editor/diagnostics.md), with the real language host. They need no network. Run
//! `dotnet build host` first.

use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use gpui::{ClipboardItem, PaddedBool32, TestAppContext, VisualTestContext};
use rustide::{Workbench, main_window_bounds, open_main_window};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::workbench::{git_that_reads_nothing, open_solution_as_a_person, read_state, run_command, wait_until_loaded};

/// How long the host may take. It is started for the test, on a computer that may be busy.
const WAIT_LIMIT: Duration = Duration::from_secs(100);

/// How long the test waits before it looks again.
const LOOK_INTERVAL: Duration = Duration::from_millis(10);

/// A program without a class of its own, whose last line is empty.
const TOP_LEVEL: &str = "// A program.\nConsole.WriteLine(\"Hello, World!\");\n";

/// A program with a class and `Main`, in which nothing is wrong.
const PROGRAM: &str = "internal class Program\n{\n    private static int Twice(int number)\n    {\n        return number * 2;\n    }\n\n    private static void Main()\n    {\n        string text = \"a\";\n        int count = Twice(3);\n        int[] all = [1, 2];\n        Console.WriteLine(text + count + all[0]);\n    }\n}\n";

/// A slip while typing in [`PROGRAM`].
struct Slip {
    /// What is wrong afterwards.
    what: &'static str,
    /// The caret is directly behind the first place with this text.
    behind: &'static str,
    /// The keys pressed there first.
    keys: &'static str,
    /// The text typed then.
    typed: &'static str,
    /// The codes of the errors there are then, and the line that each begins on.
    found: &'static [(&'static str, u64)],
}

/// The slips.
const SLIPS: &[Slip] = &[
    Slip { what: "a letter", behind: "Twice(3);", keys: "", typed: "x", found: &[("CS0103", 11), ("CS1002", 11)] },
    Slip { what: "{{ before text", behind: "all = [1, 2];\n        ", keys: "", typed: "{{", found: &[("CS1513", 16)] },
    Slip { what: "a missing }", behind: "all[0]);\n    }\n}", keys: "backspace", typed: "", found: &[("CS1513", 14)] },
    Slip { what: "a missing )", behind: "Twice(3)", keys: "backspace", typed: "", found: &[("CS1026", 11)] },
    Slip { what: "a missing ]", behind: "all[0]", keys: "backspace", typed: "", found: &[("CS1003", 13), ("CS1026", 13)] },
    Slip { what: "a missing ;", behind: "Twice(3);", keys: "backspace", typed: "", found: &[("CS1002", 11)] },
    Slip { what: "a missing quotation mark", behind: "\"a\"", keys: "backspace", typed: "", found: &[("CS1010", 10), ("CS1002", 10)] },
    Slip { what: "one } too many", behind: "all[0]);\n    }\n}\n", keys: "", typed: "}", found: &[("CS1022", 16)] },
    Slip { what: "an unknown name", behind: "text + count", keys: "", typed: "s", found: &[("CS0103", 13)] },
    Slip { what: "an unknown type", behind: "string", keys: "", typed: "s", found: &[("CS0246", 10)] },
    Slip { what: "an unknown member", behind: "Console.WriteLine", keys: "", typed: "s", found: &[("CS0117", 13)] },
    Slip { what: "a wrong argument", behind: "= Twice(", keys: "shift-right", typed: "text", found: &[("CS1503", 11)] },
    Slip { what: "a missing return", behind: "return number * 2;", keys: "shift-home backspace", typed: "", found: &[("CS0161", 3)] },
    Slip { what: "text for a number", behind: "int count = ", keys: "shift-end", typed: "text;", found: &[("CS0029", 11)] },
    Slip { what: "an unfinished statement", behind: "all[0]);", keys: "enter", typed: "int more =", found: &[("CS1002", 14), ("CS1525", 14)] },
];
/// The workbench in its window with a console project, whose `Program.cs` is open and has the focus.
struct TypedProgram {
    /// The application.
    context: TestAppContext,
    /// The main window.
    window: VisualTestContext,
    /// Its parts, which live as long as this does.
    _workbench: Workbench,
    /// The folder of the solution, removed with this.
    folder: tempfile::TempDir,
}

impl TypedProgram {
    /// Opens a solution with one console project that has `files`, each a name and a text, as a person, and the first of them in the editor.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up, also that the host was not built.
    fn new(files: &[(&str, &str)]) -> Result<Self, Box<dyn Error>> {
        let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../host/Rustide.Host/bin/Debug/net11.0/Rustide.Host.dll");
        let assembly = env::var_os("RUSTIDE_HOST_PATH").map_or(built, PathBuf::from);
        if !assembly.exists() {
            return Err(format!("{} does not exist; run `dotnet build host` first", assembly.display()).into());
        }
        let host = HostLaunchOptions::new(env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from), assembly);
        let folder = tempfile::tempdir()?;
        let project = "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net11.0</TargetFramework><ImplicitUsings>enable</ImplicitUsings><Nullable>enable</Nullable></PropertyGroup></Project>";
        let others = [
            ("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>"),
            ("Shop.slnx", "<Solution><Project Path=\"Shop.csproj\" /></Solution>"),
            ("Shop.csproj", project),
        ];
        for (name, text) in others.iter().chain(files) {
            fs::write(folder.path().join(name), text)?;
        }
        let context = TestAppContext::single();
        let workbench = context.update(|app| Workbench::create_with_git(app, host, git_that_reads_nothing()))?;
        context.update(|app| {
            let bounds = main_window_bounds(app, false);
            open_main_window(app, &workbench, bounds);
        });
        context.run_until_parked();
        open_solution_as_a_person(&context, &folder.path().join("Shop.slnx"));
        wait_until_loaded(&context, &workbench);
        let window_handle = context.windows().into_iter().next().ok_or("the main window did not open")?;
        let mut window = VisualTestContext::from_window(window_handle, &context);
        window.update(|opened, _| opened.activate_window());
        let mut shell = Self { context, window, _workbench: workbench, folder };
        if let Some((name, _)) = files.first() {
            shell.open(name);
        }
        shell.wait_until("the meaning of the text is known", || shell.diagnostics().get("isSyntaxOnly") == Some(&json!(false)) && shell.is_current());
        Ok(shell)
    }

    /// Opens the file `name` of the project in the editor, which then has the focus.
    fn open(&mut self, name: &str) {
        let path = self.folder.path().join(name).to_string_lossy().into_owned();
        run_command(&self.context, "file.open-file", &[("path", &path)]);
        self.window.run_until_parked();
    }

    /// Presses `keys`.
    fn press(&mut self, keys: &str) {
        self.window.simulate_keystrokes(keys);
        self.window.run_until_parked();
    }

    /// Types `text`, one key after the other.
    fn type_text(&mut self, text: &str) {
        self.window.simulate_input(text);
        self.window.run_until_parked();
    }

    /// Lets everything go on until `is_met` holds.
    fn wait_until(&self, what: &str, is_met: impl Fn() -> bool) {
        self.context.executor().allow_parking();
        let deadline = Instant::now() + WAIT_LIMIT;
        loop {
            self.context.run_until_parked();
            if is_met() {
                return;
            }
            assert!(Instant::now() < deadline, "not in time: {what}: {} {:?}", self.diagnostics(), self.text());
            let before = Instant::now();
            thread::park_timeout(LOOK_INTERVAL);
            self.context.executor().advance_clock(before.elapsed());
        }
    }

    /// Waits until the host has answered for the text as it is.
    fn wait_for_the_answer(&self) {
        self.wait_until("an answer for the current text", || self.is_current());
    }

    /// Returns the state of the active document's editor.
    fn editor(&self) -> Value {
        let documents = read_state(&self.context, "shell.documents");
        let active = documents.get("active").cloned().unwrap_or_default();
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        all.iter().find(|document| document.get("path") == Some(&active)).and_then(|document| document.get("state")).cloned().unwrap_or_default()
    }

    /// Returns the text of the active document.
    fn text(&self) -> String {
        self.editor().get("text").and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    /// Returns what is wrong in the active document, as agents read it.
    fn diagnostics(&self) -> Value {
        self.editor().get("diagnostics").cloned().unwrap_or_default()
    }

    /// Returns whether that is the answer for the text as it is.
    fn is_current(&self) -> bool {
        self.diagnostics().get("isCurrent") == Some(&json!(true))
    }

    /// Puts `text` in the place of all text of the document, as pasting does, and waits for the answer.
    fn paste(&mut self, text: &str) {
        self.context.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        self.press("ctrl-a");
        self.press("ctrl-v");
        self.wait_for_the_answer();
    }

    /// Puts the caret directly behind the first place with the text `behind`.
    ///
    /// # Panics
    ///
    /// Panics when the text is not there, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a test that names a text which is not there must fail")]
    fn put_caret_behind(&mut self, behind: &str) {
        let text = self.text();
        let end = text.find(behind).expect("the text is in the document") + behind.len();
        let before = text.get(..end).unwrap_or_default();
        let column = before.rsplit('\n').next().unwrap_or_default().chars().count();
        self.press("ctrl-home");
        for _ in 0..before.matches('\n').count() {
            self.press("down");
        }
        for _ in 0..column {
            self.press("right");
        }
    }

    /// Takes edits back until the text is `text` again, and waits for the answer.
    fn undo_until(&mut self, text: &str) {
        for _ in 0..20 {
            if self.text() == text {
                break;
            }
            self.press("ctrl-z");
        }
        assert_eq!(self.text(), text, "Undo brings the text back");
        self.wait_for_the_answer();
    }

    /// Returns the code of each diagnostic of the document with its line and column, counted from 1, in the order of the text.
    fn found(&self) -> Vec<(String, u64, u64)> {
        let text = self.text();
        let items = self.diagnostics().get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        let place = |item: &Value| {
            let start = item.get("start").and_then(Value::as_u64).and_then(|start| usize::try_from(start).ok()).unwrap_or_default();
            let before = text.get(..start).unwrap_or_default();
            let line = before.matches('\n').count() + 1;
            let column = before.rsplit('\n').next().unwrap_or_default().encode_utf16().count() + 1;
            (u64::try_from(line).unwrap_or_default(), u64::try_from(column).unwrap_or_default())
        };
        items.iter().map(|item| (words(item, "id"), place(item).0, place(item).1)).collect()
    }

    /// Returns the code, the line and the column of each entry of the Error List that was found while typing.
    fn listed(&self) -> Vec<(String, u64, u64)> {
        let entries = read_state(&self.context, "error-list.entries").get("entries").and_then(Value::as_array).cloned().unwrap_or_default();
        let number = |entry: &Value, name: &str| entry.get(name).and_then(Value::as_u64).unwrap_or_default();
        let live = entries.iter().filter(|entry| words(entry, "source") == "Live Analysis");
        live.map(|entry| (words(entry, "code"), number(entry, "line"), number(entry, "column"))).collect()
    }

    /// Waits until the Error List has exactly what was found in the document.
    fn wait_for_the_list(&self, case: &str) {
        let mut found = self.found();
        found.sort();
        self.wait_until(&format!("{case}: the entries for {found:?}"), || {
            let mut listed = self.listed();
            listed.sort();
            listed == found
        });
    }

    /// Returns how many wavy lines are drawn.
    fn wave_count(&mut self) -> usize {
        self.window.update(|drawn, _| drawn.refresh());
        self.window.run_until_parked();
        let is_wavy = PaddedBool32::from(true);
        self.window.update(|drawn, _| drawn.painted_underlines()).iter().filter(|line| line.wavy == is_wavy).count()
    }
}

/// Returns the text in the field `name` of `state`.
fn words(state: &Value, name: &str) -> String {
    state.get(name).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Covers DIAG-004, DIAG-021, DIAG-023, DIAG-050 and DIAG-051: each slip is underlined and in the Error List a moment later, and gone when it is taken back.
#[test]
fn simulate_input_when_a_slip_is_typed_should_underline_it_and_list_it_until_it_is_repaired() {
    // Arrange
    let mut shell = TypedProgram::new(&[("Program.cs", PROGRAM)]).expect("the project can be opened");
    assert_eq!((shell.found(), shell.wave_count()), (Vec::new(), 0), "nothing is wrong at first");

    let mut others: Vec<String> = Vec::new();
    for slip in SLIPS {
        shell.put_caret_behind(slip.behind);

        // Act
        if !slip.keys.is_empty() {
            shell.press(slip.keys);
        }
        shell.type_text(slip.typed);

        // Assert
        shell.wait_for_the_answer();
        let found: Vec<(String, u64)> = shell.found().into_iter().map(|(code, line, _)| (code, line)).collect();
        let expected: Vec<(String, u64)> = slip.found.iter().map(|(code, line)| ((*code).to_owned(), *line)).collect();
        if found != expected {
            others.push(format!("{}: found {found:?}, not {expected:?}, in {:?}", slip.what, shell.text()));
        }
        assert!(shell.wave_count() > 0, "{}: no line is drawn", slip.what);
        shell.wait_for_the_list(slip.what);
        shell.undo_until(PROGRAM);
        assert_eq!((shell.found(), shell.wave_count()), (Vec::new(), 0), "{} is repaired", slip.what);
        shell.wait_for_the_list(slip.what);
    }
    assert!(others.is_empty(), "other errors were found: {others:#?}");
}

/// Covers DIAG-023, DIAG-050 and DIAG-051: what the operator typed, a letter that is replaced by two braces, whichever way it goes away.
#[test]
fn simulate_input_when_a_letter_is_replaced_by_two_open_braces_should_say_that_one_is_not_closed() {
    // Arrange
    let mut shell = TypedProgram::new(&[("Program.cs", TOP_LEVEL)]).expect("the project can be opened");

    for keys in ["backspace", "shift-left delete", "ctrl-z"] {
        shell.paste(TOP_LEVEL);
        shell.put_caret_behind("// A program.\n");
        shell.type_text("x");
        shell.wait_for_the_answer();
        shell.wait_for_the_list(keys);
        assert!(!shell.listed().is_empty(), "{keys}: the letter is wrong");

        // Act
        shell.press(keys);
        shell.type_text("{{");

        // Assert
        shell.wait_for_the_answer();
        let found: Vec<String> = shell.found().into_iter().map(|(code, ..)| code).collect();
        assert_eq!(found, ["CS1513"], "{keys}: {:?}", shell.text());
        assert_eq!(shell.wave_count(), 1, "{keys}");
        shell.wait_for_the_list(keys);
    }
}

/// Covers DIAG-020, DIAG-027 and DIAG-050: a brace that is missing at the end of the file is missing behind the last text, also after more line breaks.
#[test]
fn simulate_input_when_empty_lines_follow_an_open_brace_should_show_the_error_at_the_brace() {
    // Arrange
    let mut shell = TypedProgram::new(&[("Program.cs", TOP_LEVEL)]).expect("the project can be opened");

    // Act
    shell.paste(&format!("{TOP_LEVEL}{{ {{\n\n"));

    // Assert: pasting has put the second brace on a line of its own.
    let expected = [("CS1513".to_owned(), 4, 6)];
    assert_eq!(shell.found(), expected);
    shell.wait_for_the_list("the braces are there");
    shell.put_caret_behind("{\n    {");
    shell.press("enter");
    shell.wait_for_the_answer();
    assert_eq!(shell.found(), expected);
    shell.wait_for_the_list("a line break was typed");
}

/// Covers DIAG-011, DIAG-050, DIAG-051 and DIAG-054: an edit makes something wrong in another file. The one that is open is in the list without being shown,
/// and has no entries any more once it is closed.
#[test]
fn simulate_input_when_an_edit_breaks_another_open_file_should_list_that_at_once_and_until_it_is_closed() {
    // Arrange
    let other_text = "internal static class Shelf\n{\n    public static int Size => 3;\n}\n";
    let mut shell = TypedProgram::new(&[("Program.cs", "Console.WriteLine(Shelf.Size);\n"), ("Shelf.cs", other_text)]).expect("the project can be opened");
    shell.open("Shelf.cs");
    shell.put_caret_behind("Size");

    // Act
    shell.type_text("s");

    // Assert
    shell.wait_for_the_answer();
    assert_eq!(shell.found(), [], "the edited file is in order");
    let expected = [("CS0117".to_owned(), 1, 25)];
    shell.wait_until("the error of the file that no tab shows is listed", || shell.listed() == expected);
    assert_eq!(shell.found(), [], "the edited file is still the one in front");
    shell.open("Program.cs");
    shell.wait_until("the other file is wrong", || !shell.found().is_empty() && shell.is_current());
    assert_eq!(shell.found(), expected);
    shell.wait_for_the_list("the other file is shown");
    shell.press("ctrl-f4");
    shell.wait_until("the entries of the closed file go", || shell.listed().is_empty());
}

/// Covers DIAG-055: the Source box shows the entries found while typing or leaves them out, at once.
#[test]
fn select_source_when_only_builds_are_chosen_should_leave_out_what_was_found_while_typing() {
    // Arrange
    let mut shell = TypedProgram::new(&[("Program.cs", TOP_LEVEL)]).expect("the project can be opened");
    shell.type_text("x");
    shell.wait_for_the_answer();
    shell.wait_for_the_list("a letter");
    let error_count = || read_state(&shell.context, "error-list.entries").pointer("/counts/errors/total").cloned().unwrap_or_default();
    let count_before = error_count();

    // Act
    run_command(&shell.context, "error-list.select-source", &[("name", "Build Only")]);

    // Assert
    shell.wait_until("no entry of a build is there", || shell.listed().is_empty());
    assert_eq!(error_count(), json!(0));
    assert_ne!(count_before, json!(0));
    run_command(&shell.context, "error-list.select-source", &[("name", "Live Analysis Only")]);
    shell.wait_for_the_list("they are chosen again");
}
