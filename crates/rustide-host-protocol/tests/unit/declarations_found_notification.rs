//! Unit tests for [`DeclarationsFoundNotification`].

use proptest::{collection::vec, prelude::*};

use crate::{CompletionEntryKind, Declaration, DeclarationsFoundNotification, DeclaringFile, RequestId};

/// The wire format of a file with one method.
const FILE: &str =
    r#"{"path":"C:/Sample/Shelf.cs","declarations":[{"name":"Add","signature":"(string, int)","container":"Shelf","icon":"method","line":5,"column":17}]}"#;

/// Covers GOTOALL-022.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let declaration = Declaration {
        name: "Add".to_owned(),
        signature: "(string, int)".to_owned(),
        container: "Shelf".to_owned(),
        icon: CompletionEntryKind::Method,
        line: 5,
        column: 17,
    };
    let files = vec![
        DeclaringFile { path: "C:/Sample/Shelf.cs".to_owned(), declarations: vec![declaration] },
        DeclaringFile { path: "C:/Sample/Gone.cs".to_owned(), declarations: Vec::new() },
    ];
    let notification = DeclarationsFoundNotification { request_id: RequestId::new(3), files };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, format!(r#"{{"requestId":3,"files":[{FILE},{{"path":"C:/Sample/Gone.cs","declarations":[]}}]}}"#));
}

/// Covers GOTOALL-022.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("in the notification", format!(r#"{{"requestId":3,"files":[{FILE}],"extra":1}}"#)),
        ("in a file", format!(r#"{{"requestId":3,"files":[{}]}}"#, FILE.replace(r#""path""#, r#""extra":1,"path""#))),
        ("in a declaration", format!(r#"{{"requestId":3,"files":[{}]}}"#, FILE.replace(r#""name""#, r#""extra":1,"name""#))),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<DeclarationsFoundNotification>(&json);

        // Assert
        let error = result.expect_err("a notification with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for any declaration.
fn declaration() -> impl Strategy<Value = Declaration> {
    let kinds = prop_oneof![Just(CompletionEntryKind::Class), Just(CompletionEntryKind::Method), Just(CompletionEntryKind::EnumMember)];
    ("\\PC{0,16}", "\\PC{0,16}", "\\PC{0,16}", kinds, any::<u32>(), any::<u32>()).prop_map(|(name, signature, container, icon, line, column)| Declaration {
        name,
        signature,
        container,
        icon,
        line,
        column,
    })
}

proptest! {
    /// Covers GOTOALL-022.
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(
        request_id in 0..=u64::MAX,
        files in vec(("\\PC{0,32}", vec(declaration(), 0..4)), 0..4),
    ) {
        // Arrange
        let files = files.into_iter().map(|(path, declarations)| DeclaringFile { path, declarations }).collect();
        let notification = DeclarationsFoundNotification { request_id: RequestId::new(request_id), files };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: DeclarationsFoundNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
