//! Behavior tests for the tab that compares two commits or two branches (specs/editor/comparison.md, COMPARE-073 to COMPARE-077, COMPARE-102, COMPARE-104 to
//! COMPARE-106; specs/git/connections-to-other-features.md, GITLINK-016).

use std::{fs, path::Path, thread, time::Duration};

use gpui::{App, Focusable as _};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::{ComparisonDocument, MAXIMUM_COMPARED_BYTES, register_text_editor};
use rustide_git::{BRANCHES_FROM_MERGE_BASE, fixtures::TestRepository};
use rustide_testkit::link_folder;
use rustide_text::ComparedSide;
use rustide_user_interface::{CommandDispatcher, SettingsRegistry, StatePart, StateRegistry, StatusMessage, active_document};
use serde_json::{Value, json};

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, end_of_command, run_as_agent},
    branches_support::shell_with_repository,
    compared_commits::{commands_in, repository_with_parted_branches, trace_git},
    git_shell::{GitShell, field},
    git_window::GitWindow,
    repository_window::{RepositoryWindow, example_repository},
};

/// Returns the state `name` of `shell`.
pub(crate) fn state(shell: &GitShell, name: &str) -> Value {
    shell.context.read(|app| StateRegistry::read(app, name)).unwrap_or_default()
}

/// Waits until the active tab has read what it compares and the chosen file, and returns the state of its files.
fn finish(shell: &GitShell) -> Value {
    shell.wait_until("the tab has read what it compares", |waiting| field(&state(waiting, "comparison.files"), "/isReading") == Some(json!(false)));
    state(shell, "comparison.files")
}

/// Opens [`repository_with_parted_branches`] and compares `main`, which is checked out, with `feature`: `main` is the base. The person has chosen before
/// that branches are compared from where they parted.
fn compare_branches() -> (TestRepository, GitShell) {
    let repository = repository_with_parted_branches();
    let mut shell = shell_with_repository(&repository);
    shell.context.update(|app| SettingsRegistry::set(app, &BRANCHES_FROM_MERGE_BASE, true));
    let outcome = shell.run("git.compare-branches", &[("branch", "main"), ("with", "feature")]);
    assert_eq!(outcome, CommandOutcome::Completed);
    finish(&shell);
    (repository, shell)
}

/// Returns the paths of the files in `state`.
fn paths(state: &Value) -> Vec<&str> {
    let files = state.get("files").and_then(Value::as_array);
    files.map_or_else(Vec::new, |known| known.iter().filter_map(|file| file.get("path")?.as_str()).collect())
}

/// Returns the name with the version and the text of each side of the comparison that the active tab holds, or null when it holds none.
fn compared(shell: &GitShell) -> Value {
    let shown = shell.context.read(|app| {
        let comparison = active_document(app)?.main_view(app).downcast::<ComparisonDocument>().ok()?;
        let view = comparison.read(app);
        Some(json!(
            [ComparedSide::Left, ComparedSide::Right]
                .map(|side| { json!([view.name(side).as_ref(), view.editor(side).read(app).model().map(|model| model.snapshot().to_text())]) })
        ))
    });
    shown.unwrap_or_default()
}
/// Returns the first eight characters of the id of the commit that `name` stands for.
fn short(repository: &TestRepository, name: &str) -> String {
    repository.git(["rev-parse", name]).map_or_default(|id| id.chars().take(8).collect())
}

/// Returns the title of the active tab.
fn title(shell: &GitShell) -> String {
    shell.context.read(|app| shell.documents.read(app).active().map(|entry| entry.title(app).to_string())).unwrap_or_default()
}

/// Covers COMPARE-073, COMPARE-074 and COMPARE-102: the tab names both branches, lists what one has changed since they parted, and shows the topmost file.
#[test]
fn compare_branches_when_they_have_parted_should_show_the_topmost_file_of_what_changed_since() {
    // Act
    let (repository, shell) = compare_branches();

    // Assert
    let files = state(&shell, "comparison.files");
    let expected = json!([
        { "path": "added.txt", "oldPath": null, "letter": "A" },
        { "path": "folder/new name.txt", "oldPath": "old name.txt", "letter": "R" },
        { "path": "gone.txt", "oldPath": null, "letter": "D" },
    ]);
    assert_eq!(title(&shell), "Comparing Branches - main with feature");
    assert_eq!(files["files"], expected);
    assert_eq!((&files["kind"], &files["way"], &files["fileCount"]), (&json!("branches"), &json!("sinceParted"), &json!(3)));
    assert_eq!((&files["base"]["name"], &files["compare"]["name"]), (&json!("main"), &json!("feature")));
    assert_eq!(files["compare"]["message"], "Move and delete");
    assert_eq!(files["mergeBase"].as_str().map(|id| id.chars().take(8).collect::<String>()), Some(short(&repository, "main~1")));
    // Folders stand above files in the tree.
    assert_eq!(files["chosenFile"]["path"], "folder/new name.txt");
    assert_eq!(
        compared(&shell),
        json!([
            [format!("old name.txt ({})", short(&repository, "main~1")), "one\ntwo\nthree\nfour\n"],
            [format!("new name.txt ({})", short(&repository, "feature")), "one\ntwo\nthree\nfour\n"],
        ])
    );
}

/// Covers COMPARE-073 and COMPARE-064: a file that one of the two does not have is empty there.
#[test]
fn choose_compared_file_when_one_side_does_not_have_it_should_show_it_empty_there() {
    // Arrange
    let (repository, mut shell) = compare_branches();
    let (left, right) = (short(&repository, "main~1"), short(&repository, "feature"));
    let cases = [
        ("added.txt", json!([["added.txt (Does not exist)", ""], [format!("added.txt ({right})"), "added\n"]])),
        ("gone.txt", json!([[format!("gone.txt ({left})"), "gone\n"], ["gone.txt (Does not exist)", ""]])),
    ];

    for (path, expected) in cases {
        // Act
        let outcome = shell.run("git.choose-compared-file", &[("path", path)]);

        // Assert
        let files = finish(&shell);
        assert_eq!((outcome, &files["chosenFile"]["path"]), (CommandOutcome::Completed, &json!(path)));
        assert_eq!(compared(&shell), expected, "{path}");
    }
}

