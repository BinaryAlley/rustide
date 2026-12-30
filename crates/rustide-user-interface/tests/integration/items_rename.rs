//! Integration tests for [`rename_items`](rustide_user_interface::rename_items): files and folders of the solution that get another name
//! (specs/solution-explorer/file-operations.md, FILEOP-002, FILEOP-003, FILEOP-005, FILEOP-074 to FILEOP-083, FILEOP-181 and FILEOP-210 to FILEOP-212).

use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_host_protocol::{EvaluatedProject, ItemPattern, ProjectEvaluationOutcome, ProjectItem};
use rustide_testkit::link_folder;
use rustide_text::EncodingDetection;
use rustide_user_interface::{
    AgentFolders, FileChangesError, FileRenameError, FolderPlace, OUTSIDE_REFUSAL, RENAME_AND_MOVE_FILES,
    fixtures::{switch_agent_permissions_on, switch_mcp},
    permission_refusal,
};
use rustide_workspace::{FailureReason, RenamePlan, SolutionFile, SolutionSession, fixtures::SolutionOnDisk};

use crate::{
    agent_loss::AgentLoss,
    global_shell::{GlobalShell, StartedChange},
};

/// The text of each file at first.
const BEFORE: &str = "old text";

/// How many steps of the work are looked at before a test gives up.
const MOST_STEPS: usize = 400;

/// How long the clock goes on at a time while a rename waits.
const CLOCK_STEP: Duration = Duration::from_millis(100);

/// How often the clock goes on before a test gives up: for much longer than Rustide tries.
const MOST_CLOCK_STEPS: usize = 100;

/// Returns the shell with `old.txt`, `old.more.txt` and two files in the folder `data`.
///
/// # Panics
///
/// Panics when it cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test")]
fn shell() -> GlobalShell {
    let files = ["old.txt", "old.more.txt", "data/a.txt", "data/deep/b.txt"].map(|name| (name, BEFORE));
    GlobalShell::new(&files).expect("the shell can be set up")
}

/// Returns the plan that gives `old` of `shell` the name `new_name`, in a solution whose project ties `old.more.txt` to `old.txt`.
///
/// # Panics
///
/// Panics when there is none, which makes the test fail.
#[expect(clippy::expect_used, reason = "a plan that cannot be made must fail the test")]
fn plan(shell: &GlobalShell, old: &str, new_name: &str) -> RenamePlan {
    let solution = SolutionFile::parse(&shell.path("Shop.slnx"), r#"<Solution><Project Path="Shop.csproj" /></Solution>"#).expect("the solution is valid");
    let mut session = SolutionSession::new(solution);
    let path = shell.path("old.more.txt").to_string_lossy().into_owned();
    let nested = ProjectItem { item_type: "None".to_owned(), path, link: None, dependent_upon: Some("old.txt".to_owned()) };
    let pattern = ItemPattern { item_type: "None".to_owned(), includes: vec!["**/*".to_owned()], excludes: Vec::new() };
    let project = Box::new(EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: Vec::new(),
        root_namespace: None,
        language_version: None,
        item_patterns: vec![pattern],
        items: vec![nested],
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    });
    session.apply_project_outcome(&shell.path("Shop.csproj"), ProjectEvaluationOutcome::Evaluated { project });
    let renamed = shell.path(old);
    RenamePlan::new(&session, &renamed, new_name, renamed.is_dir(), EncodingDetection::default()).expect("no other file names it")
}

/// Starts to give `old` of `shell` the name `new_name`, on behalf of `origin`.
fn start(shell: &GlobalShell, origin: CommandOrigin, old: &str, new_name: &str) -> StartedChange {
    shell.start_renaming_items(origin, plan(shell, old, new_name), Arc::default())
}

/// Lets `started` go on to its end, the clock too, and returns how it ended.
///
/// # Panics
///
/// Panics when it does not end, which makes the test fail.
#[expect(clippy::expect_used, reason = "a rename that never ends must fail the test")]
fn end(shell: &GlobalShell, started: &StartedChange) -> Result<(), FileChangesError> {
    shell.context.run_until_parked();
    for _ in 0..MOST_CLOCK_STEPS {
        if started.outcome().is_some() {
            break;
        }
        shell.context.executor().advance_clock(CLOCK_STEP);
        shell.context.run_until_parked();
    }
    started.outcome().expect("the rename ends")
}

