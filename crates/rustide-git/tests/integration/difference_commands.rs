//! Behavior tests for staging, unstaging and undoing single differences of a comparison (COMPARE-080 to COMPARE-086, COMPARE-103, COMPARE-104). They run the
//! installed Git in repositories of their own.

use std::{fs, io, path::Path};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::register_text_editor;
use rustide_git::fixtures::TestRepository;
use rustide_testkit::link_folder;
use rustide_user_interface::{CommandDispatcher, OUTSIDE_REFUSAL, StatusMessage, fixtures::switch_agent_permissions_off};
use serde_json::{Value, json};

use crate::{
    agent_folders::{end_of_command, run_as_agent},
    repository_window::RepositoryWindow,
};

/// Stages a difference.
const STAGE: &str = "git.stage-difference";

/// Unstages a difference.
const UNSTAGE: &str = "git.unstage-difference";

/// Undoes a difference.
const UNDO: &str = "git.undo-difference";

/// The committed text of the file.
const COMMITTED: &str = "one\ntwo\nthree\nfour\nfive\n";

/// The text of the file on disk, which has two differences.
const CHANGED: &str = "one\n2\n2b\nthree\nfour\n5\n";

/// The file.
const FILE: &str = "Cart.cs";

/// Returns the state of the comparison in the active tab.
fn state(window: &mut RepositoryWindow) -> Value {
    window.wait_state("comparison.active", |state| state["differences"].is_array() && state["isComputing"] == json!(false))
}

/// Opens a repository with [`COMMITTED`] in the last commit, `staged` in the index and [`CHANGED`] on disk, and compares the versions of `section`, or the last
/// commit with the file without one.
///
/// # Errors
///
/// Returns why that could not be set up.
fn comparing(staged: &str, section: Option<&str>) -> Result<RepositoryWindow, String> {
    let set_up = || {
        let repository = TestRepository::new()?;
        repository.commit_file(FILE, COMMITTED)?;
        repository.write(FILE, staged)?;
        repository.git(["add", "--all"])?;
        repository.write(FILE, CHANGED)?;
        Ok::<_, io::Error>(repository)
    };
    let mut window = RepositoryWindow::open_changes_only(set_up().map_err(|error| error.to_string())?)?;
    window.git.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    let path = window.repo.path(FILE).to_string_lossy().into_owned();
    let arguments: Vec<(&str, &str)> = [("path", path.as_str())].into_iter().chain(section.map(|name| ("section", name))).collect();
    let outcome = window.run("git.compare-with-unmodified", &arguments);
    let shown = state(&mut window);
    if shown.get("differences").is_some_and(Value::is_array) { Ok(window) } else { Err(format!("{outcome:?}, {shown}")) }
}

/// Returns `arguments` with the versions of both texts as the comparison shows them now.
fn with_versions(window: &mut RepositoryWindow, arguments: &[(&str, &str)]) -> Vec<(String, String)> {
    let shown = state(window);
    let versions = [("leftVersion", version(&shown, "left")), ("rightVersion", version(&shown, "right"))];
    let given = arguments.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    given.chain(versions.map(|(name, value)| (name.to_owned(), value))).collect()
}

/// Returns `arguments` as a command takes them.
fn borrowed(arguments: &[(String, String)]) -> Vec<(&str, &str)> {
    arguments.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect()
}

/// Runs `command` with `arguments` and the versions of now, lets the file be saved when that is asked, and waits until the repository is read again.
fn run(window: &mut RepositoryWindow, command: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let arguments = with_versions(window, arguments);
    let outcome = window.run(command, &borrowed(&arguments));
    let answers = window.question().get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
    if let Some(answer) = answers.iter().find(|answer| answer["isWayOut"] == json!(false)).and_then(|answer| answer["id"].as_str()) {
        window.answer(answer);
    }
    state(window);
    outcome
}

/// Returns whether exactly `text` is staged.
fn is_staged(window: &RepositoryWindow, text: &str) -> bool {
    let id = window.repo.git_in(&window.repo.folder(), ["hash-object", "--stdin"], text.as_bytes()).ok();
    id.is_some() && window.repo.git(["rev-parse", &format!(":{FILE}")]).ok() == id
}

/// Returns the text of the file on disk.
fn on_disk(window: &RepositoryWindow) -> String {
    fs::read_to_string(window.repo.path(FILE)).unwrap_or_default()
}

/// Returns the version of the text on `side`, as an agent hands it over.
fn version(shown: &Value, side: &str) -> String {
    shown.get(side).and_then(|text| text.get("snapshotVersion")).cloned().unwrap_or_default().to_string()
}

