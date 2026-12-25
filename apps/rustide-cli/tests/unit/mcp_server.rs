//! Unit tests for [`McpServer`].

use rustide_automation::{AgentAccessDescription, AutomationRequest, AutomationResponse, CommandDescription, StateDescription, fixtures::FakeAutomationClient};
use serde_json::{Value, json};

use crate::{McpServerError, fixtures::FakeBrokenStream, mcp_server::McpServer};

#[test]
fn answer_line_when_initialize_asks_for_a_supported_version_should_answer_with_that_version() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);
    let cases = ["2025-06-18", "2025-03-26"];

    for requested_version in cases {
        let line = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": requested_version, "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });

        // Act
        let answer = server.answer_line(line.to_string().as_bytes()).expect("a request gets an answer");

        // Assert
        assert_eq!(answer["result"]["protocolVersion"], requested_version, "case: {requested_version}");
    }
}

#[test]
fn answer_line_when_initialize_asks_for_an_unsupported_version_should_answer_with_the_latest_supported_version() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);
    let line = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05", "capabilities": {} } });

    // Act
    let answer = server.answer_line(line.to_string().as_bytes()).expect("a request gets an answer");

    // Assert
    assert_eq!(answer["result"]["protocolVersion"], "2025-06-18");
}

#[test]
fn answer_line_when_initialize_succeeds_should_describe_the_server_and_its_tools_capability() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);
    let line = json!({ "jsonrpc": "2.0", "id": "first", "method": "initialize", "params": { "protocolVersion": "2025-06-18" } });

    // Act
    let answer = server.answer_line(line.to_string().as_bytes()).expect("a request gets an answer");

    // Assert
    assert_eq!(answer["jsonrpc"], "2.0");
    assert_eq!(answer["id"], "first");
    assert_eq!(answer["result"]["capabilities"], json!({ "tools": { "listChanged": false } }));
    assert_eq!(answer["result"]["serverInfo"], json!({ "name": "rustide", "version": env!("CARGO_PKG_VERSION") }));
    assert!(answer["result"]["instructions"].as_str().is_some_and(|instructions| !instructions.is_empty()), "unexpected answer: {answer}");
    assert_eq!(client.requests(), Vec::<AutomationRequest>::new());
}

#[test]
fn answer_line_when_initialize_has_no_protocol_version_should_answer_invalid_params() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);
    let cases = [
        ("missing", json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} })),
        ("no params", json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" })),
        ("not a string", json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": 20_250_618 } })),
    ];

    for (case, line) in cases {
        // Act
        let answer = server.answer_line(line.to_string().as_bytes()).expect("a request gets an answer");

        // Assert
        assert_eq!(answer["error"]["code"], -32_602, "case: {case}");
        assert_eq!(answer["id"], 1, "case: {case}");
    }
}

#[test]
fn answer_line_when_ping_arrives_should_answer_an_empty_result() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);

    // Act
    let answer = server.answer_line(br#"{"jsonrpc":"2.0","id":"123","method":"ping"}"#);

    // Assert
    assert_eq!(answer, Some(json!({ "jsonrpc": "2.0", "id": "123", "result": {} })));
}

#[test]
fn answer_line_when_message_is_a_notification_should_not_answer() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);
    let cases = [
        ("initialized", r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
        ("cancelled", r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#),
        ("unknown", r#"{"jsonrpc":"2.0","method":"notifications/unknown"}"#),
        ("request method sent as a notification", r#"{"jsonrpc":"2.0","method":"tools/list"}"#),
    ];

    for (case, line) in cases {
        // Act
        let answer = server.answer_line(line.as_bytes());

        // Assert
        assert_eq!(answer, None, "case: {case}");
    }
    assert_eq!(client.requests(), Vec::<AutomationRequest>::new());
}

#[test]
fn answer_line_when_message_is_a_response_from_the_client_should_not_answer() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);
    let cases = [("result", r#"{"jsonrpc":"2.0","id":5,"result":{}}"#), ("error", r#"{"jsonrpc":"2.0","id":5,"error":{"code":-1,"message":"no"}}"#)];

    for (case, line) in cases {
        // Act
        let answer = server.answer_line(line.as_bytes());

        // Assert
        assert_eq!(answer, None, "case: {case}");
    }
}

#[test]
fn answer_line_when_line_is_blank_should_not_answer() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);

    // Act
    let answer = server.answer_line(b" \t ");

    // Assert
    assert_eq!(answer, None);
}

#[test]
fn answer_line_when_method_is_unknown_should_answer_method_not_found() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);

    // Act
    let answer = server.answer_line(br#"{"jsonrpc":"2.0","id":7,"method":"resources/list"}"#).expect("a request gets an answer");

    // Assert
    assert_eq!(answer["error"]["code"], -32_601);
    assert_eq!(answer["id"], 7);
    assert!(answer.get("result").is_none(), "an answer must not hold both a result and an error: {answer}");
}

