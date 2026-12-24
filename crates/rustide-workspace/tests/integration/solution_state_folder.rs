//! Integration tests for [`SolutionStateFolder`] (specs/shell/solution-folder-state.md, ADR 0007): remembering, marking, replacing and forgetting. What others
//! put there is in `hostile_input.rs`. Every folder, the one of the key included, is a temporary one.

use std::{
    array,
    fs::{self, File},
    io,
    sync::{Arc, Barrier},
    thread,
};

use rustide_platform::is_hidden_folder;
use rustide_workspace::{SolutionStateError, SolutionStateFolder, StateFileName, fixtures::SolutionOnDisk};

/// Where the folder of the solution's own is, for [`SolutionOnDisk`].
const FOLDER: &str = "Shop/.rt/Shop.slnx";

/// The file of the key, for [`SolutionOnDisk`].
const KEY: &str = "Computer/Rustide/solution-folder.key";

/// Returns `name` as the name of a file or folder.
fn named(name: &str) -> StateFileName {
    SolutionOnDisk::state_name(name)
}

/// Returns the names of the files in `folder`, sorted.
fn listed(state: &SolutionStateFolder, folder: &str) -> Vec<String> {
    let mut names: Vec<String> = state.files_in(&named(folder)).iter().map(|file| file.as_str().to_owned()).collect();
    names.sort_unstable();
    names
}

/// Returns the paths of everything below `relative`, sorted.
fn paths_below(files: &SolutionOnDisk, relative: &str) -> Vec<String> {
    files.everything_below(relative).into_keys().collect()
}

/// Covers SOLSTATE-001: several solutions can be in one folder, also with names that differ only in the extension.
#[test]
fn path_when_called_should_name_a_folder_for_each_solution_beside_its_file() {
    // Arrange
    let files = SolutionOnDisk::new();

    for name in ["Shop.slnx", "Shop.sln", "My Shop.v2.slnx"] {
        // Act
        let state = SolutionStateFolder::new(&files.solution_folder().join(name), &files.key_folder());

        // Assert
        assert_eq!(state.path(), files.solution_folder().join(".rt").join(name));
    }
    assert_eq!(paths_below(&files, "Shop"), Vec::<String>::new(), "naming the folder does not create it");
}

/// Covers SOLSTATE-004: looking for something that was never remembered leaves no trace beside the solution.
#[test]
fn read_when_nothing_was_remembered_should_find_nothing_and_create_nothing() {
    // Arrange
    let files = SolutionOnDisk::new();
    let state = files.state_folder();

    // Act
    let read = state.read(&named("documents.json"));

    // Assert
    assert_eq!(read, None);
    assert_eq!(listed(&state, "builds"), Vec::<String>::new());
    assert_eq!(state.rename(&named("builds/a.json"), &named("builds/a.void.json")), Ok(()));
    assert_eq!(state.remove(&named("documents.json")), Ok(()));
    assert_eq!(paths_below(&files, "Shop"), Vec::<String>::new());
}

/// Covers SOLSTATE-005 for the good case: the next Rustide of this user on this computer gets back exactly what was written.
#[test]
fn write_when_called_should_give_the_content_to_a_rustide_that_starts_later() {
    // Arrange
    let long = "{\"text\":\"\u{1f600}\"}\n".repeat(60_000);
    let contents: [(&str, &[u8]); 7] = [
        ("JSON", b"{\"kind\":\"documents\",\"format\":1}"),
        ("nothing", b""),
        ("only line endings", b"\n\r\n\n"),
        ("line endings at both ends", b"\r\n{}\r\n"),
        ("no text", &[0xFF, 0x00, 0xFE, 0x0A, 0x80]),
        ("something like a mark", b"0000000000000000000000000000000000000000000000000000000000000000\n{}"),
        ("more than a megabyte", long.as_bytes()),
    ];

    for (case, content) in contents {
        let files = SolutionOnDisk::new();

        // Act
        let written = files.state_folder().write(&named("builds/3f9a.json"), content);

        // Assert
        assert_eq!(written, Ok(()), "case: {case}");
        assert!(files.state_folder().read(&named("builds/3f9a.json")).as_deref() == Some(content), "case: {case}");
    }
}

