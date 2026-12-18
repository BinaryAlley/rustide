//! Unit tests for [`CompletionResponse`].

use proptest::{collection, option, prelude::*, sample};

use crate::{CompletionEntry, CompletionEntryKind, CompletionOutcome, CompletionResponse, EntryAccessibility, RequestId, Utf16Offset};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let completed = CompletionOutcome::Completed {
        start: Utf16Offset::new(13),
        end: Utf16Offset::new(15),
        entries: vec![
            CompletionEntry {
                id: 1,
                display_text: "Water".to_owned(),
                display_suffix: String::new(),
                secondary_text: String::new(),
                filter_text: "Water".to_owned(),
                sort_text: "Water".to_owned(),
                kind: CompletionEntryKind::Method,
                accessibility: EntryAccessibility::Private,
                is_from_unimported_namespace: false,
                is_preselected: true,
                insertion_text: Some("Water".to_owned()),
            },
            CompletionEntry {
                id: 2,
                display_text: "PriorityQueue".to_owned(),
                display_suffix: "<>".to_owned(),
                secondary_text: "System.Collections.Generic".to_owned(),
                filter_text: "PriorityQueue".to_owned(),
                sort_text: "PriorityQueue".to_owned(),
                kind: CompletionEntryKind::Class,
                accessibility: EntryAccessibility::Public,
                is_from_unimported_namespace: true,
                is_preselected: false,
                insertion_text: None,
            },
        ],
        is_suggestion_mode_required: false,
    };
    let response = CompletionResponse { request_id: RequestId::new(9), outcome: completed };

    // Act
    let json = serde_json::to_string(&response).expect("a response always serializes");

    // Assert
    assert_eq!(
        json,
        concat!(
            r#"{"requestId":9,"outcome":{"kind":"completed","start":13,"end":15,"entries":["#,
            r#"{"id":1,"displayText":"Water","displaySuffix":"","secondaryText":"","filterText":"Water","sortText":"Water","kind":"method","#,
            r#""accessibility":"private","isFromUnimportedNamespace":false,"isPreselected":true,"insertionText":"Water"},"#,
            r#"{"id":2,"displayText":"PriorityQueue","displaySuffix":"<>","secondaryText":"System.Collections.Generic","filterText":"PriorityQueue","#,
            r#""sortText":"PriorityQueue","kind":"class","accessibility":"public","isFromUnimportedNamespace":true,"isPreselected":false,"#,
            r#""insertionText":null}],"isSuggestionModeRequired":false}}"#,
        )
    );
}

