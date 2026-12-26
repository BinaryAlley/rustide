//! Unit tests for [`RestoreChoice`].

use crate::RestoreChoice;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (choice, expected) in [(RestoreChoice::Run, "\"run\""), (RestoreChoice::LeaveOut, "\"leaveOut\""), (RestoreChoice::Only, "\"only\"")] {
        // Act
        let json = serde_json::to_string(&choice).expect("a choice always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<RestoreChoice>(&json).expect("serialized output always deserializes"), choice);
    }
}

#[test]
fn deserialize_when_the_name_is_unknown_should_fail() {
    for json in ["\"Run\"", "\"none\"", "\"\"", "true", "null"] {
        // Act
        let result = serde_json::from_str::<RestoreChoice>(json);

        // Assert
        assert!(result.is_err(), "{json} was read as {result:?}");
    }
}
