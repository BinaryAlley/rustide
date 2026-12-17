//! Integration tests for [`FakeAutomationClient`], which other crates' tests rely on.

use rustide_automation::{AutomationClient as _, AutomationError, AutomationRequest, AutomationResponse, fixtures::FakeAutomationClient};

#[test]
fn send_when_responses_are_prepared_should_give_them_in_order_and_then_fail() {
    // Arrange
    let client = FakeAutomationClient::default();
    client.push_response(Ok(AutomationResponse::Error { message: "first".to_owned() }));

    // Act
    let first = client.send(AutomationRequest::ListCommands);
    let second = client.send(AutomationRequest::ListStates);

    // Assert
    assert_eq!(first, Ok(AutomationResponse::Error { message: "first".to_owned() }));
    assert!(matches!(second, Err(AutomationError::Disconnected { .. })));
    assert_eq!(client.requests(), [AutomationRequest::ListCommands, AutomationRequest::ListStates]);
}
