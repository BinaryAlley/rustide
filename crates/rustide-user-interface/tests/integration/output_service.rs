//! Integration tests for [`OutputService`] with the shell's commands and states (specs/build/output-window.md, the parts that need no window).

use std::{env, fs, path::Path};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome, ReadingNeeds};
use rustide_user_interface::{ClosedFolder, ClosedFolders, CommandDispatcher, OutputService, READ_THE_CLIPBOARD, StatePart, StateRegistry, register_mcp};
use rustide_workspace::{FilePlace, OutputEntry, OutputMessage, OutputText, Severity};
use serde_json::{Value, json};

use crate::file_command_shell::{FileCommandShell, UNTOUCHED};

/// A word that a message about a file in a closed folder has from that file.
const CLOSED_WORD: &str = "Zanzibar";

/// What an agent reads in the place of such a message, as in the Error List.
const WITHHELD: &str = "The text is not shown, because the file is in a folder that is closed to AI agents.";

/// Returns the entry that a tool's plain `text` is written as.
fn plain(text: &str) -> OutputEntry {
    OutputEntry { text: text.to_owned(), project_number: None, message: None }
}

/// Returns the entry of the error `text` at line `line` and column `column` of the file at `path`.
fn error(text: &str, path: &Path, line: u32, column: Option<u32>) -> OutputEntry {
    let place = FilePlace { path: path.to_path_buf(), line, column };
    OutputEntry { text: text.to_owned(), project_number: Some(2), message: Some(OutputMessage { severity: Severity::Error, place: Some(place) }) }
}

/// Registers the output `name` in `shell`.
fn register(shell: &FileCommandShell, name: &'static str) -> Result<OutputText, &'static str> {
    shell.context.update(|app| OutputService::register(app, name))
}

/// Returns the fields `outputs`, `selected` and `lineCount` of the state `output.text`.
fn shown(shell: &FileCommandShell) -> (Value, Value, Value) {
    let state = shell.state("output.text");
    let field = |name: &str| state.get(name).cloned().unwrap_or_default();
    (field("outputs"), field("selected"), field("lineCount"))
}

/// Covers OUTPUT-010 and OUTPUT-011: the list holds what was written to, by name; writing does not choose another output.
#[test]
fn register_when_features_write_should_list_their_outputs_by_name_and_keep_the_chosen_one() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let tests = register(&shell, "Tests").expect("the name is new");
    let build = register(&shell, "Build").expect("the name is new");
    let _unwritten = register(&shell, "Git").expect("the name is new");
    let nothing_written = shown(&shell);

    // Act
    tests.append([plain("one"), plain("two")]);
    shell.settle();
    let first_written = shown(&shell);
    build.append([plain("three")]);
    shell.settle();
    let second_written = shown(&shell);

    // Assert
    assert_eq!(nothing_written, (json!([]), Value::Null, json!(0)));
    assert_eq!(first_written, (json!(["Tests"]), json!("Tests"), json!(2)));
    assert_eq!(second_written, (json!(["Build", "Tests"]), json!("Tests"), json!(2)));
}

#[test]
fn register_when_the_name_is_taken_should_refuse_it() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let first = register(&shell, "Build").expect("the name is new");

    // Act
    let second = register(&shell, "Build");

    // Assert
    assert_eq!(second.map(|_| ()), Err("Build"));
    first.append([plain("still there")]);
    shell.settle();
    assert_eq!(shown(&shell).2, json!(1));
}

