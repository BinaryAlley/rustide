//! Unit tests for [`BuildTask`].

use crate::BuildTask;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    let cases = [(BuildTask::Build, "\"build\""), (BuildTask::Rebuild, "\"rebuild\""), (BuildTask::Clean, "\"clean\""), (BuildTask::Pack, "\"pack\"")];
    for (task, expected) in cases {
        // Act
        let json = serde_json::to_string(&task).expect("a task always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<BuildTask>(&json).expect("serialized output always deserializes"), task);
    }
}

#[test]
fn deserialize_when_the_name_is_unknown_should_fail() {
    for json in ["\"Build\"", "\"publish\"", "\"\"", "true", "null"] {
        // Act
        let result = serde_json::from_str::<BuildTask>(json);

        // Assert
        assert!(result.is_err(), "{json} was read as {result:?}");
    }
}
