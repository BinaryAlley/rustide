//! Unit tests for [`DescribeSymbolResponse`].

use proptest::{collection, option, prelude::*};

use crate::{
    CompletionEntryKind, DescribeSymbolOutcome, DescribeSymbolResponse, DescriptionPart, DescriptionSection, DescriptionSectionKind, EntryAccessibility,
    RequestId, SymbolDescription, Utf16Offset,
};

/// Covers SYMINFO-040 and SYMINFO-041.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let section = |kind, text: &str, classification: Option<&str>| DescriptionSection {
        kind,
        parts: vec![DescriptionPart { text: text.to_owned(), classification: classification.map(str::to_owned) }],
    };
    let cases = [
        (
            "described",
            DescribeSymbolOutcome::Described {
                description: Some(SymbolDescription {
                    start: Utf16Offset::new(6),
                    end: Utf16Offset::new(11),
                    entry_kind: Some(CompletionEntryKind::ExtensionMethod),
                    accessibility: Some(EntryAccessibility::Internal),
                    sections: vec![
                        section(DescriptionSectionKind::Signature, "void", Some("keyword")),
                        section(DescriptionSectionKind::Documentation, "Waters é𝄞.", None),
                        section(DescriptionSectionKind::Remarks, "Slow.", None),
                        section(DescriptionSectionKind::More, "Returns:\n  Nothing.", None),
                    ],
                }),
            },
            concat!(
                r#"{"requestId":9,"outcome":{"kind":"described","description":{"start":6,"end":11,"entryKind":"extensionMethod","accessibility":"internal","#,
                r#""sections":[{"kind":"signature","parts":[{"text":"void","classification":"keyword"}]},"#,
                r#"{"kind":"documentation","parts":[{"text":"Waters é𝄞.","classification":null}]},"#,
                r#"{"kind":"remarks","parts":[{"text":"Slow.","classification":null}]},"#,
                r#"{"kind":"more","parts":[{"text":"Returns:\n  Nothing.","classification":null}]}]}}}"#,
            ),
        ),
        (
            "described without a kind and an accessibility",
            DescribeSymbolOutcome::Described {
                description: Some(SymbolDescription {
                    start: Utf16Offset::new(0),
                    end: Utf16Offset::new(u32::MAX),
                    entry_kind: None,
                    accessibility: None,
                    sections: Vec::new(),
                }),
            },
            r#"{"requestId":9,"outcome":{"kind":"described","description":{"start":0,"end":4294967295,"entryKind":null,"accessibility":null,"sections":[]}}}"#,
        ),
        ("nothing to describe", DescribeSymbolOutcome::Described { description: None }, r#"{"requestId":9,"outcome":{"kind":"described","description":null}}"#),
        ("cancelled", DescribeSymbolOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        (
            "failed",
            DescribeSymbolOutcome::Failed { message: "no compilation".to_owned() },
            r#"{"requestId":9,"outcome":{"kind":"failed","message":"no compilation"}}"#,
        ),
    ];

    for (case, outcome, expected) in cases {
        let response = DescribeSymbolResponse { request_id: RequestId::new(9), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

/// Covers SYMINFO-040 and SYMINFO-041.
#[test]
fn deserialize_when_json_does_not_fit_the_protocol_should_fail() {
    // Arrange: each case with a part of the message that names what is wrong.
    let responses = [
        ("unknown field in the response", "extra", r#"{"requestId":9,"outcome":{"kind":"cancelled"},"extra":1}"#),
        ("no request", "requestId", r#"{"outcome":{"kind":"cancelled"}}"#),
        ("no outcome", "outcome", r#"{"requestId":9}"#),
    ];
    let outcomes = [
        ("unknown outcome", "partial", r#"{"kind":"partial"}"#),
        ("unknown field in a described outcome", "extra", r#"{"kind":"described","description":null,"extra":1}"#),
        ("unknown field in a failed outcome", "extra", r#"{"kind":"failed","message":"m","extra":1}"#),
        ("no message", "message", r#"{"kind":"failed"}"#),
    ];
    let descriptions = [
        ("unknown field in a description", "extra", r#"{"start":6,"end":11,"entryKind":null,"accessibility":null,"sections":[],"extra":1}"#),
        ("unknown entry kind", "widget", r#"{"start":6,"end":11,"entryKind":"widget","accessibility":null,"sections":[]}"#),
        ("unknown accessibility", "secret", r#"{"start":6,"end":11,"entryKind":null,"accessibility":"secret","sections":[]}"#),
        ("no start", "start", r#"{"end":11,"entryKind":null,"accessibility":null,"sections":[]}"#),
        ("no end", "end", r#"{"start":6,"entryKind":null,"accessibility":null,"sections":[]}"#),
        ("no sections", "sections", r#"{"start":6,"end":11,"entryKind":null,"accessibility":null}"#),
        ("negative start", "-1", r#"{"start":-1,"end":11,"entryKind":null,"accessibility":null,"sections":[]}"#),
        ("end too large", "4294967296", r#"{"start":6,"end":4294967296,"entryKind":null,"accessibility":null,"sections":[]}"#),
    ];
    let sections = [
        ("unknown field in a section", "extra", r#"{"kind":"more","parts":[],"extra":1}"#),
        ("unknown kind of section", "usage", r#"{"kind":"usage","parts":[]}"#),
        ("kind of section in another letter case", "Signature", r#"{"kind":"Signature","parts":[]}"#),
        ("no kind of section", "kind", r#"{"parts":[]}"#),
        ("no parts", "parts", r#"{"kind":"more"}"#),
        ("unknown field in a part", "extra", r#"{"kind":"more","parts":[{"text":"a","classification":null,"extra":1}]}"#),
        ("no text in a part", "text", r#"{"kind":"more","parts":[{"classification":null}]}"#),
    ];
    let with_outcome = |outcome: &str| format!(r#"{{"requestId":9,"outcome":{outcome}}}"#);
    let with_description = |description: &str| with_outcome(&format!(r#"{{"kind":"described","description":{description}}}"#));
    let with_section = |section: &str| with_description(&format!(r#"{{"start":6,"end":11,"entryKind":null,"accessibility":null,"sections":[{section}]}}"#));
    let cases = responses
        .map(|(case, named, json)| (case, named, json.to_owned()))
        .into_iter()
        .chain(outcomes.map(|(case, named, json)| (case, named, with_outcome(json))))
        .chain(descriptions.map(|(case, named, json)| (case, named, with_description(json))))
        .chain(sections.map(|(case, named, json)| (case, named, with_section(json))));

    for (case, named, json) in cases {
        // Act
        let result = serde_json::from_str::<DescribeSymbolResponse>(&json);

        // Assert
        let error = result.expect_err("a response that does not fit the protocol must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for any description of a symbol.
fn description() -> impl Strategy<Value = SymbolDescription> {
    let part = ("\\PC{0,16}", option::of("[a-z.]{1,16}")).prop_map(|(text, classification)| DescriptionPart { text, classification });
    let section_kind = prop_oneof![
        Just(DescriptionSectionKind::Signature),
        Just(DescriptionSectionKind::Documentation),
        Just(DescriptionSectionKind::Remarks),
        Just(DescriptionSectionKind::More),
    ];
    let section = (section_kind, collection::vec(part, 0..4)).prop_map(|(kind, parts)| DescriptionSection { kind, parts });
    let any_entry_kind =
        option::of(prop_oneof![Just(CompletionEntryKind::Class), Just(CompletionEntryKind::LocalOrParameter), Just(CompletionEntryKind::Other)]);
    let any_accessibility = option::of(prop_oneof![
        Just(EntryAccessibility::Public),
        Just(EntryAccessibility::Protected),
        Just(EntryAccessibility::Internal),
        Just(EntryAccessibility::Private),
    ]);
    (0..=u32::MAX, 0..=u32::MAX, any_entry_kind, any_accessibility, collection::vec(section, 0..4)).prop_map(
        |(start, end, entry_kind, accessibility, sections)| SymbolDescription {
            start: Utf16Offset::new(start),
            end: Utf16Offset::new(end),
            entry_kind,
            accessibility,
            sections,
        },
    )
}

/// Returns a strategy for any outcome of a request to describe a symbol.
fn outcome() -> impl Strategy<Value = DescribeSymbolOutcome> {
    prop_oneof![
        option::of(description()).prop_map(|description| DescribeSymbolOutcome::Described { description }),
        Just(DescribeSymbolOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| DescribeSymbolOutcome::Failed { message }),
    ]
}

proptest! {
    /// Covers SYMINFO-040 and SYMINFO-041.
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = DescribeSymbolResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: DescribeSymbolResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