/// Gives `old` of `shell` the name `new_name` for a person, to the end.
fn rename(shell: &GlobalShell, old: &str, new_name: &str) -> Result<(), FileChangesError> {
    end(shell, &start(shell, CommandOrigin::User, old, new_name))
}

/// Returns the names in `folder` of `shell`, sorted.
fn names(shell: &GlobalShell, folder: &str) -> Vec<String> {
    let entries = fs::read_dir(shell.path(folder)).into_iter().flatten().filter_map(Result::ok);
    let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort_unstable();
    names
}

/// Checks that every file of `shell` has the name and the text that it had at first. Another file `also` can be there too.
#[track_caller]
fn assert_unchanged(shell: &GlobalShell, also: Option<&str>, case: &str) {
    let mut expected: Vec<&str> = ["data", "old.more.txt", "old.txt"].into_iter().chain(also).collect();
    expected.sort_unstable();
    assert_eq!(names(shell, ""), expected, "{case}");
    assert_eq!(["old.txt", "old.more.txt", "data/a.txt", "data/deep/b.txt"].map(|name| shell.on_disk(name)), [BEFORE; 4], "{case}");
}

/// Lets an agent work in the folder `folder` of `shell`, with the permission to rename when `is_permitted`, and returns it.
fn agent(shell: &GlobalShell, folder: &str, is_permitted: bool) -> CommandOrigin {
    let connection = AgentConnectionId::new(7);
    shell.context.update(|app| {
        AgentFolders::give(app, connection, vec![FolderPlace::new(shell.path(folder)).follow()]);
        switch_mcp(app, true);
        switch_agent_permissions_on(app, if is_permitted { &[RENAME_AND_MOVE_FILES.name] } else { &[] });
    });
    CommandOrigin::Agent(Some(connection))
}

/// Covers FILEOP-005, FILEOP-078 and FILEOP-079: open documents go along with their unsaved edits and their places, nested files too, nothing is saved, and
/// there is nothing to undo.
#[test]
fn rename_items_when_a_file_is_open_should_take_its_document_and_nested_files_along() {
    // Arrange
    let shell = shell();
    for name in ["old.txt", "data/a.txt", "old.more.txt"] {
        shell.open(name);
    }
    shell.type_at_start("old.txt", "typed ");

    // Act
    let outcome = rename(&shell, "old.txt", "new.txt");

    // Assert
    assert_eq!((outcome, names(&shell, "")), (Ok(()), ["data", "new.more.txt", "new.txt"].map(str::to_owned).to_vec()));
    assert_eq!(shell.open_names(), ["new.more.txt", "a.txt", "new.txt"]);
    assert_eq!((shell.texts(["new.txt"]), shell.on_disk("new.txt")), (["typed old text".to_owned()], BEFORE.to_owned()));
    assert_eq!(shell.global_enabled(), (false, false));
    shell.run("edit.undo", &[("path", &shell.path("new.txt").to_string_lossy())]);
    assert_eq!((shell.texts(["new.txt"]), names(&shell, "").len()), ([BEFORE.to_owned()], 3), "undo takes back what was typed, not the name");
}

/// Covers FILEOP-002, FILEOP-078 and FILEOP-080: the documents below a folder go along with their unsaved edits, and are saved in its new place.
#[test]
fn rename_items_when_a_folder_has_unsaved_documents_should_take_them_along() {
    // Arrange
    let shell = shell();
    for name in ["data/a.txt", "old.txt", "data/deep/b.txt"] {
        shell.open(name);
        shell.type_at_start(name, "typed ");
    }

    // Act
    let outcome = rename(&shell, "data", "kept");

    // Assert
    assert_eq!((outcome, names(&shell, "")), (Ok(()), ["kept", "old.more.txt", "old.txt"].map(str::to_owned).to_vec()));
    let open = ["kept/a.txt", "old.txt", "kept/deep/b.txt"].map(|name| shell.entry(name).is_some());
    assert_eq!((open, shell.open_names()), ([true; 3], ["b.txt", "old.txt", "a.txt"].map(str::to_owned).to_vec()));
    assert_eq!(shell.texts(["kept/a.txt", "kept/deep/b.txt"]), ["typed old text"; 2]);
    assert_eq!(["kept/a.txt", "kept/deep/b.txt"].map(|name| shell.on_disk(name)), [BEFORE; 2]);
    shell.run("file.save-all", &[]);
    shell.context.run_until_parked();
    assert_eq!(["kept/a.txt", "kept/deep/b.txt"].map(|name| shell.on_disk(name)), ["typed old text"; 2]);
    assert!(!shell.path("data").exists(), "saving does not make the old folder again");
}

