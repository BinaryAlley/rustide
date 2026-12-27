//! Hostile-input tests for the ways an AI agent has in a comparison besides reading its state: working in the text at the right, copying across both texts in
//! the inline mode, and comparing two files itself (specs/editor/comparison.md: COMPARE-049, COMPARE-053, COMPARE-066, COMPARE-101, COMPARE-104 and
//! COMPARE-105). The agents may use the solution's folder only.

use std::{error::Error, fs, path::Path, sync::Arc};

use rustide_automation::{AutomationResponse, RunOutcome};
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_editor_view::ComparisonWithFile;
use rustide_language::{
    CompletionInsertion, CompletionItem, SymbolLocation, SymbolRelation,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use rustide_text::{ComparedSide, TextEncoding};
use rustide_user_interface::{CommandDispatcher, DocumentView as _, GIT_FOLDER_REFUSAL, OUTSIDE_REFUSAL};
use rustide_workspace::TextFile;
use serde_json::{Value, json};

use crate::{
    comparison_for_agents::{
        ACTIVE, CLOSED_PLACES, ComparisonShell, EARLIER, EARLIER_NAME, EARLIER_WORDS, NOW, NOW_NAME, NOW_WORDS, Place, differences, is_refused, states_with,
    },
    debug_limits_shell::{BREAKPOINTS, listed_breakpoints},
    editor_context_menu::{read_state, use_language_service},
};

/// The code at the right. The word in its fifth line can be completed to `Water`.
const CODE: &str = "class Use\n{\n    void Go()\n    {\n        Wat();\n    }\n}\n";

/// The number of the line of [`CODE`] with the caret.
const CARET_LINE: u64 = 5;

/// The text of the file with the definition that is peeked at.
const TARGET: &str = "// treasure-4406 map\nclass Target4406;\n";

/// The words of [`TARGET`] that nothing else says.
const TARGET_WORDS: [&str; 2] = ["treasure-4406", "Target4406;"];

/// The command that compares two files.
const COMPARE_FILES: &str = "comparison.compare-files";

/// What an agent is told about the folder in which Rustide remembers things (MCPOPTIONS-054).
pub(crate) const RUSTIDES_FOLDER_REFUSAL: &str = "This did not run. AI agents cannot change Rustide's own settings files.";

/// Where the two files of a comparison lie in which an agent may work at the right: the earlier path may be closed to it (COMPARE-105).
const OPEN_AT_THE_RIGHT: [(Place, Place); 3] = [(Place::Inside, Place::Inside), (Place::Outside, Place::Inside), (Place::InGitsFolder, Place::Inside)];

/// A comparison of code whose language answers as the tests tell it, which a person has opened. The caret is behind the word at the right that can be
/// completed.
struct ComparedCode {
    /// The workbench and the folders.
    comparison: ComparisonShell,
    /// The language.
    service: Arc<FakeLanguageService>,
}

impl ComparedCode {
    /// Opens the comparison of a file in `earlier` with one in `now`.
    ///
    /// # Errors
    ///
    /// Returns why there is none, or that the caret is not at the right.
    fn open(earlier: Place, now: Place) -> Result<Self, Box<dyn Error>> {
        let comparison = ComparisonShell::new()?;
        let service = Arc::new(FakeLanguageService::default());
        service.offer_completions(vec![water()]);
        use_language_service(&comparison.shell, &service);
        let file = comparison.path(now, NOW_NAME);
        fs::write(&file, CODE)?;
        let wanted = ComparisonWithFile {
            earlier_path: comparison.path(earlier, EARLIER_NAME),
            file,
            earlier_version: "a1b2c3d4".into(),
            earlier_text: TextFile { text: CODE.replace("Wat", "Old"), encoding: TextEncoding::Utf8, line_ending: None }.into(),
            version: "Working tree".into(),
        };
        comparison.shell.context.update(|app| wanted.open(app))?;
        comparison.shell.settle();
        let shown = comparison.active()?;
        if comparison.shell.context.read(|app| shown.read(app).keyboard_side()) != ComparedSide::Right {
            return Err("the caret is not at the right".into());
        }
        let caret = CODE.find("();").ok_or("the code has no call")?.to_string();
        comparison.shell.run("editor.set-selection", &[("anchor", &caret), ("head", &caret)]);
        Ok(Self { comparison, service })
    }

    /// Returns what the editor at the right tells `origin`.
    ///
    /// # Errors
    ///
    /// Returns that the active tab is no comparison.
    fn right_state(&self, origin: CommandOrigin) -> Result<Value, &'static str> {
        let shown = self.comparison.active()?;
        Ok(self.comparison.shell.context.update(|app| {
            let right = shown.read(app).editor(ComparedSide::Right).clone();
            CommandDispatcher::run_for(app, origin, |origin_app| right.read(origin_app).state(origin_app))
        }))
    }
}

