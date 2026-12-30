//! Unit tests for [`read_run`] with files that a collector says it has left and that are not its own (COVERAGE-015).

use std::{fs, path::PathBuf, time::SystemTime};

use rustide_workspace::fixtures::SolutionOnDisk;

use crate::{
    coverage_scope::CoverageScope,
    results_file::read_results_file,
    run_reading::{read_run, tests::collected},
};

/// The most bytes of a results file that is read, as COVERAGE-015 says.
const LARGEST_FILE: u64 = 512 * 1024 * 1024;

/// Covers COVERAGE-015: a file that lies outside of the folder for the results is not read, however its path is written, and that is said.
#[test]
fn read_run_when_a_path_leads_out_of_the_folder_should_not_read_the_file() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("run/files/0-0-coverage.json", "{}");
    files.write("run/files-of-others/coverage.json", "{}");
    files.write("mine/coverage.json", "{}");
    files.link_folder("run/files/link", "mine");
    let results = files.path("run/files");
    let cases: [(&str, PathBuf); 6] = [
        ("through the parent folder", files.path("run/files/../../mine/coverage.json")),
        ("through the parent folder of a folder that is not there", files.path("run/files/missing/../../../mine/coverage.json")),
        ("in a folder whose name begins the same", files.path("run/files-of-others/coverage.json")),
        ("through a link", files.path("run/files/link/coverage.json")),
        ("relative", PathBuf::from("0-0-coverage.json")),
        ("the folder itself", results.clone()),
    ];

    for (case, path) in cases {
        // Act
        let read = read_run(&[collected(&[&path])], &results, &CoverageScope::default(), SystemTime::now());

        // Assert
        assert!(read.results.is_none(), "case: {case}");
        assert!(!read.problems.is_empty(), "case: {case}");
    }
}

/// Covers COVERAGE-003, COVERAGE-015: very many files that are not there give nothing, and that is said.
#[test]
fn read_run_when_no_file_is_there_should_say_so() {
    // Arrange
    let files = SolutionOnDisk::new();
    let results = files.path("run/files");
    let missing: Vec<PathBuf> = (0..500).map(|number| results.join(format!("{number}.json"))).collect();
    let paths: Vec<_> = missing.iter().map(PathBuf::as_path).collect();

    // Act
    let read = read_run(&[collected(&paths)], &results, &CoverageScope::default(), SystemTime::now());

    // Assert
    assert!(read.results.is_none());
    assert_ne!(read.problems, Vec::<String>::new());
}

/// Covers COVERAGE-015: a file of more than 512 MB is refused for its size, and not for what is in it.
#[test]
fn read_results_file_when_the_file_is_too_large_should_say_another_thing_than_for_a_damaged_one() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [damaged, too_large] = ["damaged.json", "too-large.json"].map(|name| files.write(name, "{}\0"));
    let file = fs::File::options().write(true).open(&too_large).expect("the file is there");
    file.set_len(LARGEST_FILE + 1).expect("there is space for the file");
    drop(file);
    let without_name = |path: &PathBuf| {
        let sentence = read_results_file(path, &|_| true).map(|_| ()).expect_err("neither of the files can be read");
        sentence.replace("too-large.json", "").replace("damaged.json", "")
    };

    // Act
    let sentences = [&damaged, &too_large].map(without_name);

    // Assert
    assert_ne!(sentences[0], sentences[1]);
}