/// Covers SOLSTATE-001 to SOLSTATE-003: what is created is the folder, its `.gitignore` and the file, the folder is hidden, and the user's own `.gitignore` is
/// left alone.
#[test]
fn write_when_the_folder_is_new_should_hide_it_and_keep_it_out_of_git() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("Shop/.gitignore", "bin/\n");

    // Act
    let written = files.state_folder().write(&named("documents.json"), b"{}");

    // Assert
    assert_eq!(written, Ok(()));
    let expected = ["Shop/.gitignore", "Shop/.rt", "Shop/.rt/.gitignore", FOLDER, "Shop/.rt/Shop.slnx/documents.json"];
    assert_eq!(paths_below(&files, "Shop"), expected, "nothing else is left behind");
    let ignored = fs::read_to_string(files.path("Shop/.rt/.gitignore")).expect("the file was made");
    assert_eq!(ignored.lines().collect::<Vec<_>>(), ["*"]);
    assert_eq!(fs::read_to_string(files.path("Shop/.gitignore")).ok().as_deref(), Some("bin/\n"));
    let folder = files.path("Shop/.rt");
    let metadata = fs::metadata(&folder).expect("the folder was made");
    assert!(is_hidden_folder(&folder, &metadata));
}

/// Covers ADR 0007, point 4: a `.gitignore` that is there already stays as it is.
#[test]
fn write_when_the_folder_has_a_gitignore_should_leave_it_as_it_is() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("Shop/.rt/.gitignore", "*\n!notes.txt\n");

    // Act
    let written = files.state_folder().write(&named("documents.json"), b"{}");

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(fs::read_to_string(files.path("Shop/.rt/.gitignore")).ok().as_deref(), Some("*\n!notes.txt\n"));
}

/// Covers ADR 0007, points 3 and 5, with marks that another program computed: the HMAC-SHA-256 of the line `rustide-file` and the content. The keys and texts
/// are those of two examples in RFC 4231, with the keys filled up with zeros to 32 bytes.
#[test]
fn read_when_another_program_computed_the_mark_should_give_the_content() {
    // Arrange
    let cases: [(&[u8], &str, &str); 2] = [
        (&[0x0B; 20], "Hi There", "0869394553cc173a970607af6239ebac01a6d7a33751eb162593881d7ba8bdb6"),
        (b"Jefe", "what do ya want for nothing?", "1166ae9bf4b0f0f4ca4b7ab9744dcaeb82ba94eac4a6edcb0166c372c427d10d"),
    ];

    for (short_key, content, mark) in cases {
        let files = SolutionOnDisk::new();
        let mut key = short_key.to_vec();
        key.resize(32, 0);
        files.write(KEY, &key);
        files.write("Shop/.rt/Shop.slnx/documents.json", format!("{mark}\n{content}"));

        // Act
        let read = files.state_folder().read(&named("documents.json"));

        // Assert
        assert_eq!(read.as_deref(), Some(content.as_bytes()));
        let rewritten = files.state_folder().write(&named("copy.json"), content.as_bytes());
        assert_eq!(rewritten, Ok(()));
        assert_eq!(fs::read_to_string(files.path("Shop/.rt/Shop.slnx/copy.json")).ok(), Some(format!("{mark}\n{content}")));
        assert_eq!(fs::read(files.path(KEY)).ok(), Some(key), "a key that can be used is kept");
    }
}