/// Returns the item `Water`.
fn water() -> CompletionItem {
    CompletionItemFixture::default().create_with(CompletionItemOverrides {
        display_text: Override::Fixed("Water".to_owned()),
        filter_text: Override::Fixed("Water".to_owned()),
        display_suffix: Override::Fixed(String::new()),
        secondary_text: Override::Fixed(String::new()),
        is_from_unimported_namespace: Override::Fixed(false),
        insertion: Override::Fixed(CompletionInsertion::Text("Water".to_owned())),
        ..CompletionItemOverrides::default()
    })
}

/// Returns what an agent is told that wants to use a file in `place` (MCPOPTIONS-054, MCPOPTIONS-059 and GITBASE-098).
const fn refusal_for(place: Place) -> &'static str {
    match place {
        Place::InGitsFolder => GIT_FOLDER_REFUSAL,
        Place::InRustidesFolder => RUSTIDES_FOLDER_REFUSAL,
        Place::Inside | Place::Outside | Place::ThroughTheParentFolder | Place::ThroughALink => OUTSIDE_REFUSAL,
    }
}

/// Returns whether `response` says that a command ran or was started.
pub(crate) const fn has_run(response: &AutomationResponse) -> bool {
    matches!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } | RunOutcome::Started { .. } })
}

/// Compares the files at `left` and `right` as a person, and lets the differences be found.
fn compare_as_a_person(comparison: &ComparisonShell, left: &Path, right: &Path) -> CommandOutcome {
    let outcome = comparison.shell.run(COMPARE_FILES, &[("leftPath", &left.to_string_lossy()), ("rightPath", &right.to_string_lossy())]);
    comparison.shell.settle();
    outcome
}

/// Compares the files at `left` and `right` as an agent. Returns the answer, and what an agent then reads in the status bar.
fn compare_as_an_agent(comparison: &ComparisonShell, left: &Path, right: &Path) -> (AutomationResponse, String) {
    let answer = comparison.run_as_an_agent(COMPARE_FILES, &[("leftPath", &left.to_string_lossy()), ("rightPath", &right.to_string_lossy())]);
    (answer, read_state(&comparison.shell, "shell.status-bar").to_string())
}

/// Covers COMPARE-049, COMPARE-105 and PEEK-016: at the right of a comparison an agent peeks at a definition in its folders as in any document there, also when
/// the earlier path is closed to it.
#[test]
fn answer_request_when_an_agent_peeks_at_the_right_should_show_a_definition_in_its_folders() {
    for (earlier, now) in OPEN_AT_THE_RIGHT {
        // Arrange
        let code = ComparedCode::open(earlier, now).expect("the comparison opens");
        let target = code.comparison.path(Place::Inside, "Target.cs");
        fs::write(&target, TARGET).expect("the file can be written");
        let place = SymbolLocation { path: target, start_line: 2, start_column: 7, end_line: 2, end_column: 17, code: Vec::new() };
        code.service.set_symbol_locations(SymbolRelation::Definition, vec![place]);

        // Act
        let answer = code.comparison.run_as_an_agent("edit.peek-definition", &[]);

        // Assert
        let state = code.right_state(CommandOrigin::Agent(None)).expect("the comparison is there");
        assert!(has_run(&answer), "case: {earlier:?}, {answer:?}");
        assert!(state["peekDefinition"].to_string().contains("Target4406"), "case: {earlier:?}, {answer:?}, {state}");
    }
}

