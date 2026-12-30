//! Unit tests for [`RunFolder`] and [`recover_runs`] beside another Rustide, and with folders and links that are not of a run (COVERAGE-011, COVERAGE-081).

use std::{fs, path::PathBuf};

use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::json;

use crate::{
    run_folder::{RunFolder, recover_runs},
    sample_assembly::sample_assembly,
};

/// The name that the collector writes into every assembly that it changes.
const MARK_OF_COLLECTOR: &[u8] = b"Coverlet.Core.Instrumentation.Tracker";

/// Returns the assembly `Shop` as it was built.
fn original() -> Vec<u8> {
    sample_assembly("Shop", b"the original")
}

/// Returns the same assembly after a collector has changed it.
fn changed() -> Vec<u8> {
    sample_assembly("Shop", MARK_OF_COLLECTOR)
}

/// Creates a run in `disk/runs` of `files` whose collector has changed `disk/bin/Shop.dll`, and returns it with the folder of its originals.
///
/// # Errors
///
/// Returns why the run could not be created.
fn run_with_a_changed_assembly(files: &SolutionOnDisk) -> Result<(RunFolder, PathBuf), String> {
    files.write("disk/coverlet/net8.0/coverlet.collector.dll", "");
    let assembly = files.write("disk/bin/Shop.dll", changed());
    let run = RunFolder::create(&files.path("disk/runs"))?;
    let collector = run.collector(Some(&files.path("disk/coverlet")), &["Shop".to_owned()])?;
    let kept = PathBuf::from(collector.kept_folder).join("0");
    let list = json!({ "files": [{ "path": assembly, "copy": "0.dll" }] }).to_string();
    fs::create_dir_all(&kept)
        .and_then(|()| fs::write(kept.join("0.dll"), original()))
        .and_then(|()| fs::write(kept.join("kept.json"), list))
        .map_err(|error| error.to_string())?;
    Ok((run, kept))
}

/// Covers COVERAGE-011: while the tests of one Rustide run, another one that starts neither puts its assemblies back nor takes its originals away. Once the
/// first one is gone, it does.
#[test]
fn recover_runs_when_another_rustide_measures_should_touch_nothing_of_its_run() {
    // Arrange
    let files = SolutionOnDisk::new();
    let (run, kept) = run_with_a_changed_assembly(&files).expect("the run is created");
    let built = || fs::read(files.path("disk/bin/Shop.dll")).unwrap_or_default();
    let own_run = RunFolder::create(&files.path("disk/runs")).expect("a second run has a folder of its own");

    // Act
    let during = recover_runs(&files.path("disk/runs"));
    let (built_during, is_kept) = (built(), kept.join("kept.json").exists() && kept.join("0.dll").exists());
    drop(run);
    let after = recover_runs(&files.path("disk/runs"));

    // Assert
    assert!(during.restored.is_empty() && during.failures.is_empty(), "{during:?}");
    assert_eq!((built_during, is_kept), (changed(), true));
    assert_eq!(after.restored, [files.path("disk/bin/Shop.dll")]);
    assert_eq!((built(), kept.exists()), (original(), false));
    drop(own_run);
}

/// Covers COVERAGE-011: what one run cannot put back stays for the next time and is said each time.
#[test]
fn recover_runs_when_a_list_is_damaged_should_keep_the_folder_and_say_so_each_time() {
    // Arrange
    let files = SolutionOnDisk::new();
    let (run, kept) = run_with_a_changed_assembly(&files).expect("the run is created");
    let whole = fs::read(kept.join("kept.json")).expect("the list is there");
    fs::write(kept.join("kept.json"), "{\"files\":[{").expect("the list is cut off");
    drop(run);

    // Act
    let failed = [recover_runs(&files.path("disk/runs")), recover_runs(&files.path("disk/runs"))];
    let is_kept = kept.join("0.dll").exists();
    fs::write(kept.join("kept.json"), whole).expect("the list is whole again");
    let repaired = recover_runs(&files.path("disk/runs"));

    // Assert
    assert!(is_kept && failed.iter().all(|outcome| outcome.restored.is_empty() && !outcome.failures.is_empty()), "{failed:?}");
    assert_eq!(repaired.restored, [files.path("disk/bin/Shop.dll")]);
    assert_eq!(fs::read(files.path("disk/bin/Shop.dll")).ok(), Some(original()));
}

/// Covers COVERAGE-011, COVERAGE-081: a link in the place of a run, in one, or in the place of the folder for all of them is never followed to delete
/// something.
#[test]
fn recover_runs_when_a_link_is_among_the_runs_should_delete_nothing_behind_it() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("disk/mine/photo.txt", "my photo");
    files.write("disk/mine/album/photo.txt", "my other photo");
    let before = files.everything_below("disk/mine");
    let run = RunFolder::create(&files.path("disk/runs")).expect("the run is created");
    let folder = run.results().parent().and_then(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    files.link_folder(&format!("disk/runs/{folder}/kept"), "disk/mine");
    files.link_folder("disk/runs/link", "disk/mine");
    files.link_folder("disk/linked-runs", "disk/mine");
    drop(run);

    // Act
    recover_runs(&files.path("disk/runs"));
    recover_runs(&files.path("disk/linked-runs"));

    // Assert
    assert!(files.everything_below("disk/mine") == before);
}

/// Covers COVERAGE-081: only what Rustide wrote itself is deleted, so files and folders that somebody else has put beside the runs stay.
#[test]
fn recover_runs_when_something_else_is_beside_the_runs_should_leave_it() {
    // Arrange
    let files = SolutionOnDisk::new();
    let mine = [files.write("disk/runs/photo.txt", "my photo"), files.write("disk/runs/album/photo.txt", "my other photo")];

    // Act
    recover_runs(&files.path("disk/runs"));

    // Assert
    assert_eq!(mine.each_ref().map(|path| path.exists()), [true, true]);
}

/// Covers COVERAGE-081, COVERAGE-082: deleting the folder of a run does not go through a link in it.
#[test]
fn delete_when_a_link_is_among_the_results_should_delete_nothing_behind_it() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("disk/mine/photo.txt", "my photo");
    let run = RunFolder::create(&files.path("disk/runs")).expect("the run is created");
    fs::create_dir_all(run.results()).expect("the folder for the results is created");
    let folder = run.results().parent().and_then(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    files.link_folder(&format!("disk/runs/{folder}/files/more"), "disk/mine");

    // Act
    run.delete();

    // Assert
    assert!(files.path("disk/mine/photo.txt").exists());
}