#[test]
fn serialize_when_outcome_has_no_entries_or_is_not_a_list_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (
            "completed without entries, in suggestion mode",
            CompletionOutcome::Completed { start: Utf16Offset::new(0), end: Utf16Offset::new(0), entries: Vec::new(), is_suggestion_mode_required: true },
            r#"{"requestId":9,"outcome":{"kind":"completed","start":0,"end":0,"entries":[],"isSuggestionModeRequired":true}}"#,
        ),
        ("cancelled", CompletionOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        (
            "failed",
            CompletionOutcome::Failed { message: "no compilation".to_owned() },
            r#"{"requestId":9,"outcome":{"kind":"failed","message":"no compilation"}}"#,
        ),
    ];

    for (case, outcome, expected) in cases {
        let response = CompletionResponse { request_id: RequestId::new(9), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

#[test]
fn serialize_when_entry_kind_is_each_kind_should_write_its_wire_name() {
    // Arrange
    let cases = [
        (CompletionEntryKind::Namespace, r#""namespace""#),
        (CompletionEntryKind::Class, r#""class""#),
        (CompletionEntryKind::Structure, r#""structure""#),
        (CompletionEntryKind::Interface, r#""interface""#),
        (CompletionEntryKind::Enum, r#""enum""#),
        (CompletionEntryKind::Delegate, r#""delegate""#),
        (CompletionEntryKind::Constant, r#""constant""#),
        (CompletionEntryKind::Field, r#""field""#),
        (CompletionEntryKind::Event, r#""event""#),
        (CompletionEntryKind::Property, r#""property""#),
        (CompletionEntryKind::Method, r#""method""#),
        (CompletionEntryKind::ExtensionMethod, r#""extensionMethod""#),
        (CompletionEntryKind::LocalOrParameter, r#""localOrParameter""#),
        (CompletionEntryKind::Keyword, r#""keyword""#),
        (CompletionEntryKind::Snippet, r#""snippet""#),
        (CompletionEntryKind::EnumMember, r#""enumMember""#),
        (CompletionEntryKind::Other, r#""other""#),
    ];

    for (kind, expected) in cases {
        // Act
        let json = serde_json::to_string(&kind).expect("a kind always serializes");

        // Assert
        assert_eq!(json, expected, "case: {kind:?}");
    }
}

#[test]
fn serialize_when_accessibility_is_each_accessibility_should_write_its_wire_name() {
    // Arrange
    let cases = [
        (EntryAccessibility::Public, r#""public""#),
        (EntryAccessibility::Protected, r#""protected""#),
        (EntryAccessibility::Internal, r#""internal""#),
        (EntryAccessibility::Private, r#""private""#),
    ];

    for (accessibility, expected) in cases {
        // Act
        let json = serde_json::to_string(&accessibility).expect("an accessibility always serializes");

        // Assert
        assert_eq!(json, expected, "case: {accessibility:?}");
    }
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let entry = r#""displayText":"a","displaySuffix":"","secondaryText":"","filterText":"a","sortText":"a","kind":"field","accessibility":"public","#;
    let flags = r#""isFromUnimportedNamespace":false,"isPreselected":false,"insertionText":"a""#;
    let in_an_entry = format!(
        r#"{{"requestId":9,"outcome":{{"kind":"completed","start":0,"end":1,"entries":[{{"id":1,{entry}{flags},"extra":1}}],"isSuggestionModeRequired":false}}}}"#
    );
    let cases = [
        ("in the response", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m"},"extra":1}"#.to_owned()),
        ("in a failed outcome", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m","extra":1}}"#.to_owned()),
        (
            "in a completed outcome",
            r#"{"requestId":9,"outcome":{"kind":"completed","start":0,"end":0,"entries":[],"isSuggestionModeRequired":false,"extra":1}}"#.to_owned(),
        ),
        ("in an entry", in_an_entry),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<CompletionResponse>(&json);

        // Assert
        let error = result.expect_err("a response with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("the outcome", r#"{"requestId":9}"#, "outcome"),
        (
            "the entries of a completed outcome",
            r#"{"requestId":9,"outcome":{"kind":"completed","start":0,"end":0,"isSuggestionModeRequired":false}}"#,
            "entries",
        ),
        ("the end of a completed outcome", r#"{"requestId":9,"outcome":{"kind":"completed","start":0,"entries":[],"isSuggestionModeRequired":false}}"#, "end"),
        (
            "the suggestion mode of a completed outcome",
            r#"{"requestId":9,"outcome":{"kind":"completed","start":0,"end":0,"entries":[]}}"#,
            "isSuggestionModeRequired",
        ),
        ("the message of a failed outcome", r#"{"requestId":9,"outcome":{"kind":"failed"}}"#, "message"),
        (
            "the kind of an entry",
            concat!(
                r#"{"requestId":9,"outcome":{"kind":"completed","start":0,"end":0,"entries":[{"id":1,"displayText":"a","displaySuffix":"","#,
                r#""secondaryText":"","filterText":"a","sortText":"a","accessibility":"public","isFromUnimportedNamespace":false,"#,
                r#""isPreselected":false,"insertionText":null}],"isSuggestionModeRequired":false}}"#,
            ),
            "kind",
        ),
    ];

    for (case, json, field) in cases {
        // Act
        let result = serde_json::from_str::<CompletionResponse>(json);

        // Assert
        let error = result.expect_err("a response without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn deserialize_when_a_name_is_unknown_should_fail() {
    // Arrange
    let entry_with = |kind: &str, accessibility: &str| {
        format!(
            concat!(
                r#"{{"requestId":9,"outcome":{{"kind":"completed","start":0,"end":0,"entries":[{{"id":1,"displayText":"a","displaySuffix":"","#,
                r#""secondaryText":"","filterText":"a","sortText":"a","kind":"{}","accessibility":"{}","isFromUnimportedNamespace":false,"#,
                r#""isPreselected":false,"insertionText":null}}],"isSuggestionModeRequired":false}}}}"#,
            ),
            kind, accessibility
        )
    };
    let cases = [
        ("an outcome kind", r#"{"requestId":9,"outcome":{"kind":"guessed"}}"#.to_owned()),
        ("an entry kind", entry_with("guessed", "public")),
        ("an accessibility", entry_with("field", "guessed")),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<CompletionResponse>(&json);

        // Assert
        let error = result.expect_err("a name the protocol does not define must be rejected");
        assert!(error.to_string().contains("guessed"), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn deserialize_when_entry_id_does_not_fit_32_bits_should_fail() {
    // Arrange
    let entry_with_id = |id: &str| {
        format!(
            concat!(
                r#"{{"requestId":9,"outcome":{{"kind":"completed","start":0,"end":0,"entries":[{{"id":{},"displayText":"a","displaySuffix":"","#,
                r#""secondaryText":"","filterText":"a","sortText":"a","kind":"field","accessibility":"public","isFromUnimportedNamespace":false,"#,
                r#""isPreselected":false,"insertionText":null}}],"isSuggestionModeRequired":false}}}}"#,
            ),
            id
        )
    };
    let cases = [("negative", entry_with_id("-1")), ("above the largest", entry_with_id("4294967296")), ("a fraction", entry_with_id("1.5"))];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<CompletionResponse>(&json);

        // Assert
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Returns a strategy for any entry of a completion list.
fn entry() -> impl Strategy<Value = CompletionEntry> {
    let kinds = vec![
        CompletionEntryKind::Namespace,
        CompletionEntryKind::Class,
        CompletionEntryKind::Structure,
        CompletionEntryKind::Interface,
        CompletionEntryKind::Enum,
        CompletionEntryKind::Delegate,
        CompletionEntryKind::Constant,
        CompletionEntryKind::Field,
        CompletionEntryKind::Event,
        CompletionEntryKind::Property,
        CompletionEntryKind::Method,
        CompletionEntryKind::ExtensionMethod,
        CompletionEntryKind::LocalOrParameter,
        CompletionEntryKind::Keyword,
        CompletionEntryKind::Snippet,
        CompletionEntryKind::EnumMember,
        CompletionEntryKind::Other,
    ];
    let accessibilities = vec![EntryAccessibility::Public, EntryAccessibility::Protected, EntryAccessibility::Internal, EntryAccessibility::Private];
    (
        (0..=u32::MAX, "\\PC{0,16}", "\\PC{0,4}", "\\PC{0,16}", "\\PC{0,16}", "\\PC{0,16}"),
        (sample::select(kinds), sample::select(accessibilities), any::<bool>(), any::<bool>(), option::of("\\PC{0,16}")),
    )
        .prop_map(
            |(
                (id, display_text, display_suffix, secondary_text, filter_text, sort_text),
                (kind, accessibility, is_from_unimported_namespace, is_preselected, insertion_text),
            )| CompletionEntry {
                id,
                display_text,
                display_suffix,
                secondary_text,
                filter_text,
                sort_text,
                kind,
                accessibility,
                is_from_unimported_namespace,
                is_preselected,
                insertion_text,
            },
        )
}

/// Returns a strategy for any outcome of a completion request.
fn outcome() -> impl Strategy<Value = CompletionOutcome> {
    prop_oneof![
        (0..=u32::MAX, 0..=u32::MAX, collection::vec(entry(), 0..=4), any::<bool>()).prop_map(|(start, end, entries, is_suggestion_mode_required)| {
            CompletionOutcome::Completed { start: Utf16Offset::new(start), end: Utf16Offset::new(end), entries, is_suggestion_mode_required }
        }),
        Just(CompletionOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| CompletionOutcome::Failed { message }),
    ]
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = CompletionResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: CompletionResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
