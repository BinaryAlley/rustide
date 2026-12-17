//! Hostile-input tests for [`rustide_cli::serve_mcp`]: messages that no well-behaved MCP client sends.

use rustide_automation::{AutomationRequest, fixtures::FakeAutomationClient};
use rustide_cli::serve_mcp;
use serde_json::{Value, json};

#[test]
fn serve_mcp_when_a_line_is_longer_than_the_limit_should_answer_an_error_and_go_on_with_the_next_line() {
    // Arrange
    let client = FakeAutomationClient::default();
    let mut input = Vec::with_capacity(17 * 1024 * 1024);
    input.extend_from_slice(br#"{"jsonrpc":"2.0","id":1,"method":"ping","params":{"padding":""#);
    input.resize(17 * 1024 * 1024, b'x');
    input.extend_from_slice(b"\"}}\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n");
    let mut output = Vec::new();

    // Act
    let result = serve_mcp(input.as_slice(), &mut output, &client, &[]);

    // Assert
    assert!(matches!(result, Ok(())), "unexpected result: {result:?}");
    let answers: Vec<Value> =
        String::from_utf8(output).expect("answers are UTF-8").lines().map(|line| serde_json::from_str(line).expect("every answer is JSON")).collect();
    assert_eq!(answers.len(), 2);
    assert_eq!(answers[0]["error"]["code"], -32_600);
    assert_eq!(answers[0]["id"], Value::Null);
    assert_eq!(answers[1], json!({ "jsonrpc": "2.0", "id": 2, "result": {} }));
}

#[test]
fn serve_mcp_when_json_is_nested_a_thousand_levels_deep_should_answer_a_parse_error_and_go_on() {
    // Arrange
    let client = FakeAutomationClient::default();
    let input = format!("{}{}\n{}\n", "[".repeat(1_000), "]".repeat(1_000), r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#);
    let mut output = Vec::new();

    // Act
    let result = serve_mcp(input.as_bytes(), &mut output, &client, &[]);

    // Assert
    assert!(matches!(result, Ok(())), "unexpected result: {result:?}");
    let answers: Vec<Value> =
        String::from_utf8(output).expect("answers are UTF-8").lines().map(|line| serde_json::from_str(line).expect("every answer is JSON")).collect();
    assert_eq!(answers.len(), 2);
    assert_eq!(answers[0]["error"]["code"], -32_700);
    assert_eq!(answers[1]["id"], 2);
}

#[test]
fn serve_mcp_when_lines_are_garbage_should_answer_each_with_an_error_and_never_stop() {
    // Arrange
    let client = FakeAutomationClient::default();
    let mut input = Vec::new();
    input.extend_from_slice(b"\xFF\xFE\x00garbage\n");
    input.extend_from_slice(b"\0\0\0\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":\"\xF0\x9D\x84\x9E\",\"method\":\"\xC3\xA9\"}\r\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"id\":2,\"method\":\"ping\"}\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}");
    let mut output = Vec::new();

    // Act
    let result = serve_mcp(input.as_slice(), &mut output, &client, &[]);

    // Assert
    assert!(matches!(result, Ok(())), "unexpected result: {result:?}");
    let answers: Vec<Value> =
        String::from_utf8(output).expect("answers are UTF-8").lines().map(|line| serde_json::from_str(line).expect("every answer is JSON")).collect();
    assert_eq!(answers.len(), 5, "every line gets exactly one answer: {answers:?}");
    assert_eq!(answers[0]["error"]["code"], -32_700);
    assert_eq!(answers[1]["error"]["code"], -32_700);
    assert_eq!(answers[2]["error"]["code"], -32_601);
    assert_eq!(answers[2]["id"], "\u{1D11E}");
    assert_eq!(answers[4], json!({ "jsonrpc": "2.0", "id": 3, "result": {} }));
    assert_eq!(client.requests(), Vec::<AutomationRequest>::new());
}

#[test]
fn serve_mcp_when_tool_arguments_have_wrong_types_or_huge_values_should_answer_without_crashing() {
    // Arrange
    let client = FakeAutomationClient::default();
    let huge_value = "a".repeat(1024 * 1024);
    let input = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "command_file_open", "arguments": { "path": 42 } } }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "command_file_open", "arguments": "path" } }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": ["command_file_open"] } }),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": huge_value } }),
        json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "command_\u{0}" } }),
    ]
    .iter()
    .map(Value::to_string)
    .collect::<Vec<_>>()
    .join("\n");
    let mut output = Vec::new();

    // Act
    let result = serve_mcp(input.as_bytes(), &mut output, &client, &[]);

    // Assert
    assert!(matches!(result, Ok(())), "unexpected result: {result:?}");
    let answers: Vec<Value> =
        String::from_utf8(output).expect("answers are UTF-8").lines().map(|line| serde_json::from_str(line).expect("every answer is JSON")).collect();
    assert_eq!(answers.iter().map(|answer| answer["error"]["code"].clone()).collect::<Vec<_>>(), vec![json!(-32_602); 5]);
    assert_eq!(client.requests(), Vec::<AutomationRequest>::new(), "no hostile call may reach Rustide");
}

#[test]
fn serve_mcp_when_many_notifications_and_client_responses_arrive_should_write_nothing() {
    // Arrange
    let client = FakeAutomationClient::default();
    let input = [
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"x","reason":"no"}}"#,
        r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"command_file_exit"}}"#,
        r#"{"jsonrpc":"2.0","id":5,"result":{}}"#,
        "",
        "   ",
    ]
    .join("\n");
    let mut output = Vec::new();

    // Act
    let result = serve_mcp(input.as_bytes(), &mut output, &client, &[]);

    // Assert
    assert!(matches!(result, Ok(())), "unexpected result: {result:?}");
    assert_eq!(String::from_utf8_lossy(&output), "");
    assert_eq!(client.requests(), Vec::<AutomationRequest>::new());
}
