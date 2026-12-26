//! Unit tests for [`check_project_message`]. How much each field can hold is tested with whole lines, in the integration tests.

use crate::{
    CreateProjectOutcome, CreateProjectResponse, CreationRefusal, HostReadyNotification, MessageFromHost, PROTOCOL_VERSION, ProjectMessageLimits,
    ProtocolError, RequestId, project_message_check::check_project_message,
};

/// Returns the answer to a creation that was refused for `reason`.
fn refused(reason: CreationRefusal) -> MessageFromHost {
    MessageFromHost::CreateProjectResponse(CreateProjectResponse { request_id: RequestId::new(3), outcome: CreateProjectOutcome::Refused { reason } })
}

#[test]
fn check_project_message_when_the_message_is_about_something_else_should_pass() {
    // Arrange
    let message = MessageFromHost::HostReadyNotification(HostReadyNotification { protocol_version: PROTOCOL_VERSION });

    // Act
    let result = check_project_message(&message);

    // Assert
    assert_eq!(result, Ok(()));
}

#[test]
fn check_project_message_when_a_field_is_too_long_should_name_it() {
    // Arrange
    let name = "é".repeat(ProjectMessageLimits::NAME_LENGTH + 1);

    // Act
    let result = check_project_message(&refused(CreationRefusal::MissingOption { name }));

    // Assert
    assert!(matches!(&result, Err(ProtocolError::InvalidMessage { reason }) if reason.contains("`name`")), "unexpected result: {result:?}");
}

#[test]
fn check_project_message_when_a_text_has_more_bytes_than_characters_should_count_characters() {
    // Arrange
    let name = "é".repeat(ProjectMessageLimits::NAME_LENGTH);

    // Act
    let result = check_project_message(&refused(CreationRefusal::MissingOption { name }));

    // Assert
    assert_eq!(result, Ok(()));
}