/// Covers DEBUGRUN-082 for every feature: an output is withheld from agents because it was registered so, with the permission that it names, and another one
/// is not. The permission counts as needed at once, and a name that is taken is refused as without one.
#[test]
fn register_sensitive_when_an_agent_reads_the_output_should_withhold_it_until_its_permission_is_on() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    shell.context.update(register_mcp).expect("the names are new");
    let register_private = |name| shell.context.update(|app| OutputService::register_sensitive(app, name, &READ_THE_CLIPBOARD));
    let private = register_private("Private").expect("the name is new");
    let public = register(&shell, "Public").expect("the name is new");
    let taken = register_private("Public").map(|_| ());
    private.append([plain("a password")]);
    public.append([plain("nothing private")]);
    shell.settle();
    let read_with = |name: &str, names_on: &[&'static str]| {
        shell.run("output.select-source", &[("name", name)]);
        let names_on = names_on.iter().copied().collect();
        shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| StateRegistry::read(agent_app, "output.text"))
        })
    };

    // Act
    let [withheld, with_another, allowed, of_the_other] =
        [("Private", vec![]), ("Private", vec!["Read Program Output"]), ("Private", vec![READ_THE_CLIPBOARD.name]), ("Public", vec![])]
            .map(|(name, names_on)| read_with(name, &names_on).unwrap_or_default());

    // Assert
    assert_eq!(taken, Err("Public"));
    let permissions = shell.state("mcp.permissions");
    let is_needed = |entry: &Value| entry.get("name") == Some(&json!(READ_THE_CLIPBOARD.name)) && entry.get("isImplemented") == Some(&json!(true));
    assert!(permissions.as_array().is_some_and(|entries| entries.iter().any(is_needed)), "{permissions}");
    assert_eq!(with_another, withheld, "another permission does not count");
    assert_eq!((withheld.get("selected"), withheld.get("lines"), withheld.get("lineCount")), (Some(&json!("Private")), Some(&json!([])), Some(&Value::Null)));
    assert!(withheld.get("withheld").and_then(Value::as_str).is_some_and(|told| told.contains(READ_THE_CLIPBOARD.name)), "{withheld}");
    for (state, text) in [(allowed, "a password"), (of_the_other, "nothing private")] {
        assert!(state.get("withheld").is_none() && state.to_string().contains(text), "{state}");
    }
    let permission_of = |name: &str| shell.context.update(|app| OutputService::global(app).read(app).permission_of(name));
    assert_eq!((permission_of("Private"), permission_of("Public"), permission_of("Unknown")), (Some(&READ_THE_CLIPBOARD), None, None));
}

/// Covers OUTPUT-061 for choosing the output.
#[test]
fn select_source_when_run_should_choose_a_listed_output_and_refuse_others() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let outputs = ["Build", "Tests", "Git"].map(|name| register(&shell, name).expect("the name is new"));
    outputs[0].append([plain("one")]);
    outputs[1].append([plain("two"), plain("three")]);
    shell.settle();

    // Act
    let chosen = shell.run("output.select-source", &[("name", "Tests")]);
    let after_choosing = shown(&shell);
    let refused = ["Git", "build", ""].map(|name| shell.run("output.select-source", &[("name", name)]));

    // Assert
    assert_eq!(chosen, CommandOutcome::Completed);
    assert_eq!((after_choosing.1, after_choosing.2), (json!("Tests"), json!(2)));
    for outcome in refused {
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "unexpected outcome: {outcome:?}");
    }
    assert_eq!(shown(&shell).1, json!("Tests"));
}

/// Covers OUTPUT-005 and OUTPUT-010: an output that was written to stays listed and chosen when its feature empties it.
#[test]
fn output_text_when_a_feature_empties_its_output_should_still_list_and_show_it() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let output = register(&shell, "Build").expect("the name is new");
    output.append([plain("one")]);
    shell.settle();

    // Act
    output.clear();
    shell.settle();

    // Assert
    assert_eq!(shown(&shell), (json!(["Build"]), json!("Build"), json!(0)));
}

/// Covers BUILD-050 for every feature: one that starts work can choose its output, also before anything is written to it.
#[test]
fn choose_when_nothing_was_written_yet_should_list_and_show_the_output() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let other = register(&shell, "Git").expect("the name is new");
    let _build = register(&shell, "Build").expect("the name is new");
    other.append([plain("one")]);
    shell.settle();

    // Act
    let known = shell.context.update(|app| OutputService::choose(app, "Build"));
    let unknown = shell.context.update(|app| OutputService::choose(app, "Unknown"));

    // Assert
    assert!(known, "the output was not chosen");
    assert!(!unknown, "an output that no feature registered was chosen");
    assert_eq!(shown(&shell), (json!(["Build", "Git"]), json!("Build"), json!(0)));
}

