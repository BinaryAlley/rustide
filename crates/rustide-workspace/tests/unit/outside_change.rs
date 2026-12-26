//! Unit tests for [`OutsideChange`].

use std::fs;

use crate::{ChangedFiles, OutsideChange, SolutionFile, SolutionSession, WorkspaceError, fixtures::SampleSolutionFolder};

/// Covers OUTSIDE-073: the solution file is read again when it was changed, and only then.
#[test]
fn find_when_the_solution_file_is_named_should_say_what_it_says_now() {
    let project = "<Project Path=\"Sample.Listing/Sample.Listing.csproj\" />";
    for (case, is_named, replacement, is_changed) in
        [("it changed", true, "", true), ("it says the same", true, project, false), ("it was not named", false, "", false)]
    {
        // Arrange
        let folder = SampleSolutionFolder::new(0).expect("the files can be written");
        let path = folder.path("SampleSolution.slnx");
        let session = SolutionSession::new(SolutionFile::read(&path).expect("the solution file can be read"));
        let text = fs::read_to_string(&path).expect("the solution file can be read");
        fs::write(&path, text.replace(project, replacement)).expect("the solution file can be written");
        let named = if is_named { path } else { folder.path("readme.md") };
        let files = ChangedFiles::new([named], []);

        // Act
        let change = OutsideChange::find(&session, &files);

        // Assert
        let count = change.solution.map(|solution| solution.map_or(0, |read| read.project_paths().len()));
        assert_eq!(count, is_changed.then(|| session.solution().project_paths().len() - 1), "case: {case}");
        assert!(change.remade_projects.is_empty() && change.revisions.is_empty(), "case: {case}");
    }
}

/// Covers OUTSIDE-073 and OUTSIDE-074: a solution file that is broken or gone gives the reason.
#[test]
fn find_when_the_solution_file_cannot_be_read_should_say_why() {
    for text in [Some("<Solution><Folder"), None] {
        // Arrange
        let folder = SampleSolutionFolder::new(0).expect("the files can be written");
        let path = folder.path("SampleSolution.slnx");
        let session = SolutionSession::new(SolutionFile::read(&path).expect("the solution file can be read"));
        text.map_or_else(|| fs::remove_file(&path), |broken| fs::write(&path, broken)).expect("the solution file can be changed");

        // Act
        let change = OutsideChange::find(&session, &ChangedFiles::on_disk([path.as_path()]));

        // Assert
        let error = change.solution.map(|solution| solution.map(|_| ()));
        let is_expected = match text {
            Some(_) => matches!(error, Some(Err(WorkspaceError::SolutionFileInvalid { .. }))),
            None => matches!(error, Some(Err(WorkspaceError::SolutionFileUnreadable { .. }))),
        };
        assert!(is_expected, "{text:?}: {error:?}");
    }
}
