//! Unit tests for [`SaveFinisher`].

use std::{
    fs::{self, File},
    iter,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use async_channel::Receiver;
use rustide_platform::{
    SaveRecovery, SavesFolder,
    fixtures::{SaveStep, start_whole_file, start_whole_file_through},
};

use crate::{SolutionLoadEvent, save_finisher::SaveFinisher};

/// Returns the files that were told so far, each with what became of its save.
fn told(events: &Receiver<SolutionLoadEvent>) -> Vec<(PathBuf, SaveRecovery)> {
    let saves = iter::from_fn(|| events.try_recv().ok()).filter_map(|event| {
        let SolutionLoadEvent::SaveRecovered { target, recovery, .. } = event else { return None };
        Some((target, recovery))
    });
    saves.collect()
}

/// Cuts the save of "new" to the file at `path` off after `step`.
fn cut_off(path: &Path, step: SaveStep) {
    drop(start_whole_file(path, b"new", step).expect("the save starts"));
}

/// The folder of the solution is looked into before the solution is read and again in the end.
#[test]
fn finish_the_rest_when_a_save_was_told_before_should_not_tell_it_again() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (solution, deep) = (folder.path().join("Shop.slnx"), folder.path().join("App").join("notes.txt"));
    fs::create_dir_all(folder.path().join("App")).expect("the folder can be created");
    cut_off(&solution, SaveStep::PartlyWritten);
    cut_off(&deep, SaveStep::Written);
    let (sender, events) = async_channel::unbounded();
    let mut finisher = SaveFinisher::new(&sender);
    finisher.finish_before_reading(&solution);
    let before = told(&events);

    // Act
    finisher.finish_the_rest(vec![folder.path().to_path_buf(), folder.path().join("missing")]);

    // Assert
    assert_eq!(before, [(solution, SaveRecovery::Incomplete)]);
    assert_eq!(told(&events), [(deep, SaveRecovery::Finished)]);
}

#[test]
fn finish_missing_when_a_project_is_there_should_not_look_for_its_saves() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (there, missing) = (folder.path().join("There.csproj"), folder.path().join("Missing.csproj"));
    fs::write(&there, "old").expect("the file can be written");
    cut_off(&there, SaveStep::Written);
    cut_off(&missing, SaveStep::Written);
    let (sender, events) = async_channel::unbounded();

    // Act
    SaveFinisher::new(&sender).finish_missing(&[there, missing.clone()]);

    // Assert
    assert_eq!(told(&events), [(missing, SaveRecovery::Finished)]);
}

/// Closing the solution ends the search.
#[test]
fn finish_the_rest_when_nobody_listens_should_leave_everything() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("notes.txt");
    cut_off(&path, SaveStep::Written);
    let (sender, events) = async_channel::unbounded();
    drop(events);

    // Act
    SaveFinisher::new(&sender).finish_the_rest(vec![folder.path().to_path_buf()]);

    // Assert
    assert!(!path.exists());
}

/// Covers FILECMD-042: of several saves of one file the newest is finished first, also when their temporary files are in different places.
#[test]
fn finish_before_reading_when_the_newest_save_is_beside_the_file_should_finish_that_one_first() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let solution = folder.path().join("Shop.slnx");
    fs::write(&solution, "old").expect("the file can be written");
    let saves = SavesFolder::new(folder.path(), &folder.path().join(".rt").join("saves"));
    let older = start_whole_file_through(&saves, &solution, b"older", SaveStep::MarkedComplete).expect("the save starts");
    let an_hour_ago = SystemTime::now() - Duration::from_hours(1);
    let older_file = File::options().write(true).open(older.temporary_path()).expect("the file can be opened");
    older_file.set_modified(an_hour_ago).expect("the time can be set");
    drop((older_file, older));
    cut_off(&solution, SaveStep::MarkedComplete);
    let (sender, events) = async_channel::unbounded();

    // Act
    SaveFinisher::new(&sender).finish_before_reading(&solution);

    // Assert
    assert_eq!(fs::read_to_string(&solution).ok().as_deref(), Some("new"));
    assert_eq!(told(&events).len(), 2);
}
