//! Hostile-input tests for which files a rename of an agent may change, and what a refusal tells (specs/editor/rename.md: RENAME-023, RENAME-032, RENAME-033
//! and RENAME-034). The agent may use the solution's folder only.

use std::{fs, path::PathBuf};

use rustide_automation::RunOutcome;
use rustide_language::{ChangedFile, ChangedText, RenameChanges, RenameObstacle, RenamePlaces};
use rustide_testkit::link_folder;
use rustide_text::TextVersion;
use serde_json::{Value, json};

use crate::{
    mcp_shell::text,
    quick_action_shell::{CART, OPERATIONS, SHELF, WAYS, Way, change_at_start, has_failed_with_a_reason, leaks_in, vault_change},
    rename_shell::{CLOSED_FILES, EVERY_PRESENT, Present, RENAME, Renames as _, SHELF_NAME, changing, conflict_in, place, start_renaming},
};

/// The longest message that is still one to read, however many files the answer names.
const LONGEST_MESSAGE: usize = 2_000;

/// Has the language service name a file that the agent may not use in every [`Way`], alone or among files that it may use, although agents have the permission
/// Change Closed Files. Nothing is changed, opened or left to undo, and nothing that the agent reads names the file.
///
/// # Panics
///
/// Panics when that is not so, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn name_closed_files(is_alone: bool) {
    for way in WAYS {
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let closed = vault_change(shell.vault(way).expect("the file can be named"));
        let (before, steps) = (shell.now(), shell.shell.state("shell.undo-steps"));
        let outcome = shell.rename();
        shell.find_places();

        shell.answer_rename(changing(if is_alone { vec![closed] } else { vec![shell.cart_rename(), shell.shelf_change(), closed] }));

        let case = format!("{way:?}, alone: {is_alone}");
        let ending = shell.ending(outcome.as_ref());
        assert!(has_failed_with_a_reason(&ending), "{case}: {ending}");
        assert!(text(&ending, "message").contains("1 file "), "{case}: it says how many: {ending}");
        assert_eq!(shell.now(), before, "{case}");
        assert_eq!(shell.shell.state("shell.undo-steps"), steps, "{case}: there is nothing to undo");
        assert_eq!(leaks_in(&shell.everything_read()), [], "{case}");
    }
}

/// Covers RENAME-034: a file that the agent may not use, however it is named, stops the rename as a whole among files that it may use.
#[test]
fn rename_when_an_answer_also_names_a_file_closed_to_the_agent_should_change_nothing_and_not_name_it() {
    name_closed_files(false);
}

/// Covers RENAME-034: a file that the agent may not use, however it is named, stops the rename also when it is the only one.
#[test]
fn rename_when_an_answer_only_names_a_file_closed_to_the_agent_should_change_nothing_and_not_name_it() {
    name_closed_files(true);
}

/// Covers RENAME-034: an agent reads the same, word for word, whatever is at the path of a file that it may not use, with and without the permission.
#[test]
fn rename_when_a_file_is_closed_to_the_agent_should_not_tell_whether_it_is_there() {
    // Arrange
    let told_after = |way: Way, present: Present, permissions: &[&str]| {
        let shell = start_renaming(permissions).expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        place(present, &path).expect("the file can be prepared");
        let outcome = shell.rename();
        shell.find_places();
        shell.answer_rename(changing(vec![shell.cart_rename(), vault_change(path)]));
        let ending = shell.ending(outcome.as_ref());
        [ending.get("message").cloned().unwrap_or_default(), shell.read(OPERATIONS), shell.read("shell.status-bar")]
    };

    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InTheSettingsFolder] {
        for permissions in [&[][..], &[CLOSED_FILES]] {
            // Act
            let told = EVERY_PRESENT.map(|present| told_after(way, present, permissions));

            // Assert
            assert!(told[0][0].as_str().is_some_and(|message| !message.is_empty()), "{way:?}: {told:?}");
            assert!(told.iter().all(|own| *own == told[0]), "{way:?}, {permissions:?}: {told:?}");
        }
    }
}

