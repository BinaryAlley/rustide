//! Hostile-input tests for the Call Stack (specs/debugger/running-and-stepping.md, DEBUGRUN-050 to DEBUGRUN-056 and DEBUGRUN-110 to DEBUGRUN-119): answers that
//! no well-behaved debugger gives, and answers that come when they are not wanted any more. Whatever comes, nothing hangs, no old frame is shown as a present
//! one, and no file is opened that DEBUGRUN-081 forbids. Written from the specification by a session that knows no implementation.

use rustide_commands::CommandOutcome;
use rustide_debug_adapter::AdapterRequest;
use serde_json::{Value, json};

use crate::{
    call_stack_limits_shell::{COPY, CallStackLimitsShell, FRAMES, SELECT_ROW, SET_CURRENT, SWITCH, WINDOW, beginning, frame_at, frames_in, numbers},
    debug_limits_shell::{AGENT, failure},
};

/// The most frames that Rustide keeps (DEBUGRUN-056).
const MOST_FRAMES: usize = 1_000;

/// The most characters of the debugger's words in a place that has one line (DEBUGRUN-083).
const LONGEST_WORDS: usize = 4_096;

/// How many characters Rustide's own words around the debugger's may have.
const OWN_WORDS: usize = 300;

/// The name of the frame that was true at an earlier pause.
const STALE: &str = "Harbor.Stale()";

/// The name of the frame that is true now.
const FRESH: &str = "Harbor.Fresh()";

/// Paths that are not those of an ordinary file on this computer: devices, pipes, files on another computer, and relative ones. No computer has a name that
/// ends in `.invalid`.
const NO_ORDINARY_FILES: [&str; 17] = [
    r"\\.\NUL",
    "//./NUL",
    r"\\?\GLOBALROOT\Device\Null",
    r"\\.\pipe\rustide-test-that-nobody-serves",
    r"\\?\pipe\rustide-test-that-nobody-serves",
    "/dev/null",
    r"\\build-server.invalid\share\Vault.cs",
    "//build-server.invalid/share/Vault.cs",
    r"\\?\UNC\build-server.invalid\share\Vault.cs",
    r"\\.\UNC\build-server.invalid\share\Vault.cs",
    "file://build-server.invalid/share/Vault.cs",
    "Pier.cs",
    "./work/Pier.cs",
    r"\Pier.cs",
    "C:Pier.cs",
    " ",
    "\0",
];

/// Returns the body of an answer with one frame that is called `name`, in the solution's folder.
fn answer(paused: &CallStackLimitsShell, name: &str) -> Value {
    json!({"stackFrames": [paused.frame(name, "work/Pier.cs", 6)], "totalFrames": 1})
}

/// Returns how often the debugger was asked for frames so far.
fn times_asked(paused: &CallStackLimitsShell) -> usize {
    paused.program.requests().iter().filter(|request| matches!(request, AdapterRequest::StackTrace { .. })).count()
}

/// Returns the names of the frames that Rustide has.
fn names(paused: &CallStackLimitsShell) -> Vec<String> {
    frames_in(&paused.shell.state(FRAMES)).iter().filter_map(|frame| frame["name"].as_str().map(str::to_owned)).collect()
}

/// Returns in which state the session is.
fn session_state(paused: &CallStackLimitsShell) -> Value {
    paused.shell.state("debug.session").get("state").cloned().unwrap_or_default()
}

/// Returns whether `text` is one line without control characters that is no longer than the debugger's words may be.
fn is_one_short_line(text: &str) -> bool {
    !text.chars().any(char::is_control) && text.chars().count() <= 2 * LONGEST_WORDS + OWN_WORDS
}

/// Opens the workbench with the program paused at [`FRESH`], pauses it again and holds the answer about the frames of that pause, which has [`STALE`].
///
/// # Errors
///
/// Returns what could not be set up or did not happen.
fn shell_with_a_held_answer() -> Result<CallStackLimitsShell, String> {
    let paused = CallStackLimitsShell::new()?;
    paused.pause_in(vec![paused.frame(FRESH, "work/Pier.cs", 6)])?;
    paused.shell.fake_adapter.hold_next_frames(answer(&paused, STALE));
    let asked_before = times_asked(&paused);
    paused.begin_pause()?;
    if paused.wait_until(|waiting| times_asked(waiting) > asked_before) { Ok(paused) } else { Err("no frames are asked for".to_owned()) }
}

