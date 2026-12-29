//! Hostile-input tests for what an agent learns about files that it may not use, and for links, when a file is renamed with its type (specs/editor/rename.md:
//! RENAME-034 and RENAME-037; MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062 in specs/options/mcp-page.md).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use crate::{
    mcp_shell::text,
    previewed_changes_shell::lead,
    quick_action_shell::{ActionShell, CART, OPERATIONS, VAULT, Way, has_failed_with_a_reason, leaks_in},
    rename_file_shell::{BOTH, HAMPER_NAME, RenamesTypeFiles as _, SET_OPTIONS, named},
    rename_meanwhile_for_agents::{STEP_COUNTS, take_steps},
    rename_shell::{BOX, RENAME, RenameBox as _, Renames as _, SET_NAME, start_renaming, without_folders},
};

/// The ways to a file that is closed to the agent, or outside its folders, which a person may have open.
const CLOSED_WAYS: [Way; 6] = [Way::Outside, Way::ThroughALink, Way::InASimilarFolder, Way::InGitsFolder, Way::InRustidesFolder, Way::InTheSettingsFolder];

/// What is at the path that the file would get.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AtTheNewPath {
    /// Nothing: the name is free.
    Nothing,
    /// A file.
    File,
    /// A folder.
    Folder,
}

/// Every [`AtTheNewPath`].
const EVERY_NEW_PATH: [AtTheNewPath; 3] = [AtTheNewPath::Nothing, AtTheNewPath::File, AtTheNewPath::Folder];

/// Puts `present` at `path`.
///
/// # Errors
///
/// Returns why it could not be made.
fn put(present: AtTheNewPath, path: &Path) -> io::Result<()> {
    match present {
        AtTheNewPath::Nothing => Ok(()),
        AtTheNewPath::File => fs::write(path, "class Other { }\n"),
        AtTheNewPath::Folder => fs::create_dir_all(path),
    }
}

/// Returns what the agent reads of the open rename, its operations and the status bar, without what differs between two apps.
fn read_by_the_agent(shell: &ActionShell) -> [Value; 3] {
    [BOX, OPERATIONS, "shell.status-bar"].map(|state| without_folders(&shell.read(state)))
}

/// Starts the app in which a person has the file open that `way` leads to, and `present` is at the path that the file would get with the name `Hamper`.
///
/// # Panics
///
/// Panics when that cannot be prepared, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn start_in(way: Way, present: AtTheNewPath) -> (ActionShell, PathBuf) {
    let shell = start_renaming(&BOTH).expect("the app starts");
    let path = shell.vault(way).expect("the file can be named");
    put(present, &path.with_file_name(HAMPER_NAME)).expect("the new path can be prepared");
    shell.open_as_a_person(&path).expect("the file opens");
    (shell, path)
}

/// Has the box of a person be open for a file in a closed folder, where the new name is free or taken. The agent reads the same state, messages and status bar
/// in each case, whoever types the name, also when it switches the box for the file on and presses Enter.
///
/// # Panics
///
/// Panics when that is not so, which makes the test fail.
#[expect(clippy::expect_used, reason = "a box that does not open must fail the test that needs it")]
fn enter_for_a_person(is_typed_by_the_agent: bool) {
    for way in CLOSED_WAYS {
        let read = [AtTheNewPath::Nothing, AtTheNewPath::File].map(|present| {
            let (shell, path) = start_in(way, present);
            shell.open_type_box(false, &path, "Interim", &[]).expect("the box opens");
            let before = shell.now();

            let typed = shell.type_name(is_typed_by_the_agent, &path, "Hamper", &[]);
            let open = read_by_the_agent(&shell);
            let switched = shell.ending(shell.run_for(true, SET_OPTIONS, &[("renameFile", "true")]).as_ref());
            let entered = shell.enter(true);

            assert!(has_failed_with_a_reason(&entered), "{way:?}, {present:?}: {entered}");
            assert_eq!(shell.now(), before, "{way:?}, {present:?}");
            let messages = [typed, switched, entered].map(|ending| ending.get("message").cloned().unwrap_or_default());
            (open, messages, read_by_the_agent(&shell))
        });

        let case = format!("{way:?}, typed by the agent: {is_typed_by_the_agent}");
        assert_eq!(read[0], read[1], "{case}");
    }
}

/// Covers RENAME-037, "That a file of the new name exists is told only for folders that the agent may read": the agent does not learn it from the name that a
/// person types.
#[test]
fn rename_file_when_a_person_types_the_name_in_a_closed_folder_should_not_tell_the_agent_whether_it_is_taken() {
    enter_for_a_person(false);
}