/// Covers RENAME-034, "The answer says how many files that are": several files in different closed places are counted together.
#[test]
fn rename_when_several_files_are_closed_to_the_agent_should_say_how_many() {
    // Arrange
    let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
    let mut files: Vec<ChangedFile> =
        [Way::Outside, Way::InASimilarFolder, Way::InGitsFolder].map(|way| vault_change(shell.vault(way).expect("the file can be named"))).into();
    let before = shell.now();
    let outcome = shell.rename();
    shell.find_places();

    // Act
    files.extend([shell.cart_rename(), shell.shelf_change()]);
    shell.answer_rename(changing(files));

    // Assert
    let ending = shell.ending(outcome.as_ref());
    assert!(text(&ending, "message").contains("3 files"), "{ending}");
    assert_eq!(shell.now(), before);
    assert_eq!(leaks_in(&shell.everything_read()), []);
}

/// Has a rename of the agent or of a person end with a conflict in a file that the agent may not use. Nothing changes, and the agent reads the same whatever is
/// at the path of that file, without its name.
///
/// # Panics
///
/// Panics when that is not so, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn collide_in_closed_files(is_by_the_agent: bool) {
    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InRustidesFolder, Way::InTheSettingsFolder] {
        let read_by_the_agent = EVERY_PRESENT.map(|present| {
            let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
            let path = shell.vault(way).expect("the file can be named");
            place(present, &path).expect("the file can be prepared");
            let before = shell.now();
            let outcome = if is_by_the_agent {
                shell.rename()
            } else {
                shell.rename_as_a_person();
                None
            };
            shell.find_places();

            let conflicts = vec![conflict_in(&path)];
            shell.answer_rename(RenameChanges::Renamed { files: vec![shell.cart_rename()], conflicts, has_more_conflicts: false });

            let case = format!("{way:?}, {present:?}, by the agent: {is_by_the_agent}");
            assert!(!is_by_the_agent || has_failed_with_a_reason(&shell.ending(outcome.as_ref())), "{case}: {outcome:?}");
            assert_eq!(shell.now(), before, "{case}");
            assert_eq!(leaks_in(&shell.everything_read()), [], "{case}");
            [shell.read(OPERATIONS), shell.read("shell.status-bar")]
        });
        assert!(read_by_the_agent.iter().all(|own| *own == read_by_the_agent[0]), "{way:?}, by the agent: {is_by_the_agent}: {read_by_the_agent:?}");
    }
}

/// Covers RENAME-034, "naming up to 10 places inside the folders": a conflict in a file that the agent may not use stops its rename without naming the file.
#[test]
fn rename_when_a_conflict_is_in_a_closed_file_should_not_tell_the_agent_where() {
    collide_in_closed_files(true);
}

/// Covers RENAME-034, "also when a person had started it": the agent that looks at the status bar reads no name of the closed file with the conflict.
#[test]
fn rename_when_that_of_a_person_collides_in_a_closed_file_should_not_tell_the_agent_where() {
    collide_in_closed_files(false);
}

/// Covers RENAME-034 and FILECMD-053: when a person's rename fails for a file that the agent may not use, the person reads its name and the agent, everywhere,
/// a sentence without it, which is the same whatever the reason.
#[test]
fn rename_when_that_of_a_person_fails_for_a_closed_file_should_not_name_it_to_the_agent() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InTheSettingsFolder] {
        let read_by_the_agent = [Present::AnotherText, Present::Nothing].map(|present| {
            // Arrange
            let shell = start_renaming(&[]).expect("the app starts");
            let path = shell.vault(way).expect("the file can be named");
            place(present, &path).expect("the file can be prepared");
            let before = shell.now();
            shell.rename_as_a_person();
            shell.find_places();

            // Act
            shell.answer_only(changing(vec![shell.cart_rename(), shell.shelf_change(), vault_change(path)]));
            let is_told = shell.shell.wait_until(|own| text(&own.state("shell.status-bar"), "text").contains("Vault7391.cs"));

            // Assert
            assert!(is_told, "{way:?}, {present:?}: a person reads the name: {}", shell.shell.state("shell.status-bar"));
            assert_eq!(shell.now(), before, "{way:?}, {present:?}");
            assert_eq!(leaks_in(&shell.everything_read()), [], "{way:?}, {present:?}");
            text(&shell.read("shell.status-bar"), "text").to_owned()
        });
        assert_eq!(read_by_the_agent[0], read_by_the_agent[1], "{way:?}");
    }
}