/// Covers OUTPUT-060, OUTCOLOR-090 and LONGSTATE-020: a part of the lines, with what is known of each.
#[test]
fn output_text_when_read_in_parts_should_return_the_lines_asked_for() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let output = register(&shell, "Build").expect("the name is new");
    let path = Path::new("/shop/Customer.cs");
    let no_place = OutputEntry { message: Some(OutputMessage { severity: Severity::Warning, place: None }), ..plain("a warning") };
    output.append([plain("zero"), error("broken", path, 3, Some(23)), no_place]);
    output.append((0..5_000).map(|_| plain("more")));
    shell.settle();

    // Act
    let read = |start: usize, count: usize| {
        shell.context.read(|app| StateRegistry::read_part(app, "output.text", StatePart::new(Some(start), Some(count)))).expect("the state is long")
    };
    let (part, past_the_end, unlimited) = (read(1, 2), read(9_000, 2), read(0, 5_000));

    // Assert
    let message = json!({ "severity": "error", "file": path.display().to_string(), "line": 3, "column": 23 });
    let expected = json!([
        { "text": "2>broken", "isCut": false, "project": 2, "message": message, "kind": "error", "kindSource": "data" },
        {
            "text": "a warning",
            "isCut": false,
            "project": null,
            "message": { "severity": "warning", "file": null, "line": null, "column": null },
            "kind": "warning",
            "kindSource": "data",
        },
    ]);
    assert_eq!(part["lines"], expected);
    assert_eq!((&part["firstLine"], &part["lineCount"], &part["removedLineCount"]), (&json!(1), &json!(5_003), &json!(0)));
    assert_eq!((&past_the_end["firstLine"], &past_the_end["lines"]), (&json!(9_000), &json!([])));
    assert_eq!(unlimited["lines"].as_array().map(Vec::len), Some(StatePart::MAXIMUM_COUNT));
}

/// Covers OUTPUT-060: a very long line is cut, and says so. The cut never splits a character.
#[test]
fn output_text_when_a_line_is_very_long_should_cut_it_and_say_so() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let output = register(&shell, "Build").expect("the name is new");
    output.append([plain(&"𝄞".repeat(10_000)), plain(&"𝄞".repeat(10_001))]);
    shell.settle();

    // Act
    let state = shell.state("output.text");

    // Assert
    let lines = state["lines"].as_array().expect("the state lists the lines");
    let read: Vec<_> = lines.iter().map(|line| (line["text"].as_str().map(|text| text.chars().count()), line["isCut"].as_bool())).collect();
    assert_eq!(read, [(Some(10_000), Some(false)), (Some(10_000), Some(true))]);
}

/// Covers OUTPUT-060 and LONGSTATE-012: a thousand of the longest lines are too much for one answer. Each answer has 4 MiB of lines at most, and reading on
/// from its end gives every line.
#[test]
fn output_text_when_the_lines_are_too_much_for_an_answer_should_return_those_that_fit() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let output = register(&shell, "Build").expect("the name is new");
    output.append((0..500).map(|index| plain(&format!("{index} {}", "ð„ž".repeat(9_000)))));
    shell.settle();
    let mut starts = Vec::new();

    // Act
    while starts.len() < 500 {
        let part = StatePart::new(Some(starts.len()), Some(1_000));
        let state = shell.context.read(|app| StateRegistry::read_part(app, "output.text", part)).expect("the state is long");
        let lines = state["lines"].as_array().expect("the state lists the lines");
        assert!(!lines.is_empty() && state["lines"].to_string().len() <= 4 * 1024 * 1024, "{} lines from {} on", lines.len(), part.start());
        starts.extend(lines.iter().filter_map(|line| line["text"].as_str()?.split(' ').next()?.parse::<usize>().ok()));
    }

    // Assert
    assert_eq!(starts, (0..500).collect::<Vec<usize>>());
}