/// Covers RENAME-037, "That a file of the new name exists is told only for folders that the agent may read": the agent does not learn it by typing a name into
/// the box of a person.
#[test]
fn rename_file_when_the_agent_types_the_name_in_a_closed_folder_should_not_tell_it_whether_it_is_taken() {
    enter_for_a_person(true);
}

/// Covers RENAME-037: a person who types a name in a folder closed to agents sees the box for the file switched off when the name is taken there.
#[test]
fn rename_file_when_a_person_types_a_taken_name_in_a_closed_folder_should_tell_the_person() {
    for present in EVERY_NEW_PATH {
        // Arrange
        let (shell, path) = start_in(Way::Outside, present);
        shell.open_type_box(false, &path, "Interim", &[]).expect("the box opens");

        // Act
        shell.type_name(false, &path, "Hamper", &[]);

        // Assert
        let expected = json!(present == AtTheNewPath::Nothing);
        let is_shown = shell.shell.wait_until(|_| shell.file_box(false).get("isEnabled") == Some(&expected));
        assert!(is_shown, "{present:?}: {}", shell.open_rename());
    }
}
/// Has the agent rename the class of a document in a closed folder with `more` arguments. It ends with the same words whether the new name is free or taken
/// there, and changes nothing.
///
/// # Panics
///
/// Panics when that is not so, which makes the test fail.
fn rename_in_closed_folders(more: &[(&str, &str)]) {
    for way in CLOSED_WAYS {
        let read = EVERY_NEW_PATH.map(|present| {
            let (shell, path) = start_in(way, present);
            let before = shell.now();
            let ending = shell.rename_type_in(true, &path, "Hamper", more, &[]);
            assert!(has_failed_with_a_reason(&ending), "{way:?}, {present:?}, {more:?}: {ending}");
            assert_eq!(shell.now(), before, "{way:?}, {present:?}, {more:?}: {ending}");
            (ending.get("message").cloned(), read_by_the_agent(&shell))
        });
        assert!(read.iter().all(|own| *own == read[0]), "{way:?}, {more:?}: {read:#?}");
    }
}

/// Covers RENAME-037 and MCPOPTIONS-062: without `renameFile`, `edit.rename` of the agent in a closed folder does not tell whether the new name is taken there.
#[test]
fn rename_file_when_the_agent_renames_in_a_closed_folder_should_not_tell_it_whether_the_name_is_taken() {
    rename_in_closed_folders(&[]);
}

/// Covers RENAME-037 and MCPOPTIONS-062: with `renameFile` `true` it does not tell either.
#[test]
fn rename_file_when_the_agent_asks_for_the_file_in_a_closed_folder_should_not_tell_it_whether_the_name_is_taken() {
    rename_in_closed_folders(&[("renameFile", "true")]);
}

/// Covers RENAME-037 and MCPOPTIONS-062: with `renameFile` `false` it is refused all the same, as the document itself is closed to the agent.
#[test]
fn rename_file_when_the_agent_declines_the_file_in_a_closed_folder_should_be_refused_in_the_same_words() {
    rename_in_closed_folders(&[("renameFile", "false")]);
}

/// Covers RENAME-037: `renameFile` in the state is null in all but `kind` for an agent that may not use the new path, also when the agent has opened the box.
#[test]
fn rename_file_when_the_new_path_is_closed_should_have_no_details_in_the_state() {
    for way in CLOSED_WAYS {
        for is_by_the_agent in [true, false] {
            // Arrange
            let (shell, path) = start_in(way, AtTheNewPath::File);

            // Act
            let opened = shell.run_for(is_by_the_agent, RENAME, &[("path", &path.to_string_lossy())]);
            shell.find_type_in(&path, &[]);
            shell.type_name(is_by_the_agent, &path, "Hamper", &[]);

            // Assert
            let own = shell.file_box(true);
            let details = ["isOn", "isEnabled", "newPath"].map(|name| own.get(name).cloned().unwrap_or_default());
            assert_eq!(details, [Value::Null, Value::Null, Value::Null], "{way:?}, by the agent: {is_by_the_agent}: {own}, {opened:?}");
            if !is_by_the_agent {
                assert!(text(&shell.file_box(false), "newPath").ends_with(HAMPER_NAME), "{way:?}: a person reads it: {}", shell.file_box(false));
            }
        }
    }
}

