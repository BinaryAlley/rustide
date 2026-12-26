//! Unit tests for [`AgentNotes`] (MCPOPTIONS-067, GITBASE-103).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use tempfile::TempDir;

use super::{AgentNote, AgentNotes, FOLDER_NAME, LENGTH_LIMIT, NoteKind, NotedPlace, follow};

/// Makes the content of a damaged note.
type Damage<'content> = &'content dyn Fn(&NotesOnDisk) -> Vec<u8>;

/// A folder with solutions and the notes beside them.
struct NotesOnDisk {
    /// The folder.
    folder: TempDir,
    /// The notes.
    notes: AgentNotes,
}

impl NotesOnDisk {
    /// Creates the folder, without a note.
    fn new() -> Self {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        for name in ["Shop/Inner", "Other"] {
            fs::create_dir_all(folder.path().join(name)).expect("the folder is writable");
        }
        for name in ["Outer.slnx", "Shop/Shop.slnx", "Shop/Second.slnx", "Shop/Inner/Inner.slnx", "Other/Other.slnx"] {
            fs::write(folder.path().join(name), "<Solution />").expect("the folder is writable");
        }
        let notes = AgentNotes::new(Some(&folder.path().join("Private")));
        Self { folder, notes }
    }

    /// Returns the followed path of `name`.
    fn path(&self, name: &str) -> PathBuf {
        follow(&self.folder.path().join(name))
    }

    /// Returns the note about a file in the folder `folder` while the solution `solution` was open.
    fn note(&self, solution: Option<&str>, folder: Option<&str>) -> AgentNote {
        let folders = folder.into_iter().map(|name| self.path(name)).collect();
        AgentNote { kind: NoteKind::Projects, place: solution.map(|name| self.path(name)), folders, files: Vec::new() }
    }

    /// Returns the names of the notes that count for the solution `solution`.
    fn names_for(&self, solution: &str) -> io::Result<Vec<String>> {
        self.notes.names_for(&NotedPlace::of_solution(&self.folder.path().join(solution)))
    }

    /// Returns the path of the file `name` among the notes.
    fn file(&self, name: &str) -> PathBuf {
        self.folder.path().join("Private").join(FOLDER_NAME).join(name)
    }
}

/// Covers "The same file is noted once, however often it is written", and that a note can be taken away.
#[test]
fn keep_when_the_note_is_there_should_leave_one_file() {
    // Arrange
    let disk = NotesOnDisk::new();
    let note = disk.note(Some("Shop/Shop.slnx"), Some("Shop"));

    // Act
    let names = [(); 2].map(|()| disk.notes.keep(&note).expect("the folder is writable"));
    let found = disk.names_for("Shop/Shop.slnx").expect("the notes can be read");
    let [first, second] = names;
    disk.notes.remove(&first);
    disk.notes.remove(&first);

    // Assert
    assert_eq!(first, second);
    assert_eq!(found, [first]);
    assert_eq!(disk.names_for("Shop/Shop.slnx").expect("the notes can be read"), Vec::<String>::new());
}

/// Covers "For which solution": the one that was open, and those whose folder is the file's, contains it or lies below it.
#[test]
fn names_for_when_there_is_a_note_should_go_by_the_solution_and_the_folders() {
    let solutions = ["Outer.slnx", "Shop/Shop.slnx", "Shop/Second.slnx", "Shop/Inner/Inner.slnx", "Other/Other.slnx"];
    let cases = [
        ("the solution alone", Some("Shop/Shop.slnx"), None, [false, true, false, false, false]),
        ("the folder alone", None, Some("Shop"), [true, true, true, true, false]),
        ("a folder below", None, Some("Shop/Inner"), [true, true, true, true, false]),
        ("a solution elsewhere", Some("Other/Other.slnx"), Some("Shop"), [true; 5]),
        ("nobody knows where", None, None, [true; 5]),
    ];
    for (name, solution, folder, expected) in cases {
        // Arrange
        let disk = NotesOnDisk::new();
        disk.notes.keep(&disk.note(solution, folder)).expect("the folder is writable");

        // Act
        let counts = solutions.map(|asked| !disk.names_for(asked).expect("the notes can be read").is_empty());

        // Assert
        assert_eq!(counts, expected, "case: {name}");
    }
}

