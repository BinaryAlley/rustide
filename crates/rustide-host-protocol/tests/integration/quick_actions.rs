//! Tests for the messages about the quick actions of a place (QUICKACT-022 to QUICKACT-024 in specs/editor/quick-actions.md), as lines of JSON: what is written
//! on the wire is the contract with the language host. The tests of the host have the same lines, in `MessageCodecQuickActionsTests.cs`.

use rustide_host_protocol::{
    FixAllScope, MessageToHost, ProtocolError, QuickAction, QuickActionDiagnostic, QuickActionKind, QuickActionListId, QuickActionNumber, QuickActionsOutcome,
    QuickActionsRequest, QuickActionsResponse, RequestId, Utf16Offset, decode_message_from_host, encode_message_line,
};
use serde_json::Value;

/// A well-formed request for the actions of a selection.
const ACTIONS_REQUEST: &str = r#"{"type":"quickActionsRequest","body":{"requestId":7,"path":"C:/Sample/Shelf.cs","version":4,"start":3,"end":9}}"#;

/// A well-formed answer with one action, which has everything that an action can have but children.
const LISTED_LINE: &str = concat!(
    r#"{"type":"quickActionsResponse","body":{"requestId":7,"outcome":{"kind":"listed","list":5,"actions":["#,
    r#"{"action":1,"title":"Add a type","group":2,"kind":"error","diagnostic":{"id":"CS0246","message":"no such type","start":3,"end":8},"#,
    r#""fixAllScopes":["document","project"],"children":[]}]}}}"#,
);

/// The one action of [`LISTED_LINE`].
const ACTION: &str = concat!(
    r#"{"action":1,"title":"Add a type","group":2,"kind":"error","diagnostic":{"id":"CS0246","message":"no such type","start":3,"end":8},"#,
    r#""fixAllScopes":["document","project"],"children":[]}"#,
);

/// The diagnostic of [`ACTION`].
const DIAGNOSTIC: &str = r#"{"id":"CS0246","message":"no such type","start":3,"end":8}"#;

/// The body of an answer with an action of every kind, children in three levels and every scope.
const EVERY_KIND_BODY: &str = concat!(
    r#"{"requestId":7,"outcome":{"kind":"listed","list":5,"actions":["#,
    r#"{"action":0,"title":"Add a type","group":0,"kind":"error","diagnostic":{"id":"CS0246","message":"no such type","start":3,"end":8},"fixAllScopes":[],"children":["#,
    r#"{"action":1,"title":"Here","group":0,"kind":"error","diagnostic":{"id":"CS0246","message":"no such type","start":3,"end":8},"fixAllScopes":[],"children":["#,
    r#"{"action":2,"title":"As a class","group":1,"kind":"error","diagnostic":{"id":"CS0246","message":"no such type","start":3,"end":8},"fixAllScopes":[],"children":[]}]}]},"#,
    r#"{"action":3,"title":"Remove 'late'","group":1,"kind":"warning","diagnostic":{"id":"CS0219","message":"never used","start":20,"end":20},"#,
    r#""fixAllScopes":["document","project","solution","containingMember","containingType"],"children":[]},"#,
    r#"{"action":4,"title":"é𝄞","group":2,"kind":"refactoring","diagnostic":null,"fixAllScopes":[],"children":[]},"#,
    r#"{"action":5,"title":"Remove what is not needed","group":3,"kind":"suggestion","diagnostic":{"id":"CS8019","message":"not needed","start":0,"end":4294967295},"#,
    r#""fixAllScopes":["solution"],"children":[]}]}}"#,
);

/// Covers QUICKACT-022: the request is written with these names, in this order.
#[test]
fn encode_message_line_when_message_is_a_quick_actions_request_should_produce_the_wire_format() {
    // Arrange
    let request = QuickActionsRequest {
        request_id: RequestId::new(7),
        path: "C:/Sample/Shelf.cs".to_owned(),
        version: 4,
        start: Utf16Offset::new(3),
        end: Utf16Offset::new(9),
    };

    // Act
    let line = encode_message_line(&MessageToHost::QuickActionsRequest(request));

    // Assert
    assert_eq!(line, Ok(format!("{ACTIONS_REQUEST}\n")));
}