/// Covers DEBUGRUN-056 (a debugger that lists what it was not asked for): of 5,000 frames the newest 1,000 are kept, whatever the debugger says how many there
/// are. How many are not listed is told only when the total is larger than the number of those that are.
#[test]
fn frames_when_the_debugger_lists_more_than_it_was_asked_for_should_be_the_newest_thousand() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let _window = paused.shell.open_window().expect("the main window opens");
    let frames: Vec<Value> = (1..=5_000).map(|number| paused.frame(&format!("Harbor.Dive{number}()"), "work/Pier.cs", 6)).collect();
    let totals = [(json!(5_000), Some(4_000)), (json!(0), None), (json!(3), None), (json!(1_000), None), (json!(u64::MAX), Some(u64::MAX - 1_000))];

    for (total, expected) in totals {
        // Act
        paused.shell.fake_adapter.answer_frames_with(json!({"stackFrames": frames, "totalFrames": total}));
        paused.pause().expect("the program pauses");
        let state = paused.shell.state(FRAMES);

        // Assert
        let listed = numbers(&state);
        assert_eq!((listed.len(), listed.first(), listed.last()), (MOST_FRAMES, Some(&1), Some(&1_000)), "{total}");
        assert_eq!(state.get("notListedCount").and_then(Value::as_u64), expected, "{total}");
        assert!(names(&paused).last().is_some_and(|name| name.contains("Dive1000()")), "{total}");
        let beyond = paused.shell.run_as_a_person(SELECT_ROW, &[("frame", "1001")]);
        assert!(!failure(&beyond).is_empty(), "{total}: {beyond:?}");
    }
}

/// Covers DEBUGRUN-110 and DEBUGRUN-118 with DEBUGRUN-083: names of a megabyte, of frames and of their module, with line ends, tabs and other control
/// characters. Every state has them in one short line, and Copy puts one line with one tab on the clipboard for each row, so that a program cannot make up rows
/// in what is pasted.
#[test]
fn copy_when_names_are_long_and_have_line_ends_should_put_one_short_line_for_each_row_on_the_clipboard() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let _window = paused.shell.open_window().expect("the main window opens");
    paused.shell.run_as_a_person("view.call-stack", &[]);
    let hostile = |word: &str| format!("{word}\r\nHarbor.Forged() Line 1\tC#\n\0\u{1b}[31m\u{85}{}", "x".repeat(1_000_000));
    paused.program.report("module", json!({"reason": "new", "module": {"id": "m", "name": hostile("module"), "path": hostile("path")}}));
    let external = json!({"id": 11, "name": hostile("Outer"), "line": 0, "column": 0});
    let frames = vec![paused.frame(&hostile("Inner"), "work/Pier.cs", 6), external, paused.frame("Harbor.Main()", "work/Quay.cs", 1)];

    // Act
    paused.pause_in(frames).expect("the program pauses");
    paused.shell.run_as_a_person("call-stack.show-external-code", &[]);
    let selecting = paused.shell.run_as_a_person("call-stack.select-all", &[]);
    let copying = paused.shell.run_as_a_person(COPY, &[]);

    // Assert
    let told = names(&paused);
    let copied = paused.clipboard();
    let lines: Vec<&str> = copied.trim_end_matches(['\r', '\n']).split('\n').collect();
    assert_eq!((selecting, copying), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(told.len() == 3 && told.iter().all(|name| is_one_short_line(name)), "{:?}", told.iter().map(String::len).collect::<Vec<usize>>());
    assert_eq!(lines.len(), 3, "{} characters", copied.len());
    for line in lines {
        let parts: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
        assert!(parts.len() == 2 && parts.iter().all(|part| is_one_short_line(part)), "{} parts, {} characters", parts.len(), line.len());
    }
    let window = paused.shell.state(WINDOW).to_string();
    assert!(!window.contains(r"\n") && window.chars().count() < 100_000, "{} characters", window.chars().count());
}

