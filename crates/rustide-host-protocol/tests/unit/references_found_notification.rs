//! Unit tests for [`ReferencesFoundNotification`].

use proptest::{collection, option, prelude::*};

use crate::{CompletionEntryKind, DescriptionPart, ReferenceDefinition, ReferenceKind, ReferencePlace, ReferencesFoundNotification, RequestId};

/// Every kind of use, with its name on the wire.
const KINDS: [(ReferenceKind, &str); 6] = [
    (ReferenceKind::Read, "read"),
    (ReferenceKind::Write, "write"),
    (ReferenceKind::ReadWrite, "readWrite"),
    (ReferenceKind::Constructor, "constructor"),
    (ReferenceKind::Name, "name"),
    (ReferenceKind::Other, "other"),
];

/// Returns a part of a code without a color.
fn plain(text: &str) -> DescriptionPart {
    DescriptionPart { text: text.to_owned(), classification: None }
}

/// Returns a place that uses the definition 0 as `kind` says.
fn place(kind: ReferenceKind) -> ReferencePlace {
    ReferencePlace {
        definition: 0,
        project: "Sample".to_owned(),
        path: "C:/Sample/Use.cs".to_owned(),
        start_line: 5,
        start_column: 9,
        end_line: 6,
        end_column: 14,
        kind,
        code: vec![plain("Shelf first;")],
        code_start: 0,
        code_end: 5,
    }
}

/// Covers FINDREF-025.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let in_source = ReferenceDefinition {
        number: 0,
        code: vec![DescriptionPart { text: "class".to_owned(), classification: Some("keyword".to_owned()) }, plain(" Shelf")],
        icon: CompletionEntryKind::Class,
        path: Some("C:/Sample/Shelf.cs".to_owned()),
        line: Some(3),
        column: Some(14),
    };
    let of_library = ReferenceDefinition { number: 1, code: Vec::new(), icon: CompletionEntryKind::Method, path: None, line: None, column: None };
    let notification =
        ReferencesFoundNotification { request_id: RequestId::new(9), definitions: vec![in_source, of_library], places: vec![place(ReferenceKind::Other)] };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    let expected = concat!(
        r#"{"requestId":9,"definitions":[{"number":0,"code":[{"text":"class","classification":"keyword"},{"text":" Shelf","classification":null}],"#,
        r#""icon":"class","path":"C:/Sample/Shelf.cs","line":3,"column":14},{"number":1,"code":[],"icon":"method","path":null,"line":null,"column":null}],"#,
        r#""places":[{"definition":0,"project":"Sample","path":"C:/Sample/Use.cs","startLine":5,"startColumn":9,"endLine":6,"endColumn":14,"kind":"other","#,
        r#""code":[{"text":"Shelf first;","classification":null}],"codeStart":0,"codeEnd":5}]}"#,
    );
    assert_eq!(json, expected);
}

/// Covers FINDREF-010 and FINDREF-025.
#[test]
fn serialize_when_a_place_has_a_kind_should_write_its_name() {
    for (kind, name) in KINDS {
        // Act
        let json = serde_json::to_string(&place(kind)).expect("a place always serializes");

        // Assert
        assert!(json.contains(&format!(r#""kind":"{name}""#)), "{name}: {json}");
    }
}

/// Covers FINDREF-025.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let definition = r#"{"number":0,"code":[],"icon":"class","path":null,"line":null,"column":null"#;
    let place = concat!(
        r#"{"definition":0,"project":"Sample","path":"a.cs","startLine":1,"startColumn":1,"endLine":1,"endColumn":2,"kind":"read","code":[],"#,
        r#""codeStart":0,"codeEnd":0"#,
    );
    let cases = [
        ("in the notification", r#"{"requestId":9,"definitions":[],"places":[],"extra":1}"#.to_owned()),
        ("in a definition", format!(r#"{{"requestId":9,"definitions":[{definition},"extra":1}}],"places":[]}}"#)),
        ("in a place", format!(r#"{{"requestId":9,"definitions":[],"places":[{place},"extra":1}}]}}"#)),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<ReferencesFoundNotification>(&json);

        // Assert
        let error = result.expect_err("a notification with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for the parts of any code.
fn code() -> impl Strategy<Value = Vec<DescriptionPart>> {
    let part = ("\\PC{0,16}", option::of("[a-z.]{1,16}")).prop_map(|(text, classification)| DescriptionPart { text, classification });
    collection::vec(part, 0..=3)
}

/// Returns a strategy for any definition, in source or of a library.
fn definitions() -> impl Strategy<Value = ReferenceDefinition> {
    let icon = prop_oneof![Just(CompletionEntryKind::Class), Just(CompletionEntryKind::ExtensionMethod), Just(CompletionEntryKind::Other)];
    let declaration = option::of(("\\PC{0,32}", 0..=u32::MAX, 0..=u32::MAX));
    (0..=u32::MAX, code(), icon, declaration).prop_map(|(number, code, icon, declaration)| ReferenceDefinition {
        number,
        code,
        icon,
        path: declaration.as_ref().map(|(path, _, _)| path.clone()),
        line: declaration.as_ref().map(|(_, line, _)| *line),
        column: declaration.as_ref().map(|(_, _, column)| *column),
    })
}

/// Returns a strategy for any place.
fn places() -> impl Strategy<Value = ReferencePlace> {
    let kind = (0..KINDS.len()).prop_map(|index| KINDS.get(index).map_or(ReferenceKind::Other, |(kind, _)| *kind));
    let range = [0..=u32::MAX, 0..=u32::MAX, 0..=u32::MAX, 0..=u32::MAX];
    (0..=u32::MAX, "\\PC{0,16}", "\\PC{0,32}", range, kind, code(), 0..=u32::MAX, 0..=u32::MAX).prop_map(
        |(definition, project, path, [start_line, start_column, end_line, end_column], kind, code, code_start, code_end)| ReferencePlace {
            definition,
            project,
            path,
            start_line,
            start_column,
            end_line,
            end_column,
            kind,
            code,
            code_start,
            code_end,
        },
    )
}

proptest! {
    /// Covers FINDREF-025.
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(
        request_id in 0..=u64::MAX,
        definitions in collection::vec(definitions(), 0..=3),
        places in collection::vec(places(), 0..=3),
    ) {
        // Arrange
        let notification = ReferencesFoundNotification { request_id: RequestId::new(request_id), definitions, places };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: ReferencesFoundNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