/// Covers COMPARE-073: what does not differ cannot be chosen, and what is shown stays.
#[test]
fn choose_compared_file_when_the_file_does_not_differ_should_refuse() {
    // Arrange
    let (_repository, mut shell) = compare_branches();

    // Act
    let outcome = shell.run("git.choose-compared-file", &[("path", "shared.txt")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(state(&shell, "comparison.files")["chosenFile"]["path"], "folder/new name.txt");
}

/// Covers COMPARE-074: compared directly, what only the base has changed shows, and a person's choice counts for the next comparison.
#[test]
fn set_compared_way_when_a_person_chooses_direct_should_compare_directly_and_remember_it() {
    // Arrange
    let (repository, mut shell) = compare_branches();

    // Act
    let outcome = shell.run("git.set-compared-way", &[("way", "direct")]);

    // Assert
    let files = finish(&shell);
    assert_eq!((outcome, &files["way"]), (CommandOutcome::Completed, &json!("direct")));
    assert!(paths(&files).contains(&"shared.txt"), "{files}");
    assert_eq!(compared(&shell)[0][0], format!("old name.txt ({})", short(&repository, "main")));
    assert!(!shell.context.read(|app| SettingsRegistry::get(app, &BRANCHES_FROM_MERGE_BASE)));
    repository.git(["branch", "third", "feature"]).expect("git works");
    shell.run("git.compare-with-current-branch", &[("branch", "third")]);
    assert_eq!(finish(&shell)["way"], "direct");
}

/// Covers COMPARE-074: an agent chooses the way for the tab, and the person's setting stays.
#[test]
fn set_compared_way_when_an_agent_chooses_should_change_no_setting() {
    // Arrange
    let (_repository, shell) = compare_branches();

    // Act
    let outcome = run_as_agent(&shell, None, &[], "git.set-compared-way", &[("way", "direct")]);

    // Assert
    assert_eq!((outcome, &finish(&shell)["way"]), (CommandOutcome::Completed, &json!("direct")));
    assert!(shell.context.read(|app| SettingsRegistry::get(app, &BRANCHES_FROM_MERGE_BASE)));
}

/// Covers COMPARE-074: branches without a commit in common are compared directly, and there is nothing to choose.
#[test]
fn compare_branches_when_they_have_nothing_in_common_should_compare_directly() {
    // Arrange
    let repository = repository_with_parted_branches();
    repository.git(["checkout", "--quiet", "--orphan", "other"]).expect("git works");
    repository.git(["commit", "--quiet", "-m", "A start of its own"]).expect("git works");
    let mut shell = shell_with_repository(&repository);

    // Act
    shell.run("git.compare-with-current-branch", &[("branch", "feature")]);

    // Assert
    let files = finish(&shell);
    assert_eq!((&files["way"], &files["mergeBase"], &files["compare"]["name"]), (&json!("direct"), &Value::Null, &json!("other")));
    assert!(!shell.is_enabled("git.set-compared-way"));
}

/// Covers COMPARE-073: switching puts each branch at the place of the other, in the same tab.
#[test]
fn switch_compared_branches_when_run_should_exchange_both() {
    // Arrange
    let (_repository, mut shell) = compare_branches();

    // Act
    let outcome = shell.run("git.switch-compared-branches", &[]);

    // Assert
    let files = finish(&shell);
    assert_eq!((outcome, title(&shell)), (CommandOutcome::Completed, "Comparing Branches - feature with main".to_owned()));
    assert_eq!(paths(&files), ["shared.txt"]);
    assert_eq!(shell.open_paths().len(), 1);
}

/// Covers COMPARE-073 and COMPARE-074: two commits are compared directly with the older one at the left, and have nothing to switch or to choose.
#[test]
fn compare_commits_when_the_newer_one_is_named_first_should_put_the_older_one_at_the_left() {
    // Arrange
    let repository = repository_with_parted_branches();
    let mut shell = shell_with_repository(&repository);
    let (older, newer) = (short(&repository, "feature~1"), short(&repository, "feature"));

    // Act
    let outcome = shell.run("git.compare-commits", &[("commit", &newer), ("other-commit", &older)]);

    // Assert
    let files = finish(&shell);
    assert_eq!((outcome, title(&shell)), (CommandOutcome::Completed, format!("Comparing Commits - {older} with {newer}")));
    assert_eq!((&files["kind"], &files["way"], &files["base"]["name"]), (&json!("commits"), &json!("direct"), &Value::Null));
    assert_eq!(paths(&files), ["folder/new name.txt", "gone.txt"]);
    assert!(!shell.is_enabled("git.switch-compared-branches") && !shell.is_enabled("git.set-compared-way"));
}

/// Covers COMPARE-073: the same two compared again bring their tab to the front.
#[test]
fn compare_branches_when_the_same_two_are_open_should_show_their_tab() {
    // Arrange
    let (_repository, mut shell) = compare_branches();
    shell.open_document(Path::new("other.txt"));
    let before = shell.open_paths().len();

    // Act
    let outcome = shell.run("git.compare-branches", &[("branch", "feature"), ("with", "main")]);

    // Assert
    finish(&shell);
    assert_eq!((outcome, title(&shell)), (CommandOutcome::Completed, "Comparing Branches - feature with main".to_owned()));
    assert_eq!(shell.open_paths().len(), before);
}

/// Covers COMPARE-073 and COMPARE-106: a name that nothing has is said in the tab, one that Git could take for an option opens none.
#[test]
fn compare_branches_when_a_name_is_unknown_should_say_so() {
    // Arrange
    let repository = repository_with_parted_branches();
    let mut shell = shell_with_repository(&repository);

    // Act
    let option = shell.run("git.compare-branches", &[("branch", "--output=x"), ("with", "main")]);
    let tabs_after_option = shell.open_paths().len();
    shell.run("git.compare-branches", &[("branch", "nothing"), ("with", "main")]);

    // Assert
    let files = finish(&shell);
    assert!(matches!(option, CommandOutcome::Failed { .. }), "{option:?}");
    assert_eq!(tabs_after_option, 0);
    assert_eq!((&files["problem"], &files["fileCount"]), (&json!("There is no branch \"nothing\"."), &json!(0)));
}

/// Returns a shell with the text editor, whose commands and state act on the comparison that a tab holds, and with `repository` open.
#[expect(clippy::expect_used, reason = "the text editor must be possible to register, or the test that asks for it fails")]
fn shell_with_editor(repository: &TestRepository) -> GitShell {
    let shell = shell_with_repository(repository);
    shell.context.update(register_text_editor).expect("nothing else has registered it");
    shell
}

/// Returns the state of the comparison that the active tab holds, once nothing is looked for any more.
pub(crate) fn finished_comparison(shell: &GitShell) -> Value {
    finish(shell);
    shell.wait_until("the versions were compared", |waiting| field(&state(waiting, "comparison.active"), "/isComputing") == Some(json!(false)));
    state(shell, "comparison.active")
}

/// Commits everything in `repository`.
#[expect(clippy::expect_used, reason = "Git must be able to commit, or the test that asks for it fails")]
fn commit_all(repository: &TestRepository, message: &str) {
    repository.git(["add", "--all"]).expect("git works");
    repository.git(["commit", "--quiet", "-m", message]).expect("git works");
}

/// Covers COMPARE-062, COMPARE-064 and COMPARE-073: versions without a text are told at each side with what is known of them, and whether both are the same
/// is said by the ids that Git has.
#[test]
fn choose_compared_file_when_versions_have_no_text_should_tell_them_at_their_sides() {
    // Arrange
    let [picture, other, new]: [&[u8]; 3] = [b"\x89PNG", b"\x89PNG, another one", b"\xFFnothing like the others"];
    let [size, other_size, new_size] = [picture, other, new].map(|bytes| Some(json!(bytes.len())));
    let repository = repository_with_parted_branches();
    for name in ["changed.bin", "gone.bin", "mode.bin", "becomes text.bin"] {
        fs::write(repository.path(name), picture).expect("the file can be written");
    }
    fs::write(repository.path("large.txt"), "x".repeat(MAXIMUM_COMPARED_BYTES)).expect("the file can be written");
    commit_all(&repository, "Before");
    fs::write(repository.path("new.bin"), new).expect("the file can be written");
    fs::write(repository.path("changed.bin"), other).expect("the file can be written");
    fs::write(repository.path("becomes text.bin"), "text\n").expect("the file can be written");
    fs::write(repository.path("large.txt"), "x".repeat(MAXIMUM_COMPARED_BYTES.saturating_add(1))).expect("the file can be written");
    fs::remove_file(repository.path("gone.bin")).expect("the file is there");
    commit_all(&repository, "After");
    repository.git(["update-index", "--chmod=+x", "mode.bin"]).expect("git works");
    repository.add_to_index(&[("160000", 0, b"Module")]).expect("git works");
    repository.git(["commit", "--quiet", "-m", "Mode"]).expect("git works");
    let mut shell = shell_with_editor(&repository);
    let (before, after) = (short(&repository, "HEAD~2"), short(&repository, "HEAD"));
    shell.run("git.compare-commits", &[("commit", &before), ("other-commit", &after)]);
    finish(&shell);
    let cases = [
        ("changed.bin", [size.clone(), other_size], "The versions differ."),
        ("mode.bin", [size.clone(), size.clone()], "The versions are the same."),
        ("new.bin", [None, new_size], "The versions differ."),
        ("gone.bin", [size.clone(), None], "The versions differ."),
        ("becomes text.bin", [size, None], "The versions differ."),
        ("large.txt", [None, Some(json!(MAXIMUM_COMPARED_BYTES.saturating_add(1)))], "The versions differ."),
        ("Module", [None, Some(Value::Null)], "The versions differ."),
    ];

    for (path, sizes, expected) in cases {
        // Act
        let outcome = shell.run("git.choose-compared-file", &[("path", path)]);

        // Assert
        let told = finished_comparison(&shell);
        assert_eq!((outcome, &told["message"]), (CommandOutcome::Completed, &json!(expected)), "{path}: {told}");
        for (side, expected_size) in ["left", "right"].into_iter().zip(sizes) {
            let without_text = &told[side]["withoutText"];
            assert_eq!(without_text.is_object(), expected_size.is_some(), "{path}, {side}: {told}");
            assert_eq!(without_text["size"], expected_size.unwrap_or_default(), "{path}, {side}: {told}");
        }
        assert_eq!(state(&shell, "comparison.files")["problem"], Value::Null, "{path}");
    }
}

/// Covers COMPARE-063 and COMPARE-073: a version at the right that Git cannot read says so, and "Try Again" compares it once Git can.
#[test]
fn read_again_when_git_has_the_right_version_again_should_compare_it() {
    // Arrange
    let repository = repository_with_parted_branches();
    let object = repository.git(["rev-parse", "main:shared.txt"]).expect("git works");
    let (object_folder, object_name) = object.trim().split_at(2);
    let stored = repository.path(".git/objects").join(object_folder).join(object_name);
    let away = repository.root().join("away");
    fs::rename(&stored, &away).expect("git stores the version by itself");
    let mut shell = shell_with_editor(&repository);
    let (older, newer) = (short(&repository, "main~1"), short(&repository, "main"));
    shell.run("git.compare-commits", &[("commit", &older), ("other-commit", &newer)]);
    let failed = finished_comparison(&shell);
    fs::rename(&away, &stored).expect("the folder is still there");

    // Act
    let outcome = shell.run("comparison.read-again", &[]);

    // Assert
    let read = finished_comparison(&shell);
    assert!(failed["message"].as_str().is_some_and(|message| message.starts_with("Git cannot read this version")), "{failed}");
    assert_eq!((outcome, &read["message"], &read["differenceCount"]), (CommandOutcome::Completed, &Value::Null, &json!(1)), "{read}");
}

/// Returns a shell that compares two commits in which `folder/a.txt` differs twice, `folder/b.png` is no text, `c.txt` differs once and `d.txt` twice, in the
/// order of the tree.
#[expect(clippy::expect_used, reason = "the repository must be possible to create, or the test that asks for it fails")]
pub(crate) fn compare_four_files() -> (TestRepository, GitShell) {
    let repository = TestRepository::new().expect("git works");
    fs::create_dir_all(repository.path("folder")).expect("the folder is new");
    for (message, version) in [("Before", "old"), ("After", "new")] {
        for (name, text) in
            [("folder/a.txt", format!("{version}\nsame\n{version}\n")), ("c.txt", format!("{version}\n")), ("d.txt", format!("{version}\nsame\n{version}\n"))]
        {
            fs::write(repository.path(name), text).expect("the file can be written");
        }
        fs::write(repository.path("folder/b.png"), [b"\x89PNG", version.as_bytes()].concat()).expect("the file can be written");
        commit_all(&repository, message);
    }
    let mut shell = shell_with_editor(&repository);
    let (before, after) = (short(&repository, "HEAD~1"), short(&repository, "HEAD"));
    shell.run("git.compare-commits", &[("commit", &before), ("other-commit", &after)]);
    finished_comparison(&shell);
    (repository, shell)
}

/// Runs `command`, waits until what it shows is compared, and returns the file and the number of the difference with the caret.
pub(crate) fn stop_after(shell: &mut GitShell, command: &'static str) -> (String, Value) {
    shell.run(command, &[]);
    place_in(shell)
}

/// Returns the file that is compared, once it is, and the number of the difference with the caret.
fn place_in(shell: &GitShell) -> (String, Value) {
    let difference = field(&finished_comparison(shell), "/currentDifference").unwrap_or_default();
    let file = field(&state(shell, "comparison.files"), "/chosenFile/path");
    (file.as_ref().and_then(Value::as_str).unwrap_or_default().to_owned(), difference)
}

/// Covers COMPARE-041: F8 goes through the differences of all files in the order of the tree and Shift+F8 back again, to the last difference of each.
#[test]
fn next_difference_when_commits_are_compared_should_go_through_all_files_and_back() {
    // Arrange
    let (_repository, mut shell) = compare_four_files();
    let stop = |file: &str, difference: Value| (file.to_owned(), difference);
    let (picture, first) = ("folder/b.png", place_in(&shell));

    // Act
    let forwards = [(); 9].map(|()| stop_after(&mut shell, "comparison.next-difference"));
    let backwards = [(); 9].map(|()| stop_after(&mut shell, "comparison.previous-difference"));

    // Assert
    assert_eq!(first, stop("folder/a.txt", json!(0)));
    let expected_forwards = [
        stop("folder/a.txt", json!(1)),
        stop("folder/a.txt", json!(1)),
        stop(picture, Value::Null),
        stop(picture, Value::Null),
        stop("c.txt", json!(0)),
        stop("c.txt", json!(0)),
        stop("d.txt", json!(0)),
        stop("d.txt", json!(1)),
        stop("d.txt", json!(1)),
    ];
    assert_eq!(forwards, expected_forwards);
    let expected_backwards = [
        stop("d.txt", json!(0)),
        stop("d.txt", json!(0)),
        stop("c.txt", json!(0)),
        stop("c.txt", json!(0)),
        stop(picture, Value::Null),
        stop(picture, Value::Null),
        stop("folder/a.txt", json!(1)),
        stop("folder/a.txt", json!(0)),
        stop("folder/a.txt", json!(0)),
    ];
    assert_eq!(backwards, expected_backwards);
}

/// Covers COMPARE-041: files in a collapsed folder are left out, and from one of them it goes on from the folder.
#[test]
fn next_difference_when_the_folder_is_collapsed_should_go_on_from_the_folder() {
    // Arrange
    let (_repository, mut shell) = compare_four_files();
    shell.run("git.toggle-compared-folder", &[("path", "folder")]);
    shell.context.run_until_parked();

    // Act
    let forwards = [(); 3].map(|()| stop_after(&mut shell, "comparison.next-difference").0);
    let backwards = [(); 2].map(|()| stop_after(&mut shell, "comparison.previous-difference").0);

    // Assert
    assert_eq!(forwards, ["folder/a.txt", "folder/a.txt", "c.txt"]);
    assert_eq!(backwards, ["c.txt", "c.txt"], "above it is nothing but the collapsed folder");
}

/// Covers COMPARE-041: the keyboard goes along from text to text, also through a file without a text, and stays in the tree when it was there.
#[test]
fn f8_when_the_text_has_the_keyboard_should_take_it_along() {
    // Arrange
    let (_repository, shell) = compare_four_files();
    let mut window = GitWindow::new(shell).expect("the window can be opened");
    let has_keyboard = |shown: &mut GitWindow| {
        shown.window.run_until_parked();
        shown.window.update(|drawn, app| {
            let comparison = active_document(app).and_then(|entry| entry.main_view(app).downcast::<ComparisonDocument>().ok());
            comparison.is_some_and(|view| view.focus_handle(app).contains_focused(drawn, app))
        })
    };
    let in_tree = has_keyboard(&mut window);
    window.shell.run("git.choose-compared-file", &[("path", "c.txt")]);
    finished_comparison(&window.shell);
    let still_in_tree = has_keyboard(&mut window);
    window.shell.run("git.choose-compared-file", &[("path", "folder/a.txt")]);
    finished_comparison(&window.shell);
    assert!(window.click("comparison-text-right"));

    // Act
    let mut stops = Vec::new();
    for _ in 0..8 {
        window.window.simulate_keystrokes("f8");
        stops.push((place_in(&window.shell).0, has_keyboard(&mut window)));
    }

    // Assert
    assert_eq!((in_tree, still_in_tree), (false, false));
    assert!(stops.iter().all(|(_, is_in_text)| *is_in_text), "{stops:?}");
    assert_eq!(stops.last().map(|(file, _)| file.as_str()), Some("d.txt"), "{stops:?}");
}

/// Covers COMPARE-041 and COMPARE-105: for an agent only files that are open to it count, and nothing tells it of the others.
#[test]
fn next_difference_when_the_other_files_are_closed_to_the_agent_should_say_that_there_are_no_more() {
    // Arrange
    let (_repository, shell) = compare_with_the_solution_in_a_folder();
    shell.context.update(register_text_editor).expect("nothing else has registered it");
    run_as_agent(&shell, None, &[], "git.choose-compared-file", &[("path", "folder/open.txt")]);
    finished_comparison(&shell);
    let mut told = Vec::new();

    // Act
    for command in ["comparison.next-difference", "comparison.next-difference", "comparison.previous-difference", "comparison.previous-difference"] {
        let outcome = run_as_agent(&shell, None, &[], command, &[]);
        told.push((end_of_command(&shell, &outcome), shell.context.read(StatusMessage::text).to_string(), place_in(&shell).0));
    }

    // Assert
    let expected = (("finished".to_owned(), None), "There are no more differences.".to_owned(), "folder/open.txt".to_owned());
    assert_eq!(told, vec![expected; 4]);
}

/// Puts a link that leads out of the solution's folder in the place of the folder `folder` of `repository`.
#[expect(clippy::expect_used, reason = "the link must be possible to make, or the test that asks for it fails")]
pub(crate) fn lead_outside(repository: &TestRepository, folder: &str) {
    let outside = repository.path("other");
    fs::create_dir_all(&outside).expect("the folder can be made");
    fs::remove_dir_all(repository.path(folder)).expect("the folder is there");
    link_folder(&outside, &repository.path(folder)).expect("a link can be made");
}

/// Compares `main` with `feature` as [`compare_with_the_solution_in_a_folder`] does, with the files `folder/a.txt`, `folder/lane/b.txt` and `folder/z.txt`
/// besides, which an agent may use. In the tree the one in `lane` comes first.
#[expect(clippy::expect_used, reason = "a test helper: without what it sets up the test cannot go on")]
pub(crate) fn compare_with_a_lane() -> (TestRepository, GitShell) {
    let (repository, mut shell) = compare_with_the_solution_in_a_folder();
    for name in ["folder/a.txt", "folder/lane/b.txt", "folder/z.txt"] {
        repository.commit_file(name, "one more\n").expect("the file can be committed");
    }
    shell.context.update(register_text_editor).expect("nothing else has registered it");
    shell.refresh();
    shell.finish_reading();
    shell.run("git.compare-with-current-branch", &[("branch", "main")]);
    finish(&shell);
    shell.context.run_until_parked();
    (repository, shell)
}

/// Reads the state of the files as an agent does that is connected: what it needs is looked up in the background first. Returns whether that took a look, what
/// a reading before the end of the look says, and the reading.
pub(crate) fn read_as_connected_agent(shell: &GitShell) -> (bool, Value, Value) {
    let agent = CommandOrigin::Agent(None);
    let read = || shell.context.update(|app| CommandDispatcher::run_for(app, agent, |agent_app| StateRegistry::read(agent_app, "comparison.files")));
    let looking = shell.context.update(|app| CommandDispatcher::run_for(app, agent, |agent_app| StateRegistry::prepare(agent_app, "comparison.files")));
    let (was_looking, early) = (!looking.is_ready(), read().unwrap_or_default());
    looking.detach();
    shell.context.run_until_parked();
    (was_looking, early, read().unwrap_or_default())
}

/// Covers COMPARE-105: before each reading by a connected agent the paths are followed anew in the background, so a link that was made while the comparison is
/// open withholds the files behind it, and until the look has ended all files are withheld.
#[test]
fn prepare_when_a_link_was_made_meanwhile_should_withhold_what_is_behind_it() {
    // Arrange
    let (repository, shell) = compare_with_a_lane();
    let (_, _, before) = read_as_connected_agent(&shell);
    lead_outside(&repository, "folder/lane");

    // Act
    let (was_looking, early, after) = read_as_connected_agent(&shell);

    // Assert
    assert!(paths(&before).contains(&"folder/lane/b.txt"), "{before}");
    assert!(was_looking, "the window does not wait for the disk");
    assert_eq!(paths(&early), Vec::<&str>::new(), "{early}");
    assert_eq!(paths(&after), ["folder/a.txt", "folder/open.txt", "folder/z.txt"], "{after}");
    assert_eq!(after["fileCount"], before["fileCount"]);
    assert!(paths(&state(&shell, "comparison.files")).contains(&"folder/lane/b.txt"), "the person sees them all");
}

/// Covers COMPARE-041 and COMPARE-105: going on to the next or the previous file, an agent passes over one that is behind a link that leads outside, without a
/// word, also when the link was made since anybody looked. When no other is left, its operation has failed with the sentence of the status bar, which does not
/// say that there is one it may not use; the comparison that is shown can be used as before.
#[test]
fn next_difference_when_the_nearest_file_is_behind_a_link_should_pass_over_it_for_an_agent() {
    // Arrange
    let (repository, mut shell) = compare_with_a_lane();
    shell.run("git.choose-compared-file", &[("path", "folder/a.txt")]);
    finished_comparison(&shell);
    lead_outside(&repository, "folder/lane");

    // Act
    let outcomes = [(); 2].map(|()| run_as_agent(&shell, None, &[], "comparison.previous-difference", &[]));
    let status = shell.context.read(StatusMessage::text).to_string();
    let again = run_as_agent(&shell, None, &[], "comparison.previous-difference", &[]);

    // Assert
    let files = finish(&shell);
    let no_other = "There is no other file to compare.";
    assert_eq!(
        outcomes.each_ref().map(|outcome| end_of_command(&shell, outcome)),
        [("finished".to_owned(), None), ("failed".to_owned(), Some(no_other.to_owned()))]
    );
    assert_eq!(files["chosenFile"]["path"], "folder/a.txt", "{files}");
    assert_eq!((&files["problem"], status.as_str()), (&Value::Null, no_other));
    assert_eq!(end_of_command(&shell, &again), ("finished".to_owned(), None), "the other file is not said to be read");
}

/// Covers COMPARE-041 and COMPARE-105: an agent that goes on to a file that is open to it reads that its operation has finished, and the file is the chosen
/// one.
#[test]
fn next_difference_when_another_file_is_open_to_the_agent_should_finish_once_it_is_chosen() {
    // Arrange
    let (_repository, mut shell) = compare_with_a_lane();
    shell.run("git.choose-compared-file", &[("path", "folder/a.txt")]);
    finished_comparison(&shell);

    // Act
    let outcomes = [(); 2].map(|()| run_as_agent(&shell, None, &[], "comparison.previous-difference", &[]));

    // Assert
    let files = finish(&shell);
    assert_eq!(outcomes.each_ref().map(|outcome| end_of_command(&shell, outcome)), [("finished".to_owned(), None), ("finished".to_owned(), None)]);
    assert_eq!(files["chosenFile"]["path"], "folder/lane/b.txt", "{files}");
}

/// Covers COMPARE-077: a branch that moves changes nothing until the newest is asked for.
#[test]
fn compare_newest_commits_when_a_branch_has_moved_should_compare_its_newest_commit() {
    // Arrange
    let (repository, mut shell) = compare_branches();
    let before = state(&shell, "comparison.files");
    assert!(!shell.is_enabled("git.compare-newest-commits"));
    repository.git(["update-ref", "refs/heads/feature", "feature~1"]).expect("git works");
    shell.refresh();
    shell.finish_reading();
    shell.wait_until("the branch was seen to move", |waiting| state(waiting, "comparison.files")["hasMoved"] == true);
    let moved = state(&shell, "comparison.files");

    // Act
    let outcome = shell.run("git.compare-newest-commits", &[]);

    // Assert
    let newest = finish(&shell);
    assert_eq!((&moved["compare"], &moved["files"]), (&before["compare"], &before["files"]));
    assert_eq!((outcome, paths(&newest), &newest["hasMoved"]), (CommandOutcome::Completed, vec!["added.txt"], &json!(false)));
}

/// Covers COMPARE-077: a branch that moves while both are read is told when the read is done.
#[test]
fn compare_branches_when_a_branch_moves_while_they_are_read_should_offer_the_newest() {
    // Arrange
    let (repository, mut shell) = compare_branches();
    let trace = trace_git(&repository).expect("Git can be told to write down what it runs");
    shell.run("git.switch-compared-branches", &[]);
    for _ in 0..1_000 {
        // Both branches were looked up when Git compares files.
        if commands_in(&trace).iter().any(|command| command.contains("diff-tree")) {
            break;
        }
        thread::park_timeout(Duration::from_millis(10));
    }

    // Act
    repository.git(["update-ref", "refs/heads/feature", "feature~1"]).expect("git works");
    let service = shell.service.clone().expect("the service is there");
    shell.context.update(|app| service.update(app, |_, context| context.notify()));

    // Assert
    let read = finish(&shell);
    assert_ne!(read["base"]["commit"], json!(repository.git(["rev-parse", "feature"]).map_or_default(|id| id.trim().to_owned())), "it was read before");
    shell.wait_until("the branch was seen to move", |waiting| state(waiting, "comparison.files")["hasMoved"] == true);
}

/// Covers COMPARE-073: the link of an end shows the details of its commit.
#[test]
fn show_compared_commit_when_run_should_open_the_details_of_that_commit() {
    // Arrange
    let (repository, mut shell) = compare_branches();

    // Act
    let outcome = shell.run("git.show-compared-commit", &[("side", "compare")]);

    // Assert
    assert_eq!((outcome, title(&shell)), (CommandOutcome::Completed, format!("Commit {}", short(&repository, "feature"))));
}

/// Covers COMPARE-102 and LONGSTATE-001: the files are given in parts.
#[test]
fn state_when_read_in_parts_should_give_the_files_from_the_first_one_asked_for() {
    // Arrange
    let (_repository, shell) = compare_branches();

    // Act
    let part = shell.context.read(|app| StateRegistry::read_part(app, "comparison.files", StatePart::new(Some(1), Some(1)))).unwrap_or_default();

    // Assert
    assert_eq!((field(&part, "/firstFile"), field(&part, "/fileCount")), (Some(json!(1)), Some(json!(3))), "{part}");
    assert_eq!(paths(&part), ["folder/new name.txt"]);
}

/// Covers COMPARE-073 and COMPARE-074: the part at the right shows both branches, the choice and the files beside the comparison, and its links and
/// choices act.
#[test]
fn click_when_the_tab_is_drawn_should_choose_the_way_and_switch_the_branches() {
    // Arrange
    let (_repository, shell) = compare_branches();
    let mut window = GitWindow::new(shell).expect("the window can be opened");
    window.shell.finish_reading();
    let tab = window.bounds("git-compared-commits").expect("the tab is drawn");
    let part = window.bounds("git-compared-part").expect("the part is drawn");

    // Act
    let has_chosen = window.click("git-compared-direct");
    let way = finish(&window.shell)["way"].clone();
    let has_switched = window.click("git-compared-switch");
    let base = finish(&window.shell)["base"]["name"].clone();

    // Assert
    assert!(part.left() > tab.left() && part.right() <= tab.right(), "{part:?} in {tab:?}");
    for selector in ["git-compared-heading", "git-compared-base", "git-compared-base-message", "git-compared-compare", "git-compared-changes"] {
        let bounds = window.bounds(selector).expect("it is drawn");
        assert!(bounds.left() >= part.left() && bounds.right() <= part.right(), "{selector}: {bounds:?} in {part:?}");
    }
    assert!(window.bounds("git-compared-moved").is_none() && window.bounds("git-compared-nothing-in-common").is_none());
    assert_eq!((has_chosen, way, has_switched, base), (true, json!("direct"), true, json!("feature")));
}

/// Covers COMPARE-073: two commits have no choice and nothing to switch.
#[test]
fn tab_when_it_compares_commits_should_draw_no_choice() {
    // Arrange
    let repository = repository_with_parted_branches();
    let mut shell = shell_with_repository(&repository);
    let (older, newer) = (short(&repository, "feature~1"), short(&repository, "feature"));
    shell.run("git.compare-commits", &[("commit", &older), ("other-commit", &newer)]);
    finish(&shell);

    // Act
    let mut window = GitWindow::new(shell).expect("the window can be opened");

    // Assert
    assert!(window.bounds("git-compared-compare-message").is_some());
    assert!(window.bounds("git-compared-direct").is_none() && window.bounds("git-compared-switch").is_none());
}

/// Compares `main` with `feature` while the solution is in `folder`, so that agents may use only the files there. Beside those of
/// [`repository_with_parted_branches`], `folder/open.txt` and `other/closed.txt` differ.
#[expect(clippy::expect_used, reason = "the repository and the shell must be possible to create, or the test that asks for them fails")]
fn compare_with_the_solution_in_a_folder() -> (TestRepository, GitShell) {
    let repository = repository_with_parted_branches();
    repository.git(["checkout", "--quiet", "feature"]).expect("git works");
    repository.commit_file("folder/open.txt", "open\n").expect("the file can be committed");
    repository.commit_file("other/closed.txt", "closed\n").expect("the file can be committed");
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.open_solution(&repository.path("folder"));
    shell.finish_reading();
    shell.run("git.compare-with-current-branch", &[("branch", "main"), ("way", "sinceParted")]);
    finish(&shell);
    (repository, shell)
}

/// Covers COMPARE-104 and COMPARE-105: an agent chooses only files whose both paths are open to it, and is told of the others only that they are withheld.
#[test]
fn choose_compared_file_when_files_are_closed_to_the_agent_should_refuse_and_withhold_them() {
    // Arrange
    let (_repository, shell) = compare_with_the_solution_in_a_folder();
    shell.context.update(register_text_editor).unwrap_or_default();
    let choose = |path: &str| run_as_agent(&shell, None, &[], "git.choose-compared-file", &[("path", path)]);

    // Act
    let refused = ["added.txt", "other/closed.txt", "folder/new name.txt"].map(|path| (path, choose(path)));
    let chosen_after_refusals = state(&shell, "comparison.files")["chosenFile"]["path"].clone();
    let told =
        shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| StateRegistry::read(agent_app, "comparison.files")));
    let allowed = choose("folder/open.txt");

    // Assert
    for (path, outcome) in refused {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(OUTSIDE_REFUSAL)), "{path}: {outcome:?}");
    }
    assert_eq!(chosen_after_refusals, "folder/new name.txt");
    let told = told.unwrap_or_default();
    let withheld = json!({ "withheld": true });
    let open = json!({ "path": "folder/open.txt", "oldPath": null, "letter": "A" });
    assert_eq!((&told["files"], &told["chosenFile"]), (&json!([withheld, withheld, open, withheld, withheld]), &withheld));
    assert_eq!(end_of_command(&shell, &allowed), ("finished".to_owned(), None));
    assert_eq!(finish(&shell)["chosenFile"]["path"], "folder/open.txt");
}