/// Covers ADR 0007, point 5: the key is made once, in its own folder, where nothing else is left, and not beside the solution.
#[test]
fn write_when_there_is_no_key_should_make_one_for_every_solution_of_this_computer() {
    // Arrange
    let files = SolutionOnDisk::new();
    let other_solution = SolutionStateFolder::new(&files.path("Other/Other.sln"), &files.key_folder());
    fs::create_dir_all(files.path("Other")).expect("the folder can be created");

    // Act
    let written = [files.state_folder().write(&named("documents.json"), b"one"), other_solution.write(&named("documents.json"), b"two")];

    // Assert
    assert_eq!(written, [Ok(()), Ok(())]);
    assert_eq!(paths_below(&files, "Computer"), ["Computer/Rustide", KEY], "no lock and no unfinished file is left");
    assert_eq!(fs::read(files.path(KEY)).map(|key| key.len()).ok(), Some(32));
    assert_eq!(files.state_folder().read(&named("documents.json")).as_deref(), Some(&b"one"[..]));
    assert_eq!(other_solution.read(&named("documents.json")).as_deref(), Some(&b"two"[..]));
    let next_computer = SolutionOnDisk::new();
    assert_eq!(next_computer.state_folder().write(&named("documents.json"), b"one"), Ok(()));
    assert_ne!(fs::read(files.path(KEY)).ok(), fs::read(next_computer.path(KEY)).ok(), "another computer has another key");
}

/// Covers ADR 0007, point 5: only the user may read the key. On Windows the user's own folder gives it those rights, so there is nothing to see here.
#[cfg(unix)]
#[test]
fn write_when_it_makes_the_key_should_let_only_the_user_read_it() {
    use std::os::unix::fs::PermissionsExt as _;

    // Arrange
    let files = SolutionOnDisk::new();

    // Act
    let written = files.state_folder().write(&named("documents.json"), b"{}");

    // Assert
    let mode = fs::metadata(files.path(KEY)).expect("the key was made").permissions().mode();
    assert_eq!(written, Ok(()));
    assert_eq!(mode & 0o077, 0, "mode: {mode:o}");
}

/// Covers SOLSTATE-001: two solutions in one folder have nothing in common.
#[test]
fn write_when_two_solutions_are_in_one_folder_should_keep_them_apart() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [first, second] = ["Shop.slnx", "Shop.sln"].map(|name| SolutionStateFolder::new(&files.solution_folder().join(name), &files.key_folder()));

    // Act
    let written = [first.write(&named("documents.json"), b"first"), second.write(&named("documents.json"), b"second")];

    // Assert
    assert_eq!(written, [Ok(()), Ok(())]);
    assert_eq!(first.read(&named("documents.json")).as_deref(), Some(&b"first"[..]));
    assert_eq!(second.remove(&named("documents.json")), Ok(()));
    assert_eq!(first.read(&named("documents.json")).as_deref(), Some(&b"first"[..]));
}

/// Covers SOLSTATE-008: a file that is open while it is replaced still holds all of the old content, which it would not if the new one were written into it.
#[test]
fn write_when_the_file_exists_should_put_a_new_file_in_its_place_in_one_step() {
    // Arrange
    let files = SolutionOnDisk::new();
    let state = files.state_folder();
    let old = "x".repeat(10_000);
    state.write(&named("documents.json"), old.as_bytes()).expect("the folder is writable");
    let old_file = File::open(files.path("Shop/.rt/Shop.slnx/documents.json")).expect("the file can be opened");

    // Act
    let written = state.write(&named("documents.json"), b"new");

    // Assert
    let still_there = io::read_to_string(old_file).expect("the old file can still be read");
    assert_eq!(written, Ok(()));
    assert!(still_there.ends_with(&old), "the old file was changed instead of replaced");
    assert_eq!(state.read(&named("documents.json")).as_deref(), Some(&b"new"[..]));
    assert_eq!(paths_below(&files, FOLDER), ["Shop/.rt/Shop.slnx/documents.json"]);
}