/// Covers COMPARE-080, COMPARE-083 and COMPARE-103: a difference or lines of it are staged, and the file stays as it is.
#[test]
fn stage_difference_when_run_should_stage_that_difference_or_those_lines_only() {
    let cases: [(&[(&str, &str)], &str); 4] = [
        (&[("index", "0")], "one\n2\n2b\nthree\nfour\nfive\n"),
        (&[("index", "1")], "one\ntwo\nthree\nfour\n5\n"),
        (&[("index", "0"), ("firstLine", "3"), ("lastLine", "3")], "one\ntwo\n2b\nthree\nfour\nfive\n"),
        (&[("index", "0"), ("firstRemovedLine", "2"), ("lastRemovedLine", "2")], "one\n2\nthree\nfour\nfive\n"),
    ];
    for (arguments, expected) in cases {
        // Arrange
        let mut window = comparing(COMMITTED, None).expect("the comparison opens");

        // Act
        let outcome = run(&mut window, STAGE, arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "{arguments:?}, {outcome:?}");
        assert!(is_staged(&window, expected), "{arguments:?}: {:?}", window.repo.git(["show", &format!(":{FILE}")]));
        assert_eq!(on_disk(&window), CHANGED, "{arguments:?}");
    }
}

/// Covers COMPARE-080 and COMPARE-086: the differences of a comparison with the last commit can be staged one after the other, and one that is staged already
/// is told so.
#[test]
fn stage_difference_when_others_were_staged_before_should_add_to_them() {
    // Arrange
    let mut window = comparing(COMMITTED, None).expect("the comparison opens");

    // Act
    run(&mut window, STAGE, &[("index", "0"), ("firstLine", "3"), ("lastLine", "3")]);
    run(&mut window, STAGE, &[("index", "1")]);
    run(&mut window, STAGE, &[("index", "1")]);

    // Assert
    assert!(is_staged(&window, "one\ntwo\n2b\nthree\nfour\n5\n"), "{:?}", window.repo.git(["show", &format!(":{FILE}")]));
    let said = window.repository_message().to_string();
    assert!(said.contains("already"), "{said}");
}

/// Returns the texts of the added lines of each difference in `shown`, and the 1-based line of the caret at the right.
fn left_to_stage(shown: &Value) -> (Vec<String>, Value) {
    let differences = shown.get("differences").and_then(Value::as_array).cloned().unwrap_or_default();
    let first_line = |difference: &Value| difference.pointer("/right/lines/0/text").and_then(Value::as_str).unwrap_or_default().trim_end().to_owned();
    (differences.iter().map(first_line).collect(), shown.pointer("/right/caret/line").cloned().unwrap_or_default())
}

/// Covers COMPARE-051 and COMPARE-080: in a comparison from the section Changes, a change that was staged goes away, and the caret goes to the next one that is
/// left, or to the last one. It stays when none is left.
#[test]
fn stage_difference_when_the_comparison_is_of_changes_should_leave_what_is_not_staged_yet() {
    for (first, remaining, caret, second_caret) in [("0", "5", 6, 6), ("1", "2", 2, 2)] {
        // Arrange
        let mut window = comparing(COMMITTED, Some("changes")).expect("the comparison opens");
        window.run("comparison.go-to-difference", &[("index", first)]);

        // Act
        run(&mut window, STAGE, &[("index", first)]);
        let after_first = window.wait_state("comparison.active", |state| state["differenceCount"] == json!(1) && state["isComputing"] == json!(false));
        run(&mut window, STAGE, &[("index", "0")]);
        let after_both = window.wait_state("comparison.active", |state| state["differenceCount"] == json!(0) && state["isComputing"] == json!(false));

        // Assert
        assert_eq!(after_first["left"]["version"], json!("staged"), "{after_first}");
        assert_eq!(left_to_stage(&after_first), (vec![remaining.to_owned()], json!(caret)), "staged first: {first}");
        assert_eq!(left_to_stage(&after_both), (Vec::new(), json!(second_caret)), "staged first: {first}");
        assert!(is_staged(&window, CHANGED), "{:?}", window.repo.git(["show", &format!(":{FILE}")]));
    }
}

/// Covers COMPARE-051: what another program stages goes away too, and the caret stays where it is.
#[test]
fn comparison_of_changes_when_another_program_stages_should_keep_the_caret() {
    // Arrange
    let mut window = comparing(COMMITTED, Some("changes")).expect("the comparison opens");
    window.run("comparison.go-to-difference", &[("index", "0")]);

    // Act
    window.repo.write(FILE, "one\n2\n2b\nthree\nfour\nfive\n").and_then(|()| window.repo.git(["add", "--all"])).expect("git works");
    window.repo.write(FILE, CHANGED).expect("the file can be written");
    window.run("git.refresh", &[]);
    let after = window.wait_state("comparison.active", |state| state["differenceCount"] == json!(1) && state["isComputing"] == json!(false));

    // Assert
    assert_eq!(left_to_stage(&after), (vec!["5".to_owned()], json!(2)), "{after}");
}