/// Covers FILEOP-076: the letter case alone can change, of a file and of a folder.
#[test]
fn rename_items_when_only_the_letter_case_changes_should_change_it() {
    for (old, new, expected) in [("old.txt", "Old.txt", ["Old.more.txt", "Old.txt", "data"]), ("data", "Data", ["Data", "old.more.txt", "old.txt"])] {
        // Arrange
        let shell = shell();
        shell.open("old.txt");
        shell.open("data/a.txt");

        // Act
        let outcome = rename(&shell, old, new);

        // Assert
        assert_eq!((outcome, names(&shell, "")), (Ok(()), expected.map(str::to_owned).to_vec()), "case: {new}");
        assert_eq!(shell.open_names().len(), 2, "case: {new}");
    }
}

/// Covers FILEOP-012 and UNDOREDO-052: an earlier action finds its files after a folder above them was renamed, and is taken back there.
#[test]
fn rename_items_when_an_earlier_action_changed_a_file_below_should_leave_it_to_be_undone() {
    // Arrange
    let shell = shell();
    let edits = vec![shell.edits_of("data/a.txt", ("old", "new"))];
    assert_eq!(shell.change_and_write_files("Replace", edits), Ok(()));

    // Act
    let outcome = rename(&shell, "data", "kept");

    // Assert
    assert_eq!((outcome, shell.on_disk("kept/a.txt")), (Ok(()), "new text".to_owned()));
    shell.run("edit.undo-last-global-action", &[]);
    assert_eq!(shell.on_disk("kept/a.txt"), BEFORE, "{}", shell.status());
}

/// Covers FILEOP-003 and FILEOP-074: a name that is taken from the start, by a file or a folder and also for a file that goes along, stops everything.
#[test]
fn rename_items_when_the_name_is_taken_should_change_nothing() {
    for (old, new, taken) in [("old.txt", "new.txt", "new.txt"), ("old.txt", "new.txt", "new.more.txt"), ("data", "kept", "kept")] {
        // Arrange
        let shell = shell();
        fs::create_dir_all(shell.path(taken)).expect("the folder can be made");

        // Act
        let outcome = rename(&shell, old, new);

        // Assert
        assert_eq!(outcome, Err(FileRenameError::AlreadyExists { path: shell.path(taken) }.into()), "case: {taken}");
        assert_unchanged(&shell, Some(taken), taken);
    }
}

/// Covers FILEOP-002 and FILEOP-003: whatever appears under a new name at any moment is never replaced, and all is renamed or nothing.
#[test]
fn rename_items_when_the_name_is_taken_meanwhile_should_never_replace_it() {
    for (old, new, taken) in [("old.txt", "new.txt", "new.txt"), ("old.txt", "new.txt", "new.more.txt"), ("data", "kept", "kept")] {
        let (mut renamed_count, mut refused_count) = (0, 0);
        for step_count in 0..MOST_STEPS {
            // Arrange
            let shell = shell();
            let started = start(&shell, CommandOrigin::User, old, new);
            let has_more = (0..step_count).all(|_| shell.context.executor().tick());
            let was_made = fs::File::create_new(shell.path(taken)).is_ok();

            // Act
            let outcome = end(&shell, &started);

            // Assert
            let case = format!("{taken} after {step_count} steps");
            if was_made && outcome.is_err() {
                refused_count += 1;
                assert_eq!(outcome, Err(FileRenameError::AlreadyExists { path: shell.path(taken) }.into()), "{case}");
                assert_unchanged(&shell, Some(taken), &case);
                assert_eq!(fs::read_to_string(shell.path(taken)).ok().as_deref(), Some(""), "{case}");
            } else {
                renamed_count += 1;
                assert_eq!((outcome, was_made, shell.path(old).exists()), (Ok(()), false, false), "{case}");
            }
            if !has_more {
                break;
            }
        }
        assert!(renamed_count > 0 && refused_count > 1, "{taken}: {renamed_count} went through and {refused_count} did not");
    }
}