/// Covers SOLSTATE-008: whoever reads while two Rustides write sees one whole content or the other, and the last one written stays.
#[test]
fn write_when_two_rustides_write_at_once_should_never_show_a_part_of_a_file() {
    // Arrange
    const WRITE_COUNT: usize = 50;
    let files = SolutionOnDisk::new();
    let contents = ["a".repeat(3), "b".repeat(200_000)];
    let state = files.state_folder();
    state.write(&named("documents.json"), contents[0].as_bytes()).expect("the folder is writable");

    // Act
    let writers = contents.clone().map(|content| {
        let writing = files.state_folder();
        thread::spawn(move || (0..WRITE_COUNT).filter(|_| writing.write(&named("documents.json"), content.as_bytes()).is_ok()).count())
    });
    let mut others = Vec::new();
    while writers.iter().any(|writer| !writer.is_finished()) {
        others.extend(state.read(&named("documents.json")).filter(|read| contents.iter().all(|content| content.as_bytes() != read)).map(|read| read.len()));
    }

    // Assert
    let successes = writers.map(|writer| writer.join().unwrap_or_default());
    assert_eq!(others, Vec::<usize>::new(), "the lengths of what was read and never written");
    assert!(successes.iter().all(|count| *count > 0), "writes that worked: {successes:?}");
    assert_eq!(state.write(&named("documents.json"), b"last"), Ok(()));
    assert_eq!(files.state_folder().read(&named("documents.json")).as_deref(), Some(&b"last"[..]));
    assert_eq!(paths_below(&files, FOLDER), ["Shop/.rt/Shop.slnx/documents.json"], "no unfinished file is left");
}

/// Covers ADR 0007, point 5: Rustides that need the key first at the same moment agree on one, whether there was none or one that cannot be used. Otherwise
/// what one of them remembers would be gone at its next start.
#[test]
fn write_when_several_rustides_need_the_first_key_at_once_should_agree_on_one() {
    // Arrange
    const RUSTIDE_COUNT: usize = 8;
    const ROUND_COUNT: usize = 10;

    for round in 0..ROUND_COUNT {
        let files = SolutionOnDisk::new();
        if round % 2 == 1 {
            files.write(KEY, "cut off");
        }
        let start = Arc::new(Barrier::new(RUSTIDE_COUNT));

        // Act
        let started: [_; RUSTIDE_COUNT] = array::from_fn(|index| {
            let (state, begin) = (files.state_folder(), Arc::clone(&start));
            thread::spawn(move || {
                begin.wait();
                state.write(&named(&format!("builds/{index}.json")), index.to_string().as_bytes())
            })
        });
        let written = started.map(|rustide| rustide.join().ok());

        // Assert
        let state = files.state_folder();
        let read: Vec<_> = (0..RUSTIDE_COUNT).map(|index| state.read(&named(&format!("builds/{index}.json")))).collect();
        let expected: Vec<_> = (0..RUSTIDE_COUNT).map(|index| Some(index.to_string().into_bytes())).collect();
        assert_eq!(written, [const { Some(Ok(())) }; RUSTIDE_COUNT], "round: {round}");
        assert_eq!(read, expected, "round: {round}");
        assert_eq!(paths_below(&files, "Computer"), ["Computer/Rustide", KEY], "round: {round}");
    }
}

/// Covers ADR 0007, point 13: the file gets its new name in one step, takes the place of one that has it, and can still be read.
#[test]
fn rename_when_the_file_is_there_should_give_it_the_new_name_in_place_of_another() {
    for is_taken in [false, true] {
        // Arrange
        let files = SolutionOnDisk::new();
        let state = files.state_folder();
        state.write(&named("builds/a.json"), b"valid").expect("the folder is writable");
        if is_taken {
            state.write(&named("builds/a.void.json"), b"older").expect("the folder is writable");
        }

        // Act
        let renamed = state.rename(&named("builds/a.json"), &named("builds/a.void.json"));

        // Assert
        assert_eq!(renamed, Ok(()), "taken: {is_taken}");
        assert_eq!(files.state_folder().read(&named("builds/a.void.json")).as_deref(), Some(&b"valid"[..]), "taken: {is_taken}");
        assert_eq!(listed(&state, "builds"), ["builds/a.void.json"], "taken: {is_taken}");
    }
}