/// Covers DEBUGRUN-056 with DEBUGRUN-083: the words with which a debugger refuses to list the frames have line ends and a megabyte. They are one short line in
/// the state, the window and the status bar.
#[test]
fn reason_when_the_debugger_refuses_with_a_hostile_text_should_be_one_short_line() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let _window = paused.shell.open_window().expect("the main window opens");
    paused.shell.run_as_a_person("view.call-stack", &[]);
    paused.shell.fake_adapter.refuse("stackTrace", &format!("no pears\r\n\t\0\u{1b}[31m\u{85}{}", "x".repeat(1_000_000)));

    // Act
    paused.pause().expect("the program pauses");

    // Assert
    let reason = paused.shell.state(FRAMES)["reason"].as_str().unwrap_or_default().to_owned();
    assert!(reason.contains("no pears") && reason.chars().count() <= LONGEST_WORDS + OWN_WORDS && is_one_short_line(&reason), "{} characters", reason.len());
    for state in [WINDOW, "shell.status-bar"] {
        let told = paused.shell.state(state).to_string();
        assert!(!told.contains(r"\n") && !told.contains(r"\u001b") && told.chars().count() < 100_000, "{state}: {} characters", told.chars().count());
    }
}

/// Covers DEBUGRUN-081 with DEBUGRUN-112 and DEBUGRUN-117: the sources of frames are devices, pipes, files on another computer and relative paths. A person who
/// chooses such a frame, by its number or by its row, gets nothing opened and is told so; an agent is not told of the frame, and its refusal is that for a
/// frame that is not there.
#[test]
fn set_current_frame_when_the_source_is_no_ordinary_file_should_open_nothing() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let mut frames = vec![paused.frame("Harbor.Nail()", "work/Pier.cs", 6)];
    frames.extend(NO_ORDINARY_FILES.iter().map(|path| frame_at("Walrus.Dive()", path, 1)));
    paused.pause_in(frames).expect("the program pauses");
    let is_told = paused.wait_until(|waiting| numbers(&waiting.shell.state_for(AGENT, FRAMES)).contains(&1));
    let opened_before = paused.shell.open_files();
    let absent = paused.shell.run_as_an_agent(&[], SET_CURRENT, &[("frame", "99")]);

    for (index, path) in NO_ORDINARY_FILES.iter().enumerate() {
        let number = (index + 2).to_string();

        // Act
        let of_agent = paused.shell.run_as_an_agent(&[], SET_CURRENT, &[("frame", &number)]);
        paused.shell.run_as_a_person("edit.encapsulate-field", &[]);
        let status_before = paused.shell.state("shell.status-bar");
        let choosing = paused.shell.run_as_a_person(SET_CURRENT, &[("frame", &number)]);
        let is_said = !failure(&choosing).is_empty() || paused.shell.state("shell.status-bar") != status_before;
        paused.shell.run_as_a_person(SELECT_ROW, &[("frame", &number)]);
        paused.shell.run_as_a_person(SWITCH, &[]);

        // Assert
        assert_eq!(paused.shell.open_files(), opened_before, "{path:?}: {choosing:?}");
        assert!(is_said, "{path:?}: {choosing:?}");
        assert_eq!(failure(&of_agent), failure(&absent).replace("99", &number), "{path:?}");
        assert_eq!(session_state(&paused), json!("paused"), "{path:?}");
    }
    assert_eq!((is_told, numbers(&paused.shell.state_for(AGENT, FRAMES))), (true, vec![1]));
}