/// Covers RENAME-032, point 2, and RENAME-034: a file that is not open needs the permission under every name that leads to it, and with the permission it is
/// changed once at most, also when the answer has it under two names.
#[test]
fn rename_when_a_closed_file_has_other_names_should_need_the_permission_and_change_it_once() {
    for (name_index, is_permitted) in (0..5).flat_map(|index| [(index, false), (index, true)]) {
        // Arrange
        let shell = start_renaming(if is_permitted { &[CLOSED_FILES] } else { &[] }).expect("the app starts");
        let (folder, own_name) = (shell.solution_folder(), shell.shelf());
        link_folder(&folder, &folder.join("around")).expect("the folder can be linked");
        let names = [
            folder.join("around").join(SHELF_NAME),
            PathBuf::from(own_name.to_string_lossy().to_uppercase()),
            PathBuf::from(own_name.to_string_lossy().replace('\\', "/")),
            PathBuf::from(format!(r"\\?\{}", own_name.display())),
            folder.join("around").join("..").join("around").join(SHELF_NAME),
        ];
        let other = ChangedFile { path: names[name_index].clone(), ..shell.shelf_change() };
        let before = shell.now();
        let outcome = shell.rename();
        shell.find_places();

        // Act
        shell.answer_rename(changing(vec![shell.cart_rename(), shell.shelf_change(), other]));

        // Assert
        let case = format!("{}, permitted: {is_permitted}", names[name_index].display());
        let ending = shell.ending(outcome.as_ref());
        if is_permitted && text(&ending, "status") == "finished" {
            assert_eq!(shell.is_renamed(), (true, true), "{case}: once: {ending}");
        } else {
            assert_eq!(shell.now(), before, "{case}: {ending}");
            assert!(has_failed_with_a_reason(&ending), "{case}: {ending}");
        }
        assert!(is_permitted || text(&ending, "message").contains(CLOSED_FILES), "{case}: {ending}");
    }
}

/// Covers RENAME-032 and RENAME-034: an open document that the answer calls closed is never written on disk, under none of its names, with or without the
/// permission.
#[test]
fn rename_when_an_open_document_is_called_closed_should_not_write_its_file() {
    for is_permitted in [false, true] {
        for is_through_a_link in [false, true] {
            // Arrange
            let shell = start_renaming(if is_permitted { &[CLOSED_FILES] } else { &[] }).expect("the app starts");
            let folder = shell.solution_folder();
            link_folder(&folder, &folder.join("around")).expect("the folder can be linked");
            fs::write(shell.shelf(), CART).expect("the file can be written");
            shell.shell.run("file.open-file", &[("path", &shell.shelf().to_string_lossy())]);
            let is_open = shell.shell.wait_until(|_| shell.now().document(SHELF_NAME) == Some((CART, false)));
            fs::write(shell.shelf(), SHELF).expect("the file can be written");
            let on_disk = shell.now().on_disk;
            let name = if is_through_a_link { folder.join("around").join(SHELF_NAME) } else { shell.shelf() };
            let outcome = shell.rename();
            shell.find_places();

            // Act
            shell.answer_rename(changing(vec![shell.cart_rename(), ChangedFile { path: name, ..shell.shelf_change() }]));

            // Assert
            assert!(is_open, "the file is open");
            assert_eq!(shell.now().on_disk, on_disk, "permitted: {is_permitted}, link: {is_through_a_link}: {}", shell.ending(outcome.as_ref()));
        }
    }
}