/// Covers ADR 0007: without the file nothing happens, so one that has the new name stays.
#[test]
fn rename_when_the_file_is_missing_should_leave_the_one_with_the_new_name() {
    // Arrange
    let files = SolutionOnDisk::new();
    let state = files.state_folder();
    state.write(&named("builds/a.void.json"), b"older").expect("the folder is writable");

    // Act
    let renamed = state.rename(&named("builds/a.json"), &named("builds/a.void.json"));

    // Assert
    assert_eq!(renamed, Ok(()));
    assert_eq!(state.read(&named("builds/a.void.json")).as_deref(), Some(&b"older"[..]));
}

#[test]
fn remove_when_the_file_is_there_should_delete_it_and_no_other() {
    // Arrange
    let files = SolutionOnDisk::new();
    let state = files.state_folder();
    for name in ["builds/a.json", "builds/b.json"] {
        state.write(&named(name), name.as_bytes()).expect("the folder is writable");
    }

    // Act
    let removed = state.remove(&named("builds/a.json"));

    // Assert
    assert_eq!(removed, Ok(()));
    assert_eq!(state.read(&named("builds/a.json")), None);
    assert_eq!(listed(&state, "builds"), ["builds/b.json"]);
}

/// Covers ADR 0007: files are listed whether their marks fit or not, so that what nobody can read any more can be deleted too, and folders are not.
#[test]
fn files_in_when_called_should_list_the_files_directly_in_the_folder() {
    // Arrange
    let files = SolutionOnDisk::new();
    let state = files.state_folder();
    for name in ["documents.json", "builds/a.json", "builds/a.void.json", "builds/older/b.json"] {
        state.write(&named(name), b"{}").expect("the folder is writable");
    }
    files.write("Shop/.rt/Shop.slnx/builds/damaged.json", "without a mark");

    // Act
    let names = listed(&state, "builds");

    // Assert
    assert_eq!(names, ["builds/a.json", "builds/a.void.json", "builds/damaged.json"]);
    assert_eq!(state.remove(&named("builds/damaged.json")), Ok(()));
    assert_eq!(listed(&state, "builds"), ["builds/a.json", "builds/a.void.json"]);
}

/// Covers SOLSTATE-004: whatever is deleted while the solution is open, Rustide starts afresh, and the folder is hidden and out of Git again.
#[test]
fn write_when_the_folder_was_deleted_meanwhile_should_start_afresh() {
    for (deleted, is_still_believed) in
        [("Shop/.rt", false), (FOLDER, false), ("Shop/.rt/Shop.slnx/builds", false), ("Shop/.rt/.gitignore", true), ("Computer", false)]
    {
        // Arrange
        let files = SolutionOnDisk::new();
        let state = files.state_folder();
        state.write(&named("builds/a.json"), b"before").expect("the folder is writable");
        let path = files.path(deleted);
        if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }.expect("it can be deleted");

        // Act
        let between = files.state_folder().read(&named("builds/a.json"));
        let written = state.write(&named("builds/b.json"), b"after");

        // Assert
        assert_eq!(between.is_some(), is_still_believed, "deleted: {deleted}");
        assert_eq!(written, Ok(()), "deleted: {deleted}");
        assert_eq!(state.read(&named("builds/b.json")).as_deref(), Some(&b"after"[..]), "deleted: {deleted}");
        assert!(files.path("Shop/.rt/.gitignore").is_file(), "deleted: {deleted}");
        let folder = files.path("Shop/.rt");
        assert!(is_hidden_folder(&folder, &fs::metadata(&folder).expect("the folder is there")), "deleted: {deleted}");
    }
}