/// Covers COMPARE-104, COMPARE-105, PEEK-016 and MCPOPTIONS-059: a definition in a closed file is not shown to an agent that peeks at the right of a
/// comparison, however the language names the file.
#[test]
fn answer_request_when_an_agent_peeks_from_the_right_into_a_closed_file_should_show_no_text_of_it() {
    for (case, place) in CLOSED_PLACES {
        // Arrange
        let code = ComparedCode::open(Place::Inside, Place::Inside).expect("the comparison opens");
        let target = code.comparison.path(place, "Target.cs");
        fs::write(&target, TARGET).expect("the file can be written");
        let location = SymbolLocation { path: target, start_line: 2, start_column: 7, end_line: 2, end_column: 17, code: Vec::new() };
        code.service.set_symbol_locations(SymbolRelation::Definition, vec![location]);

        // Act
        let answer = code.comparison.run_as_an_agent("edit.peek-definition", &[]);

        // Assert
        let state = code.right_state(CommandOrigin::Agent(None)).expect("the comparison is there");
        let mut told = code.comparison.read_everything();
        told.push(("the editor at the right".to_owned(), state.to_string()));
        told.push(("the answer".to_owned(), format!("{answer:?}")));
        assert_eq!(code.service.symbol_location_calls().len(), 1, "case: {case}, the definition is looked for: {answer:?}");
        assert_eq!(states_with(&told, &TARGET_WORDS), Vec::<&str>::new(), "case: {case}");
    }
}

/// Covers COMPARE-105, MCPOPTIONS-054 and GITBASE-098: when the file at the right lies in a closed folder, an agent that peeks there reads neither a line of
/// the text nor the name of the symbol at the caret, which comes from it.
#[test]
fn answer_request_when_an_agent_peeks_from_a_text_in_a_closed_folder_should_tell_nothing_of_that_text() {
    for place in [Place::InGitsFolder, Place::InRustidesFolder] {
        // Arrange
        let code = ComparedCode::open(Place::Inside, place).expect("a person opens the comparison");
        let target = code.comparison.path(Place::Inside, "Target.cs");
        fs::write(&target, TARGET).expect("the file can be written");
        let location = SymbolLocation { path: target, start_line: 2, start_column: 7, end_line: 2, end_column: 17, code: Vec::new() };
        code.service.set_symbol_locations(SymbolRelation::Definition, vec![location]);
        code.service.set_symbol_name("Symbol9034");

        // Act
        let answer = code.comparison.run_as_an_agent("edit.peek-definition", &[]);

        // Assert
        let mut told = code.comparison.read_everything();
        told.push(("the answer".to_owned(), format!("{answer:?}")));
        assert_eq!(states_with(&told, &["Wat();", "Symbol9034"]), Vec::<&str>::new(), "case: {place:?}");
    }
}

/// Covers COMPARE-049 and COMPARE-105: at the right of a comparison an agent completes a word and toggles the breakpoint at the caret as in any document in its
/// folders, also when the earlier path is closed to it.
#[test]
fn answer_request_when_an_agent_works_at_the_right_should_complete_and_toggle_a_breakpoint() {
    for (earlier, now) in OPEN_AT_THE_RIGHT {
        // Arrange
        let code = ComparedCode::open(earlier, now).expect("the comparison opens");

        // Act
        let toggled = code.comparison.run_as_an_agent("debug.toggle-breakpoint", &[]);
        let breakpoints = listed_breakpoints(&code.comparison.shell.state(BREAKPOINTS));
        let completed = code.comparison.run_as_an_agent("edit.complete-word", &[]);

        // Assert
        assert!(has_run(&toggled), "case: {earlier:?}, {toggled:?}");
        assert_eq!(breakpoints, [(NOW_NAME.to_owned(), CARET_LINE, Some(true))], "case: {earlier:?}, {toggled:?}");
        assert_eq!(code.comparison.right_text(), Ok(CODE.replace("Wat", "Water")), "case: {earlier:?}, {completed:?}");
    }
}

