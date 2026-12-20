//! Unit tests for [`SaveFinisher`].

use std::{
    fs, iter,
    path::{Path, PathBuf},
};

use async_channel::Receiver;
use rustide_platform::{
    SaveRecovery,
    fixtures::{SaveStep, start_whole_file},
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