/// Covers OUTPUT-013: outputs live until the solution is closed. The feature can write again afterwards.
#[test]
fn output_text_when_the_solution_is_closed_should_be_empty() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let output = register(&shell, "Build").expect("the name is new");
    shell.open_solution().expect("the solution can be written");
    output.append([plain("one")]);
    shell.settle();

    // Act
    shell.close_solution();

    // Assert
    assert_eq!(shown(&shell), (json!([]), Value::Null, json!(0)));
    output.append([plain("two")]);
    shell.settle();
    assert_eq!(shown(&shell), (json!(["Build"]), json!("Build"), json!(1)));
}

/// Covers OUTPUT-050, OUTPUT-052 and OUTPUT-061: the place is opened where it is after the edits made since it was written. Columns count UTF-16 units.
#[test]
fn go_to_message_when_the_line_has_a_place_should_open_it_there() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let output = register(&shell, "Build").expect("the name is new");
    let folder = tempfile::tempdir().expect("a folder can be made");
    let path = folder.path().join("Customer.txt");
    fs::write(&path, "one\né𝄞x\nthree\n").expect("the file can be written");
    output.append([plain("first"), error("broken", &path, 2, Some(4)), error("no column", &path, 3, None)]);
    shell.settle();
    shell.run("file.open-file", &[("path", &path.to_string_lossy())]);
    shell.set_lines(&path, &["one", "é𝄞x", "three"]);

    // Act
    let outcome = shell.run("output.go-to-message", &[("line", "1")]);
    let caret = shell.caret(&path);
    shell.run("output.go-to-message", &[("line", "2")]);
    let caret_without_column = shell.caret(&path);
    shell.insert_lines(&path, 0, 2);
    shell.set_lines(&path, &["", "", "one", "é𝄞x", "three"]);
    shell.run("output.go-to-message", &[("line", "1")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(caret, Some((1, "é𝄞".len())));
    assert_eq!(caret_without_column, Some((2, 0)));
    assert_eq!(shell.caret(&path), Some((3, "é𝄞".len())));
}

/// Covers OUTPUT-061 and AGENTS.md rule 30: a line that names no place, and one that is not there, says why and opens nothing.
#[test]
fn go_to_message_when_there_is_nothing_to_open_should_say_why() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let output = register(&shell, "Build").expect("the name is new");
    let folder = tempfile::tempdir().expect("a folder can be made");
    output.append([plain("no message"), error("a message", &folder.path().join("Customer.txt"), 1, Some(1))]);
    shell.settle();
    shell.set_status(UNTOUCHED);

    for line in ["0", "2", "-1", "one", "99999999999999999999999"] {
        // Act
        let outcome = shell.run("output.go-to-message", &[("line", line)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "line: {line}, unexpected outcome: {outcome:?}");
        assert_ne!(shell.status(), UNTOUCHED, "line: {line}");
    }
    assert!(shell.tabs().0.is_empty(), "a document was opened");
}

/// Covers OUTPUT-052: a file that is gone is opened as any other, since nothing asks the disk on the way. What its document then says is up to its editor.
#[test]
fn go_to_message_when_the_file_is_gone_should_open_its_document() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let output = register(&shell, "Build").expect("the name is new");
    let folder = tempfile::tempdir().expect("a folder can be made");
    let path = folder.path().join("Gone.txt");
    output.append([error("gone", &path, 1, Some(1))]);
    shell.settle();

    // Act
    let outcome = shell.run("output.go-to-message", &[("line", "0")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.tabs(), (vec![path.clone()], Some(path)));
}

/// Covers OUTPUT-060, OUTPUT-020 and OUTPUT-031 without the window: how the output is read, and the commands that work on it all the same.
#[test]
fn select_all_and_copy_when_there_is_no_window_should_work_on_the_chosen_output() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let output = register(&shell, "Build").expect("the name is new");
    output.append([plain("one"), plain("zwei ü")]);
    shell.settle();
    let nothing_selected = shell.run("output.copy", &[]);
    let field = |name: &str| shell.state("output.text").get(name).cloned().unwrap_or_default();
    let before = ["isFollowing", "isWrapping", "firstVisibleLine", "caret", "openedLine"].map(field);

    // Act
    let outcomes = (shell.run("output.select-all", &[]), shell.run("output.copy", &[]));

    // Assert
    assert!(matches!(nothing_selected, CommandOutcome::Failed { .. }), "{nothing_selected:?}");
    assert_eq!(before, [json!(true), json!(false), json!(0), json!({ "line": 1, "character": 6 }), Value::Null]);
    assert_eq!(outcomes, (CommandOutcome::Completed, CommandOutcome::Completed));
    let copied = shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    assert_eq!(copied, format!("one{}zwei ü", if cfg!(windows) { "\r\n" } else { "\n" }));
    assert_eq!((field("isFollowing"), field("caret")), (json!(false), json!({ "line": 1, "character": 6 })));
}