/// Covers COMPARE-049, COMPARE-104, COMPARE-105 and MCPOPTIONS-059: when the file at the right is closed to it, an agent neither completes nor toggles a
/// breakpoint there, and is told so in the sentence for the place. The person who has the comparison open does both.
#[test]
fn answer_request_when_the_right_file_is_closed_to_the_agent_should_not_complete_or_toggle_a_breakpoint() {
    let mut unexplained = Vec::new();
    for (case, place) in CLOSED_PLACES {
        // Arrange
        let code = ComparedCode::open(Place::Inside, place).expect("a person opens the comparison");

        for id in ["edit.complete-word", "debug.toggle-breakpoint"] {
            // Act
            let answer = code.comparison.run_as_an_agent(id, &[]);

            // Assert
            // What is answered later, once the language has offered its items, is told in the status bar.
            let status = read_state(&code.comparison.shell, "shell.status-bar").to_string();
            if !is_refused(&answer, refusal_for(place)) && !status.contains(refusal_for(place)) {
                unexplained.push(format!("{id}, {case}: {answer:?}"));
            }
            let state = code.right_state(CommandOrigin::User).expect("the comparison is there");
            assert_eq!(state.get("completionList").filter(|list| !list.is_null()), None, "case: {id}, {case}: no list opens");
            assert_eq!(code.comparison.right_text().as_deref(), Ok(CODE), "case: {id}, {case}");
            assert_eq!(listed_breakpoints(&code.comparison.shell.state(BREAKPOINTS)), Vec::new(), "case: {id}, {case}");
        }

        for id in ["debug.toggle-breakpoint", "edit.complete-word"] {
            code.comparison.shell.run(id, &[]);
            code.comparison.shell.settle();
        }
        assert_eq!(code.comparison.right_text(), Ok(CODE.replace("Wat", "Water")), "case: {case}, the person completes the word");
        assert_eq!(listed_breakpoints(&code.comparison.shell.state(BREAKPOINTS)).len(), 1, "case: {case}, the person sets a breakpoint");
    }
    assert_eq!(unexplained, Vec::<String>::new(), "commands that do not say why they did not run");
}

/// Covers COMPARE-049, COMPARE-105 and MCPOPTIONS-059: an item of a completion list at the right goes into the text for an agent only when the file is in its
/// folders, whoever opened the list.
#[test]
fn answer_request_when_an_agent_commits_an_item_at_the_right_should_change_only_a_file_in_its_folders() {
    for (case, place) in CLOSED_PLACES.into_iter().chain([("in its folders", Place::Inside)]) {
        for is_opened_by_the_agent in [true, false] {
            // Arrange
            let code = ComparedCode::open(Place::Inside, place).expect("a person opens the comparison");
            if is_opened_by_the_agent {
                code.comparison.run_as_an_agent("edit.list-members", &[]);
            } else {
                code.comparison.shell.run("edit.list-members", &[]);
                code.comparison.shell.settle();
                let state = code.right_state(CommandOrigin::User).expect("the comparison is there");
                assert!(state.get("completionList").is_some_and(Value::is_object), "case: {case}, the person opens the list: {state}");
            }

            // Act
            let answer = code.comparison.run_as_an_agent("completion.commit", &[]);

            // Assert
            let expected = if place == Place::Inside { CODE.replace("Wat", "Water") } else { CODE.to_owned() };
            assert_eq!(code.comparison.right_text(), Ok(expected), "case: {case}, opened by the agent: {is_opened_by_the_agent}, {answer:?}");
        }
    }
}