/// Covers COMPARE-051 and COMPARE-053: with both texts in one editor, the caret goes to the next change that is left after one was staged, from the added line
/// as well as from the removed one above it. When another program stages it, the caret stays in its line.
#[test]
fn comparison_of_changes_when_both_texts_are_in_one_editor_should_carry_the_caret_over() {
    for (case, is_own, is_in_removed_line, expected) in
        [("own", true, false, 6), ("own, from the removed line", true, true, 6), ("other program", false, false, 2)]
    {
        // Arrange
        let mut window = comparing(COMMITTED, Some("changes")).expect("the comparison opens");
        window.run("comparison.set-view-mode", &[("mode", "inline")]);
        window.run("comparison.go-to-difference", &[("index", "0")]);
        if is_in_removed_line {
            window.run("editor.caret-up", &[]);
        }

        // Act
        if is_own {
            run(&mut window, STAGE, &[("index", "0")]);
        } else {
            window.repo.write(FILE, "one\n2\n2b\nthree\nfour\nfive\n").and_then(|()| window.repo.git(["add", "--all"])).expect("git works");
            window.repo.write(FILE, CHANGED).expect("the file can be written");
            window.run("git.refresh", &[]);
        }
        let after = window.wait_state("comparison.active", |state| state["differenceCount"] == json!(1) && state["isComputing"] == json!(false));

        // Assert
        assert_eq!(left_to_stage(&after), (vec!["5".to_owned()], json!(expected)), "{case}: {after}");
    }
}