/// Covers "Notes that cannot be read": they count for every solution. What is no note does not.
#[test]
fn names_for_when_a_file_is_no_whole_note_should_count_it_everywhere() {
    let whole = |disk: &NotesOnDisk| String::from_utf8(disk.note(Some("Shop/Shop.slnx"), None).content()).expect("a note is text");
    let cases: [(&str, Damage<'_>); 7] = [
        ("empty", &|_| Vec::new()),
        ("no text", &|_| vec![0xFF, 0x00]),
        ("cut off", &|disk| whole(disk).chars().take(20).collect::<String>().into_bytes()),
        ("another version", &|disk| whole(disk).replace("\"format\":1", "\"format\":2").into_bytes()),
        ("another kind", &|disk| whole(disk).replace("\"projects\"", "\"weather\"").into_bytes()),
        ("no path", &|disk| whole(disk).replace("\"folders\":[]", "\"folders\":[1]").into_bytes()),
        ("no solution", &|disk| whole(disk).replace("\"place\":\"", "\"spot\":\"").into_bytes()),
    ];
    for (name, content) in cases {
        // Arrange
        let disk = NotesOnDisk::new();
        fs::create_dir_all(disk.file("")).expect("the folder is writable");
        fs::write(disk.file("damaged.json"), content(&disk)).expect("the folder is writable");
        fs::write(disk.file("left.tmp"), "").expect("the folder is writable");

        // Act
        let names = disk.names_for("Other/Other.slnx").expect("the notes can be listed");

        // Assert
        assert_eq!(names, ["damaged.json"], "case: {name}");
    }
}

/// Covers "larger than 16 MiB": the limit is not read, and what is as long as it is.
#[test]
fn read_limited_when_a_file_is_longer_than_a_note_can_be_should_not_read_it() {
    // Arrange
    let disk = NotesOnDisk::new();
    let path = disk.path("long.json");
    let set_length = |length: u64| fs::File::create(&path).and_then(|file| file.set_len(length)).expect("the folder is writable");

    // Act
    set_length(LENGTH_LIMIT);
    let at_the_limit = super::read_limited(&path).expect("the file is there").map(|content| content.len() as u64);
    set_length(LENGTH_LIMIT + 1);
    let above = super::read_limited(&path).expect("the file is there");
    let folder = super::read_limited(&disk.path("Shop")).expect("the folder is there");

    // Assert
    assert_eq!((at_the_limit, above, folder), (Some(LENGTH_LIMIT), None, None));
}

/// Covers "Notes that cannot be written" and "When there is no file, nothing was written".
#[test]
fn keep_when_there_is_no_place_for_notes_should_fail_and_find_nothing() {
    // Arrange
    let disk = NotesOnDisk::new();
    fs::write(disk.folder.path().join("Private"), "a file where the folder should be").expect("the folder is writable");
    let note = disk.note(None, Some("Shop"));
    let place = NotedPlace::of_solution(&disk.path("Shop/Shop.slnx"));

    // Act
    let results = [&disk.notes, &AgentNotes::new(None)].map(|notes| (notes.keep(&note).is_err(), notes.names_for(&place).ok()));

    // Assert
    assert_eq!(results, [(); 2].map(|()| (true, Some(Vec::new()))));
}

/// Covers "through which link": a solution is found by the folder in which its name is and by the one where it leads, and a path that is not there keeps its
/// name.
#[test]
fn of_solution_when_nothing_is_there_should_keep_the_name() {
    // Arrange
    let disk = NotesOnDisk::new();

    // Act
    let place = NotedPlace::of_solution(&disk.folder.path().join("Shop/Inner/../Gone.slnx"));

    // Assert
    assert_eq!(place.path(), disk.path("Shop").join("Gone.slnx"));
    assert_eq!(place.folders.first().map(PathBuf::as_path), Some(disk.path("Shop").as_path()));
    assert!(place.folders.iter().all(|folder| Path::new(folder).is_absolute()));
}

/// Covers GITBASE-103, "Later sessions": a note for a repository counts for that one alone and for no solution, and one for a solution for no repository. One
/// that is damaged counts for what its name says, and for everything when that says nothing.
#[test]
fn notes_for_when_there_are_notes_of_both_kinds_should_keep_them_apart() {
    // Arrange
    let disk = NotesOnDisk::new();
    let of_repository = AgentNote { kind: NoteKind::Repository, place: Some(disk.path("Shop")), folders: vec![disk.path("Other")], files: Vec::new() };
    let for_shop = disk.notes.keep(&of_repository).expect("the folder is writable");
    let for_solution = disk.notes.keep(&disk.note(Some("Shop/Shop.slnx"), Some("Shop"))).expect("the folder is writable");
    for name in ["repository-0.json", "projects-0.json", "0.json"] {
        fs::write(disk.file(name), "").expect("the folder is writable");
    }

    // Act
    let of_the_repository = |name: &str| {
        let mut notes = disk.notes.notes_for(&NotedPlace::of_repository(&disk.folder.path().join(name))).expect("the notes can be read");
        notes.sort_unstable_by(|first, second| first.name.cmp(&second.name));
        notes.into_iter().map(|found| (found.name, found.note)).collect::<Vec<_>>()
    };
    let (shop, other) = (of_the_repository("Shop"), of_the_repository("Other"));
    let mut solution = disk.names_for("Shop/Shop.slnx").expect("the notes can be read");
    solution.sort_unstable();

    // Assert
    let damaged = [("0.json".to_owned(), None), ("repository-0.json".to_owned(), None)];
    assert_eq!(other, damaged, "another repository");
    assert!(shop.contains(&(for_shop, Some(of_repository))) && damaged.iter().all(|found| shop.contains(found)), "{shop:?}");
    assert_eq!(shop.len(), 3, "nothing about solutions: {shop:?}");
    assert_eq!(solution.len(), 3, "nothing about repositories: {solution:?}");
    assert!(solution.contains(&for_solution), "{solution:?}");
}