/// Covers RENAME-034 and RENAME-037: when Enter of a person stops for a file of the new name in a closed folder, the person reads its name, and the agent reads
/// it nowhere.
#[test]
fn rename_file_when_that_of_a_person_stops_in_a_closed_folder_should_not_name_it_to_the_agent() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let (shell, path) = start_in(way, AtTheNewPath::Nothing);
        shell.open_type_box(false, &path, "Cellar7391", &[]).expect("the box opens");
        fs::write(path.with_file_name("Cellar7391.cs"), "class Other { }\n").expect("the file can be written");
        let before = shell.now();

        // Act
        shell.enter(false);
        let is_told = shell.is_told("Cellar7391.cs");

        // Assert
        assert!(is_told, "{way:?}: a person reads the name: {}", shell.shell.state("shell.status-bar"));
        assert_eq!(shell.now(), before, "{way:?}");
        let told = shell.read("shell.status-bar").to_string();
        assert_eq!(leaks_in(&[(String::new(), told.clone())]), [], "{way:?}: {told}");
    }
}

/// Covers RENAME-037, "Where the new path is a link that leads out of an agent's folders, its rename is refused as one that would change a file there": also
/// when the link leads nowhere, in the same words. With `renameFile` `false` nothing has to do with the link.
#[test]
fn rename_file_when_the_new_path_is_a_link_that_leads_out_should_be_refused_in_the_same_words() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InRustidesFolder, Way::InTheSettingsFolder] {
        for more in [&[][..], &[("renameFile", "true")], &[("renameFile", "false")]] {
            let read = [true, false].map(|leads_somewhere| {
                // Arrange
                let shell = start_renaming(&BOTH).expect("the app starts");
                let folder = shell.vault(way).expect("the file can be named").with_file_name("");
                let target = if leads_somewhere { folder } else { folder.join("Missing") };
                lead(&shell.solution_folder().join(HAMPER_NAME), &target).expect("the link can be made");
                let before = shell.files_and_documents();

                // Act
                let ending = shell.rename_cart(true, more, &[]);

                // Assert
                let case = format!("{way:?}, {more:?}, leads somewhere: {leads_somewhere}: {ending}");
                if more == [("renameFile", "false")] {
                    assert!(shell.is_renamed().0 && shell.cart().is_file(), "{case}");
                } else {
                    assert!(has_failed_with_a_reason(&ending), "{case}");
                    assert_eq!(shell.files_and_documents(), before, "{case}");
                }
                assert_eq!(leaks_in(&[(String::new(), ending.to_string())]), [], "{case}");
                (ending.get("message").cloned(), read_by_the_agent(&shell))
            });
            assert_eq!(read[0], read[1], "{way:?}, {more:?}");
        }
    }
}

/// What a test about links compares, which [`Renames::now`] cannot list when a link has the name of a code file.
trait ListsFiles {
    /// Returns the text of `Cart.cs` on disk, the open documents, and the names in the folder outside and in Git's folder.
    fn files_and_documents(&self) -> (Option<String>, String, Vec<PathBuf>);
}

impl ListsFiles for ActionShell {
    fn files_and_documents(&self) -> (Option<String>, String, Vec<PathBuf>) {
        let folders = [self.outside_folder(), self.solution_folder().join(".git")];
        let mut files: Vec<PathBuf> =
            folders.iter().filter_map(|folder| fs::read_dir(folder).ok()).flatten().filter_map(|entry| entry.ok().map(|own| own.path())).collect();
        files.sort();
        let documents = self.shell.state("shell.documents");
        let shown = documents.get("documents").and_then(Value::as_array).into_iter().flatten();
        let texts = shown.map(|document| format!("{} {}", text(document, "path"), document.pointer("/state/text").cloned().unwrap_or_default()));
        (fs::read_to_string(self.cart()).ok(), texts.collect(), files)
    }
}

/// Starts the app with `Cart.cs` in the folder `Kept` of the solution, which a person has opened through the link `passage`. Returns the path through the link.
///
/// # Panics
///
/// Panics when that cannot be prepared, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn start_through_a_link() -> (ActionShell, PathBuf) {
    let shell = start_renaming(&BOTH).expect("the app starts");
    let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
    fs::create_dir_all(&kept).expect("the folder can be made");
    fs::write(kept.join("Vault7391.cs"), VAULT).expect("the file can be written");
    lead(&link, &kept).expect("the folder can be linked");
    let path = link.join("Vault7391.cs");
    shell.open_as_a_person(&path).expect("the file opens");
    (shell, path)
}

/// Covers RENAME-037, "a link to a folder above it is followed, and changes nothing here": the agent renames the file where the link leads, inside its folders.
#[test]
fn rename_file_when_a_folder_above_is_a_link_inside_should_rename_the_file_there() {
    // Arrange
    let (shell, path) = start_through_a_link();

    // Act
    let ending = shell.rename_type_in(true, &path, "Hamper", &[("renameFile", "true")], &[]);

    // Assert
    let kept = shell.solution_folder().join("Kept");
    assert_eq!((kept.join(HAMPER_NAME).is_file(), kept.join("Vault7391.cs").exists()), (true, false), "{ending}");
    assert!(shell.now().document(HAMPER_NAME).is_some_and(|(shown, is_dirty)| shown.starts_with("class Hamper ") && is_dirty), "{ending}");
}

