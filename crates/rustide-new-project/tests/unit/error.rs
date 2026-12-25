//! Unit tests for [`AdditionProblem`].

use rustide_workspace::ProjectAdditionError;

use crate::error::AdditionProblem;

/// Covers NEWPROJ-051 and NEWPROJ-065: only what another project would not have lets a person choose again. The text stays as it is.
#[test]
fn from_when_the_text_of_the_solution_refuses_a_project_should_say_whether_another_one_would_help() {
    let name = || "App".to_owned();
    let cases = [
        (ProjectAdditionError::AlreadyThere { name: name() }, true),
        (ProjectAdditionError::SameName { name: name() }, true),
        (ProjectAdditionError::UnknownKind { file: name() }, true),
        (ProjectAdditionError::UnwritablePath { file: name() }, true),
        (ProjectAdditionError::NoSuchFolder { folder: name() }, false),
        (ProjectAdditionError::Unusable { reason: name() }, false),
    ];
    for (error, would_another_help) in cases {
        // Arrange
        let text = error.to_string();

        // Act
        let problem = AdditionProblem::from(error);

        // Assert
        assert_eq!(problem.to_string(), text);
        assert_eq!(matches!(problem, AdditionProblem::Refused(_)), would_another_help, "case: {text}");
    }
}
