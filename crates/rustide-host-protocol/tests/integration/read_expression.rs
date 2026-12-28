//! Tests for the messages that have the language host read an expression before it is evaluated (EXPREAD-010 to EXPREAD-014 in
//! specs/debugger/reading-expressions.md), as lines of JSON: what is written on the wire is the contract with the language host. The tests of the host have the
//! same lines, in `MessageCodecReadExpressionTests.cs`.

use rustide_host_protocol::{
    EvaluationPart, EvaluationStep, ExpressionConstruct, ExpressionSymbol, MessageFromHost, MessageToHost, ProtocolError, ReadExpressionOutcome,
    ReadExpressionRequest, ReadExpressionResponse, RequestId, Utf16Offset, decode_message_from_host, encode_message_line,
};
use serde_json::Value;

/// A well-formed request for a file that is open and a value that is to be set.
const REQUEST: &str = concat!(
    r#"{"type":"readExpressionRequest","body":{"requestId":7,"path":"C:/Sample/Basket.cs","version":4,"line":12,"column":8,"#,
    r#""expression":"total","value":"5"}}"#,
);

/// The body of an answer whose plan has a step of every kind that can stand below the root.
const READABLE_BODY: &str = concat!(
    r#"{"requestId":7,"outcome":{"kind":"readable","symbol":"calculation","type":"int?","hasEffects":true,"canBeSet":false,"plan":"#,
    r#"{"kind":"choose","condition":{"kind":"isNull","step":{"kind":"ask","parts":[{"text":"numbers"}],"mayBeException":false}},"#,
    r#""whenTrue":{"kind":"constant","value":"null","type":null},"#,
    r#""whenFalse":{"kind":"ask","parts":[{"text":"basket.Add("},{"step":{"kind":"length","step":{"kind":"ask","parts":[{"text":"numbers"}],"#,
    r#""mayBeException":false}}},{"text":")"}],"mayBeException":true}}}}"#,
);

/// The body of an answer that sets something.
const SETTING_BODY: &str = concat!(
    r#"{"requestId":7,"outcome":{"kind":"readable","symbol":"variable","type":"int","hasEffects":false,"canBeSet":true,"plan":"#,
    r#"{"kind":"set","target":"total","value":{"kind":"constant","value":"5","type":"int"}}}}"#,
);

/// The body of an answer about an expression that the debugger cannot evaluate.
const NOT_EVALUABLE_BODY: &str = concat!(
    r#"{"requestId":7,"outcome":{"kind":"notEvaluable","symbol":"method","type":"bool","hasEffects":true,"canBeSet":false,"#,
    r#""construct":"lambda"}}"#,
);

/// The body of an answer with an error of the compiler.
const WRONG_BODY: &str = concat!(
    r#"{"requestId":7,"outcome":{"kind":"wrong","message":"The name 'é𝄞' does not exist in the current context","code":"CS0103","#,
    r#""start":2,"end":5,"isInValue":false}}"#,
);

