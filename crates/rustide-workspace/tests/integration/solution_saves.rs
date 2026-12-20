//! Integration tests for [`SolutionSaves`]: saves of an open solution, whose temporary files are in `.rt/saves` (FILECMD-044, SOLSTATE-010).

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

use rustide_platform::is_same_path;
use rustide_testkit::link_folder;
use rustide_text::{ByteOffset, TextEdit, TextEncoding};
use rustide_workspace::{FileChange, KnownText, SolutionSaves, TextFile, TextFileError};
use tempfile::TempDir;

/// Returns a temporary folder that holds `Shop/Shop.slnx`, `Shop/App/Shelf.cs` and `Outside/notes.txt`, and the folder `Shop`.
///
/// # Errors
///
/// Returns why the files could not be written.
fn shop() -> io::Result<(TempDir, PathBuf)> {
    let folder = tempfile::tempdir()?;
    let root = folder.path().join("Shop");
    fs::create_dir_all(root.join("App"))?;
    fs::create_dir_all(folder.path().join("Outside"))?;
    for path in [root.join("Shop.slnx"), root.join("App").join("Shelf.cs"), folder.path().join("Outside").join("notes.txt")] {
        fs::write(path, "old")?;
    }
    Ok((folder, root))
}

/// Returns the names in `folder`, or none when it cannot be read.
fn names_in(folder: &Path) -> BTreeSet<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect()
}

/// Replaces "old" at the start of the file at `path` by "new" through `saves`.
fn change(saves: &SolutionSaves, path: &Path) -> Result<(), TextFileError> {
    let edits = [TextEdit::new(ByteOffset::new(0)..ByteOffset::new(3), "new")];
    saves.change(path, &[FileChange { expected: &KnownText::of("old"), edits: &edits }])
}

/// A way to put "new" into a file that holds "old".
type Save = fn(&SolutionSaves, &Path) -> Result<(), TextFileError>;

/// Both ways, with their names.
const WAYS: [(&str, Save); 2] = [("write", |saves, path| saves.write(path, "new", TextEncoding::Utf8)), ("change", change)];

/// Covers FILECMD-044, SOLSTATE-002, SOLSTATE-003 and SOLSTATE-004: opening a solution makes no folder. The first save does, hidden and out of Git, and leaves
/// nothing in it and nothing beside the file.
#[test]
fn save_when_it_is_the_first_one_should_make_the_hidden_folder_and_leave_it_empty() {
    for (way, save) in WAYS {
        // Arrange
        let (_folder, root) = shop().expect("the files can be written");
        let saves = SolutionSaves::new(&root.join("Shop.slnx"));
        let path = root.join("App").join("Shelf.cs");
        let is_there_before = root.join(".rt").exists();

        // Act
        let outcome = save(&saves, &path);

        // Assert
        assert_eq!((outcome, is_there_before), (Ok(()), false), "{way}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new"), "{way}");
        assert_eq!(names_in(&root.join("App")), BTreeSet::from(["Shelf.cs".to_owned()]), "{way}");
        assert_eq!(names_in(&root.join(".rt")), BTreeSet::from([".gitignore".to_owned(), "saves".to_owned()]), "{way}");
        assert_eq!(names_in(&root.join(".rt").join("saves")), BTreeSet::new(), "{way}");
        let ignored = fs::read_to_string(root.join(".rt").join(".gitignore")).unwrap_or_default();
        assert_eq!(ignored.lines().collect::<Vec<_>>(), ["*"], "{way}");
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt as _;

            let hidden = 2;
            let attributes = fs::metadata(root.join(".rt")).map(|metadata| metadata.file_attributes());
            assert!(attributes.as_ref().is_ok_and(|all| all & hidden == hidden), "{way}: {attributes:?}");
        }
    }
}

/// Covers SOLSTATE-010: several solutions in one folder share the folder for saves, and it is the one beside them.
#[test]
fn folder_when_solutions_are_in_one_folder_should_be_the_same() {
    // Arrange
    let (_folder, root) = shop().expect("the files can be written");

    // Act
    let [first, second] = ["Shop.slnx", "Other.sln"].map(|name| SolutionSaves::new(&root.join(name)));

    // Assert
    let folder = first.folder().expect("a solution has a folder");
    assert!(is_same_path(folder.root(), &root) && is_same_path(folder.path(), &root.join(".rt").join("saves")), "{folder:?}");
    assert_eq!(first.folder(), second.folder());
    assert_eq!(SolutionSaves::default().folder(), None);
    assert!(!root.join(".rt").exists(), "naming the folder creates nothing");
}

