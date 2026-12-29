//! Unit tests for [`FilesInChange`].

use std::path::{Path, PathBuf};

use gpui::TestAppContext;
use rustide_platform::PathDestination;

use super::{FilesInChange, file_key};

/// Returns the path that leads to the file `name` in the current folder without links.
fn real(name: &str) -> PathBuf {
    PathDestination::by_name(Path::new(name)).path().unwrap_or_else(|| Path::new(name)).to_path_buf()
}

/// Returns whether an editor that wants to read the file at `path` now can go on, as far as `context` can tell.
fn is_settled(context: &TestAppContext, files: &FilesInChange, path: &str) -> bool {
    let (asked, destination) = (files.clone(), PathDestination::by_name(Path::new(path)));
    let settled = context.executor().spawn(async move { asked.settled(&destination).await });
    context.run_until_parked();
    settled.is_ready()
}

/// Covers FINDFILES-057: an editor waits for the files that are being changed, and for no others.
#[test]
fn settled_when_a_file_is_held_should_wait_until_it_is_free() {
    // Arrange
    let context = TestAppContext::single();
    let files = FilesInChange::default();

    // Act
    let paths = ["one/a.txt", "one/b.txt"].map(real);
    let hold = files.try_hold(paths.iter().map(PathBuf::as_path)).expect("nobody holds a file");
    let while_held = ["one/a.txt", "one/b.txt", "one/c.txt"].map(|path| is_settled(&context, &files, path));
    drop(hold);

    // Assert
    assert_eq!(while_held, [false, false, true]);
    assert!(is_settled(&context, &files, "one/a.txt"));
}

#[test]
fn settled_when_the_file_becomes_free_should_go_on() {
    // Arrange
    let context = TestAppContext::single();
    let files = FilesInChange::default();
    let hold = files.try_hold([real("a.txt").as_path()]).expect("nobody holds a file");
    let (asked, destination) = (files, PathDestination::by_name(Path::new("a.txt")));
    let settled = context.executor().spawn(async move { asked.settled(&destination).await });
    context.run_until_parked();
    let was_ready = settled.is_ready();

    // Act
    drop(hold);
    context.run_until_parked();

    // Assert
    assert_eq!((was_ready, settled.is_ready()), (false, true));
}

/// Two that change the same file come one after the other, and the second one holds none of its files meanwhile.
#[test]
fn try_hold_when_one_of_the_files_is_held_should_hold_none() {
    // Arrange
    let files = FilesInChange::default();
    let hold = files.try_hold([Path::new("a.txt")]).expect("nobody holds a file");

    // Act
    let refused = files.try_hold(["b.txt", "a.txt"].map(Path::new));

    // Assert
    let can_hold = |name: &str| matches!(files.try_hold([Path::new(name)]), Ok(_hold));
    assert!(matches!(refused, Err(_wait)));
    assert!(can_hold("b.txt"));
    assert!(format!("{hold:?}").contains("a.txt"));
    drop(hold);
    assert!(can_hold("a.txt"));
}

#[test]
fn file_key_when_paths_name_different_files_should_differ() {
    // Arrange
    let paths = ["one/a.txt", "one/b.txt", "two/a.txt", "a.txt"].map(Path::new);

    // Act
    let keys = paths.map(file_key);

    // Assert
    for (index, key) in keys.iter().enumerate() {
        assert_eq!(keys.iter().position(|other| other == key), Some(index), "{key:?}");
    }
}

/// Covers FILEOP-080 and FILEOP-083: while a folder is renamed, everything below it is held, for an editor and for a save too, and nothing beside it.
#[test]
fn try_hold_with_renames_when_a_folder_is_renamed_should_hold_what_is_below_it() {
    // Arrange
    let context = TestAppContext::single();
    let files = FilesInChange::default();
    let can_hold = |name: &str| matches!(files.try_hold([real(name).as_path()]), Ok(_hold));
    let is_renamed = |name: &str| files.rename_end(&PathDestination::by_name(Path::new(name))).is_some();

    // Act
    let hold = files.try_hold_with_renames(Vec::new(), vec![file_key(&real("one"))]).expect("nobody holds anything");

    // Assert
    assert_eq!(["one", "one/a.txt", "one/deep/b.txt", "one.txt", "two/one"].map(can_hold), [false, false, false, true, true]);
    assert_eq!(["one/deep/b.txt", "one.txt"].map(is_renamed), [true, false]);
    assert_eq!(["one/deep/b.txt", "one.txt"].map(|name| is_settled(&context, &files, name)), [false, true]);
    drop(hold);
    assert_eq!((can_hold("one/a.txt"), is_renamed("one/a.txt")), (true, false));
}

/// Covers FILEOP-004 and FILEOP-083: a folder is not renamed while something below it is held, and what is only held, not renamed, keeps nothing below it.
#[test]
fn try_hold_with_renames_when_something_below_is_held_should_refuse() {
    // Arrange
    let files = FilesInChange::default();
    let hold = files.try_hold([real("one/deep/b.txt").as_path()]).expect("nobody holds a file");
    let is_free = |name: &str| files.try_hold_with_renames(Vec::new(), vec![file_key(&real(name))]).is_ok();

    // Act
    let while_held = ["one", "one/deep", "one/other", "on"].map(is_free);
    drop(hold);

    // Assert
    assert_eq!((while_held, is_free("one")), ([false, false, true, true], true));
}