/// Covers OUTPUT-030 and AGENTS.md rule 24: a very long text is put together in the background, and all of it arrives.
#[test]
fn copy_when_the_selection_is_very_long_should_put_all_of_it_on_the_clipboard() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let output = register(&shell, "Build").expect("the name is new");
    let line = "x".repeat(1_000);
    output.append((0..3_000).map(|_| plain(&line)));
    shell.settle();
    shell.run("output.select-all", &[]);

    // Act
    let outcome = shell.run("output.copy", &[]);
    shell.settle();

    // Assert
    let copied = shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    assert_eq!((outcome, copied.lines().count()), (CommandOutcome::Completed, 3_000));
    assert!(copied.lines().all(|copied_line| copied_line == line), "a line is not as it was written");
}

/// Covers OUTPUT-063 and AGENTS.md rule 24: also from a very long text, which is put together in the background, an agent copies no line about a file in a
/// closed folder, and every other one.
#[test]
fn copy_when_an_agent_copies_a_very_long_text_should_leave_out_the_withheld_lines() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    shell.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(folder.path().join("closed"), "This did not run. The folder is closed.")));
    let output = register(&shell, "Build").expect("the name is new");
    let ordinary = "x".repeat(1_000);
    let secret = error(CLOSED_WORD, &folder.path().join("closed/a.txt"), 1, None);
    output.append((0..3_000).map(|index| if index % 1_000 == 0 { secret.clone() } else { plain(&ordinary) }));
    shell.settle();
    shell.run("output.select-all", &[]);

    // Act
    shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
            CommandDispatcher::run(CommandId::new("output.copy"), &CommandArguments::default(), agent_app)
        })
    });
    shell.settle();

    // Assert
    let copied = shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    let count_of = |wanted: &str| copied.lines().filter(|line| *line == wanted).count();
    assert_eq!((count_of(WITHHELD), count_of(&ordinary), copied.lines().count()), (3, 2_997, 3_000));
}

/// Covers OUTPUT-050: the status bar shows the summary of the message in one line; without one it stays as it is.
#[test]
fn go_to_message_when_the_message_has_a_summary_should_show_it_in_the_status_bar() {
    for (summary, expected) in [(Some("error CS0103: no\nsuch name"), "error CS0103: no such name"), (None, UNTOUCHED)] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a folder can be made");
        let path = folder.path().join("Customer.txt");
        fs::write(&path, "one\ntwo\n").expect("the file can be written");
        let output = register(&shell, "Build").expect("the name is new");
        output.append_with_summaries([(error("Customer.txt(2): broken", &path, 2, None), summary.map(str::to_owned))]);
        shell.settle();
        shell.set_status(UNTOUCHED);

        // Act
        let outcome = shell.run("output.go-to-message", &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "summary: {summary:?}");
        assert_eq!(shell.status(), expected, "summary: {summary:?}");
        assert_eq!(shell.state("output.text").get("openedLine"), Some(&json!(0)), "summary: {summary:?}");
    }
}