/// Covers FILECMD-044: without an open solution files are saved as well, and no folder is made.
#[test]
fn save_when_there_is_no_solution_should_make_no_folder() {
    for (way, save) in WAYS {
        // Arrange
        let (folder, root) = shop().expect("the files can be written");
        let path = root.join("App").join("Shelf.cs");

        // Act
        let outcome = save(&SolutionSaves::default(), &path);

        // Assert
        assert_eq!(outcome, Ok(()), "{way}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new"), "{way}");
        assert_eq!(names_in(&root.join("App")), BTreeSet::from(["Shelf.cs".to_owned()]), "{way}");
        assert!(!root.join(".rt").exists() && !root.join("App").join(".rt").exists() && !folder.path().join(".rt").exists(), "{way}");
    }
}

/// Covers FILECMD-044: a file elsewhere is saved, and no folder is made beside it.
#[test]
fn save_when_the_file_is_elsewhere_should_leave_nothing_beside_it() {
    for (way, save) in WAYS {
        // Arrange
        let (folder, root) = shop().expect("the files can be written");
        let outside = folder.path().join("Outside");

        // Act
        let outcome = save(&SolutionSaves::new(&root.join("Shop.slnx")), &outside.join("notes.txt"));

        // Assert
        assert_eq!(outcome, Ok(()), "{way}");
        assert_eq!(fs::read_to_string(outside.join("notes.txt")).ok().as_deref(), Some("new"), "{way}");
        assert_eq!(names_in(&outside), BTreeSet::from(["notes.txt".to_owned()]), "{way}");
        assert_eq!(names_in(&root.join(".rt").join("saves")), BTreeSet::new(), "{way}");
    }
}

/// Covers SOLSTATE-003 and ADR 0007: a `.gitignore` in the folder that is there already is the user's and stays.
#[test]
fn save_when_the_folder_has_a_gitignore_should_leave_that_as_it_is() {
    // Arrange
    let (_folder, root) = shop().expect("the files can be written");
    fs::create_dir_all(root.join(".rt")).and_then(|()| fs::write(root.join(".rt").join(".gitignore"), "saves/\n")).expect("the file can be written");
    let path = root.join("App").join("Shelf.cs");

    // Act
    let outcome = SolutionSaves::new(&root.join("Shop.slnx")).write(&path, "new", TextEncoding::Utf8);

    // Assert
    assert_eq!(outcome, Ok(()));
    assert_eq!(fs::read_to_string(root.join(".rt").join(".gitignore")).ok().as_deref(), Some("saves/\n"));
}

/// Covers FILECMD-044, SOLSTATE-004 and SOLSTATE-007: the user can delete the folder while the solution is open, and something else can be in its place.
#[test]
fn save_when_the_folder_is_gone_or_cannot_be_made_should_save_all_the_same() {
    for (way, save) in WAYS {
        // Arrange
        let (_folder, root) = shop().expect("the files can be written");
        let saves = SolutionSaves::new(&root.join("Shop.slnx"));
        let path = root.join("App").join("Shelf.cs");
        save(&saves, &path).expect("the file can be outcome");
        fs::remove_dir_all(root.join(".rt")).and_then(|()| fs::write(&path, "old")).expect("the folder can be deleted");

        // Act
        let after_deleting = save(&saves, &path);
        let text_after_deleting = fs::read_to_string(&path).ok();
        let is_made_again = root.join(".rt").join("saves").is_dir();
        fs::remove_dir_all(root.join(".rt")).and_then(|()| fs::write(root.join(".rt"), "a file")).expect("the file can be written");
        fs::write(&path, "old").expect("the file can be written");
        let beside_a_file = save(&saves, &path);

        // Assert
        assert_eq!((after_deleting, text_after_deleting.as_deref(), is_made_again), (Ok(()), Some("new"), true), "{way}");
        assert_eq!((beside_a_file, fs::read_to_string(&path).ok().as_deref()), (Ok(()), Some("new")), "{way}");
        assert_eq!(fs::read_to_string(root.join(".rt")).ok().as_deref(), Some("a file"), "{way}");
        assert_eq!(names_in(&root.join("App")), BTreeSet::from(["Shelf.cs".to_owned()]), "{way}");
    }
}