/// Runs `runs`, each a command with its path, as an agent without a connection does, one after the other and without letting anything go on that they leave
/// for later, and then `after`. Returns their answers.
fn start_as_agent(shell: &GitShell, runs: &[(&'static str, &str)], after: impl FnOnce(&mut App)) -> Vec<CommandOutcome> {
    let answers = shell.context.update(|app| {
        let run = |(id, path): &(&'static str, &str)| {
            let arguments = CommandArguments::default().with("path", *path);
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app))
        };
        let answers = runs.iter().map(run).collect();
        after(app);
        answers
    });
    shell.context.run_until_parked();
    answers
}

/// Covers COMPARE-105: when an agent chooses another file before the look at the disk for the first one has ended, the first choice is told as one that changed
/// nothing.
#[test]
fn choose_compared_file_when_another_one_is_chosen_during_the_look_should_say_that_the_first_changed_nothing() {
    // Arrange
    let (_repository, shell) = compare_branches();
    shell.context.update(register_text_editor).unwrap_or_default();
    let choose = "git.choose-compared-file";

    // Act
    let answers = start_as_agent(&shell, &[(choose, "added.txt"), (choose, "gone.txt")], |_| {});

    // Assert
    let [first, second] = answers.as_slice() else { panic!("both have answered: {answers:?}") };
    let ends = [first, second].map(|answer| end_of_command(&shell, answer));
    assert_eq!(ends, [("failed".to_owned(), Some("Another file was chosen meanwhile.".to_owned())), ("finished".to_owned(), None)]);
    assert_eq!(finish(&shell)["chosenFile"]["path"], "gone.txt");
}

