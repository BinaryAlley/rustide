//! Unit tests for [`RunFolder`].

use std::fs;

use crate::run_folder::{HOTSPOTS_FILE, RESULTS_FILE, RunFolder, recover_runs};

mod run_folder_limits;

/// Covers COVERAGE-003: without a collector, or without an assembly to measure, the reason is told.
#[test]
fn collector_when_something_is_missing_should_say_what() {
    // Arrange
    let root = tempfile::tempdir().expect("there is a temporary folder");
    let run = RunFolder::create(&root.path().join("runs")).expect("the folder is created");
    let assemblies = ["Shop.Core".to_owned()];

    // Act
    let outcomes = [run.collector(None, &assemblies), run.collector(Some(root.path()), &assemblies), run.collector(Some(root.path()), &[])];

    // Assert
    assert!(outcomes.iter().all(Result::is_err));
}

/// Covers COVERAGE-060, COVERAGE-061: the collector measures the assemblies of the solution, the test projects among them, without generated code.
#[test]
fn collector_when_it_is_there_should_include_the_assemblies() {
    // Arrange
    let root = tempfile::tempdir().expect("there is a temporary folder");
    let assembly = root.path().join("net8.0/coverlet.collector.dll");
    fs::create_dir_all(root.path().join("net8.0")).and_then(|()| fs::write(&assembly, "")).expect("the collector is written");
    let run = RunFolder::create(&root.path().join("runs")).expect("the folder is created");

    // Act
    let collector = run.collector(Some(root.path()), &["Shop.Core".to_owned(), "Shop.Tests".to_owned()]).expect("the collector is there");

    // Assert
    let setting = |name: &str| collector.settings.iter().find(|setting| setting.name == name).map(|setting| setting.value.as_str());
    assert_eq!(setting("Include"), Some("[Shop.Core]*,[Shop.Tests]*"));
    assert_eq!((setting("IncludeTestAssembly"), setting("ExcludeByAttribute")), (Some("true"), Some("GeneratedCodeAttribute")));
    assert_eq!(collector.kept_assembly_names, ["Shop.Core", "Shop.Tests"]);
    assert_eq!(collector.dotnet_framework_assembly_path, None);
}

/// Covers COVERAGE-011: the folder of a run that goes on is left alone, and one that nobody holds any more is cleared away.
#[test]
fn recover_runs_when_a_run_goes_on_should_leave_its_folder_alone() {
    // Arrange
    let root = tempfile::tempdir().expect("there is a temporary folder");
    let run = RunFolder::create(root.path()).expect("the folder is created");
    fs::create_dir_all(run.results()).expect("the folder for the results is created");

    // Act
    recover_runs(root.path());
    let is_left_alone = run.results().exists();
    drop(run);
    recover_runs(root.path());

    // Assert
    assert!(is_left_alone);
    assert_eq!(fs::read_dir(root.path()).map(Iterator::count).ok(), Some(0));
}

/// Covers COVERAGE-081: a folder of a run in which somebody else has put something stays with that, without the files of Rustide, and so do folders that are
/// not of a run.
#[test]
fn recover_runs_when_something_else_is_in_the_folder_of_a_run_should_delete_only_what_is_its_own() {
    // Arrange
    let root = tempfile::tempdir().expect("there is a temporary folder");
    let run = RunFolder::create(root.path()).expect("the folder is created");
    let results = run.results();
    fs::create_dir_all(&results).expect("the folder for the results is created");
    let own = ["0-0-coverage.json", "12-3-coverage.json", RESULTS_FILE, HOTSPOTS_FILE].map(|name| results.join(name));
    let mine = ["photo.txt", "0-coverage.json", "one-0-coverage.json"].map(|name| results.join(name));
    for path in own.iter().chain(&mine) {
        fs::write(path, "{}").expect("the file is written");
    }
    let empty = root.path().join("my empty folder");
    fs::create_dir_all(&empty).expect("the folder is created");
    drop(run);

    // Act
    let outcome = recover_runs(root.path());

    // Assert
    assert!(outcome.failures.is_empty(), "{outcome:?}");
    assert!(own.iter().all(|path| !path.exists()));
    assert!(mine.iter().all(|path| path.exists()) && empty.exists());
    let left: Vec<_> = fs::read_dir(results.parent().expect("the results are in the folder of the run")).expect("the folder is there").collect();
    assert_eq!(left.len(), 1, "{left:?}");
}