/// Covers FILECMD-044 and SOLSTATE-009: where `.rt` or `saves` in it leads to another folder, nothing is made there, also no `.gitignore`.
#[test]
fn save_when_the_folder_is_a_link_should_change_nothing_where_it_leads() {
    for ((way, save), linked) in WAYS.iter().flat_map(|way| [".rt", "saves"].map(|linked| (*way, linked))) {
        // Arrange
        let (folder, root) = shop().expect("the files can be written");
        let outside = folder.path().join("Outside");
        let link = if linked == "saves" {
            fs::create_dir_all(root.join(".rt")).expect("the folder can be created");
            root.join(".rt").join("saves")
        } else {
            root.join(".rt")
        };
        link_folder(&outside, &link).expect("a link can be made");
        let path = root.join("App").join("Shelf.cs");

        // Act
        let outcome = save(&SolutionSaves::new(&root.join("Shop.slnx")), &path);

        // Assert
        assert_eq!(outcome, Ok(()), "{way}, {linked}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new"), "{way}, {linked}");
        assert_eq!(names_in(&outside), BTreeSet::from(["notes.txt".to_owned()]), "{way}, {linked}");
    }
}

/// Covers SOLSTATE-008: a solution's folder that is gone is not made again by a save.
#[test]
fn write_when_the_folder_of_the_solution_is_gone_should_fail_and_not_make_it_again() {
    // Arrange
    let (_folder, root) = shop().expect("the files can be written");
    let saves = SolutionSaves::new(&root.join("Shop.slnx"));
    fs::remove_dir_all(&root).expect("the folder can be deleted");

    // Act
    let outcome = saves.write(&root.join("App").join("Shelf.cs"), "new", TextEncoding::Utf8);

    // Assert
    assert!(matches!(outcome, Err(TextFileError::Unwritable { .. })), "{outcome:?}");
    assert!(!root.exists());
}

/// Covers FILECMD-044 and FILECMD-038: what holds for a save beside the file holds here too: the encoding stays, and a text that is not the expected one is
/// left alone.
#[test]
fn change_when_called_should_keep_the_encoding_and_refuse_another_text() {
    // Arrange
    let (_folder, root) = shop().expect("the files can be written");
    let saves = SolutionSaves::new(&root.join("Shop.slnx"));
    let path = root.join("App").join("Shelf.cs");
    saves.write(&path, "old \u{f6}", TextEncoding::Utf16LittleEndian).expect("the file can be outcome");
    let edits = [TextEdit::new(ByteOffset::new(0)..ByteOffset::new(3), "new")];

    // Act
    let refused = saves.change(&path, &[FileChange { expected: &KnownText::of("old"), edits: &edits }]);
    let text_after_refusal = TextFile::read(&path).map(|file| file.text);
    let changed = saves.change(&path, &[FileChange { expected: &KnownText::of("old \u{f6}"), edits: &edits }]);

    // Assert
    assert_eq!(refused, Err(TextFileError::Changed { path: path.clone() }));
    assert_eq!(text_after_refusal, Ok("old \u{f6}".to_owned()));
    assert_eq!(changed, Ok(()));
    let file = TextFile::read(&path).expect("the file can be read");
    assert_eq!((file.text.as_str(), file.encoding), ("new \u{f6}", TextEncoding::Utf16LittleEndian));
    assert_eq!(names_in(&root.join(".rt").join("saves")), BTreeSet::new());
}

/// Covers FINDFILES-057 and UNDOREDO-052: a file that another program writes between reading and writing it is left as it is. The file is large, so that there
/// is time for that while the new text is on its way to the disk.
#[test]
fn change_when_another_program_writes_while_the_new_text_is_on_its_way_should_never_lose_its_text() {
    // Arrange
    let (_folder, root) = shop().expect("the files can be written");
    let saves = SolutionSaves::new(&root.join("Shop.slnx"));
    let path = root.join("App").join("Shelf.cs");
    let before = format!("old{}", " text".repeat(8_000_000));
    fs::write(&path, &before).expect("the file can be written");
    let expected = KnownText::of(&before);
    let edits = [TextEdit::new(ByteOffset::new(0)..ByteOffset::new(3), "new")];
    let temporary_files = root.join(".rt").join("saves");
    let has_ended = AtomicBool::new(false);

    // Act
    let (changed, is_written) = thread::scope(|scope| {
        let other_program = scope.spawn(|| {
            while names_in(&temporary_files).is_empty() && !has_ended.load(Ordering::Acquire) {
                thread::yield_now();
            }
            // It may be refused while Rustide writes the file. Then it knows that its text is not there.
            !has_ended.load(Ordering::Acquire) && fs::write(&path, "written by another program").is_ok()
        });
        let changed = saves.change(&path, &[FileChange { expected: &expected, edits: &edits }]);
        has_ended.store(true, Ordering::Release);
        (changed, other_program.join().expect("the other program ends"))
    });

    // Assert
    let text = fs::read_to_string(&path).expect("the file can be read");
    let start: String = text.chars().take(30).collect();
    if is_written {
        assert_eq!(start, "written by another program", "the text of the other program is lost, and the change says {changed:?}");
    } else {
        assert_eq!((changed, start.starts_with("new text")), (Ok(()), true), "{start}");
    }
}