/// Covers COMPARE-105: a file that a link leads elsewhere by now is refused after the look at the disk, and what is shown stays.
#[test]
fn choose_compared_file_when_a_link_leads_outside_should_tell_the_agent_why_nothing_changed() {
    // Arrange
    let (repository, shell) = compare_with_a_lane();
    let before = state(&shell, "comparison.files")["chosenFile"].clone();
    lead_outside(&repository, "folder/lane");
    let commands = ["git.choose-compared-file", "git.toggle-compared-folder"];

    for (command, path) in commands.into_iter().zip(["folder/lane/b.txt", "folder/lane"]) {
        // Act
        let answer = run_as_agent(&shell, None, &[], command, &[("path", path)]);

        // Assert
        let (status, message) = end_of_command(&shell, &answer);
        assert_eq!((status.as_str(), message.as_deref()), ("failed", Some(OUTSIDE_REFUSAL)), "{command}");
        let files = finish(&shell);
        assert_eq!((&files["chosenFile"], &files["isReading"]), (&before, &json!(false)), "{command}");
    }
}

/// Covers COMPARE-105: when the tab is closed during the look at the disk, the agent is told that nothing changed.
#[test]
fn commands_on_compared_files_when_the_tab_is_closed_during_the_look_should_say_that_nothing_changed() {
    for (command, path) in [("git.choose-compared-file", "added.txt"), ("git.toggle-compared-folder", "folder")] {
        // Arrange
        let (_repository, shell) = compare_branches();
        shell.context.update(register_text_editor).unwrap_or_default();
        let close = |app: &mut App| {
            let documents = shell.documents.clone();
            let active = documents.read(app).active().map_or_default(|entry| entry.path().to_path_buf());
            assert!(documents.update(app, |well, context| well.close(&active, context)).is_ok(), "the tab closes");
        };

        // Act
        let answers = start_as_agent(&shell, &[(command, path)], close);

        // Assert
        let ends: Vec<_> = answers.iter().map(|answer| end_of_command(&shell, answer)).collect();
        assert_eq!(ends, [("failed".to_owned(), Some("The tab was closed meanwhile. Nothing was changed.".to_owned()))], "{command}");
    }
}