/// Covers FILEOP-083: whenever a document is saved meanwhile, its text reaches the file under the new name, and the old one does not come back.
#[test]
fn rename_items_when_a_document_is_saved_meanwhile_should_save_it_under_the_new_name() {
    for (old, new, document, after) in [("old.txt", "new.txt", "old.txt", "new.txt"), ("data", "kept", "data/a.txt", "kept/a.txt")] {
        for step_count in 0..MOST_STEPS {
            // Arrange
            let shell = shell();
            shell.open(document);
            shell.type_at_start(document, "typed ");
            let started = start(&shell, CommandOrigin::User, old, new);
            let has_more = (0..step_count).all(|_| shell.context.executor().tick());

            // Act
            shell.start_for(CommandOrigin::User, "file.save", &[]);
            let outcome = end(&shell, &started);

            // Assert
            let case = format!("{old} after {step_count} steps");
            assert_eq!((outcome, shell.path(old).exists()), (Ok(()), false), "{case}");
            assert_eq!(shell.on_disk(after), "typed old text", "{case}");
            if !has_more {
                break;
            }
        }
    }
}

/// Covers FILEOP-083: whenever a document below the folder is opened or closed meanwhile, all is renamed or nothing.
#[test]
fn rename_items_when_documents_come_and_go_meanwhile_should_rename_all_or_nothing() {
    for is_opened in [true, false] {
        let mut renamed_count = 0;
        for step_count in 0..MOST_STEPS {
            // Arrange
            let shell = shell();
            if !is_opened {
                shell.open("data/a.txt");
            }
            let started = start(&shell, CommandOrigin::User, "data", "kept");
            let has_more = (0..step_count).all(|_| shell.context.executor().tick());
            let is_there = shell.path("data").exists();

            // Act
            if is_opened && is_there {
                // By the end of this its document can have gone along to the new name.
                shell.run("file.open-file", &[("path", &shell.path("data/a.txt").to_string_lossy())]);
            } else if !is_opened && shell.entry("data/a.txt").is_some() {
                shell.close("a.txt", "dont-save");
            }
            let outcome = end(&shell, &started);

            // Assert
            let case = format!("opened: {is_opened}, after {step_count} steps: {outcome:?}");
            if outcome.is_ok() {
                renamed_count += 1;
                assert_eq!((names(&shell, "kept"), shell.path("data").exists()), (["a.txt", "deep"].map(str::to_owned).to_vec(), false), "{case}");
                assert!(shell.entry("data/a.txt").is_none(), "{case}");
            } else {
                assert!(matches!(outcome, Err(FileChangesError::Rename(FileRenameError::Document { .. }))), "{case}");
                assert_unchanged(&shell, None, &case);
            }
            if !has_more {
                break;
            }
        }
        assert!(renamed_count > 0, "opened: {is_opened}: nothing was ever renamed");
    }
}

/// Covers FILEOP-002 and FILEOP-181: while a program holds a file, Rustide tries again for a second. Then it gives up with everything as it was; when the file
/// is free before that, it goes through.
#[cfg(windows)]
#[test]
fn rename_items_when_a_program_holds_a_file_should_try_again_for_a_second() {
    use std::os::windows::fs::OpenOptionsExt as _;

    let cases = [
        ("old.txt", "new.txt", "old.txt", FailureReason::InUse),
        ("old.txt", "new.txt", "old.more.txt", FailureReason::InUse),
        ("data", "kept", "data/deep/b.txt", FailureReason::InUseOrNoPermission),
    ];
    for (old, new, held_name, expected) in cases {
        for is_freed in [false, true] {
            // Arrange
            let shell = shell();
            let held = fs::File::options().read(true).share_mode(3).open(shell.path(held_name)).expect("the file can be opened");
            let started = start(&shell, CommandOrigin::User, old, new);
            shell.context.run_until_parked();
            let was_waiting = started.outcome().is_none();

            // Act
            let kept = if is_freed {
                drop(held);
                None
            } else {
                Some(held)
            };
            let outcome = end(&shell, &started);

            // Assert
            let case = format!("{held_name}, freed: {is_freed}");
            assert!(was_waiting, "{case}");
            if is_freed {
                assert_eq!((outcome, shell.path(old).exists()), (Ok(()), false), "{case}");
            } else {
                let reason_told = match outcome {
                    Err(FileChangesError::Rename(FileRenameError::Failed { reason, .. })) => Some(reason),
                    Ok(()) | Err(_) => None,
                };
                assert_eq!(reason_told, Some(expected), "{case}");
                drop(kept);
                assert_unchanged(&shell, None, &case);
            }
        }
    }
}

