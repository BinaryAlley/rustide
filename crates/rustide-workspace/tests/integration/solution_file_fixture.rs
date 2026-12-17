//! Integration tests for [`SolutionFileFixture`], which other crates' behavior tests rely on.

use rustide_testkit::Override;
use rustide_workspace::{
    SolutionEntry, SolutionFile,
    fixtures::{SolutionFileFixture, SolutionFileOverrides},
};

#[test]
fn create_when_called_should_write_a_solution_that_reads_back_the_same() {
    // Arrange
    let mut solution_fixture = SolutionFileFixture::default();

    // Act
    let solutions = solution_fixture.create_many(3);

    // Assert
    for solution in &solutions {
        assert_eq!(SolutionFile::read(solution.path()).ok().as_ref(), Some(solution));
        assert_ne!(solution.entries().len(), 0);
        assert_eq!(solution.project_paths().len(), 0);
    }
    assert_ne!(solutions.first().map(SolutionFile::path), solutions.get(1).map(SolutionFile::path));
}

#[test]
fn create_with_when_values_are_pinned_should_use_them() {
    // Arrange
    let mut solution_fixture = SolutionFileFixture::default();
    let overrides = SolutionFileOverrides {
        name: Override::Fixed("Sample".to_owned()),
        solution_folders: Override::Fixed(vec![("docs".to_owned(), vec!["readme.md".to_owned()])]),
    };

    // Act
    let solution = solution_fixture.create_with(overrides);

    // Assert
    assert_eq!(solution.name(), "Sample");
    assert_eq!(
        solution.entries(),
        [SolutionEntry::Folder { name: "docs".to_owned(), entries: vec![SolutionEntry::File { path: solution.folder().join("readme.md") }] }]
    );
    assert!(solution.folder().join("readme.md").is_file());
}