/// Covers DEBUGRUN-044 and DEBUGRUN-052: a frame at a line that its file does not have, before the first or far beyond the last, or that ends before it begins.
/// Choosing it ends, the session stays paused, and another frame can be chosen afterwards.
#[test]
fn set_current_frame_when_the_file_has_no_such_line_should_keep_the_session() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let _window = paused.shell.open_window().expect("the main window opens");
    let mut frames = vec![paused.frame("Harbor.Nail()", "work/Pier.cs", 6)];
    frames.extend([0, 4, 4_000_000, u64::from(u32::MAX)].map(|line| paused.frame("Harbor.Main()", "work/Quay.cs", line)));
    let mut backwards = paused.frame("Harbor.Main()", "work/Quay.cs", 3);
    backwards["column"] = json!(u32::MAX);
    backwards["endLine"] = json!(1);
    backwards["endColumn"] = json!(0);
    frames.push(backwards);
    paused.pause_in(frames).expect("the program pauses");

    for number in ["2", "3", "4", "5", "6"] {
        // Act
        let choosing = paused.shell.run_as_a_person(SET_CURRENT, &[("frame", number)]);
        let going_back = paused.shell.run_as_a_person(SET_CURRENT, &[("frame", "1")]);
        let is_back = paused.wait_until(|waiting| waiting.shell.active_file() == "Pier.cs");

        // Assert
        assert!(!matches!(choosing, CommandOutcome::Unknown | CommandOutcome::NotImplemented { .. }), "frame {number}: {choosing:?}");
        assert_eq!((going_back, is_back, session_state(&paused)), (CommandOutcome::Completed, true, json!("paused")), "frame {number}");
    }
    assert_eq!(numbers(&paused.shell.state(FRAMES)), [1, 2, 3, 4, 5, 6]);
}

/// Covers DEBUGRUN-112 (one current frame): a debugger gives all frames the same number of its own. The one that is chosen is the current one, and no other.
#[test]
fn set_current_frame_when_all_frames_have_the_same_id_should_make_only_the_chosen_one_current() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    paused.pause_in((0..4).map(|_| paused.frame("Harbor.Nail()", "work/Pier.cs", 6)).collect()).expect("the program pauses");

    // Act
    let choosing = paused.shell.run_as_a_person(SET_CURRENT, &[("frame", "3")]);

    // Assert
    let current: Vec<bool> = frames_in(&paused.shell.state(FRAMES)).iter().map(|frame| frame["isCurrent"] == json!(true)).collect();
    assert_eq!((choosing, current), (CommandOutcome::Completed, vec![false, false, true, false]));
}

/// Covers DEBUGRUN-026 and DEBUGRUN-056 with AGENTS.md rule 25 (nothing hangs): the module of a frame is no text, or a field of the frame is not what the
/// protocol says. The frames come, or a reason, or the session ends; the frames of the pause before are not shown in any case.
#[test]
fn frames_when_a_field_is_not_what_the_protocol_says_should_not_wait_for_ever() {
    let fields = [
        ("moduleId", json!(7)),
        ("moduleId", json!(u64::MAX)),
        ("moduleId", json!(null)),
        ("moduleId", json!({"id": "m"})),
        ("moduleId", json!(["m"])),
        ("moduleId", json!("m".repeat(1_000_000))),
        ("name", json!(null)),
        ("line", json!(-1)),
        ("line", json!(4_294_967_296_u64)),
        ("source", json!("Pier.cs")),
        ("source", json!({"name": "a name", "path": 5})),
    ];
    for (field, value) in fields {
        // Arrange
        let case: String = format!("{field}: {value}").chars().take(60).collect();
        let paused = CallStackLimitsShell::new().expect("the program pauses");
        paused.pause_in(vec![paused.frame(STALE, "work/Pier.cs", 6)]).expect("the program pauses");
        let mut hostile = paused.frame(FRESH, "work/Pier.cs", 6);
        hostile[field] = value;
        paused.shell.fake_adapter.set_frames(vec![hostile]);

        // Act
        paused.program.pause("breakpoint");
        let has_ended = |waiting: &CallStackLimitsShell| session_state(waiting) != json!("paused") || waiting.shell.state(FRAMES).get("reason").is_some();
        let has_come = paused.wait_until(|waiting| {
            has_ended(waiting) || frames_in(&waiting.shell.state(FRAMES)).iter().any(|frame| frame["name"] != json!(null) && !frame.to_string().contains(STALE))
        });
        paused.shell.settle();

        // Assert
        assert!(has_come, "{case}: {}", beginning(&paused.shell.state(FRAMES)));
        assert!(!names(&paused).iter().any(|name| name.contains(STALE)), "{case}: {:?}", names(&paused));
    }
}