/// Covers RENAME-033: an answer with a file that was never sent, that is no whole path, or that comes twice is refused as a whole, also with the permission.
#[test]
fn rename_when_an_answer_names_files_that_were_never_sent_should_refuse_it() {
    for case in ["never open", "relative", "twice", "neither version nor hash fits"] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let before = shell.now();
        let outcome = shell.rename();
        shell.find_places();
        let beside = shell.shelf_change();
        let others = match case {
            "never open" => vec![ChangedFile { text: ChangedText::Open(TextVersion::new(1)), ..beside }],
            "relative" => vec![ChangedFile { path: PathBuf::from(SHELF_NAME), ..beside }],
            "twice" => vec![beside.clone(), beside],
            _ => vec![ChangedFile { text: ChangedText::Closed(String::new()), ..beside }],
        };

        // Act
        shell.answer_rename(changing([shell.cart_rename()].into_iter().chain(others).collect()));

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert!(has_failed_with_a_reason(&ending), "{case}: {ending}");
        assert_eq!(shell.now(), before, "{case}");
    }
}

/// Covers RENAME-033 and RENAME-034: an answer with thousands of files is refused with a message of ordinary length that names none of those outside, below and
/// above the limit of RENAME-027.
#[test]
fn rename_when_an_answer_names_thousands_of_files_should_refuse_it_in_few_words() {
    for file_count in [3_000_usize, 10_001] {
        for is_outside in [true, false] {
            // Arrange
            let shell = start_renaming(&[]).expect("the app starts");
            let folder = if is_outside { shell.outside_folder() } else { shell.solution_folder() };
            let hash = "0".repeat(64);
            let many = (0..file_count).map(|index| change_at_start(folder.join(format!("Vault7391-{index}.cs")), ChangedText::Closed(hash.clone())));
            let before = shell.now();
            let outcome = shell.rename();
            shell.find_places();

            // Act
            shell.answer_rename(changing([shell.cart_rename()].into_iter().chain(many).collect()));

            // Assert
            let case = format!("{file_count} files, outside: {is_outside}");
            let ending = shell.ending(outcome.as_ref());
            assert!(has_failed_with_a_reason(&ending) && text(&ending, "message").len() < LONGEST_MESSAGE, "{case}: {ending}");
            assert_eq!(shell.now(), before, "{case}");
            assert!(!is_outside || leaks_in(&shell.everything_read()).is_empty(), "{case}: {ending}");
        }
    }
}

/// Covers MCPOPTIONS-061, "Every way in which an agent decides what is in the file": a file that the build reads and that a rename of an agent writes counts as
/// written by it, so that its build needs Open Solutions from then on.
#[test]
fn rename_when_it_writes_a_file_that_the_build_reads_should_count_as_writing_it() {
    for is_renamed in [false, true] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES, "Run Programs"]).expect("the app starts");
        let build_file = shell.solution_folder().join("Directory.Build.props");
        fs::copy(shell.shelf(), &build_file).expect("the file can be written");
        if is_renamed {
            shell.rename();
            shell.find_places();
            shell.answer_rename(changing(vec![shell.cart_rename(), ChangedFile { path: build_file.clone(), ..shell.shelf_change() }]));
        }

        // Act
        let outcome = shell.run_for_the_agent("build.build-solution", &[]);

        // Assert
        let has_written = fs::read_to_string(&build_file).is_ok_and(|now| now != SHELF);
        assert_eq!(has_written, is_renamed);
        assert_eq!(format!("{outcome:?}").contains("Open Solutions"), is_renamed, "{outcome:?}");
    }
}

/// Covers RENAME-023 and RENAME-034: an agent cannot rename in a document that a person has open and that lies outside its folders or in a closed one, where
/// open documents alone would need no permission.
#[test]
fn rename_when_the_open_document_is_closed_to_the_agent_should_change_nothing() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        shell.open_as_a_person(&path).expect("the file opens");
        let before = shell.now();
        let outcome = shell.run_for_the_agent(RENAME, &[("path", &path.to_string_lossy()), ("newName", "Hamper")]);
        shell.find_places();

        // Act
        let calls = shell.service.rename_calls().len();
        if calls > 0 {
            shell.answer_rename(changing(vec![ChangedFile { path, ..shell.cart_rename() }]));
        }

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert!(has_failed_with_a_reason(&ending), "{way:?}, asked {calls} times: {ending}");
        assert_eq!(shell.now(), before, "{way:?}");
        assert_eq!(leaks_in(&[("ending".to_owned(), ending.to_string())]), [], "{way:?}");
    }
}