/// Covers RENAME-034, "links resolved first", and RENAME-037: when the link above the file leads to a closed folder by the time the files are changed, whenever
/// that happens, no file there gets another name, although one of the same name and text is there.
#[test]
fn rename_file_when_the_link_above_leads_out_meanwhile_should_rename_nothing_there() {
    for way in [Way::Outside, Way::InGitsFolder] {
        for step_count in STEP_COUNTS.into_iter().step_by(2) {
            // Arrange
            let (shell, path) = start_through_a_link();
            let closed = shell.vault(way).expect("the file can be named");
            shell.run_for(true, RENAME, &[("path", &path.to_string_lossy()), ("newName", "Hamper"), ("renameFile", "true")]);
            shell.find_type_in(&path, &[]);
            shell.answer_type_only(&path, "Hamper", &[]);
            take_steps(&shell, step_count);

            // Act
            // A file in use can keep the link from being changed for a moment; then nothing has happened to it either.
            let is_changed = lead(&shell.solution_folder().join("passage"), &closed.with_file_name(""));
            shell.let_end();

            // Assert
            let case = format!("{way:?} after {step_count} steps, {is_changed:?}: {}", shell.read(OPERATIONS));
            assert_eq!(fs::read_to_string(&closed).ok().as_deref(), Some(VAULT), "{case}");
            assert!(!closed.with_file_name(HAMPER_NAME).exists(), "{case}");
        }
    }
}

/// Covers RENAME-034 and RENAME-037: a link that somebody puts at the new path while the rename of the agent waits is neither replaced nor followed. Nothing is
/// renamed, or everything was before the link came.
#[test]
fn rename_file_when_a_link_is_put_at_the_new_path_meanwhile_should_not_follow_it() {
    let mut refused_count = 0;
    for step_count in STEP_COUNTS {
        // Arrange
        let shell = start_renaming(&BOTH).expect("the app starts");
        let new_path = shell.solution_folder().join(HAMPER_NAME);
        let before = shell.files_and_documents();
        shell.run_for(true, RENAME, &[("path", &shell.cart().to_string_lossy()), ("newName", "Hamper"), ("renameFile", "true")]);
        shell.find_type_in(&shell.cart(), &[]);
        shell.answer_type_only(&shell.cart(), "Hamper", &[shell.shelf_change()]);
        take_steps(&shell, step_count);

        // Act
        let is_linked = !new_path.exists() && lead(&new_path, &shell.outside_folder()).is_ok();
        shell.let_end();

        // Assert
        let case = format!("after {step_count} steps, linked: {is_linked}: {}", shell.read(OPERATIONS));
        if is_linked {
            refused_count += 1;
            assert_eq!(shell.files_and_documents(), before, "{case}");
            assert!(!shell.is_renamed().1 && new_path.is_dir(), "{case}");
            assert_eq!(leaks_in(&[(String::new(), shell.read(OPERATIONS).to_string())]), [], "{case}");
        } else {
            assert_eq!(named(&shell.now(), HAMPER_NAME), Some(CART), "{case}");
        }
    }
    assert!(refused_count > 0, "the link never came first");
}

/// Covers RENAME-035 and RENAME-037: `edit.set-new-name` of the agent in the box of a person asks the disk of a closed folder nothing that the agent could tell
/// from its answer, for many names one after the other.
#[test]
fn rename_file_when_the_agent_tries_many_names_in_a_closed_folder_should_read_the_same_for_each() {
    for way in [Way::Outside, Way::InTheSettingsFolder] {
        // Arrange
        let (shell, path) = start_in(way, AtTheNewPath::File);
        shell.open_type_box(false, &path, "Interim", &[]).expect("the box opens");

        // Act
        let read = ["Hamper", "Humper", "Homper", "Con"].map(|name| {
            let typed = shell.run_for(true, SET_NAME, &[("name", name)]);
            shell.answer_type_only(&path, name, &[]);
            shell.shell.wait_until(|_| shell.file_box(false).get("isEnabled").is_some_and(|is_enabled| !is_enabled.is_null()));
            (shell.file_box(true), text(&shell.ending(typed.as_ref()), "message").to_owned())
        });

        // Assert
        assert!(read.iter().all(|own| *own == read[0]), "{way:?}: {read:?}");
    }
}