/// Covers COMPARE-081: in the comparison of staged changes a difference is unstaged, and the file stays as it is.
#[test]
fn unstage_difference_when_run_should_take_it_out_of_the_index_only() {
    // Arrange
    let mut window = comparing("one\n2\nthree\nfour\n5\n", Some("staged")).expect("the comparison opens");

    // Act
    let outcome = run(&mut window, UNSTAGE, &[("index", "0")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert!(is_staged(&window, "one\ntwo\nthree\nfour\n5\n"), "{:?}", window.repo.git(["show", &format!(":{FILE}")]));
    assert_eq!(on_disk(&window), CHANGED);
}

/// Covers COMPARE-080, COMPARE-081, COMPARE-082 and COMPARE-100: each command can run only in a comparison of the versions that it is for.
#[test]
fn difference_commands_when_the_comparison_is_of_other_versions_should_be_disabled() {
    for (section, expected) in [(None, [true, false, true]), (Some("changes"), [true, false, true]), (Some("staged"), [false, true, false])] {
        // Arrange
        let mut window = comparing("one\n2\nthree\nfour\nfive\n", section).expect("the comparison opens");

        // Act
        let enabled = [STAGE, UNSTAGE, UNDO].map(|command| window.git.shell.is_enabled(command));
        let offered = state(&mut window)["actions"].clone();
        window.run("file.close", &[]);
        window.git.window.run_until_parked();
        let without_comparison = [STAGE, UNSTAGE, UNDO].map(|command| window.git.shell.is_enabled(command));

        // Assert
        assert_eq!(enabled, expected, "section: {section:?}");
        let ids: Vec<&str> = [STAGE, UNSTAGE, UNDO].into_iter().zip(expected).filter_map(|(id, is_for)| is_for.then_some(id)).collect();
        assert_eq!(offered, json!(ids), "the comparison shows a button for each that can run");
        assert_eq!(without_comparison, [false; 3], "section: {section:?}");
    }
}

/// Covers COMPARE-020 and COMPARE-101: the upper line stages and undoes all changes of the file, or unstages them in a comparison of staged changes, and does
/// that when it is run as the button does.
#[test]
fn file_commands_when_a_comparison_offers_them_should_act_on_the_whole_file() {
    let staged = "one\n2\nthree\nfour\nfive\n";
    let both = ["git.stage", "git.undo-changes"];
    let cases: [(Option<&str>, &[&str], &'static str, &str); 3] =
        [(None, &both, "git.stage", CHANGED), (Some("changes"), &both, "git.stage", CHANGED), (Some("staged"), &["git.unstage"], "git.unstage", COMMITTED)];
    for (section, expected, command, staged_after) in cases {
        // Arrange
        let mut window = comparing(staged, section).expect("the comparison opens");
        let offered = state(&mut window)["fileActions"].clone();
        let path = window.repo.path(FILE).to_string_lossy().into_owned();

        // Act
        let outcome = window.run(command, &[("path", &path)]);
        state(&mut window);

        // Assert
        assert_eq!(offered, json!(expected), "section: {section:?}");
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "section: {section:?}, {outcome:?}");
        assert!(is_staged(&window, staged_after), "section: {section:?}, {:?}", window.repo.git(["show", &format!(":{FILE}")]));
        assert_eq!(on_disk(&window), CHANGED, "section: {section:?}");
    }
}

/// Covers COMPARE-020 and GITBASE-104: while another repository is shown, also one that has a changed file of the same name, the buttons of the upper line are
/// disabled and a click changes nothing in either. They work again when the repository of the comparison is shown again.
#[test]
fn file_buttons_when_another_repository_is_shown_should_be_disabled() {
    let cases: [(Option<&str>, &[&'static str]); 2] = [(None, &["git.stage-button", "git.undo-changes-button"]), (Some("staged"), &["git.unstage-button"])];
    for (section, buttons) in cases {
        // Arrange
        let staged = "one\n2\nthree\nfour\nfive\n";
        let mut window = comparing(staged, section).expect("the comparison opens");
        let other = TestRepository::new().expect("git works");
        other.commit_file(FILE, COMMITTED).expect("git works");
        other.write(FILE, staged).expect("the file can be written");
        other.git(["add", "--all"]).expect("git works");
        other.write(FILE, CHANGED).expect("the file can be written");
        let everything =
            |of: &TestRepository| [&["status", "--porcelain"][..], &["ls-files", "--stage"]].map(|arguments| of.git(arguments.iter().copied()).ok());
        let before = [everything(&window.repo), everything(&other)];
        let can_run = |shown: &RepositoryWindow| shown.git.state("comparison.active")["canRunFileActions"].clone();
        let show = |shown: &mut RepositoryWindow, folder: &Path| {
            shown.git.shell.open_solution(folder);
            shown.git.shell.finish_reading();
            shown.git.window.run_until_parked();
        };
        let at_first = can_run(&window);

        // Act
        show(&mut window, &other.folder());
        let elsewhere = can_run(&window);
        let mut messages = Vec::new();
        let click = |button: &&'static str| {
            let is_drawn = window.click(button);
            messages.push(window.git.shell.repository()["message"].clone());
            (is_drawn, window.question()["id"].clone())
        };
        let clicked: Vec<_> = buttons.iter().map(click).collect();
        window.git.shell.finish_reading();
        let after = [everything(&window.repo), everything(&other)];
        window.git.shell.close_solution();
        window.git.window.run_until_parked();
        let without_solution = can_run(&window);
        let home = window.repo.folder();
        show(&mut window, &home);

        // Assert
        assert!(clicked.iter().all(|(is_drawn, question)| *is_drawn && question.is_null()), "section: {section:?}: {clicked:?}");
        assert_eq!(after, before, "section: {section:?}");
        assert_eq!(messages, vec![Value::Null; buttons.len()], "section: {section:?}: the buttons run nothing that could be refused");
        assert_eq!([at_first, elsewhere, without_solution, can_run(&window)], [true, false, false, true].map(|can| json!(can)), "section: {section:?}");
    }
}

/// Covers COMPARE-082 and COMPARE-108: once the question is answered, undoing puts the left lines into the document as one step of its history and saves
/// nothing, and taking that back asks nothing.
#[test]
fn undo_difference_when_run_should_edit_the_document_in_one_step_and_not_save() {
    // Arrange
    let mut window = comparing(COMMITTED, None).expect("the comparison opens");

    // Act
    let arguments = with_versions(&mut window, &[("index", "0")]);
    let outcome = window.run(UNDO, &borrowed(&arguments));
    window.answer("undo");
    let undone = state(&mut window);
    window.run("edit.undo", &[]);
    let asked = window.question()["kind"].clone();
    let back = state(&mut window);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{outcome:?}");
    assert_eq!(asked, Value::Null);
    assert_eq!(undone["differenceCount"], json!(1), "{undone}");
    assert_eq!(undone["differences"][0]["right"]["firstLine"], json!(5), "the other difference stays: {undone}");
    assert_eq!(back["differenceCount"], json!(2), "one step brings it back: {back}");
    assert_eq!(on_disk(&window), CHANGED);
    assert!(is_staged(&window, COMMITTED));
}

/// The arguments of a case, and what the question and the button of its answer say.
type AskedCase = (&'static [(&'static str, &'static str)], &'static str, &'static str);

/// Covers COMPARE-108: the question names what is undone and the file, Cancel is its default button and its way out, and nothing changes before the answer or
/// after Cancel.
#[test]
fn undo_difference_when_a_person_runs_it_should_ask_and_change_nothing_before_the_answer() {
    let cases: [AskedCase; 3] = [
        (&[("index", "0")], "This change to Cart.cs will be undone.", "Undo Change"),
        (&[("index", "0"), ("firstLine", "3"), ("lastLine", "3")], "The change to line 3 of Cart.cs will be undone.", "Undo Line 3"),
        (&[("index", "0"), ("firstRemovedLine", "2"), ("lastRemovedLine", "2")], "The change to line 2 of Cart.cs will be undone.", "Undo Line 2"),
    ];
    for (given, text, label) in cases {
        // Arrange
        let mut window = comparing(COMMITTED, None).expect("the comparison opens");
        let arguments = with_versions(&mut window, given);

        // Act
        let outcome = window.run(UNDO, &borrowed(&arguments));
        let question = window.question();
        let while_asked = state(&mut window)["differenceCount"].clone();
        window.answer("cancel");
        let after = state(&mut window)["differenceCount"].clone();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{given:?}: {outcome:?}");
        assert_eq!((&question["kind"], &question["title"], &question["question"]), (&json!(UNDO), &json!("Undo Change"), &json!(text)), "{given:?}");
        assert!(question["items"].to_string().contains(FILE), "{given:?}: {question}");
        let answers = question["answers"].as_array().cloned().unwrap_or_default();
        let labels: Vec<&Value> = answers.iter().map(|answer| &answer["label"]).collect();
        assert_eq!(labels, [&json!(label), &json!("Cancel")], "{given:?}");
        let cancel = answers.last().cloned().unwrap_or_default();
        assert_eq!((&cancel["isDefault"], &cancel["isWayOut"]), (&json!(true), &json!(true)), "{given:?}: {question}");
        assert_eq!((while_asked, after), (json!(2), json!(2)), "{given:?}");
        assert_eq!(on_disk(&window), CHANGED, "{given:?}");
    }
}

/// Covers COMPARE-086 and COMPARE-108: when the text has changed or the comparison was closed while the question was open, nothing is undone, that is said, and
/// nobody is asked again.
#[test]
fn undo_difference_when_something_changes_while_it_is_asked_should_undo_nothing_and_say_why() {
    for (case, said) in [("text", "has changed since then. Nothing was undone."), ("tab", "The comparison was closed meanwhile. Nothing was undone.")] {
        // Arrange
        let mut window = comparing(COMMITTED, None).expect("the comparison opens");
        let arguments = with_versions(&mut window, &[("index", "0")]);
        window.run(UNDO, &borrowed(&arguments));
        let is_changed = |shown: &RepositoryWindow| shown.git.state("shell.documents").to_string().contains("\"isDirty\":true");
        if case == "text" {
            window.run("editor.insert-text", &[("text", "x")]);
        } else {
            let tab = window.git.state("shell.documents")["active"].as_str().unwrap_or_default().to_owned();
            window.run("window.close-document", &[("path", &tab)]);
        }
        let was_changed = is_changed(&window);

        // Act
        window.answer("undo");

        // Assert
        let message = window.changes()["message"].to_string();
        assert!(message.contains(said), "{case}: {message}");
        assert_eq!(window.question()["kind"], Value::Null, "{case}");
        assert_eq!((was_changed, is_changed(&window)), (case == "text", case == "text"), "{case}");
        assert_eq!(on_disk(&window), CHANGED, "{case}");
    }
}

/// Covers COMPARE-108: while a question is open a second command that asks is refused, and the answer is for the comparison that asked, also when another tab
/// is active by then.
#[test]
fn undo_difference_when_a_question_is_open_should_refuse_a_second_one_and_undo_where_it_was_asked() {
    // Arrange
    let mut window = comparing(COMMITTED, None).expect("the comparison opens");
    window.repo.write("Other.txt", "other\n").expect("the file can be written");
    let other = window.repo.path("Other.txt").to_string_lossy().into_owned();
    let first = with_versions(&mut window, &[("index", "0")]);
    let second = with_versions(&mut window, &[("index", "1")]);
    window.run(UNDO, &borrowed(&first));
    let asked = window.question()["id"].clone();

    // Act
    let refused = window.run(UNDO, &borrowed(&second));
    let still_asked = window.question()["id"].clone();
    window.run("file.open-file", &[("path", &other)]);
    window.answer("undo");
    window.run("window.close-document", &[("path", &other)]);

    // Assert
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
    assert!(asked.is_u64() && asked == still_asked, "{asked}, {still_asked}");
    let left = state(&mut window);
    assert_eq!((&left["differenceCount"], &left["differences"][0]["right"]["firstLine"]), (&json!(1), &json!(5)), "{left}");
}

/// Covers COMPARE-104 and COMPARE-108: the command of an agent has finished once the question is open, and the answer that undoes needs the permission again.
#[test]
fn undo_difference_when_an_agent_runs_it_should_ask_and_check_the_permission_again_at_the_answer() {
    // Arrange
    let mut window = comparing(COMMITTED, None).expect("the comparison opens");
    let first = with_versions(&mut window, &[("index", "0")]);
    let allowed: &[&'static str] = &["Discard Unsaved Work"];

    // Act
    let outcome = run_as_agent(&window.git.shell, None, allowed, UNDO, &borrowed(&first));
    let (end, question) = (end_of_command(&window.git.shell, &outcome), window.question());
    let count_while_asked = state(&mut window)["differenceCount"].clone();
    let number = question["id"].to_string();
    let answer = [("question", number.as_str()), ("answer", "undo")];
    let refused = run_as_agent(&window.git.shell, None, &[], "window.answer-question", &answer);
    let count_after_refusal = state(&mut window)["differenceCount"].clone();
    let answered = run_as_agent(&window.git.shell, None, allowed, "window.answer-question", &answer);

    // Assert
    assert_eq!((end, &question["kind"]), (("finished".to_owned(), None), &json!(UNDO)), "{outcome:?}");
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains("Discard Unsaved Work")), "{refused:?}");
    assert_eq!((count_while_asked, count_after_refusal), (json!(2), json!(2)));
    assert!(!matches!(answered, CommandOutcome::Failed { .. }), "{answered:?}");
    assert_eq!(state(&mut window)["differenceCount"], json!(1));
}

/// Covers COMPARE-109: a document that was changed in a comparison without having a tab counts as unsaved before every operation of Git that needs the files.
#[test]
fn git_commands_when_only_a_comparison_shows_the_unsaved_document_should_ask_to_save_it() {
    for (command, kind) in
        [("git.checkout-branch", "git.save-before-checkout"), ("git.stash-all", "git.save-before-stash"), ("git.commit-all", "git.save-before-commit")]
    {
        // Arrange
        let mut window = comparing(COMMITTED, None).expect("the comparison opens");
        window.repo.git(["branch", "feature"]).expect("git works");
        window.run("git.refresh", &[]);
        window.wait_state("git.branches", |branches| branches.to_string().contains("feature"));
        window.run("git.set-commit-message", &[("text", "a message")]);
        run(&mut window, UNDO, &[("index", "0")]);
        let documents = window.git.state("shell.documents");
        let arguments: &[(&str, &str)] = if command == "git.checkout-branch" { &[("branch", "feature")] } else { &[] };

        // Act
        window.run(command, arguments);
        let question = window.question();
        window.answer("cancel");

        // Assert
        assert_eq!((documents["documents"].as_array().map(Vec::len), documents["withoutTab"].as_array().map(Vec::len)), (Some(1), Some(1)), "{documents}");
        assert_eq!(question["kind"], json!(kind), "{command}: {question}");
        assert!(question["items"].to_string().contains(FILE), "{command}: {question}");
        assert_eq!(state(&mut window)["differenceCount"], json!(1), "{command}: the unsaved text stays");
        assert_eq!(on_disk(&window), CHANGED, "{command}");
    }
}

/// Covers COMPARE-086: a document with unsaved changes is saved before a difference of it is staged, and what is staged is what the comparison shows.
#[test]
fn stage_difference_when_the_document_is_not_saved_should_save_it_first() {
    // Arrange
    let mut window = comparing(COMMITTED, None).expect("the comparison opens");
    run(&mut window, UNDO, &[("index", "0")]);

    // Act
    run(&mut window, STAGE, &[("index", "0")]);

    // Assert
    let expected = "one\ntwo\nthree\nfour\n5\n";
    assert_eq!(on_disk(&window), expected);
    assert!(is_staged(&window, expected), "{:?}", window.repo.git(["show", &format!(":{FILE}")]));
}

/// Covers COMPARE-086 and COMPARE-103: numbers for an earlier version of a text, another file, and lines that are not in the difference do nothing.
#[test]
fn difference_commands_when_the_arguments_do_not_fit_should_do_nothing_and_say_why() {
    // Arrange
    let mut window = comparing(COMMITTED, None).expect("the comparison opens");
    let earlier = with_versions(&mut window, &[("index", "0")]);
    window.run(UNDO, &borrowed(&earlier));
    window.answer("undo");
    let after = state(&mut window);
    let other = window.repo.path("Other.cs").to_string_lossy().into_owned();
    let cases = [
        (earlier, "Cart.cs has changed since then. Nothing was"),
        (with_versions(&mut window, &[("index", "0"), ("path", &other)]), "another file"),
        (with_versions(&mut window, &[("index", "7")]), "7"),
        (with_versions(&mut window, &[("index", "first")]), "first"),
        (with_versions(&mut window, &[("index", "0"), ("firstLine", "1"), ("lastLine", "6")]), "not all in the difference"),
        (with_versions(&mut window, &[("index", "0"), ("lastLine", "5")]), "firstLine"),
        (with_versions(&mut window, &[]), "index is missing"),
        (vec![("index".to_owned(), "0".to_owned())], "leftVersion is missing"),
    ];
    for command in [STAGE, UNDO] {
        for (arguments, said) in &cases {
            // Act
            let outcome = window.run(command, &borrowed(arguments));

            // Assert
            assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(*said)), "{command}, {arguments:?}: {outcome:?}");
        }
    }
    assert_eq!(after["differenceCount"], json!(1), "the first undo had the right versions: {after}");
    assert_eq!(state(&mut window)["differenceCount"], json!(1));
    assert!(is_staged(&window, COMMITTED));
}

/// Covers COMPARE-104: an agent stages a difference without a permission and undoes one only with that for unsaved work.
#[test]
fn difference_commands_when_an_agent_runs_them_should_need_a_permission_only_to_undo() {
    // Arrange
    let mut window = comparing(COMMITTED, None).expect("the comparison opens");

    // Act
    let second = with_versions(&mut window, &[("index", "1")]);
    let staged = run_as_agent(&window.git.shell, None, &[], STAGE, &borrowed(&second));
    state(&mut window);
    let first = with_versions(&mut window, &[("index", "0")]);
    let refused = run_as_agent(&window.git.shell, None, &[], UNDO, &borrowed(&first));
    let count_after_refusal = state(&mut window)["differenceCount"].clone();
    let undone = run_as_agent(&window.git.shell, None, &["Discard Unsaved Work"], UNDO, &borrowed(&first));
    window.answer("undo");

    // Assert
    assert!(matches!(staged, CommandOutcome::Started { .. }), "{staged:?}");
    assert!(is_staged(&window, "one\ntwo\nthree\nfour\n5\n"));
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains("Discard Unsaved Work")), "{refused:?}");
    assert_eq!(count_after_refusal, json!(2));
    assert_eq!(end_of_command(&window.git.shell, &undone), ("finished".to_owned(), None), "{undone:?}");
    assert_eq!(state(&mut window)["differenceCount"], json!(1));
}

/// Covers COMPARE-086 and COMPARE-101: a version from Git has another number as soon as another text is loaded there, so that arguments for the earlier one
/// do not reach another difference, also when the comparison was opened again.
#[test]
fn unstage_difference_when_the_staged_version_is_another_should_refuse_the_earlier_numbers() {
    // Arrange
    let staged = "one\n2\nthree\nfour\n5\n";
    let mut window = comparing(staged, Some("staged")).expect("the comparison opens");
    let earlier = with_versions(&mut window, &[("index", "0")]);

    // Act
    run(&mut window, UNSTAGE, &[("index", "0")]);
    let after = window.wait_state("comparison.active", |state| state["differenceCount"] == json!(1) && state["isComputing"] == json!(false));
    let outcome = window.run(UNSTAGE, &borrowed(&earlier));

    // Assert
    assert_eq!(after["differenceCount"], json!(1), "{after}");
    assert_ne!(version(&after, "right"), earlier.last().map_or_else(String::new, |(_, value)| value.clone()));
    let expected = CommandOutcome::Failed { message: "Cart.cs has changed since then. Nothing was unstaged.".to_owned() };
    assert_eq!(outcome, expected);
    assert!(is_staged(&window, "one\ntwo\nthree\nfour\n5\n"));
}

/// Switches the permission on that undoing needs, and runs [`UNDO`] with `arguments` as an agent, without letting anything go on that it leaves for later.
fn start_undo_as_agent(window: &RepositoryWindow, arguments: &[(&str, &str)]) -> CommandOutcome {
    let permission = "Discard Unsaved Work";
    window.git.shell.switch_on(&[permission]);
    let arguments = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    let run = |app: &mut App| CommandDispatcher::run(CommandId::new(UNDO), &arguments, app);
    window.git.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [permission].into(), run))
}