/// Covers FILEOP-002 and FILEOP-181: in a folder that the user may not change nothing is renamed, and the message says so.
#[test]
fn rename_items_when_the_folder_may_not_be_changed_should_say_so() {
    // Arrange
    let shell = shell();
    let disk = SolutionOnDisk::new();
    let old = disk.write("Shop/old.txt", BEFORE);
    let solution = SolutionFile::parse(&shell.path("Shop.slnx"), "<Solution />").expect("the solution is valid");
    let plan = RenamePlan::new(&SolutionSession::new(solution), &old, "new.txt", false, EncodingDetection::default()).expect("no other file names it");
    let is_kept_out = disk.refuse_new_entries("Shop", true);

    // Act
    let outcome = end(&shell, &shell.start_renaming_items(CommandOrigin::User, plan, Arc::default()));
    disk.refuse_new_entries("Shop", false);

    // Assert
    if is_kept_out {
        let expected = FileRenameError::Failed { path: old.clone(), reason: FailureReason::NoPermission };
        assert_eq!(outcome, Err(expected.into()));
        assert_eq!(fs::read_to_string(&old).ok().as_deref(), Some(BEFORE));
    }
}

/// Covers FILEOP-082 and FILEOP-210: a link keeps its name, below a link the file is renamed where it is, and an agent does nothing through a link that leaves
/// its folders.
#[test]
fn rename_items_when_links_are_in_the_way_should_go_where_they_lead_or_refuse() {
    // Arrange
    let shell = shell();
    fs::create_dir_all(shell.path("own")).expect("the folder can be made");
    link_folder(&shell.path("data"), &shell.path("own").join("link")).expect("the folder can be linked");
    let origin = agent(&shell, "own", true);

    // Act
    let of_link = rename(&shell, "own/link", "other");
    let by_agent = end(&shell, &start(&shell, origin, "own/link/a.txt", "c.txt"));
    let outside = end(&shell, &start(&shell, origin, "data", "kept"));
    let before = names(&shell, "data");
    let by_person = rename(&shell, "own/link/a.txt", "c.txt");

    // Assert
    let refused = || Err(FileChangesError::Refused { refusal: OUTSIDE_REFUSAL.to_owned() });
    assert_eq!(of_link, Err(FileRenameError::Link { path: shell.path("own/link") }.into()));
    assert_eq!((by_agent, outside, before), (refused(), refused(), ["a.txt", "deep"].map(str::to_owned).to_vec()));
    assert_eq!((by_person, names(&shell, "data")), (Ok(()), ["c.txt", "deep"].map(str::to_owned).to_vec()));
}

/// Covers FILEOP-211 and FILEOP-212: an agent needs the permission to rename and move files.
#[test]
fn rename_items_when_an_agent_wants_it_should_need_the_permission() {
    for is_permitted in [false, true] {
        // Arrange
        let shell = shell();
        let origin = agent(&shell, "", is_permitted);

        // Act
        let outcome = end(&shell, &start(&shell, origin, "data", "kept"));

        // Assert
        let expected = if is_permitted { Ok(()) } else { Err(FileChangesError::Refused { refusal: permission_refusal(&RENAME_AND_MOVE_FILES) }) };
        assert_eq!((outcome, shell.path("data").exists()), (expected, !is_permitted), "permitted: {is_permitted}");
    }
}

/// Covers FILEOP-002: whenever it is stopped, everything has its new name or its old one.
#[test]
fn rename_items_when_stopped_should_rename_all_or_nothing() {
    let (mut renamed_count, mut stopped_count) = (0, 0);
    for step_count in 0..MOST_STEPS {
        // Arrange
        let shell = shell();
        let stop: Arc<AtomicBool> = Arc::default();
        let started = shell.start_renaming_items(CommandOrigin::User, plan(&shell, "old.txt", "new.txt"), Arc::clone(&stop));
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());

        // Act
        stop.store(true, Ordering::Relaxed);
        let outcome = end(&shell, &started);

        // Assert
        let case = format!("after {step_count} steps");
        if outcome.is_ok() {
            renamed_count += 1;
            assert_eq!(names(&shell, ""), ["data", "new.more.txt", "new.txt"], "{case}");
        } else {
            stopped_count += 1;
            assert_eq!(outcome, Err(FileChangesError::GivenUp), "{case}");
            assert_unchanged(&shell, None, &case);
        }
        if !has_more {
            break;
        }
    }
    assert!(renamed_count > 0 && stopped_count > 1, "{renamed_count} went through and {stopped_count} did not");
}