/// Shows the comparison of `comparison` in the inline mode and selects all of its rows as a person, beginning in the text at the right.
fn select_every_row_inline(comparison: &ComparisonShell) {
    comparison.shell.run("comparison.set-view-mode", &[("mode", "inline")]);
    comparison.shell.settle();
    let is_at_the_left = comparison.active().is_ok_and(|shown| comparison.shell.context.read(|app| shown.read(app).keyboard_side() == ComparedSide::Left));
    if is_at_the_left {
        comparison.shell.run("comparison.switch-side", &[]);
    }
    comparison.shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    // One more than there are rows, so that the last one is selected to its end.
    for _ in 0..=EARLIER.lines().count() + 1 {
        comparison.shell.run("editor.select-down", &[]);
    }
}

/// Covers COMPARE-053 and COMPARE-105: in the inline mode a selection across both texts copies what is seen. An agent copies it only when both files are in its
/// folders: with the earlier path closed to it, no removed line comes onto the clipboard, whoever selected it and whichever command copies.
#[test]
fn answer_request_when_an_agent_copies_across_both_texts_inline_should_copy_no_line_of_a_closed_earlier_path() {
    let mut leaks = Vec::new();
    for (case, place) in CLOSED_PLACES.into_iter().chain([("in its folders", Place::Inside)]) {
        for id in ["edit.copy", "edit.cut", "edit.line-cut"] {
            // Arrange
            let comparison = ComparisonShell::new().expect("the workbench opens");
            compare_texts(&comparison, place).expect("a person opens the comparison");
            select_every_row_inline(&comparison);
            comparison.shell.run("edit.copy", &[]);
            let copied_by_a_person = comparison.shell.clipboard().unwrap_or_default();
            comparison.shell.copy_to_clipboard("copied by a person");

            // Act
            let answer = comparison.run_as_an_agent(id, &[]);

            // Assert
            assert!(EARLIER_WORDS.iter().all(|word| copied_by_a_person.contains(word)), "case: {case}, a person copies both texts: {copied_by_a_person}");
            let copied = comparison.shell.clipboard().unwrap_or_default();
            if place != Place::Inside {
                leaks.extend(EARLIER_WORDS.iter().filter(|word| copied.contains(*word)).map(|word| format!("{id}, {case}: {word}, {answer:?}")));
            } else if id == "edit.copy" {
                assert_eq!(copied, copied_by_a_person, "case: {id}, {case}: {answer:?}");
            }
            assert_eq!(comparison.right_text().as_deref(), Ok(NOW), "case: {id}, {case}: removed lines are selected, so nothing is changed");
        }
    }
    assert_eq!(leaks, Vec::<String>::new(), "removed lines that an agent copied");
}

/// Covers COMPARE-053 and COMPARE-105: an agent that selects rows itself in the inline mode gets no removed line of a closed earlier path either, neither onto
/// the clipboard nor in a state.
#[test]
fn answer_request_when_an_agent_selects_across_both_texts_inline_should_tell_no_line_of_a_closed_earlier_path() {
    let cases = CLOSED_PLACES.into_iter().chain([("in its folders", Place::Inside)]);
    for (case, place) in cases {
        // Arrange
        let comparison = ComparisonShell::new().expect("the workbench opens");
        compare_texts(&comparison, place).expect("a person opens the comparison");
        select_every_row_inline(&comparison);
        comparison.shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
        comparison.shell.copy_to_clipboard("copied by a person");
        let mut told = Vec::new();

        for id in ["editor.select-down"; 4].into_iter().chain(["edit.select-all"]) {
            // Act
            comparison.run_as_an_agent(id, &[]);
            let answer = comparison.run_as_an_agent("edit.copy", &[]);

            // Assert
            told.push(("the clipboard".to_owned(), comparison.shell.clipboard().unwrap_or_default()));
            told.push(("the answer".to_owned(), format!("{answer:?}")));
            told.extend(comparison.read_everything());
        }
        let telling = states_with(&told, &EARLIER_WORDS);
        if place == Place::Inside {
            assert!(telling.contains(&"the clipboard"), "case: {case}, the agent copies the removed line: {telling:?}");
        } else {
            assert_eq!(telling, Vec::<&str>::new(), "case: {case}");
        }
    }
}