/// Covers SOLSTATE-009 from its other side: it is the folder `.rt` that must be no link. A solution that is itself reached through one is like any other.
#[test]
fn write_when_the_solution_is_reached_through_a_link_should_remember_as_usual() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.link_folder("Way", "Shop");
    let state = SolutionStateFolder::new(&files.path("Way/Shop.slnx"), &files.key_folder());

    // Act
    let written = state.write(&named("builds/a.json"), b"{}");

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(listed(&state, "builds"), ["builds/a.json"]);
    assert_eq!(files.state_folder().read(&named("builds/a.json")).as_deref(), Some(&b"{}"[..]));
}

/// Covers SOLSTATE-007: where something else is in the way, writing fails with the reason, and what is in the way stays.
#[test]
fn write_when_something_is_in_the_way_should_fail_and_leave_it() {
    for in_the_way in ["Shop/.rt", FOLDER, "Shop/.rt/Shop.slnx/builds", "Shop/.rt/Shop.slnx/builds/a.json/notes.txt", "Computer", "Computer/Rustide"] {
        // Arrange
        let files = SolutionOnDisk::new();
        files.write(in_the_way, "mine");
        let before = files.everything_below(".");
        let state = files.state_folder();

        // Act
        let written = state.write(&named("builds/a.json"), b"{}");

        // Assert
        assert!(matches!(&written, Err(SolutionStateError::Unwritable { reason, .. }) if !reason.is_empty()), "in the way: {in_the_way}, {written:?}");
        assert_eq!(state.read(&named("builds/a.json")), None, "in the way: {in_the_way}");
        let after = files.everything_below(".");
        assert!(before.iter().all(|(path, content)| after.get(path) == Some(content)), "in the way: {in_the_way}, {after:?}");
        assert!(after.values().flatten().all(|content| !content.ends_with(b"{}")), "an unfinished file is left: {in_the_way}, {after:?}");
    }
}

/// Covers SOLSTATE-004 for a solution whose folder was deleted or moved away while it is open: Rustide does not bring it back.
#[test]
fn write_when_the_solutions_folder_is_gone_should_fail_and_not_create_it() {
    // Arrange
    let files = SolutionOnDisk::new();
    fs::remove_dir_all(files.solution_folder()).expect("the folder can be deleted");

    // Act
    let written = files.state_folder().write(&named("documents.json"), b"{}");

    // Assert
    assert!(matches!(written, Err(SolutionStateError::Unwritable { .. })), "{written:?}");
    assert!(!files.solution_folder().exists());
}

/// Covers SOLSTATE-007: what was remembered before the drive became read-only can still be read, and nothing changes.
#[test]
fn write_when_the_folder_is_read_only_should_fail_and_keep_what_was_remembered() {
    for (refused, remembered) in [("Shop", None), (FOLDER, Some(&b"before"[..]))] {
        // Arrange
        let files = SolutionOnDisk::new();
        let state = files.state_folder();
        if let Some(content) = remembered {
            state.write(&named("documents.json"), content).expect("the folder is writable");
        }
        let before = files.everything_below("Shop");
        let is_refused = files.refuse_new_entries(refused, true);

        // Act
        let written = state.write(&named("documents.json"), b"after");

        // Assert
        let read = state.read(&named("documents.json"));
        files.refuse_new_entries(refused, false);
        if is_refused {
            assert!(matches!(written, Err(SolutionStateError::Unwritable { .. })), "refused: {refused}, {written:?}");
            assert_eq!(read.as_deref(), remembered, "refused: {refused}");
            assert_eq!(files.everything_below("Shop"), before, "refused: {refused}");
        }
    }
}