/// Covers FILEOP-002 and FILEOP-004: of two renames that begin at the same time, of a folder and of a file in it, nothing is lost: each is made or refused.
#[test]
fn rename_items_when_another_rename_runs_should_lose_nothing() {
    for step_count in 0..MOST_STEPS {
        // Arrange
        let shell = shell();
        let of_folder = start(&shell, CommandOrigin::User, "data", "kept");
        let of_file = shell.start_renaming_items(CommandOrigin::User, plan(&shell, "data/a.txt", "c.txt"), Arc::default());
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());

        // Act
        let outcomes = [end(&shell, &of_folder), end(&shell, &of_file)];

        // Assert
        let folder = if outcomes[0].is_ok() { "kept" } else { "data" };
        let file = if outcomes[1].is_ok() { "c.txt" } else { "a.txt" };
        let case = format!("after {step_count} steps: {outcomes:?}");
        assert!(outcomes.iter().any(Result::is_ok), "{case}");
        assert_eq!(
            (names(&shell, folder), shell.on_disk(&format!("{folder}/{file}"))),
            (vec![file.to_owned(), "deep".to_owned()], BEFORE.to_owned()),
            "{case}"
        );
        if !has_more {
            break;
        }
    }
}

/// The project file of the tests in which it names files, with a byte order mark, two kinds of line breaks and no line break at its end.
const PROJECT_TEXT: &str =
    "\u{feff}<Project>\r\n  <ItemGroup>\n\t<None Update='old.txt'   Pack=\"true\" />\r\n    <None Update=\"data\\a.txt\" />\r\n  </ItemGroup>\r\n</Project>";

/// Writes [`PROJECT_TEXT`] as the project file of `shell`.
///
/// # Panics
///
/// Panics when it cannot be written, which makes the test fail.
#[expect(clippy::expect_used, reason = "a project file that cannot be written must fail the test")]
fn write_project(shell: &GlobalShell) {
    fs::write(shell.path("Shop.csproj"), PROJECT_TEXT).expect("the project file can be written");
}

/// Covers FILEOP-002, FILEOP-090, FILEOP-091 and FILEOP-094: the project file gets the new name and keeps every other byte, and a tab with it shows that.
#[test]
fn rename_items_when_the_project_file_names_them_should_change_only_the_names_in_it() {
    for (old, new, (from, to)) in [("old.txt", "new.txt", ("old.txt", "new.txt")), ("data", "kept", ("data\\", "kept\\"))] {
        // Arrange
        let shell = shell();
        write_project(&shell);
        shell.open("Shop.csproj");

        // Act
        let outcome = rename(&shell, old, new);

        // Assert
        let expected = PROJECT_TEXT.replace(from, to);
        assert_eq!((outcome, shell.path(old).exists(), shell.path(new).exists()), (Ok(()), false, true), "case: {new}");
        assert_eq!(fs::read(shell.path("Shop.csproj")).ok(), Some(expected.clone().into_bytes()), "case: {new}");
        assert_eq!(shell.texts(["Shop.csproj"]), [expected.trim_start_matches('\u{feff}').to_owned()], "case: {new}");
    }
}

/// Covers FILEOP-094 and FILEOP-095: a project file that has unsaved edits, was changed since the plan was made or is write-protected stops everything.
#[test]
fn rename_items_when_the_project_file_cannot_be_changed_should_change_nothing() {
    let in_the_way = |shell: &GlobalShell, reason: &str| FileChangesError::File { path: shell.path("Shop.csproj"), reason: reason.to_owned() };
    for case in ["unsaved", "changed", "write-protected"] {
        // Arrange
        let shell = shell();
        write_project(&shell);
        let path = shell.path("Shop.csproj");
        let made = plan(&shell, "old.txt", "new.txt");
        let expected = match case {
            "unsaved" => {
                shell.open("Shop.csproj");
                shell.type_at_start("Shop.csproj", " ");
                in_the_way(&shell, "has unsaved edits")
            }
            "changed" => {
                fs::write(&path, format!("{PROJECT_TEXT}\n")).expect("the file can be written");
                FileChangesError::Outdated { path: path.clone() }
            }
            _ => {
                set_write_protected(&path, true);
                in_the_way(&shell, "is write-protected")
            }
        };
        let before = fs::read(&path).ok();

        // Act
        let outcome = end(&shell, &shell.start_renaming_items(CommandOrigin::User, made, Arc::default()));

        // Assert
        set_write_protected(&path, false);
        assert_eq!((outcome, fs::read(&path).ok()), (Err(expected), before), "case: {case}");
        assert_unchanged(&shell, Some("Shop.csproj"), case);
    }
}