/// Covers OUTPUT-063 with MCPOPTIONS-054: an agent gets no words of a message about a file in a folder that is closed to agents, as in the Error List: neither
/// in the state of the output, nor by copying, nor in the status bar after a person has gone to the message. It is told that the line is withheld, and reads
/// everything else. A person reads all of it.
#[test]
fn output_when_a_message_is_about_a_file_in_a_closed_folder_should_withhold_its_line_from_agents_only() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    shell.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(folder.path().join("closed"), "This did not run. The folder is closed.")));
    let [closed, ordinary] = ["closed/a.txt", "b.txt"].map(|name| folder.path().join(name));
    let output = register(&shell, "Build").expect("the name is new");
    let summary = Some(format!("error: {CLOSED_WORD}"));
    output.append_with_summaries([(error(&format!("a.txt(1): error: {CLOSED_WORD}"), &closed, 1, None), summary)]);
    output.append([error("b.txt(1): error: ordinary", &ordinary, 1, None), plain("Build failed.")]);
    shell.settle();
    let as_an_agent = |work: &dyn Fn(&mut App) -> Value| shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), work));
    let read = |name: &'static str| as_an_agent(&move |app| StateRegistry::read(app, name).unwrap_or_default());
    let copied = || shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();

    // Act
    let (by_a_person, by_an_agent) = (shell.state("output.text"), read("output.text"));
    shell.run("output.select-all", &[]);
    shell.run("output.copy", &[]);
    let copied_by_a_person = copied();
    as_an_agent(&|app| {
        CommandDispatcher::run(CommandId::new("output.copy"), &CommandArguments::default(), app);
        Value::Null
    });
    shell.settle();
    let copied_by_an_agent = copied();
    shell.run("output.go-to-message", &[("line", "0")]);
    let (status, status_for_an_agent) = (shell.status(), read("shell.status-bar"));

    // Assert
    let line = |state: &Value, index: usize| state.pointer(&format!("/lines/{index}")).cloned().unwrap_or_default();
    assert!([by_a_person.to_string(), copied_by_a_person, status].iter().all(|text| text.contains(CLOSED_WORD)), "a person reads all of it: {by_a_person}");
    assert_eq!([1, 2].map(|index| line(&by_an_agent, index)), [1, 2].map(|index| line(&by_a_person, index)), "the other lines");
    assert_eq!(by_an_agent.get("lineCount"), Some(&json!(3)));
    assert!(copied_by_an_agent.contains("ordinary"), "the rest is copied: {copied_by_an_agent}");
    let withheld = line(&by_an_agent, 0);
    assert_eq!((withheld.get("text"), withheld.get("withheld")), (Some(&Value::Null), Some(&json!(WITHHELD))), "{withheld}");
    assert_eq!(withheld.get("message"), line(&by_a_person, 0).get("message"), "the place is told, as in the Error List");
    let told = [by_an_agent.to_string(), copied_by_an_agent, status_for_an_agent.to_string()];
    assert_eq!(told.each_ref().map(|text| text.contains(CLOSED_WORD)), [false; 3], "the state, the copy and the status bar tell the word: {told:?}");
}

/// Covers NUGET-100: an output that tells something of a file outside the folders of an agent is withheld from it, though not from a person, and another output
/// is not.
#[test]
fn withhold_when_the_output_tells_of_a_file_outside_should_keep_it_from_agents() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let packages = register(&shell, "Packages").expect("the name is new");
    let build = register(&shell, "Build").expect("the name is new");
    let outside = env::temp_dir().join("Elsewhere").join("Tools.csproj");
    packages.append([plain("Alpha 9.1.1")]);
    build.append([plain("Alpha was built")]);
    shell.settle();
    let read_by = |name: &str, origin| {
        shell.run("output.select-source", &[("name", name)]);
        shell.context.update(|app| CommandDispatcher::run_for(app, origin, |reader| StateRegistry::read(reader, "output.text"))).unwrap_or_default().to_string()
    };
    let before = read_by("Packages", CommandOrigin::Agent(None));

    // Act
    shell.context.update(|app| OutputService::withhold(app, "Packages", ReadingNeeds::of_files([outside])));

    // Assert
    let [by_agent, by_person] = [CommandOrigin::Agent(None), CommandOrigin::User].map(|origin| read_by("Packages", origin));
    assert!(before.contains("9.1.1") && by_person.contains("9.1.1"), "{before} {by_person}");
    assert!(!by_agent.contains("9.1.1") && !by_agent.contains("Elsewhere"), "{by_agent}");
    assert!(read_by("Build", CommandOrigin::Agent(None)).contains("Alpha was built"));
}