/// Covers ADR 0007, point 16: the same value gives the same checksum on this computer, also after a restart, and nothing about it can be found out without the
/// key.
#[test]
fn keyed_checksum_when_called_should_depend_on_the_value_and_the_key() {
    // Arrange
    let files = SolutionOnDisk::new();
    let elsewhere = SolutionOnDisk::new();

    // Act
    let checksum = files.state_folder().keyed_checksum(b"abc");

    // Assert
    let known = checksum.clone().expect("a key can be made");
    assert!(known.len() >= 64 && known.bytes().all(|digit| digit.is_ascii_hexdigit()), "{known}");
    assert!(!known.contains("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"), "this is the checksum without a key");
    assert_eq!(files.state_folder().keyed_checksum(b"abc"), checksum);
    assert_ne!(files.state_folder().keyed_checksum(b"abd"), checksum);
    assert_ne!(elsewhere.state_folder().keyed_checksum(b"abc"), checksum, "another computer has another key");
    assert_eq!(paths_below(&files, "Shop"), Vec::<String>::new(), "asking for it creates nothing beside the solution");
}

/// Covers ADR 0007, points 3 and 16, with a checksum that another program computed: the HMAC-SHA-256 of the line `rustide-value` and the value.
#[test]
fn keyed_checksum_when_the_key_is_known_should_be_what_another_program_computed() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write(KEY, [[0x0B; 20].as_slice(), &[0; 12]].concat());

    // Act
    let checksum = files.state_folder().keyed_checksum(b"Hi There");

    // Assert
    assert_eq!(checksum.as_deref(), Some("f02207e1a4b1ab9dee862a18ef48049e839f3b0cafc9b77827a1f312e93dbecd"));
}

#[test]
fn keyed_checksum_when_no_key_can_be_made_should_return_none() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("Computer", "a file, not a folder");

    // Act
    let checksum = files.state_folder().keyed_checksum(b"abc");

    // Assert
    assert_eq!(checksum, None);
}

/// A solution path that names no file comes from a mistake somewhere else. Nothing may happen then, least of all in the folder around it.
#[test]
fn write_when_the_solution_path_names_no_file_should_fail_and_create_nothing() {
    // Arrange
    let files = SolutionOnDisk::new();
    let state = SolutionStateFolder::new(&files.path("Shop/.."), &files.key_folder());

    // Act
    let written = state.write(&named("documents.json"), b"{}");

    // Assert
    assert!(matches!(written, Err(SolutionStateError::Unwritable { .. })), "{written:?}");
    assert!(!files.path(".rt").exists() && !files.path("Shop/.rt").exists());
}

/// Covers SOLSTATE-032: a file that is longer than its reader allows counts as not there, and one that is exactly as long does not.
#[test]
fn read_at_most_when_the_file_is_longer_should_find_nothing() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.remember("documents.json", b"12345");
    let state = files.state_folder();

    // Act
    let found = [0, 4, 5, 6, u64::MAX].map(|limit| state.read_at_most(&named("documents.json"), limit).is_some());

    // Assert
    assert_eq!(found, [false, false, true, true, true]);
}

/// Covers SOLSTATE-029: what is beside the solution is what its folder has in it, at any depth and in any spelling that means the same.
#[test]
fn is_beside_when_paths_are_in_different_folders_should_hold_for_those_below_the_solutions_folder() {
    // Arrange
    let files = SolutionOnDisk::new();
    let state = files.state_folder();
    let is_beside = |path: &str| state.is_beside(&files.path(path));

    // Act
    let inside = ["Shop/a.cs", "Shop/App/Deep/b.cs"].map(is_beside);
    let outside = ["Shop", "Shopping/a.cs", "a.cs", "Outside/Shop/a.cs"].map(is_beside);

    // Assert
    assert_eq!(inside, [true; 2]);
    assert_eq!(outside, [false; 4]);
    if cfg!(windows) {
        assert!(is_beside("SHOP/a.cs"), "Windows ignores case");
    }
}