/// Makes the file at `path` write-protected, or not any more.
///
/// # Panics
///
/// Panics when that cannot be done, which makes the test fail.
#[expect(clippy::expect_used, reason = "a file that cannot be prepared must fail the test")]
fn set_write_protected(path: &Path, is_protected: bool) {
    let mut permissions = fs::metadata(path).expect("the file is there").permissions();
    permissions.set_readonly(is_protected);
    fs::set_permissions(path, permissions).expect("the file can be changed");
}

/// Covers FILEOP-002: whenever something else takes the new name, the project file has its old text again with the old name, byte for byte.
#[test]
fn rename_items_when_the_name_is_taken_meanwhile_should_put_the_project_file_back() {
    let mut refused_count = 0;
    for step_count in 0..MOST_STEPS {
        // Arrange
        let shell = shell();
        write_project(&shell);
        let started = start(&shell, CommandOrigin::User, "old.txt", "new.txt");
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());
        let was_made = fs::File::create_new(shell.path("new.txt")).is_ok();

        // Act
        let outcome = end(&shell, &started);

        // Assert
        let text = fs::read(shell.path("Shop.csproj")).ok();
        if was_made && outcome.is_err() {
            refused_count += 1;
            assert_eq!(text, Some(PROJECT_TEXT.into()), "after {step_count} steps: {outcome:?}");
        } else {
            assert_eq!((outcome, text), (Ok(()), Some(PROJECT_TEXT.replace("old.txt", "new.txt").into_bytes())), "after {step_count} steps");
        }
        if !has_more {
            break;
        }
    }
    assert!(refused_count > 1, "{refused_count} were refused");
}

/// Covers FILEOP-212: an agent cannot rename a file when that changes a project file outside of its folders.
#[test]
fn rename_items_when_the_project_file_is_outside_the_folders_of_an_agent_should_refuse() {
    // Arrange
    let shell = shell();
    write_project(&shell);
    let origin = agent(&shell, "data", true);

    // Act
    let outcome = end(&shell, &start(&shell, origin, "data/a.txt", "b.txt"));

    // Assert
    assert_eq!(outcome, Err(FileChangesError::Refused { refusal: OUTSIDE_REFUSAL.to_owned() }));
    assert_eq!(fs::read(shell.path("Shop.csproj")).ok(), Some(PROJECT_TEXT.into()));
    assert_unchanged(&shell, Some("Shop.csproj"), "an agent");
}

/// Covers FILEOP-218: what the agent loses while nothing is changed on the disk yet stops the rename, however long its first step waits for its turn, also when
/// the project file is written before the name.
#[test]
fn rename_items_when_an_agent_loses_something_before_the_first_change_should_change_nothing() {
    for (loss, has_project_file) in AgentLoss::ALL.into_iter().flat_map(|loss| [(loss, false), (loss, true)]) {
        let mut stopped_count = 0;
        for step_count in 0..MOST_STEPS {
            // Arrange
            let shell = shell();
            if has_project_file {
                write_project(&shell);
            }
            let (origin, project) = (agent(&shell, "", true), || fs::read(shell.path("Shop.csproj")).ok());
            let before = (names(&shell, ""), project());
            let started = start(&shell, origin, "old.txt", "new.txt");
            (0..step_count).all(|_| shell.context.executor().tick());
            if (names(&shell, ""), project()) != before {
                break;
            }

            // Act
            loss.happen(&shell, AgentConnectionId::new(7), &RENAME_AND_MOVE_FILES);
            let outcome = end(&shell, &started);

            // Assert
            let case = format!("{loss:?}, with a project file: {has_project_file}, after {step_count} steps");
            assert!(outcome.as_ref().is_err_and(|error| loss.is_told_by(error, &RENAME_AND_MOVE_FILES)), "{case}: {outcome:?}");
            assert_eq!((names(&shell, ""), project()), before, "{case}");
            stopped_count += 1;
        }
        assert!(stopped_count > 1, "it was never stopped after the work had begun");
    }
}
