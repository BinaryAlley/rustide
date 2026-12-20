//! Unit tests for [`RecoveredSave`].

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use rustide_platform::{
    SaveRecovery, SavesFolder,
    fixtures::{SaveStep, start_whole_file, start_whole_file_through},
};
use tempfile::TempDir;

use crate::RecoveredSave;

/// Returns a folder with the file `Shop/App/notes.txt`, which holds "old", the folder for saves of `Shop`, and the path of the file.
///
/// # Errors
///
/// Returns why they could not be made.
fn shop() -> io::Result<(TempDir, SavesFolder, PathBuf)> {
    let folder = tempfile::tempdir()?;
    let shop = folder.path().join("Shop");
    let path = shop.join("App").join("notes.txt");
    fs::create_dir_all(shop.join("App"))?;
    fs::write(&path, "old")?;
    Ok((folder, SavesFolder::new(&shop, &shop.join(".rt").join("saves")), path))
}

/// Returns the recoveries in `saves`.
fn recoveries(saves: Vec<RecoveredSave>) -> Vec<SaveRecovery> {
    saves.into_iter().map(|save| save.recovery).collect()
}

/// Covers FILECMD-044: without a solution the nearest folder for saves above the file is looked into, for this file only.
#[test]
fn of_file_when_saves_are_in_both_places_should_finish_those_of_the_file_only() {
    for is_missing in [false, true] {
        // Arrange
        let (_folder, saves, path) = shop().expect("the files can be written");
        let other = path.with_file_name("other.txt");
        let step = if is_missing { SaveStep::NameMissing } else { SaveStep::MarkedComplete };
        drop(start_whole_file_through(&saves, &path, b"new", step).expect("the save starts"));
        drop(start_whole_file_through(&saves, &other, b"new", SaveStep::MarkedComplete).expect("the save starts"));

        // Act
        let recovered = RecoveredSave::of_file(&path);

        // Assert
        assert_eq!(recoveries(recovered), [SaveRecovery::Finished], "missing: {is_missing}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new"), "missing: {is_missing}");
        assert!(!other.exists(), "missing: {is_missing}");
        assert_eq!(fs::read_dir(saves.path()).map(Iterator::count).ok(), Some(1), "missing: {is_missing}");
    }
}

/// Covers FILECMD-042: the newest save is the one that counts, and an older one is for the user to decide.
#[test]
fn of_file_when_there_are_several_saves_should_begin_with_the_newest() {
    // Arrange
    let (_folder, saves, path) = shop().expect("the files can be written");
    let older = start_whole_file(&path, b"older", SaveStep::MarkedComplete).map(|held| held.temporary_path().to_path_buf()).expect("the save starts");
    let newer = start_whole_file_through(&saves, &path, b"newer", SaveStep::MarkedComplete).map(|held| held.temporary_path().to_path_buf());
    let hour_ago = fs::metadata(&older).and_then(|metadata| metadata.modified()).expect("the file is there") - Duration::from_secs(3600);
    File::options().write(true).open(&older).and_then(|file| file.set_modified(hour_ago)).expect("the time can be changed");

    // Act
    let recovered = RecoveredSave::of_file(&path);

    // Assert
    assert!(
        matches!(recovered.as_slice(), [first, second] if first.recovery == SaveRecovery::Finished && matches!(second.recovery, SaveRecovery::Changed(_))),
        "{recovered:?}"
    );
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("newer"));
    assert!(older.exists() && newer.is_ok_and(|temporary| !temporary.exists()));
}

/// Covers FILECMD-042: a save that is running is left alone. The file is there, so nobody has to wait.
#[test]
fn of_file_when_a_save_is_running_should_not_tell_it() {
    // Arrange
    let (_folder, saves, path) = shop().expect("the files can be written");
    let held = start_whole_file_through(&saves, &path, b"new", SaveStep::Written).expect("the save starts");

    // Act
    let recovered = RecoveredSave::of_file(&path);

    // Assert
    assert_eq!(recovered, []);
    assert!(held.temporary_path().exists());
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("old"));
}

#[test]
fn of_file_when_nothing_was_cut_off_should_return_nothing() {
    // Arrange
    let (_folder, _, path) = shop().expect("the files can be written");
    for asked in [path.as_path(), &path.join("missing").join("notes.txt"), Path::new("")] {
        // Act
        let recovered = RecoveredSave::of_file(asked);

        // Assert
        assert_eq!(recovered, [], "case: {}", asked.display());
    }
}