#[test]
fn answer_line_when_line_is_not_json_should_answer_parse_error_with_a_null_id() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);
    let cases: [(&str, &[u8]); 4] = [
        ("truncated", br#"{"jsonrpc":"2.0","id":1,"#),
        ("not JSON", b"hello"),
        ("invalid UTF-8", b"{\"id\":\"\xFF\"}"),
        ("trailing text", br#"{"jsonrpc":"2.0"} x"#),
    ];

    for (case, line) in cases {
        // Act
        let answer = server.answer_line(line).expect("an unparseable line gets an answer");

        // Assert
        assert_eq!(answer["error"]["code"], -32_700, "case: {case}");
        assert_eq!(answer["id"], Value::Null, "case: {case}");
    }
}

#[test]
fn answer_line_when_request_is_invalid_should_answer_invalid_request() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);
    let cases = [
        ("not an object", json!(42), Value::Null),
        ("wrong version", json!({ "jsonrpc": "1.0", "id": 1, "method": "ping" }), json!(1)),
        ("no version", json!({ "id": 1, "method": "ping" }), json!(1)),
        ("method is not a string", json!({ "jsonrpc": "2.0", "id": 1, "method": 5 }), json!(1)),
        ("no method", json!({ "jsonrpc": "2.0", "id": 1 }), json!(1)),
        ("null id", json!({ "jsonrpc": "2.0", "id": null, "method": "ping" }), Value::Null),
        ("fractional id", json!({ "jsonrpc": "2.0", "id": 1.5, "method": "ping" }), Value::Null),
        ("object id", json!({ "jsonrpc": "2.0", "id": {}, "method": "ping" }), Value::Null),
        ("boolean id", json!({ "jsonrpc": "2.0", "id": true, "method": "ping" }), Value::Null),
        ("empty batch", json!([]), Value::Null),
    ];

    for (case, line, expected_id) in cases {
        // Act
        let answer = server.answer_line(line.to_string().as_bytes()).expect("an invalid request gets an answer");

        // Assert
        assert_eq!(answer["error"]["code"], -32_600, "case: {case}");
        assert_eq!(answer["id"], expected_id, "case: {case}");
    }
}

#[test]
fn answer_line_when_params_is_not_an_object_should_answer_invalid_params() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);
    let cases = [("array", json!([1])), ("string", json!("text")), ("null", Value::Null)];

    for (case, params) in cases {
        let line = json!({ "jsonrpc": "2.0", "id": 3, "method": "ping", "params": params });

        // Act
        let answer = server.answer_line(line.to_string().as_bytes()).expect("a request gets an answer");

        // Assert
        assert_eq!(answer["error"]["code"], -32_602, "case: {case}");
    }
}

#[test]
fn answer_line_when_batch_holds_requests_and_notifications_should_answer_only_the_requests() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);
    let line = json!([
        { "jsonrpc": "2.0", "id": 1, "method": "ping" },
        { "jsonrpc": "2.0", "method": "notifications/initialized" },
        { "jsonrpc": "2.0", "id": 2, "method": "unknown" },
    ]);

    // Act
    let answer = server.answer_line(line.to_string().as_bytes()).expect("a batch with requests gets an answer");

    // Assert
    assert_eq!(answer[0], json!({ "jsonrpc": "2.0", "id": 1, "result": {} }));
    assert_eq!(answer[1]["error"]["code"], -32_601);
    assert_eq!(answer.as_array().map(Vec::len), Some(2));
}