/// Covers RENAME-023 and MCPOPTIONS-062: an agent that names a document which is not open is told the same whether a file is there or not, and nothing is
/// asked.
#[test]
fn rename_when_the_document_is_not_open_should_not_tell_whether_the_file_is_there() {
    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        let arguments = [("path", path.to_string_lossy().into_owned()), ("newName", "Hamper".to_owned())];
        let pairs = arguments.each_ref().map(|(name, value)| (*name, value.as_str()));

        // Act
        let with_the_file = shell.run_for_the_agent(RENAME, &pairs);
        place(Present::Nothing, &path).expect("the file can be removed");
        let without_it = shell.run_for_the_agent(RENAME, &pairs);

        // Assert
        assert!(matches!(&with_the_file, Some(RunOutcome::Failed { message }) if !message.is_empty()), "{way:?}: {with_the_file:?}");
        assert_eq!(format!("{with_the_file:?}"), format!("{without_it:?}"), "{way:?}");
        assert_eq!(shell.service.rename_places_calls().len(), 0, "{way:?}");
    }
}

/// Covers RENAME-034 and MCPOPTIONS-054, "Words that come from such a file are withheld elsewhere too": why a person's rename in a file of a closed folder
/// found nothing can have a word of that file in it, which no agent reads.
///
/// It fails on purpose until it is repaired: the agent reads the name of the symbol in the status bar.
#[test]
fn rename_when_a_person_renames_in_a_closed_file_should_tell_the_agent_no_word_of_it() {
    let mut told_to_the_agent = Vec::new();
    for way in [Way::InGitsFolder, Way::InTheSettingsFolder, Way::InRustidesFolder] {
        // Arrange
        let shell = start_renaming(&[]).expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        shell.open_as_a_person(&path).expect("the file opens");
        shell.shell.run(RENAME, &[("path", &path.to_string_lossy()), ("newName", "Hamper")]);
        shell.shell.settle();

        // Act
        let obstacle = RenameObstacle::Library("Cellar7391".to_owned());
        shell.service.answer_rename_places_with(0, Ok(RenamePlaces::NotRenamable(obstacle)));
        shell.shell.settle();

        // Assert
        let told = shell.shell.state("shell.status-bar").to_string();
        assert!(told.contains("Cellar7391"), "{way:?}: a person reads it: {told}");
        if !leaks_in(&[(String::new(), shell.read("shell.status-bar").to_string())]).is_empty() {
            told_to_the_agent.push(way);
        }
    }
    assert_eq!(told_to_the_agent, []);
}

/// Covers RENAME-034 with QUICKACT-018: another agent reads nothing of a rename that was refused.
#[test]
fn rename_when_an_agent_was_refused_should_tell_only_this_agent() {
    // Arrange
    let shell = start_renaming(&[]).expect("the app starts");
    let other = shell.shell.attach().expect("another agent is attached");
    let outcome = shell.rename();
    shell.find_places();

    // Act
    shell.answer_rename(changing(vec![shell.cart_rename(), shell.shelf_change()]));

    // Assert
    let own = shell.ending(outcome.as_ref());
    assert!(text(&own, "message").contains(CLOSED_FILES), "{own}");
    assert_eq!(shell.read_as(&other, OPERATIONS).get("operations"), Some(&Value::Array(Vec::new())));
    assert!(!shell.read_as(&other, "shell.status-bar").to_string().contains(CLOSED_FILES));
    assert_eq!(shell.now().document("Cart.cs"), Some((CART, false)));
    assert_eq!(own.get("status"), Some(&json!("failed")));
}