/// Runs `command` with `arguments` as a person, without letting anything go on that was left for later.
fn start_as_person(window: &RepositoryWindow, command: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let arguments = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    window.git.shell.context.update(|app| CommandDispatcher::run(CommandId::new(command), &arguments, app))
}

/// Lets everything go on that was left for later, and returns what the status bar says then.
fn status_at_the_end(window: &RepositoryWindow) -> String {
    window.git.shell.context.run_until_parked();
    window.git.shell.context.read(StatusMessage::text).to_string()
}

/// Covers COMPARE-086, COMPARE-104 and COMPARE-105: while it is looked up for an agent where the paths lead, a person changes the text, leaves the comparison
/// or switches the permission off. Then nothing is undone for the agent, and it is told why.
#[test]
fn undo_difference_when_something_changes_during_the_look_at_the_disk_should_do_nothing_for_an_agent() {
    for (case, said, count) in [("text", "has changed since then. Nothing was undone.", 1), ("permission", "Discard Unsaved Work", 2), ("tab", "", 2)] {
        // Arrange
        let mut window = comparing(COMMITTED, None).expect("the comparison opens");
        let first = with_versions(&mut window, &[("index", "0")]);
        let second = with_versions(&mut window, &[("index", "1")]);

        // Act
        let outcome = start_undo_as_agent(&window, &borrowed(&first));
        if case == "text" {
            start_as_person(&window, UNDO, &borrowed(&second));
            let number = window.question()["id"].to_string();
            start_as_person(&window, "window.answer-question", &[("question", &number), ("answer", "undo")]);
        } else if case == "permission" {
            window.git.shell.context.update(|app| switch_agent_permissions_off(app, &["Discard Unsaved Work"]));
        } else {
            start_as_person(&window, "file.close", &[]);
        }
        let status = status_at_the_end(&window);

        // Assert
        assert_eq!(end_of_command(&window.git.shell, &outcome), ("failed".to_owned(), Some(status.clone())), "{case}: {outcome:?}");
        assert!(status.contains(said), "{case}: {status}");
        if case == "tab" {
            let path = window.repo.path(FILE).to_string_lossy().into_owned();
            window.run("git.compare-with-unmodified", &[("path", &path)]);
        }
        let after = state(&mut window);
        assert_eq!(after["differenceCount"], json!(count), "{case}: {after}");
        assert_eq!(after["differences"][0]["right"]["firstLine"], json!(2), "{case}: the agent's difference is still there: {after}");
    }
}