/// Covers QUICKACT-022: the request is read as the frontend writes it, for a selection and for the place of a caret.
#[test]
fn message_to_host_when_line_is_a_quick_actions_request_should_keep_every_value() {
    // Arrange
    let cases = [
        ("a selection", ACTIONS_REQUEST),
        ("a caret", r#"{"type":"quickActionsRequest","body":{"requestId":7,"path":"C:/Sample/Shelf.cs","version":4,"start":0,"end":0}}"#),
        (
            "an end before the start, which the host answers",
            r#"{"type":"quickActionsRequest","body":{"requestId":7,"path":"p","version":4,"start":9,"end":3}}"#,
        ),
        (
            "the largest values",
            r#"{"type":"quickActionsRequest","body":{"requestId":18446744073709551615,"path":"é𝄞","version":18446744073709551615,"start":4294967295,"end":4294967295}}"#,
        ),
    ];

    for (case, line) in cases {
        // Act
        let decoded = serde_json::from_str::<MessageToHost>(line);

        // Assert
        let written = decoded.and_then(|message| serde_json::to_value(&message)).map_err(|error| error.to_string());
        let sent: Value = serde_json::from_str(line).expect("the line is JSON");
        assert_eq!(written, Ok(sent), "case: {case}");
    }
}

/// Covers QUICKACT-022: a request that leaves something out or says more than the protocol defines is not a request.
#[test]
fn message_to_host_when_a_quick_actions_request_is_malformed_should_be_refused() {
    // Arrange
    let cases = [
        ("no request number", r#""requestId":7,"#, ""),
        ("no path", r#""path":"C:/Sample/Shelf.cs","#, ""),
        ("a path that is null", r#""C:/Sample/Shelf.cs""#, "null"),
        ("no version", r#""version":4,"#, ""),
        ("a negative version", r#""version":4"#, r#""version":-4"#),
        ("a version past 64 bits", r#""version":4"#, r#""version":18446744073709551616"#),
        ("a version that is text", r#""version":4"#, r#""version":"4""#),
        ("no start", r#""start":3,"#, ""),
        ("no end", r#","end":9"#, ""),
        ("an end that is null", r#""end":9"#, r#""end":null"#),
        ("a negative start", r#""start":3"#, r#""start":-3"#),
        ("a start past 32 bits", r#""start":3"#, r#""start":4294967296"#),
        ("an end past 32 bits", r#""end":9"#, r#""end":4294967296"#),
        ("a start that is not whole", r#""start":3"#, r#""start":3.5"#),
        ("a line, which the host finds itself", r#""end":9"#, r#""end":9,"line":1"#),
        ("a type in other letters", "quickActionsRequest", "QuickActionsRequest"),
    ];

    for (case, from, to) in cases {
        let line = ACTIONS_REQUEST.replacen(from, to, 1);

        // Act
        let unchanged = serde_json::from_str::<MessageToHost>(ACTIONS_REQUEST);
        let result = serde_json::from_str::<MessageToHost>(&line);

        // Assert
        assert_ne!(line, ACTIONS_REQUEST, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line is not read before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(result.is_err(), "case: {case}: the line was read");
    }
}

/// Covers QUICKACT-023: a list with an action of every kind is written with these names, in this order.
#[test]
fn encode_message_line_when_a_quick_actions_response_has_every_kind_of_action_should_produce_the_wire_format() {
    // Arrange
    let missing_type =
        QuickActionDiagnostic { id: "CS0246".to_owned(), message: "no such type".to_owned(), start: Utf16Offset::new(3), end: Utf16Offset::new(8) };
    let as_a_class = QuickAction {
        action: QuickActionNumber::new(2),
        title: "As a class".to_owned(),
        group: 1,
        kind: QuickActionKind::Error,
        diagnostic: Some(missing_type),
        fix_all_scopes: Vec::new(),
        children: Vec::new(),
    };
    let here = QuickAction { action: QuickActionNumber::new(1), title: "Here".to_owned(), group: 0, children: vec![as_a_class.clone()], ..as_a_class };
    let add_a_type = QuickAction { action: QuickActionNumber::new(0), title: "Add a type".to_owned(), children: vec![here.clone()], ..here };
    let remove = QuickAction {
        action: QuickActionNumber::new(3),
        title: "Remove 'late'".to_owned(),
        group: 1,
        kind: QuickActionKind::Warning,
        diagnostic: Some(QuickActionDiagnostic {
            id: "CS0219".to_owned(),
            message: "never used".to_owned(),
            start: Utf16Offset::new(20),
            end: Utf16Offset::new(20),
        }),
        fix_all_scopes: vec![FixAllScope::Document, FixAllScope::Project, FixAllScope::Solution, FixAllScope::ContainingMember, FixAllScope::ContainingType],
        children: Vec::new(),
    };
    let refactoring = QuickAction {
        action: QuickActionNumber::new(4),
        title: "é𝄞".to_owned(),
        group: 2,
        kind: QuickActionKind::Refactoring,
        diagnostic: None,
        fix_all_scopes: Vec::new(),
        children: Vec::new(),
    };
    let suggestion = QuickAction {
        action: QuickActionNumber::new(5),
        title: "Remove what is not needed".to_owned(),
        group: 3,
        kind: QuickActionKind::Suggestion,
        diagnostic: Some(QuickActionDiagnostic {
            id: "CS8019".to_owned(),
            message: "not needed".to_owned(),
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(u32::MAX),
        }),
        fix_all_scopes: vec![FixAllScope::Solution],
        children: Vec::new(),
    };
    let outcome = QuickActionsOutcome::Listed { list: QuickActionListId::new(5), actions: vec![add_a_type, remove, refactoring, suggestion] };
    let response = QuickActionsResponse { request_id: RequestId::new(7), outcome };

    // Act
    let line = encode_message_line(&response);

    // Assert
    assert_eq!(line, Ok(format!("{EVERY_KIND_BODY}\n")));
}

/// Covers QUICKACT-023: an empty list and every other ending are written with these names, in this order.
#[test]
fn encode_message_line_when_a_quick_actions_response_has_no_action_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (
            "nothing",
            QuickActionsOutcome::Listed { list: QuickActionListId::new(u64::MAX), actions: Vec::new() },
            r#"{"requestId":7,"outcome":{"kind":"listed","list":18446744073709551615,"actions":[]}}"#,
        ),
        ("cancelled", QuickActionsOutcome::Cancelled {}, r#"{"requestId":7,"outcome":{"kind":"cancelled"}}"#),
        ("failed", QuickActionsOutcome::Failed { message: "é𝄞".to_owned() }, r#"{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞"}}"#),
    ];

    for (case, outcome, body) in cases {
        let response = QuickActionsResponse { request_id: RequestId::new(7), outcome };

        // Act
        let line = encode_message_line(&response);

        // Assert
        assert_eq!(line, Ok(format!("{body}\n")), "case: {case}");
    }
}

/// Covers QUICKACT-023: every kind, scope and ending is read, and written again with the same fields and values.
#[test]
fn decode_message_from_host_when_line_is_a_quick_actions_response_should_keep_every_value() {
    // Arrange
    let cases = [
        ("every kind, children in three levels and every scope", format!(r#"{{"type":"quickActionsResponse","body":{EVERY_KIND_BODY}}}"#)),
        ("nothing", LISTED_LINE.replace(ACTION, "")),
        ("no diagnostic", LISTED_LINE.replace(DIAGNOSTIC, "null").replace(r#""kind":"error""#, r#""kind":"refactoring""#)),
        ("the largest numbers", LISTED_LINE.replace(r#""list":5"#, r#""list":18446744073709551615"#).replace(r#""action":1,"#, r#""action":4294967295,"#)),
        (
            "the largest group and place",
            LISTED_LINE.replace(r#""group":2"#, r#""group":4294967295"#).replace(r#""start":3,"end":8"#, r#""start":4294967295,"end":4294967295"#),
        ),
        ("a title of several lines and characters", LISTED_LINE.replace("Add a type", r"é𝄞\r\n\t\u0000")),
        ("texts as long as they may be", LISTED_LINE.replace("Add a type", &"t".repeat(1_000)).replace("no such type", &"m".repeat(10_000))),
        ("cancelled", r#"{"type":"quickActionsResponse","body":{"requestId":18446744073709551615,"outcome":{"kind":"cancelled"}}}"#.to_owned()),
        ("failed", r#"{"type":"quickActionsResponse","body":{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞\u0000"}}}"#.to_owned()),
    ];

    for (case, line) in cases {
        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        let written = decoded.map_err(|error| error.to_string()).and_then(|message| serde_json::to_value(&message).map_err(|error| error.to_string()));
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert_eq!(written, Ok(sent), "case: {case}");
    }
}

/// Covers QUICKACT-023: an answer with an action that is not one of this version is refused whole. Each case is the well-formed line with one thing changed, so
/// that nothing but the change can be what is refused.
#[test]
fn decode_message_from_host_when_a_quick_action_is_malformed_should_return_invalid_message() {
    // Arrange
    let opened_action = ACTION.strip_suffix("]}").expect("an action ends with its children");
    let deep_children = format!(r#""children":[{}{}]"#, opened_action.repeat(1_000), "]}".repeat(1_000));
    let cases = [
        ("a kind the protocol does not define", r#""kind":"error""#, r#""kind":"message""#),
        ("a kind in other letters", r#""kind":"error""#, r#""kind":"Error""#),
        ("a kind that is a number", r#""kind":"error""#, r#""kind":3"#),
        ("a kind that is null", r#""kind":"error""#, r#""kind":null"#),
        ("a scope the protocol does not define", r#""document","#, r#""file","#),
        ("a scope in other letters", r#""document","#, r#""Document","#),
        ("a scope that is null", r#""document","#, "null,"),
        ("scopes that are null", r#"["document","project"]"#, "null"),
        ("an action without its number", r#""action":1,"#, ""),
        ("an action without its title", r#""title":"Add a type","#, ""),
        ("an action without its group", r#""group":2,"#, ""),
        ("an action without its kind", r#""kind":"error","#, ""),
        ("an action that does not say that it has no diagnostic", r#""diagnostic":{"id":"CS0246","message":"no such type","start":3,"end":8},"#, ""),
        ("an action without its scopes", r#""fixAllScopes":["document","project"],"#, ""),
        ("an action that does not say that it has no children", r#","children":[]"#, ""),
        ("children that are null", r#""children":[]"#, r#""children":null"#),
        ("a child that is null", r#""children":[]"#, r#""children":[null]"#),
        ("a child without its fields", r#""children":[]"#, r#""children":[{}]"#),
        ("children nested 1,000 levels deep", r#""children":[]"#, deep_children.as_str()),
        ("an action with a field the protocol does not define", r#""action":1"#, r#""action":1,"glyph":"bulb""#),
        ("an action with its title twice", r#""title":"Add a type""#, r#""title":"Add a type","title":"b""#),
        ("a title that is null", r#""Add a type""#, "null"),
        ("a title that is half a character", "Add a type", r"\uD834"),
        ("a negative action", r#""action":1"#, r#""action":-1"#),
        ("an action past 32 bits", r#""action":1"#, r#""action":4294967296"#),
        ("an action that is text", r#""action":1"#, r#""action":"1""#),
        ("a negative group", r#""group":2"#, r#""group":-2"#),
        ("a group past 32 bits", r#""group":2"#, r#""group":4294967296"#),
        ("a diagnostic without its id", r#""id":"CS0246","#, ""),
        ("a diagnostic without its message", r#""message":"no such type","#, ""),
        ("a diagnostic without its start", r#""start":3,"#, ""),
        ("a diagnostic without its end", r#","end":8"#, ""),
        ("a diagnostic with a length", r#""end":8"#, r#""end":8,"length":5"#),
        ("a diagnostic with a negative start", r#""start":3"#, r#""start":-3"#),
        ("a diagnostic with an end past 32 bits", r#""end":8"#, r#""end":4294967296"#),
        ("a diagnostic whose id is null", r#""id":"CS0246""#, r#""id":null"#),
    ];

    for (case, from, to) in cases {
        let line = LISTED_LINE.replacen(from, to, 1);

        // Act
        let unchanged = decode_message_from_host(LISTED_LINE);
        let result = decode_message_from_host(&line);

        // Assert
        assert_ne!(line, LISTED_LINE, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line does not decode before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers QUICKACT-023: an answer whose list or ending is not one of this version is refused whole, each case for the one thing that it changes.
#[test]
fn decode_message_from_host_when_a_quick_actions_response_is_malformed_should_return_invalid_message() {
    // Arrange
    let two_messages = format!("}}]}}}}}}{LISTED_LINE}");
    let cases = [
        ("an outcome without its list", r#""list":5,"#, ""),
        ("a negative list", r#""list":5"#, r#""list":-5"#),
        ("a list past 64 bits", r#""list":5"#, r#""list":18446744073709551616"#),
        ("an outcome without its actions", r#""actions":["#, r#""items":["#),
        ("an action that is null", r#""actions":["#, r#""actions":[null,"#),
        ("an outcome with a field the protocol does not define", r#""list":5"#, r#""list":5,"omittedCount":0"#),
        ("an outcome the protocol does not define", r#""kind":"listed""#, r#""kind":"completed""#),
        ("a cancelled outcome with a list", r#""kind":"listed""#, r#""kind":"cancelled""#),
        ("a failed outcome without its message", r#""kind":"listed""#, r#""kind":"failed""#),
        ("no request", r#""requestId":7,"#, ""),
        ("a request past 64 bits", r#""requestId":7"#, r#""requestId":18446744073709551616"#),
        ("a field the protocol does not define", r#""requestId":7"#, r#""requestId":7,"version":4"#),
        ("a type in other letters", "quickActionsResponse", "QuickActionsResponse"),
        ("a truncated line", r#","children":[]}]}}}"#, r#","chi"#),
        ("two messages on one line", "}]}}}", two_messages.as_str()),
    ];

    for (case, from, to) in cases {
        let line = LISTED_LINE.replacen(from, to, 1);

        // Act
        let unchanged = decode_message_from_host(LISTED_LINE);
        let result = decode_message_from_host(&line);

        // Assert
        assert_ne!(line, LISTED_LINE, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line does not decode before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers QUICKACT-023 and QUICKACT-028: an answer that breaks the limits of the protocol is still a message, because the frontend refuses it by itself, which
/// costs the glyph and not the language host.
#[test]
fn decode_message_from_host_when_a_quick_actions_response_is_past_the_limits_should_decode_every_action() {
    // Arrange
    let action_count = 10_000_usize;
    let many: Vec<String> = (0..action_count).map(|number| ACTION.replace(r#""action":1,"#, &format!(r#""action":{number},"#))).collect();
    let five_levels = (0..4).fold(ACTION.to_owned(), |child, _| ACTION.replace(r#""children":[]"#, &format!(r#""children":[{child}]"#)));
    let cases = [
        ("more actions", LISTED_LINE.replace(ACTION, &many.join(","))),
        ("the same number twice", LISTED_LINE.replace(ACTION, &format!("{ACTION},{ACTION}"))),
        ("children in five levels", LISTED_LINE.replace(ACTION, &five_levels)),
        ("a longer title and message", LISTED_LINE.replace("Add a type", &"t".repeat(1_048_576)).replace("no such type", &"m".repeat(1_048_576))),
        ("a place that ends before its start", LISTED_LINE.replace(r#""start":3,"end":8"#, r#""start":8,"end":3"#)),
    ];

    for (case, line) in cases {
        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        let written = decoded.map_err(|error| error.to_string()).and_then(|message| serde_json::to_value(&message).map_err(|error| error.to_string()));
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert!(written == Ok(sent), "case: {case}: the message is another one");
    }
}