/// Covers DEBUGRUN-050 with DEBUGRUN-083: a debugger tells of 20,000 modules, some with names of a megabyte, before the program pauses. The frames come all the
/// same, each in one short line.
#[test]
fn frames_when_the_debugger_tells_of_very_many_modules_should_come() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let long = "x".repeat(1_000_000);
    for number in 0..20_000 {
        let name = if number % 2_000 == 0 { format!("{number}{long}") } else { format!("Harbor{number}.dll") };
        paused.program.report("module", json!({"reason": "new", "module": {"id": number.to_string(), "name": name, "path": "x"}}));
    }
    let mut frames = vec![paused.frame("Harbor.Nail()", "work/Pier.cs", 6), paused.frame("Harbor.Main()", "work/Quay.cs", 1)];
    frames[0]["moduleId"] = json!("4000");

    // Act
    let has_paused = paused.pause_in(frames);

    // Assert
    let told = names(&paused);
    assert_eq!((has_paused, told.len()), (Ok(()), 2));
    assert!(told.iter().all(|name| is_one_short_line(name)), "{:?}", told.iter().map(String::len).collect::<Vec<usize>>());
}

/// Covers DEBUGRUN-116 and DEBUGRUN-027 with AGENTS.md rule 25: the frames of an earlier pause come after those of the next one. Until the debugger has
/// answered no frame is told, and afterwards those of the present pause stay.
#[test]
fn frames_when_the_answer_of_an_earlier_pause_comes_last_should_stay_the_present_ones() {
    // Arrange
    let paused = shell_with_a_held_answer().expect("the answer is held");
    let while_held = paused.shell.state(FRAMES);

    // Act
    paused.pause().expect("the program pauses");
    let before = paused.shell.state(FRAMES);
    let is_late = paused.answer_late();

    // Assert
    assert_eq!((while_held.get("frames"), is_late), (None, true), "{while_held}");
    assert!(names(&paused).iter().any(|name| name.contains(FRESH)), "{before}");
    assert_eq!(paused.shell.state(FRAMES), before);
}

/// Covers DEBUGRUN-055, DEBUGRUN-112 and DEBUGRUN-119 with AGENTS.md rule 25: the frames come when the program runs on already. The Call Stack stays empty, and
/// no frame can be chosen or selected.
#[test]
fn frames_when_the_answer_comes_while_the_program_runs_should_not_be_shown() {
    // Arrange
    let paused = shell_with_a_held_answer().expect("the answer is held");
    let opened_before = paused.shell.open_files();

    // Act
    paused.program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
    let is_running = paused.wait_until(|waiting| session_state(waiting) == json!("running"));
    let is_late = paused.answer_late();
    let outcomes = [SET_CURRENT, SELECT_ROW].map(|id| paused.shell.run_as_a_person(id, &[("frame", "1")]));

    // Assert
    assert_eq!((is_running, is_late, paused.shell.state(FRAMES)), (true, true, json!({})));
    assert!(!paused.shell.state(WINDOW).to_string().contains(STALE), "{}", paused.shell.state(WINDOW));
    assert!(outcomes.iter().all(|outcome| !failure(outcome).is_empty()), "{outcomes:?}");
    assert_eq!(paused.shell.open_files(), opened_before);
}

/// Covers DEBUGRUN-055 and DEBUGRUN-112 with AGENTS.md rule 25: the session ends, as it should or because the debugger breaks down, while the frames are asked
/// for. The Call Stack is empty then, also after a late answer.
#[test]
fn frames_when_the_session_ends_before_the_answer_should_be_empty() {
    for breaks_down in [false, true] {
        // Arrange
        let paused = shell_with_a_held_answer().expect("the answer is held");

        // Act
        if breaks_down {
            paused.program.crash();
        } else {
            paused.program.exit(0);
        }
        paused.program.answer_late();
        let has_ended = paused.wait_until(|waiting| session_state(waiting) == json!("stopped"));
        paused.shell.settle();

        // Assert
        assert_eq!((has_ended, paused.shell.state(FRAMES)), (true, json!({})), "breaks down: {breaks_down}");
        assert!(!paused.shell.state(WINDOW).to_string().contains("Harbor."), "breaks down: {breaks_down}: {}", paused.shell.state(WINDOW));
    }
}
