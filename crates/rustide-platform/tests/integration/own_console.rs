//! Integration tests of [`OwnConsole`] in a console without a window (DEBUGRUN-141, DEBUGRUN-142). The program in the console is this test program itself, of
//! which only [`console_program_when_started_by_a_test_should_use_its_console`] runs there.

use std::{
    collections::BTreeMap,
    env, fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use rustide_platform::{OwnConsole, fixtures::HiddenConsole};

/// Names the file into which the program in the console writes what it has seen. Without it that test has nothing to do.
const REPORT_VARIABLE: &str = "RUSTIDE_TEST_OWN_CONSOLE_REPORT";

/// How long a test waits for the program. It only guards against a test hanging.
const PATIENCE: Duration = Duration::from_secs(60);

/// What the program in the console writes when Enter was pressed.
const ENTERED: &str = "entered";

/// Waits until the file at `report` holds `text`, and returns whether it does.
fn wait_for_report(report: &Path, text: &str) -> bool {
    let deadline = Instant::now() + PATIENCE;
    while Instant::now() < deadline {
        if fs::read_to_string(report).is_ok_and(|content| content.contains(text)) {
            return true;
        }
        thread::park_timeout(Duration::from_millis(5));
    }
    false
}

/// Uses the console in place of a program, when [`own_console_when_a_program_has_one_should_be_shown_written_to_and_read`] has started this.
#[test]
fn console_program_when_started_by_a_test_should_use_its_console() {
    let Some(report) = env::var_os(REPORT_VARIABLE) else { return };
    OwnConsole::take().expect("the program has a console");
    OwnConsole::set_title("Own\0 title").expect("the console takes a title");
    // Keys that came before do not count.
    thread::park_timeout(Duration::from_millis(500));
    OwnConsole::ask("\r\nPress Enter \u{4E2D}.").expect("the console takes a text");
    let lines = OwnConsole::visible_lines().expect("the console can be read");
    fs::write(&report, lines.join("\n")).expect("the report can be written");
    OwnConsole::wait_for_enter().expect("the console can be read");
    fs::write(&report, ENTERED).expect("the report can be written");
}

/// Covers DEBUGRUN-141 and DEBUGRUN-142: the program sees what its console shows, Ctrl+C does not end it, Enter that was pressed before the question does not
/// count, and Enter after it does.
#[test]
fn own_console_when_a_program_has_one_should_be_shown_written_to_and_read() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let report = folder.path().join("report.txt");
    let variables = BTreeMap::from([(REPORT_VARIABLE.to_owned(), report.to_string_lossy().into_owned())]);
    let program = env::current_exe().expect("this program is a file");
    let test = "own_console::console_program_when_started_by_a_test_should_use_its_console";

    // Act
    let mut console = HiddenConsole::start(&program, &[test, "--exact", "--nocapture"], &variables).expect("the console can be made");
    console.type_keys("\r\r").expect("the console takes keys");
    let is_asked = wait_for_report(&report, "Press Enter");
    let shown = fs::read_to_string(&report).expect("the report can be read");
    console.type_keys("\u{3}").expect("the console takes keys");
    let ended_early = console.wait(Duration::from_millis(500)).expect("the program can be asked");
    let has_entered_early = fs::read_to_string(&report).is_ok_and(|content| content == ENTERED);
    console.type_keys("\r").expect("the console takes keys");
    let has_entered = wait_for_report(&report, ENTERED);

    // Assert
    assert!(is_asked && shown.lines().any(|line| line.trim_end() == "Press Enter \u{4E2D}."), "{shown}");
    assert_eq!((ended_early, has_entered_early, has_entered), (None, false, true));
    assert!(console.drawn().contains("Own title"), "{}", console.drawn().escape_debug());
}
