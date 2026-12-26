//! Unit tests for [`AdditionProblem`] and [`CreationProblem`].

use rustide_user_interface::SaveProblem;
use rustide_workspace::ProjectAdditionError;

use crate::{
    error::{AdditionProblem, CreationProblem},
    stop_signal::StopReason,
};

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

/// Covers NEWPROJ-094 and NEWPROJ-096: what was given up stays given up, and every other reason keeps its text.
#[test]
fn from_when_a_step_of_a_creation_ends_should_tell_giving_up_from_failing() {
    // Arrange
    let text = || "the reason".to_owned();
    let failed = || CreationProblem::failed("the reason");

    // Act
    let of_the_solution_file = [AdditionProblem::from(SaveProblem::Cancelled(text())), AdditionProblem::from(SaveProblem::Failed(text()))];
    let of_a_stop = [StopReason::Cancelled, StopReason::Refused(text())].map(CreationProblem::from);
    let of_an_addition = [AdditionProblem::Cancelled(text()), AdditionProblem::Refused(text()), AdditionProblem::Failed(text())].map(CreationProblem::from);

    // Assert
    assert_eq!(of_the_solution_file, [AdditionProblem::Cancelled(text()), AdditionProblem::Failed(text())]);
    assert_eq!(of_a_stop, [CreationProblem::Cancelled, failed()]);
    assert_eq!(of_an_addition, [CreationProblem::Cancelled, failed(), failed()]);
}