/// Opens the comparison of [`EARLIER`] in `earlier` with [`NOW`] in the solution's folder as a person.
///
/// # Errors
///
/// Returns why it could not be opened.
fn compare_texts(comparison: &ComparisonShell, earlier: Place) -> Result<(), Box<dyn Error>> {
    let file = comparison.path(Place::Inside, NOW_NAME);
    fs::write(&file, NOW)?;
    let wanted = ComparisonWithFile {
        earlier_path: comparison.path(earlier, EARLIER_NAME),
        file,
        earlier_version: "a1b2c3d4".into(),
        earlier_text: TextFile { text: EARLIER.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
        version: "Working tree".into(),
    };
    comparison.shell.context.update(|app| wanted.open(app))?;
    comparison.shell.settle();
    Ok(comparison.active().map(drop)?)
}

/// Covers COMPARE-066, COMPARE-104, COMPARE-105 and MCPOPTIONS-062: an agent that compares two files of which one or both are in a closed place, also through a
/// link, gets no comparison and no document, and the sentence for that place. What it is told is the same whether the file is there or not.
#[test]
fn answer_request_when_an_agent_compares_files_in_a_closed_place_should_refuse_alike_whether_they_exist() {
    let cases = CLOSED_PLACES.into_iter().flat_map(|(case, place)| [(case, place, Place::Inside), (case, Place::Inside, place), (case, place, place)]);
    for (case, left, right) in cases {
        // Arrange
        let closed = if left == Place::Inside { right } else { left };
        let answers = [true, false].map(|is_there| {
            let comparison = ComparisonShell::new().expect("the workbench opens");
            let (left_path, right_path) = (comparison.path(left, EARLIER_NAME), comparison.path(right, NOW_NAME));
            for (place, path, text) in [(left, &left_path, EARLIER), (right, &right_path, NOW)] {
                if is_there || place == Place::Inside {
                    fs::write(path, text).expect("the file can be written");
                }
            }

            // Act
            let (answer, status) = compare_as_an_agent(&comparison, &left_path, &right_path);

            // Assert
            let told = format!("{answer:?} {status}");
            assert!(told.contains(refusal_for(closed)), "case: {case}, {left:?} and {right:?}, there: {is_there}: {told}");
            assert_eq!(comparison.read_active(), Value::Null, "case: {case}, {left:?} and {right:?}, there: {is_there}: no comparison opens");
            assert_eq!(comparison.shell.state("shell.documents").get("documents"), Some(&json!([])), "case: {case}, {left:?} and {right:?}: no tab opens");
            let words = [EARLIER_WORDS.as_slice(), &NOW_WORDS].concat();
            assert_eq!(states_with(&comparison.read_everything(), &words), Vec::<&str>::new(), "case: {case}, {left:?} and {right:?}");
            told
        });
        assert_eq!(answers[0], answers[1], "case: {case}, {left:?} and {right:?}: a file that is there and one that is not");
    }
}

/// Covers COMPARE-066, COMPARE-101 and COMPARE-104: an agent compares two files in its folders, and reads their names and the differences.
#[test]
fn answer_request_when_an_agent_compares_files_in_its_folders_should_tell_it_the_differences() {
    // Arrange
    let comparison = ComparisonShell::new().expect("the workbench opens");
    let (left, right) = (comparison.path(Place::Inside, EARLIER_NAME), comparison.path(Place::Inside, NOW_NAME));
    fs::write(&left, EARLIER).expect("the file can be written");
    fs::write(&right, NOW).expect("the file can be written");

    // Act
    let (answer, status) = compare_as_an_agent(&comparison, &left, &right);

    // Assert
    let state = comparison.read_active();
    assert!(has_run(&answer), "{answer:?}, {status}");
    assert_eq!(differences(&state).len(), 2, "{state}");
    assert_eq!((state.pointer("/left/name"), state.pointer("/right/name")), (Some(&json!(EARLIER_NAME)), Some(&json!(NOW_NAME))), "{state}");
}

/// Covers COMPARE-066, COMPARE-101 and COMPARE-105: of two files that a person compares, of which one or both are closed to an agent, the state says only that
/// the comparison is withheld. No state tells the text or the name of a closed file at the left, neither while the comparison is shown nor behind another
/// document nor after it was closed, when the lists of what was open last name it.
#[test]
fn answer_request_when_a_person_compared_files_in_a_closed_place_should_tell_an_agent_nothing_of_the_left_one() {
    let mut leaks = Vec::new();
    let cases = CLOSED_PLACES.into_iter().flat_map(|(case, place)| [(case, place, Place::Inside), (case, Place::Inside, place), (case, place, place)]);
    for (case, left, right) in cases {
        // Arrange
        let comparison = ComparisonShell::new().expect("the workbench opens");
        let (left_path, right_path) = (comparison.path(left, EARLIER_NAME), comparison.path(right, NOW_NAME));
        fs::write(&left_path, EARLIER).expect("the file can be written");
        fs::write(&right_path, NOW).expect("the file can be written");
        assert_eq!(compare_as_a_person(&comparison, &left_path, &right_path), CommandOutcome::Completed, "case: {case}, {left:?} and {right:?}");
        assert!(comparison.active().is_ok(), "case: {case}, {left:?} and {right:?}: the person sees the comparison");

        // Act
        let active = comparison.read_active();
        let mut told: Vec<(&str, Vec<(String, String)>)> = vec![("shown", comparison.read_everything())];
        comparison.shell.open("Other.cs", "class Other;\n").expect("the file can be written");
        told.push(("behind a document", comparison.read_everything()));
        for _ in ["the document in front", "the comparison behind it"] {
            comparison.shell.run("window.close-document", &[]);
            comparison.shell.settle();
        }
        assert_eq!(comparison.shell.state("shell.documents").get("documents"), Some(&json!([])), "case: {case}, {left:?} and {right:?}: no tab is left");
        told.push(("closed", comparison.read_everything()));

        // Assert
        assert_eq!(active, json!({ "withheld": true }), "case: {case}, {left:?} and {right:?}");
        for (moment, states) in told {
            assert!(states.iter().any(|(id, _)| id == ACTIVE), "the agent reads the states");
            let titles: Vec<(String, String)> = states.iter().filter(|(id, _)| id == "shell.documents").cloned().collect();
            let found = if left == Place::Inside {
                states_with(&titles, &[EARLIER_NAME])
            } else {
                states_with(&states, &[&EARLIER_WORDS[..], &[EARLIER_NAME]].concat())
            };
            leaks.extend(found.iter().map(|id| format!("{id}, {moment}, {case}: {left:?} and {right:?}")));
        }
    }
    assert_eq!(leaks, Vec::<String>::new(), "states that tell an agent of the file at the left");
}

/// Covers COMPARE-066 and COMPARE-105: when a person compares with a file that cannot be read, the message names it to the person. When the file is closed to
/// an agent, the agent reads neither its name nor its path there.
#[test]
fn answer_request_when_a_closed_file_that_a_person_compares_cannot_be_read_should_not_name_it_to_an_agent() {
    let mut leaks = Vec::new();
    for (case, place) in CLOSED_PLACES {
        // Arrange
        let comparison = ComparisonShell::new().expect("the workbench opens");
        let (missing, file) = (comparison.path(place, EARLIER_NAME), comparison.path(Place::Inside, NOW_NAME));
        fs::write(&file, NOW).expect("the file can be written");

        // Act
        let outcome = compare_as_a_person(&comparison, &missing, &file);
        let told = comparison.read_everything();

        // Assert
        let seen = comparison.shell.state("shell.status-bar").to_string();
        assert!(seen.contains(EARLIER_NAME), "case: {case}, the person is told which file it is: {outcome:?}, {seen}");
        leaks.extend(states_with(&told, &[EARLIER_NAME]).iter().map(|id| format!("{id}, {case}")));
    }
    assert_eq!(leaks, Vec::<String>::new(), "states that name the file to an agent");
}