/// Covers EXPREAD-010: the request is written with these names, in this order, and says so when it has no version or no value.
#[test]
fn encode_message_line_when_message_is_a_read_expression_request_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        ("an open file and a value", Some(4), Some("5".to_owned()), r#""version":4"#, r#""value":"5""#),
        ("a closed file", None, Some("5".to_owned()), r#""version":null"#, r#""value":"5""#),
        ("no value", Some(4), None, r#""version":4"#, r#""value":null"#),
        ("an empty value", Some(4), Some(String::new()), r#""version":4"#, r#""value":"""#),
    ];

    for (case, version, value, written_version, written_value) in cases {
        let request = ReadExpressionRequest {
            request_id: RequestId::new(7),
            path: "C:/Sample/Basket.cs".to_owned(),
            version,
            line: 12,
            column: 8,
            expression: "total".to_owned(),
            value,
        };

        // Act
        let line = encode_message_line(&MessageToHost::ReadExpressionRequest(request));

        // Assert
        let expected = REQUEST.replace(r#""version":4"#, written_version).replace(r#""value":"5""#, written_value);
        assert_eq!(line, Ok(format!("{expected}\n")), "case: {case}");
    }
}

/// Covers EXPREAD-010: the request is read as the frontend writes it, also with the longest expression.
#[test]
fn message_to_host_when_line_is_a_read_expression_request_should_keep_every_value() {
    // Arrange
    let largest = concat!(
        r#"{"type":"readExpressionRequest","body":{"requestId":18446744073709551615,"path":"é𝄞","version":18446744073709551615,"#,
        r#""line":4294967295,"column":4294967295,"expression":"\"é𝄞\u0000\n\"","value":"\t"}}"#,
    );
    let cases = [
        ("a value", REQUEST.to_owned()),
        ("the largest values", largest.to_owned()),
        ("a closed file and no value", REQUEST.replace(r#""version":4"#, r#""version":null"#).replace(r#""value":"5""#, r#""value":null"#)),
        ("the longest expression", REQUEST.replace(r#""expression":"total""#, &format!(r#""expression":"{}""#, "x".repeat(4_096)))),
        ("the longest expression, of two units each", REQUEST.replace(r#""expression":"total""#, &format!(r#""expression":"{}""#, "𝄞".repeat(2_048)))),
    ];

    for (case, line) in cases {
        // Act
        let decoded = serde_json::from_str::<MessageToHost>(&line);

        // Assert
        let written = decoded.and_then(|message| serde_json::to_value(&message)).map_err(|error| error.to_string());
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert_eq!(written, Ok(sent), "case: {case}");
    }
}

/// Covers EXPREAD-010: a request that leaves something out or says more than the protocol defines is not a request.
#[test]
fn message_to_host_when_a_read_expression_request_is_malformed_should_be_refused() {
    // Arrange
    let cases = [
        ("no request number", r#""requestId":7,"#, ""),
        ("no path", r#""path":"C:/Sample/Basket.cs","#, ""),
        ("a path that is null", r#""C:/Sample/Basket.cs""#, "null"),
        ("nothing about the version", r#""version":4,"#, ""),
        ("a negative version", r#""version":4"#, r#""version":-4"#),
        ("a version past 64 bits", r#""version":4"#, r#""version":18446744073709551616"#),
        ("no line", r#""line":12,"#, ""),
        ("a line that is null", r#""line":12"#, r#""line":null"#),
        ("a negative line", r#""line":12"#, r#""line":-1"#),
        ("a line past 32 bits", r#""line":12"#, r#""line":4294967296"#),
        ("no column", r#""column":8,"#, ""),
        ("a negative column", r#""column":8"#, r#""column":-8"#),
        ("a column that is not whole", r#""column":8"#, r#""column":8.5"#),
        ("a column past 32 bits", r#""column":8"#, r#""column":4294967296"#),
        ("no expression", r#""expression":"total","#, ""),
        ("an expression that is null", r#""expression":"total""#, r#""expression":null"#),
        ("an expression that is half a character", r#""expression":"total""#, r#""expression":"\uD834""#),
        ("nothing about the value", r#","value":"5""#, ""),
        ("a value that is a number", r#""value":"5""#, r#""value":5"#),
        ("a field the protocol does not define", r#""column":8"#, r#""column":8,"frameId":3"#),
        ("a type in other letters", "readExpressionRequest", "ReadExpressionRequest"),
    ];

    for (case, from, to) in cases {
        let line = REQUEST.replacen(from, to, 1);

        // Act
        let unchanged = serde_json::from_str::<MessageToHost>(REQUEST);
        let result = serde_json::from_str::<MessageToHost>(&line);

        // Assert
        assert_ne!(line, REQUEST, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line is not read before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(result.is_err(), "case: {case}: the line was read");
    }
}

/// Covers EXPREAD-011 and EXPREAD-013: a plan with a step of every kind below the root is written with these names, in this order.
#[test]
fn encode_message_line_when_a_read_expression_response_has_a_plan_should_produce_the_wire_format() {
    // Arrange
    let numbers = EvaluationStep::Ask { parts: vec![EvaluationPart::Text("numbers".to_owned())], may_be_exception: false };
    let call = vec![
        EvaluationPart::Text("basket.Add(".to_owned()),
        EvaluationPart::Step(EvaluationStep::Length { step: Box::new(numbers.clone()) }),
        EvaluationPart::Text(")".to_owned()),
    ];
    let plan = EvaluationStep::Choose {
        condition: Box::new(EvaluationStep::IsNull { step: Box::new(numbers) }),
        when_true: Box::new(EvaluationStep::Constant { value: "null".to_owned(), type_name: None }),
        when_false: Box::new(EvaluationStep::Ask { parts: call, may_be_exception: true }),
    };
    let outcome = ReadExpressionOutcome::Readable {
        symbol: ExpressionSymbol::Calculation,
        type_name: Some("int?".to_owned()),
        has_effects: true,
        can_be_set: false,
        plan,
    };
    let response = ReadExpressionResponse { request_id: RequestId::new(7), outcome };

    // Act
    let line = encode_message_line(&response);

    // Assert
    assert_eq!(line, Ok(format!("{READABLE_BODY}\n")));
}

/// Covers EXPREAD-011 and EXPREAD-013: a plan that sets something, and every other ending, are written with these names, in this order.
#[test]
fn encode_message_line_when_a_read_expression_response_has_another_ending_should_produce_the_wire_format() {
    // Arrange
    let five = EvaluationStep::Constant { value: "5".to_owned(), type_name: Some("int".to_owned()) };
    let setting = ReadExpressionOutcome::Readable {
        symbol: ExpressionSymbol::Variable,
        type_name: Some("int".to_owned()),
        has_effects: false,
        can_be_set: true,
        plan: EvaluationStep::Set { target: "total".to_owned(), value: Box::new(five) },
    };
    let not_evaluable = ReadExpressionOutcome::NotEvaluable {
        symbol: ExpressionSymbol::Method,
        type_name: Some("bool".to_owned()),
        has_effects: true,
        can_be_set: false,
        construct: ExpressionConstruct::Lambda,
    };
    let wrong = ReadExpressionOutcome::Wrong {
        message: "The name 'é𝄞' does not exist in the current context".to_owned(),
        code: "CS0103".to_owned(),
        start: Utf16Offset::new(2),
        end: Utf16Offset::new(5),
        is_in_value: false,
    };
    let cases = [
        ("a setting", setting, SETTING_BODY),
        ("not evaluable", not_evaluable, NOT_EVALUABLE_BODY),
        ("wrong", wrong, WRONG_BODY),
        ("an unknown place", ReadExpressionOutcome::UnknownPlace {}, r#"{"requestId":7,"outcome":{"kind":"unknownPlace"}}"#),
        ("cancelled", ReadExpressionOutcome::Cancelled {}, r#"{"requestId":7,"outcome":{"kind":"cancelled"}}"#),
        ("failed", ReadExpressionOutcome::Failed { message: "é𝄞".to_owned() }, r#"{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞"}}"#),
    ];

    for (case, outcome, body) in cases {
        let response = ReadExpressionResponse { request_id: RequestId::new(7), outcome };

        // Act
        let line = encode_message_line(&response);

        // Assert
        assert_eq!(line, Ok(format!("{body}\n")), "case: {case}");
    }
}

/// Covers EXPREAD-012: every symbol has this name on the wire.
#[test]
fn expression_symbol_when_written_and_read_should_have_the_name_of_the_protocol() {
    // Arrange
    let cases = [
        (ExpressionSymbol::Variable, r#""variable""#),
        (ExpressionSymbol::Property, r#""property""#),
        (ExpressionSymbol::Field, r#""field""#),
        (ExpressionSymbol::Method, r#""method""#),
        (ExpressionSymbol::Type, r#""type""#),
        (ExpressionSymbol::Calculation, r#""calculation""#),
    ];

    for (symbol, name) in cases {
        // Act
        let written = serde_json::to_string(&symbol).map_err(|error| error.to_string());
        let read = serde_json::from_str::<ExpressionSymbol>(name).map_err(|error| error.to_string());

        // Assert
        assert_eq!(written, Ok(name.to_owned()));
        assert_eq!(read, Ok(symbol), "name: {name}");
    }
}

/// Covers EXPREAD-014: everything that cannot be done has this name on the wire.
#[test]
fn expression_construct_when_written_and_read_should_have_the_name_of_the_protocol() {
    // Arrange
    let cases = [
        (ExpressionConstruct::Lambda, r#""lambda""#),
        (ExpressionConstruct::Query, r#""query""#),
        (ExpressionConstruct::Creation, r#""creation""#),
        (ExpressionConstruct::Await, r#""await""#),
        (ExpressionConstruct::Pattern, r#""pattern""#),
        (ExpressionConstruct::TypeTest, r#""typeTest""#),
        (ExpressionConstruct::Conversion, r#""conversion""#),
        (ExpressionConstruct::Argument, r#""argument""#),
        (ExpressionConstruct::ParameterArray, r#""parameterArray""#),
        (ExpressionConstruct::ReferenceComparison, r#""referenceComparison""#),
        (ExpressionConstruct::HiddenMember, r#""hiddenMember""#),
        (ExpressionConstruct::Range, r#""range""#),
        (ExpressionConstruct::Assignment, r#""assignment""#),
        (ExpressionConstruct::Declaration, r#""declaration""#),
        (ExpressionConstruct::Other, r#""other""#),
    ];

    for (construct, name) in cases {
        // Act
        let written = serde_json::to_string(&construct).map_err(|error| error.to_string());
        let read = serde_json::from_str::<ExpressionConstruct>(name).map_err(|error| error.to_string());

        // Assert
        assert_eq!(written, Ok(name.to_owned()));
        assert_eq!(read, Ok(construct), "name: {name}");
    }
}

/// Covers EXPREAD-011: every ending is read, and written again with the same fields and values.
#[test]
fn decode_message_from_host_when_line_is_a_read_expression_response_should_keep_every_value() {
    // Arrange
    let cases = [
        ("a plan", READABLE_BODY.to_owned()),
        ("no type", READABLE_BODY.replace(r#""type":"int?""#, r#""type":null"#)),
        ("a setting", SETTING_BODY.to_owned()),
        ("not evaluable", NOT_EVALUABLE_BODY.to_owned()),
        ("not evaluable and without a type", NOT_EVALUABLE_BODY.replace(r#""type":"bool""#, r#""type":null"#)),
        ("wrong", WRONG_BODY.to_owned()),
        ("wrong in the value", WRONG_BODY.replace(r#""isInValue":false"#, r#""isInValue":true"#)),
        ("the largest place", WRONG_BODY.replace(r#""end":5"#, r#""end":4294967295"#)),
        ("an unknown place", r#"{"requestId":7,"outcome":{"kind":"unknownPlace"}}"#.to_owned()),
        ("cancelled", r#"{"requestId":18446744073709551615,"outcome":{"kind":"cancelled"}}"#.to_owned()),
        ("failed", r#"{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞\u0000"}}"#.to_owned()),
    ];

    for (case, body) in cases {
        let line = format!(r#"{{"type":"readExpressionResponse","body":{body}}}"#);

        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        let written = decoded.map_err(|error| error.to_string()).and_then(|message| serde_json::to_value(&message).map_err(|error| error.to_string()));
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert_eq!(written, Ok(sent), "case: {case}");
    }
}

/// Covers EXPREAD-013: an answer whose plan is not one of this version is refused whole. Each case is a well-formed line with one thing changed, so that
/// nothing but the change can be what is refused.
#[test]
fn decode_message_from_host_when_a_plan_is_malformed_should_return_invalid_message() {
    // Arrange
    let cases = [
        ("no plan", SETTING_BODY, r#","plan":{"kind":"set","target":"total","value":{"kind":"constant","value":"5","type":"int"}}"#, ""),
        ("a step of a kind the protocol does not define", READABLE_BODY, r#""kind":"choose""#, r#""kind":"repeat""#),
        ("a step of a kind in other letters", READABLE_BODY, r#""kind":"isNull""#, r#""kind":"IsNull""#),
        ("a step without its kind", READABLE_BODY, r#""kind":"isNull","#, ""),
        ("a step whose kind is null", READABLE_BODY, r#""kind":"isNull""#, r#""kind":null"#),
        ("a step with a field the protocol does not define", READABLE_BODY, r#""kind":"isNull""#, r#""kind":"isNull","isNegated":true"#),
        ("a question without its parts", READABLE_BODY, r#""parts":[{"text":"numbers"}],"#, ""),
        ("parts that are null", READABLE_BODY, r#"[{"text":"numbers"}]"#, "null"),
        ("a part that is null", READABLE_BODY, r#"{"text":"numbers"}"#, "null"),
        ("a part that is plain text", READABLE_BODY, r#"{"text":"numbers"}"#, r#""numbers""#),
        ("a part that is empty", READABLE_BODY, r#"{"text":"numbers"}"#, "{}"),
        ("a part that is both", READABLE_BODY, r#"{"text":"numbers"}"#, r#"{"text":"numbers","step":{"kind":"constant","value":"5","type":"int"}}"#),
        ("a part the protocol does not define", READABLE_BODY, r#"{"text":"numbers"}"#, r#"{"name":"numbers"}"#),
        ("a part whose text is null", READABLE_BODY, r#"{"text":"numbers"}"#, r#"{"text":null}"#),
        ("a part whose text is half a character", READABLE_BODY, r#"{"text":"numbers"}"#, r#"{"text":"\uD834"}"#),
        ("a question that says nothing about exceptions", READABLE_BODY, r#","mayBeException":false"#, ""),
        ("an exception that is null", READABLE_BODY, r#""mayBeException":false"#, r#""mayBeException":null"#),
        ("a constant without its value", READABLE_BODY, r#""value":"null","#, ""),
        ("a constant whose value is no text", READABLE_BODY, r#""value":"null""#, r#""value":null"#),
        ("a constant that does not say that it has no type", READABLE_BODY, r#""value":"null","type":null"#, r#""value":"null""#),
        ("a length without its step", READABLE_BODY, r#""kind":"length","step""#, r#""kind":"length","of""#),
        ("a choice without its condition", READABLE_BODY, r#""condition""#, r#""when""#),
        ("a choice without one side", READABLE_BODY, r#""whenTrue":{"kind":"constant","value":"null","type":null},"#, ""),
        ("a choice whose side is null", READABLE_BODY, r#""whenTrue":{"kind":"constant","value":"null","type":null}"#, r#""whenTrue":null"#),
        ("a setting without its target", SETTING_BODY, r#""target":"total","#, ""),
        ("a setting whose target is a step", SETTING_BODY, r#""target":"total""#, r#""target":{"kind":"constant","value":"5","type":"int"}"#),
        ("a setting without its value", SETTING_BODY, r#","value":{"kind":"constant","value":"5","type":"int"}"#, ""),
    ];

    for (case, body, from, to) in cases {
        let well_formed = format!(r#"{{"type":"readExpressionResponse","body":{body}}}"#);
        let line = well_formed.replacen(from, to, 1);

        // Act
        let unchanged = decode_message_from_host(&well_formed);
        let result = decode_message_from_host(&line);

        // Assert
        assert_ne!(line, well_formed, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line does not decode before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers EXPREAD-011, EXPREAD-012 and EXPREAD-014: an answer whose ending is not one of this version is refused whole, each case for the one thing that it
/// changes.
#[test]
fn decode_message_from_host_when_a_read_expression_response_is_malformed_should_return_invalid_message() {
    // Arrange
    let cancelled = r#"{"requestId":7,"outcome":{"kind":"cancelled"}}"#;
    let failed = r#"{"requestId":7,"outcome":{"kind":"failed","message":"m"}}"#;
    let cases = [
        ("no symbol", READABLE_BODY, r#""symbol":"calculation","#, ""),
        ("a symbol that is null", READABLE_BODY, r#""symbol":"calculation""#, r#""symbol":null"#),
        ("a symbol the protocol does not define", READABLE_BODY, r#""calculation""#, r#""event""#),
        ("a symbol in other letters", READABLE_BODY, r#""calculation""#, r#""Calculation""#),
        ("nothing about the type", READABLE_BODY, r#""type":"int?","#, ""),
        ("nothing about effects", READABLE_BODY, r#""hasEffects":true,"#, ""),
        ("effects that are null", READABLE_BODY, r#""hasEffects":true"#, r#""hasEffects":null"#),
        ("nothing about setting", READABLE_BODY, r#""canBeSet":false,"#, ""),
        ("a readable one that names a construct", READABLE_BODY, r#""canBeSet":false"#, r#""canBeSet":false,"construct":"lambda""#),
        ("no construct", NOT_EVALUABLE_BODY, r#","construct":"lambda""#, ""),
        ("a construct that is null", NOT_EVALUABLE_BODY, r#""lambda""#, "null"),
        ("a construct the protocol does not define", NOT_EVALUABLE_BODY, r#""lambda""#, r#""delegate""#),
        ("a construct in other letters", NOT_EVALUABLE_BODY, r#""lambda""#, r#""Lambda""#),
        ("one that cannot be evaluated and does not say that it has no type", NOT_EVALUABLE_BODY, r#""type":"bool","#, ""),
        ("one that cannot be evaluated with a plan", NOT_EVALUABLE_BODY, r#""canBeSet":false"#, r#""canBeSet":false,"plan":null"#),
        ("an error without its message", WRONG_BODY, r#""message":"The name 'é𝄞' does not exist in the current context","#, ""),
        ("an error without its code", WRONG_BODY, r#""code":"CS0103","#, ""),
        ("an error without its start", WRONG_BODY, r#""start":2,"#, ""),
        ("an error without its end", WRONG_BODY, r#""end":5,"#, ""),
        ("an error with a negative start", WRONG_BODY, r#""start":2"#, r#""start":-2"#),
        ("an error with an end past 32 bits", WRONG_BODY, r#""end":5"#, r#""end":4294967296"#),
        ("an error that does not say which text it is in", WRONG_BODY, r#","isInValue":false"#, ""),
        ("cancelled with a message", cancelled, r#""kind":"cancelled""#, r#""kind":"cancelled","message":"m""#),
        ("a failure without its message", failed, r#","message":"m""#, ""),
        ("a failure whose message is null", failed, r#""message":"m""#, r#""message":null"#),
        ("an outcome the protocol does not define", cancelled, r#""kind":"cancelled""#, r#""kind":"tooMany""#),
        ("an outcome in other letters", cancelled, r#""kind":"cancelled""#, r#""kind":"Cancelled""#),
        ("an outcome without its kind", cancelled, r#""kind":"cancelled""#, ""),
        ("no request", cancelled, r#""requestId":7,"#, ""),
        ("a field the protocol does not define", cancelled, r#""requestId":7"#, r#""requestId":7,"version":4"#),
        ("a type in other letters", cancelled, "readExpressionResponse", "ReadExpressionResponse"),
    ];

    for (case, body, from, to) in cases {
        let well_formed = format!(r#"{{"type":"readExpressionResponse","body":{body}}}"#);
        let line = well_formed.replacen(from, to, 1);

        // Act
        let unchanged = decode_message_from_host(&well_formed);
        let result = decode_message_from_host(&line);

        // Assert
        assert_ne!(line, well_formed, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line does not decode before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers EXPREAD-013: a plan is used up to the limits, although 100 steps inside each other are more than 128 levels of JSON, and with a condition of every
/// kind that can be a truth value.
#[test]
fn check_plan_when_a_plan_keeps_the_rules_should_accept_it() {
    // Arrange
    let ask = r#"{"kind":"ask","parts":[{"text":"total"}],"mayBeException":false}"#;
    let number = r#"{"kind":"constant","value":"5","type":"int"}"#;
    let truth = r#"{"kind":"constant","value":"true","type":"bool"}"#;
    let is_null = format!(r#"{{"kind":"isNull","step":{ask}}}"#);
    let choice = |condition: &str| format!(r#"{{"kind":"choose","condition":{condition},"whenTrue":{number},"whenFalse":{ask}}}"#);
    let truth_choice = format!(r#"{{"kind":"choose","condition":{ask},"whenTrue":{truth},"whenFalse":{is_null}}}"#);
    let cases = [
        ("a question", ask.to_owned()),
        ("a setting at the root", format!(r#"{{"kind":"set","target":"total","value":{ask}}}"#)),
        ("a condition that is asked", choice(ask)),
        ("a condition that is a constant", choice(truth)),
        ("a condition that looks for null", choice(&is_null)),
        ("a condition that is a choice between truth values", choice(&truth_choice)),
        ("100 steps inside each other", format!(r#"{}{ask}{}"#, r#"{"kind":"isNull","step":"#.repeat(99), "}".repeat(99))),
        (
            "100 questions inside each other",
            format!(r#"{}{ask}{}"#, r#"{"kind":"ask","parts":[{"step":"#.repeat(99), r#"}],"mayBeException":false}"#.repeat(99)),
        ),
        ("500 steps", format!(r#"{{"kind":"ask","parts":[{}],"mayBeException":false}}"#, vec![format!(r#"{{"step":{number}}}"#); 499].join(","))),
    ];

    for (case, plan) in cases {
        let line = SETTING_BODY.replace(r#"{"kind":"set","target":"total","value":{"kind":"constant","value":"5","type":"int"}}"#, &plan);
        let line = format!(r#"{{"type":"readExpressionResponse","body":{line}}}"#);

        // Act
        let result = decode_message_from_host(&line)
            .map(|message| if let MessageFromHost::ReadExpressionResponse(response) = message { Some(response.outcome.check_plan()) } else { None });

        // Assert
        assert!(line.contains(&plan), "case: {case}: the line does not hold the plan");
        assert_eq!(result, Ok(Some(Ok(()))), "case: {case}");
    }
}

/// Covers EXPREAD-013: an answer whose plan breaks a rule is refused as a whole, when the line is read or when the plan is checked, and never by ending the
/// frontend.
#[test]
fn check_plan_when_a_plan_breaks_the_rules_should_refuse_it() {
    // Arrange
    let ask = r#"{"kind":"ask","parts":[{"text":"total"}],"mayBeException":false}"#;
    let number = r#"{"kind":"constant","value":"5","type":"int"}"#;
    let set = format!(r#"{{"kind":"set","target":"total","value":{number}}}"#);
    let length = format!(r#"{{"kind":"length","step":{ask}}}"#);
    let choice = |condition: &str, when_true: &str, when_false: &str| {
        format!(r#"{{"kind":"choose","condition":{condition},"whenTrue":{when_true},"whenFalse":{when_false}}}"#)
    };
    let nested = |count: usize| format!(r#"{}{ask}{}"#, r#"{"kind":"isNull","step":"#.repeat(count), "}".repeat(count));
    let cases = [
        ("101 steps inside each other", nested(100)),
        ("100,001 steps inside each other", nested(100_000)),
        (
            "101 questions inside each other",
            format!(r#"{}{ask}{}"#, r#"{"kind":"ask","parts":[{"step":"#.repeat(100), r#"}],"mayBeException":false}"#.repeat(100)),
        ),
        ("501 steps", format!(r#"{{"kind":"ask","parts":[{}],"mayBeException":false}}"#, vec![format!(r#"{{"step":{number}}}"#); 500].join(","))),
        ("a setting in a part", format!(r#"{{"kind":"ask","parts":[{{"step":{set}}}],"mayBeException":false}}"#)),
        ("a setting that is looked at for null", format!(r#"{{"kind":"isNull","step":{set}}}"#)),
        ("a setting whose length is asked", format!(r#"{{"kind":"length","step":{set}}}"#)),
        ("a setting as a condition", choice(&set, number, number)),
        ("a setting on the side for true", choice(ask, &set, number)),
        ("a setting on the side for false", choice(ask, number, &set)),
        ("a setting as the value of a setting", format!(r#"{{"kind":"set","target":"total","value":{set}}}"#)),
        ("a condition that is a number", choice(number, number, number)),
        ("a condition that is null", choice(r#"{"kind":"constant","value":"null","type":null}"#, number, number)),
        ("a condition that is a length", choice(&length, number, number)),
        ("a condition that is a choice between numbers", choice(&choice(ask, number, &length), number, number)),
    ];

    for (case, plan) in cases {
        let line = SETTING_BODY.replace(r#"{"kind":"set","target":"total","value":{"kind":"constant","value":"5","type":"int"}}"#, &plan);
        let line = format!(r#"{{"type":"readExpressionResponse","body":{line}}}"#);

        // Act
        let result = decode_message_from_host(&line)
            .and_then(|message| if let MessageFromHost::ReadExpressionResponse(response) = message { response.outcome.check_plan() } else { Ok(()) });

        // Assert
        assert!(line.contains(&plan), "case: {case}: the line does not hold the plan");
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {result:?}");
    }
}

/// Covers EXPREAD-011: an ending that has no plan has nothing that could be refused.
#[test]
fn check_plan_when_there_is_no_plan_should_accept_the_answer() {
    // Arrange
    let outcomes = [ReadExpressionOutcome::UnknownPlace {}, ReadExpressionOutcome::Cancelled {}, ReadExpressionOutcome::Failed { message: "m".to_owned() }];

    for outcome in outcomes {
        // Act
        let result = outcome.check_plan();

        // Assert
        assert_eq!(result, Ok(()), "outcome: {outcome:?}");
    }
}