/// Covers COMPARE-086 and COMPARE-103: without arguments an agent undoes the difference that had the caret when it ran the command, wherever a person puts the
/// caret while it is looked up where the paths lead.
#[test]
fn undo_difference_when_the_caret_moves_during_the_look_at_the_disk_should_undo_the_difference_from_before() {
    // Arrange
    let mut window = comparing(COMMITTED, None).expect("the comparison opens");
    window.run("comparison.go-to-difference", &[("index", "0")]);

    // Act
    let outcome = start_undo_as_agent(&window, &[]);
    let moved = start_as_person(&window, "comparison.go-to-difference", &[("index", "1")]);
    status_at_the_end(&window);
    window.answer("undo");
    let after = state(&mut window);

    // Assert
    assert_eq!(moved, CommandOutcome::Completed);
    assert_eq!(end_of_command(&window.git.shell, &outcome), ("finished".to_owned(), None), "{outcome:?}");
    assert_eq!(after["differenceCount"], json!(1), "{after}");
    assert_eq!(after["differences"][0]["right"]["firstLine"], json!(5), "the second difference stays: {after}");
}

/// Covers COMPARE-082 and COMPARE-108: a person's undo waits for nothing but the answer: the question is there as soon as the command has run, and the document
/// has changed as soon as it is answered.
#[test]
fn undo_difference_when_a_person_runs_it_should_change_the_document_at_once() {
    // Arrange
    let mut window = comparing(COMMITTED, None).expect("the comparison opens");
    let first = with_versions(&mut window, &[("index", "0")]);
    let is_dirty = |shown: &RepositoryWindow| shown.git.state("shell.documents").to_string().contains("\"isDirty\":true");
    let was_dirty = is_dirty(&window);

    // Act
    let outcome = start_as_person(&window, UNDO, &borrowed(&first));
    let was_dirty_while_asked = is_dirty(&window);
    let number = window.question()["id"].to_string();
    start_as_person(&window, "window.answer-question", &[("question", &number), ("answer", "undo")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{outcome:?}");
    assert_eq!((was_dirty, was_dirty_while_asked, is_dirty(&window)), (false, false, true));
}

/// Covers COMPARE-105 and GITBASE-085: when a link leads the folder outside in which a renamed file was before, an agent stages and undoes nothing of it, also
/// when Git does not see any more that the file was renamed.
#[test]
fn difference_commands_when_a_link_leads_the_earlier_path_outside_should_do_nothing_for_an_agent() {
    for (command, is_seen_as_renamed) in [(STAGE, true), (STAGE, false), (UNDO, true), (UNDO, false)] {
        // Arrange
        let repository = TestRepository::new().expect("a repository can be made");
        repository.commit_file("Lane/Cart.cs", COMMITTED).expect("the file can be committed");
        repository.git(["mv", "Lane/Cart.cs", FILE]).expect("git works");
        repository.write(FILE, CHANGED).expect("the folder is writable");
        let mut window = RepositoryWindow::open_changes_only(repository).expect("the window opens");
        window.git.shell.context.update(register_text_editor).expect("the editor can be registered");
        let path = window.repo.path(FILE).to_string_lossy().into_owned();
        window.run("git.compare-with-unmodified", &[("path", &path)]);
        assert_eq!(state(&mut window)["differenceCount"], json!(2));
        if !is_seen_as_renamed {
            let longer = format!("{COMMITTED}{}", "another line that the earlier file does not have\n".repeat(40));
            window.repo.write(FILE, &longer).expect("the folder is writable");
            window.repo.git(["add", FILE]).expect("git works");
            window.repo.write(FILE, CHANGED).expect("the folder is writable");
            window.run("git.refresh", &[]);
            window.wait_state("git.changed-files", |files| !files.to_string().contains("enamed"));
        }
        let arguments = with_versions(&mut window, &[("index", "0")]);
        let outside = window.repo.root().join("beside");
        fs::create_dir_all(&outside).expect("the folder can be made");
        if window.repo.path("Lane").exists() {
            fs::remove_dir_all(window.repo.path("Lane")).expect("the folder can be removed");
        }
        link_folder(&outside, &window.repo.path("Lane")).expect("the link can be made");
        let index = window.repo.git(["ls-files", "--stage"]).expect("git works");

        // Act
        let outcome = run_as_agent(&window.git.shell, None, &["Discard Unsaved Work"], command, &borrowed(&arguments));
        let after = state(&mut window);
        let status = status_at_the_end(&window);

        // Assert
        assert!(status.contains(OUTSIDE_REFUSAL), "{command}, renamed: {is_seen_as_renamed}: {outcome:?}, {status}");
        assert_eq!(after["differenceCount"], json!(2), "{command}, renamed: {is_seen_as_renamed}");
        assert_eq!(window.repo.git(["ls-files", "--stage"]).ok(), Some(index), "{command}, renamed: {is_seen_as_renamed}");
    }
}