/// Covers COMPARE-073 and COMPARE-105: a folder collapses and expands again, and neither an unknown one nor, for an agent, a closed one does.
#[test]
fn toggle_compared_folder_when_run_should_collapse_only_a_folder_that_is_there_and_open_to_the_caller() {
    // Arrange
    let (_repository, mut shell) = compare_with_the_solution_in_a_folder();
    shell.context.update(register_text_editor).unwrap_or_default();

    // Act
    let known = [shell.run("git.toggle-compared-folder", &[("path", "folder")]), shell.run("git.toggle-compared-folder", &[("path", "folder")])];
    let unknown = shell.run("git.toggle-compared-folder", &[("path", "nothing")]);
    let closed = run_as_agent(&shell, None, &[], "git.toggle-compared-folder", &[("path", "other")]);
    let open = run_as_agent(&shell, None, &[], "git.toggle-compared-folder", &[("path", "folder")]);

    // Assert
    assert_eq!(known, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(matches!(unknown, CommandOutcome::Failed { .. }), "{unknown:?}");
    assert!(matches!(&closed, CommandOutcome::Failed { message } if message.contains(OUTSIDE_REFUSAL)), "{closed:?}");
    assert_eq!(end_of_command(&shell, &open), ("finished".to_owned(), None));
}

/// Covers COMPARE-073 and COMPARE-105: when an agent compares branches of which every file is closed to it, no file is chosen, and the tab tells the person
/// what to do. Once a file is chosen, that is gone.
#[test]
fn tab_when_no_file_is_chosen_should_say_that_one_can_be() {
    // Arrange
    let repository = repository_with_parted_branches();
    fs::create_dir_all(repository.path("empty")).expect("the folder is new");
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.open_solution(&repository.path("empty"));
    shell.finish_reading();

    // Act
    let outcome = run_as_agent(&shell, None, &[], "git.compare-branches", &[("branch", "main"), ("with", "feature")]);

    // Assert
    let files = finish(&shell);
    let mut window = GitWindow::new(shell).expect("the window can be opened");
    let is_said = window.window.debug_bounds("git-compared-choose").is_some();
    window.shell.run("git.choose-compared-file", &[("path", "added.txt")]);
    finish(&window.shell);
    window.window.run_until_parked();
    let is_still_said = window.window.debug_bounds("git-compared-choose").is_some();
    assert_eq!((outcome, &files["chosenFile"], &files["problem"]), (CommandOutcome::Completed, &Value::Null, &Value::Null), "{files}");
    assert_eq!((is_said, is_still_said), (true, false));
}

/// Covers COMPARE-073 and GITHISTORY-060: a click on the history's row Compare Commits... compares both selected commits.
#[test]
fn compare_commits_row_when_two_commits_are_selected_should_compare_both() {
    // Arrange
    let repository = example_repository();
    let [newer, older] = ["HEAD", "HEAD~1"].map(|name| repository.git(["rev-parse", name]).map_or_default(|id| id.trim().to_owned()));
    let mut window = RepositoryWindow::open(repository).expect("the window opens");
    drop(window.settle());
    for id in [&newer, &older] {
        drop(window.run("git.toggle-commit-selection", &[("commit", id)]));
    }
    window.right_click("git-history-row-2");
    let is_compare = |row: &Value| row.get("command").and_then(Value::as_str) == Some("git.compare-commits");
    let index = window.context_menu().iter().position(is_compare).expect("the menu has the row");

    // Act
    let is_drawn = window.click(format!("menu-0-row-{index}").leak());

    // Assert
    let files = finish(&window.git.shell);
    assert!(is_drawn, "the row is drawn");
    assert_eq!((&files["base"]["commit"], &files["compare"]["commit"]), (&json!(older), &json!(newer)));
}

/// Covers COMPARE-106 and GITHISTORY-013: the row of a branch of the server compares that one, also when a branch of this repository has the same name.
#[test]
fn compare_branches_row_when_a_local_branch_is_called_like_one_of_the_server_should_compare_the_chosen_one() {
    // Arrange
    let repository = example_repository();
    repository.git(["update-ref", "refs/remotes/origin/topic", "feature/cart-total"]).expect("git works");
    repository.git(["update-ref", "refs/heads/origin/topic", "HEAD~1"]).expect("git works");
    let commits = ["feature/cart-total", "HEAD~1"].map(|name| repository.git(["rev-parse", name]).map_or_default(|id| id.trim().to_owned()));
    let mut window = RepositoryWindow::open(repository).expect("the window opens");
    drop(window.run("git.toggle-branch-folder", &[("folder", "remotes/origin")]));

    for (key, commit) in ["remote:origin/topic", "branch:origin/topic"].into_iter().zip(commits) {
        drop(window.run("view.git-repository", &[]));
        let shown = window.state();
        let rows = shown.get("treeRows").and_then(Value::as_array).cloned().unwrap_or_default();
        let row = rows.iter().position(|row| row.get("key") == Some(&json!(key))).unwrap_or_else(|| panic!("{key} is shown: {rows:?}"));
        window.right_click(format!("git-branches-row-{row}").leak());
        let is_compare = |entry: &Value| entry.get("command").and_then(Value::as_str) == Some("git.compare-branches");
        let index = window.context_menu().iter().position(is_compare).expect("the menu has the row");

        // Act
        let is_drawn = window.click(format!("menu-0-row-{index}").leak());

        // Assert
        let files = finish(&window.git.shell);
        assert!(is_drawn, "{key}: the row is drawn");
        assert_eq!((&files["base"]["commit"], &files["base"]["name"]), (&json!(commit), &json!("origin/topic")), "{key}");
        assert_eq!(title(&window.git.shell), "Comparing Branches - origin/topic with main", "{key}");
    }
}

/// Covers COMPARE-100 and GITBASE-090: a file whose name is not valid text is chosen by the quoted form that `comparison.files` gives it, and a quoted form
/// that is cut off names none.
#[test]
fn choose_compared_file_when_the_name_is_not_valid_text_should_take_the_quoted_form() {
    // Arrange
    let repository = TestRepository::new().expect("a temporary repository is made");
    repository.commit_file("first.txt", "first\n").expect("git works");
    repository.write("added.txt", "added\n").expect("the file can be written");
    repository.git(["add", "--all"]).expect("git works");
    repository.add_to_index(&[("100644", 0, b"caf\xe9.txt")]).expect("the index holds the name that is not valid text");
    repository.git(["commit", "--quiet", "--message", "encoded"]).expect("git works");
    let [older, newer] = ["HEAD~1", "HEAD"].map(|name| repository.git(["rev-parse", name]).expect("the commit is there"));
    let mut shell = shell_with_repository(&repository);
    shell.run("git.compare-commits", &[("commit", older.trim()), ("other-commit", newer.trim())]);
    let before = finish(&shell);

    // Act
    let outcome = shell.run("git.choose-compared-file", &[("path", r#""caf\351.txt""#)]);
    let after = finish(&shell);
    let cut_off = shell.run("git.choose-compared-file", &[("path", r#""caf\35"#)]);

    // Assert
    assert_eq!((paths(&before), &before["chosenFile"]["path"]), (vec!["added.txt", r#""caf\351.txt""#], &json!("added.txt")));
    assert_eq!((outcome, &after["chosenFile"]["path"]), (CommandOutcome::Completed, &json!(r#""caf\351.txt""#)));
    assert!(matches!(cut_off, CommandOutcome::Failed { .. }), "{cut_off:?}");
}

/// Covers COMPARE-073, COMPARE-074 and COMPARE-090: until a person chooses otherwise two branches are compared directly, which is the upper row of the choice,
/// and the title says that they are branches.
#[test]
fn compare_branches_when_nothing_was_chosen_should_compare_them_directly() {
    // Arrange
    let repository = repository_with_parted_branches();
    let mut window = GitWindow::new(shell_with_repository(&repository)).expect("the window opens");

    // Act
    let outcome = window.shell.run("git.compare-branches", &[("branch", "main"), ("with", "feature")]);

    // Assert
    let files = finish(&window.shell);
    window.window.run_until_parked();
    let [direct, since_parted] = ["git-compared-direct", "git-compared-since-parted"].map(|row| window.bounds(row).expect("both rows are drawn"));
    assert_eq!((outcome, title(&window.shell)), (CommandOutcome::Completed, "Comparing Branches - main with feature".to_owned()));
    assert_eq!(files["way"], "direct");
    assert!(paths(&files).contains(&"shared.txt"), "what only the base has changed shows too: {files}");
    assert!(direct.bottom() <= since_parted.top(), "{direct:?}, {since_parted:?}");
}

/// Covers COMPARE-073 and COMPARE-077: when both ends cannot be read anew, what is compared stays, the tab says what failed, and "Try Again" reads them.
#[test]
fn compare_branches_when_reading_them_anew_fails_should_keep_what_is_shown_and_offer_to_try_again() {
    // Arrange
    let (repository, shell) = compare_branches();
    let mut window = GitWindow::new(shell).expect("the window opens");
    let (before, texts) = (state(&window.shell, "comparison.files"), compared(&window.shell));
    let commit = repository.git(["rev-parse", "feature"]).expect("git works").trim().to_owned();
    repository.git(["update-ref", "-d", "refs/heads/feature"]).expect("git works");

    // Act
    window.shell.run("git.compare-branches", &[("branch", "main"), ("with", "feature")]);
    let failed = finish(&window.shell);
    let kept = compared(&window.shell);
    window.window.run_until_parked();
    let is_link_drawn = window.bounds("git-compared-try-again").is_some();
    repository.git(["update-ref", "refs/heads/feature", &commit]).expect("git works");
    window.click("git-compared-try-again");
    let after = finish(&window.shell);
    window.window.run_until_parked();

    // Assert
    assert_eq!(failed["problem"], "There is no branch \"feature\".");
    assert_eq!((&failed["files"], &failed["chosenFile"], &failed["compare"]), (&before["files"], &before["chosenFile"], &before["compare"]));
    assert_eq!(kept, texts);
    assert!(is_link_drawn);
    assert_eq!((&after["problem"], &after["files"]), (&Value::Null, &before["files"]));
    assert!(window.bounds("git-compared-try-again").is_none(), "there is nothing to try again");
    assert!(!window.shell.is_enabled("git.compare-newest-commits"));
}