#[test]
fn answer_line_when_batch_holds_only_notifications_should_not_answer() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);

    // Act
    let answer = server.answer_line(br#"[{"jsonrpc":"2.0","method":"notifications/initialized"}]"#);

    // Assert
    assert_eq!(answer, None);
}

#[test]
fn answer_line_when_tools_list_succeeds_should_list_every_generated_tool() {
    // Arrange
    let client = FakeAutomationClient::default();
    client.push_response(Ok(AutomationResponse::Commands {
        commands: vec![CommandDescription {
            id: "file.exit".to_owned(),
            label: "Exit".to_owned(),
            shortcut: None,
            is_implemented: true,
            parameters: Vec::new(),
            agent_access: AgentAccessDescription::Harmless,
            result_note: None,
        }],
    }));
    client.push_response(Ok(AutomationResponse::States {
        states: vec![StateDescription { id: "workspace.solution".to_owned(), description: "The open solution.".to_owned(), is_long: false }],
    }));
    let server = McpServer::new(&client, &[]);

    // Act
    let answer = server.answer_line(br#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).expect("a request gets an answer");

    // Assert
    assert_eq!(answer["result"]["tools"][0]["name"], "command_file_exit");
    assert_eq!(answer["result"]["tools"][1]["name"], "state_workspace_solution");
    assert!(answer["result"].get("nextCursor").is_none(), "every tool fits on one page: {answer}");
    assert_eq!(client.requests(), [AutomationRequest::ListCommands, AutomationRequest::ListStates]);
}

#[test]
fn answer_line_when_tools_list_has_a_cursor_should_answer_invalid_params() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);

    // Act
    let answer = server.answer_line(br#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"cursor":"page-2"}}"#).expect("a request gets an answer");

    // Assert
    assert_eq!(answer["error"]["code"], -32_602);
    assert_eq!(client.requests(), Vec::<AutomationRequest>::new());
}

#[test]
fn answer_line_when_rustide_cannot_be_reached_for_tools_list_should_answer_internal_error() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);

    // Act
    let answer = server.answer_line(br#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).expect("a request gets an answer");

    // Assert
    assert_eq!(answer["error"]["code"], -32_603);
}

#[test]
fn answer_line_when_tools_call_reads_a_state_should_answer_the_tool_result() {
    // Arrange
    let client = FakeAutomationClient::default();
    client.push_response(Ok(AutomationResponse::State { state: "workspace.solution".to_owned(), value: Value::Null }));
    let server = McpServer::new(&client, &[]);

    // Act
    let answer = server
        .answer_line(br#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"state_workspace_solution","arguments":{}}}"#)
        .expect("a request gets an answer");

    // Assert
    assert_eq!(answer["result"], json!({ "content": [{ "type": "text", "text": "null" }], "isError": false }));
}

#[test]
fn answer_line_when_tools_call_params_are_malformed_should_answer_invalid_params() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);
    let cases = [
        ("no name", json!({})),
        ("name is not a string", json!({ "name": 5 })),
        ("arguments are not an object", json!({ "name": "state_workspace_solution", "arguments": ["a"] })),
        ("unknown tool", json!({ "name": "get_weather" })),
    ];

    for (case, params) in cases {
        let line = json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": params });

        // Act
        let answer = server.answer_line(line.to_string().as_bytes()).expect("a request gets an answer");

        // Assert
        assert_eq!(answer["error"]["code"], -32_602, "case: {case}");
    }
    assert_eq!(client.requests(), Vec::<AutomationRequest>::new());
}

#[test]
fn serve_when_output_fails_should_stop_with_write_failed() {
    // Arrange
    let client = FakeAutomationClient::default();
    let server = McpServer::new(&client, &[]);

    // Act
    let result = server.serve(&br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#[..], FakeBrokenStream);

    // Assert
    assert!(matches!(result, Err(McpServerError::WriteFailed { .. })), "unexpected result: {result:?}");
}
