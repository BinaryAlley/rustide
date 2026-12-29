//! Unit tests for [`PreparePackageChangeResponse`].

use proptest::{collection, option, prelude::*};
use serde_json::{Map, Value};

use crate::{
    PackageChangeRefusal, PackageEffect, PackageFailure, PackageIdentity, PackageLicense, PackageLicenseDemand, PackageObstacle, PreparePackageChangeOutcome,
    PreparePackageChangeResponse, RequestId, StillNeededPackage,
};

/// The fields that must be there and hold a value.
const REQUIRED_FIELDS: &[&str] = &["requestId", "outcome"];

/// Returns the answer to a change that was refused for `reason`.
fn refused(reason: PackageChangeRefusal) -> PreparePackageChangeResponse {
    PreparePackageChangeResponse { request_id: RequestId::new(3), outcome: PreparePackageChangeOutcome::Refused { reason } }
}

/// Returns values of every shape, each with its JSON.
fn examples() -> Vec<(PreparePackageChangeResponse, &'static str)> {
    vec![
        (
            PreparePackageChangeResponse {
                request_id: RequestId::new(3),
                outcome: PreparePackageChangeOutcome::Prepared {
                    effects: vec![PackageEffect {
                        name: "River".to_owned(),
                        version_before: None,
                        version_after: Some("1.2.0".to_owned()),
                        frameworks: vec!["net11.0".to_owned()],
                    }],
                    licenses: vec![PackageLicenseDemand {
                        package: PackageIdentity { name: "River".to_owned(), version: "1.2.0".to_owned() },
                        authors: Some("Ann".to_owned()),
                        license: Some(PackageLicense::File { address: None }),
                    }],
                    still_needed: vec![StillNeededPackage { name: "Pond".to_owned(), needed_by: vec!["Lake".to_owned()] }],
                },
            },
            concat!(
                r#"{"requestId":3,"outcome":{"kind":"prepared","effects":[{"name":"River","versionBefore":null,"versionAfter":"1.2.0","#,
                r#""frameworks":["net11.0"]}],"licenses":[{"package":{"name":"River","version":"1.2.0"},"authors":"Ann","#,
                r#""license":{"kind":"file","address":null}}],"stillNeeded":[{"name":"Pond","neededBy":["Lake"]}]}}"#,
            ),
        ),
        (refused(PackageChangeRefusal::NotRestored), r#"{"requestId":3,"outcome":{"kind":"refused","reason":{"kind":"notRestored"}}}"#),
        (refused(PackageChangeRefusal::NotSupported), r#"{"requestId":3,"outcome":{"kind":"refused","reason":{"kind":"notSupported"}}}"#),
        (
            refused(PackageChangeRefusal::Obstacle { package_name: "River".to_owned(), obstacle: PackageObstacle::CentralVersions }),
            r#"{"requestId":3,"outcome":{"kind":"refused","reason":{"kind":"obstacle","packageName":"River","obstacle":"centralVersions"}}}"#,
        ),
        (
            refused(PackageChangeRefusal::NotInstalled { package_name: "River".to_owned() }),
            r#"{"requestId":3,"outcome":{"kind":"refused","reason":{"kind":"notInstalled","packageName":"River"}}}"#,
        ),
        (
            refused(PackageChangeRefusal::AlreadyInstalled { package_name: "River".to_owned() }),
            r#"{"requestId":3,"outcome":{"kind":"refused","reason":{"kind":"alreadyInstalled","packageName":"River"}}}"#,
        ),
        (
            PreparePackageChangeResponse { request_id: RequestId::new(3), outcome: PreparePackageChangeOutcome::Cancelled },
            r#"{"requestId":3,"outcome":{"kind":"cancelled"}}"#,
        ),
        (
            PreparePackageChangeResponse {
                request_id: RequestId::new(3),
                outcome: PreparePackageChangeOutcome::Failed { failure: PackageFailure::Failed { message: "NU1101".to_owned() } },
            },
            r#"{"requestId":3,"outcome":{"kind":"failed","failure":{"kind":"failed","message":"NU1101"}}}"#,
        ),
    ]
}

/// Returns a strategy for values with any texts and numbers.
fn any_value() -> impl Strategy<Value = PreparePackageChangeResponse> {
    let effect = ("\\PC{0,32}", option::of("\\PC{0,16}"), option::of("\\PC{0,16}"), collection::vec("\\PC{0,16}", 0..=2))
        .prop_map(|(name, version_before, version_after, frameworks)| PackageEffect { name, version_before, version_after, frameworks });
    (0..=u64::MAX, collection::vec(effect, 0..=3), "\\PC{0,32}").prop_map(|(request_id, effects, name)| PreparePackageChangeResponse {
        request_id: RequestId::new(request_id),
        outcome: PreparePackageChangeOutcome::Prepared {
            effects,
            licenses: Vec::new(),
            still_needed: vec![StillNeededPackage { needed_by: vec![name.clone()], name }],
        },
    })
}

/// Covers NUGET-053, NUGET-057 and NUGET-064: the fields in their order, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (value, expected) in examples() {
        // Act
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<PreparePackageChangeResponse>(&json).expect("serialized output always deserializes"), value);
    }
}

/// Covers NUGET-053, NUGET-057 and NUGET-064.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let (_, example) = examples().into_iter().next().expect("there is an example");
    let json = example.replacen('{', r#"{"extra":1,"#, 1);

    // Act
    let result = serde_json::from_str::<PreparePackageChangeResponse>(&json);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NUGET-053, NUGET-057 and NUGET-064.
#[test]
fn deserialize_when_a_required_field_is_missing_or_null_should_fail() {
    for (_, example) in examples() {
        for field in REQUIRED_FIELDS {
            // Arrange
            let mut without: Map<String, Value> = serde_json::from_str(example).expect("an example is an object");
            let mut with_null = without.clone();
            let removed = without.remove(*field);
            with_null.insert((*field).to_owned(), Value::Null);

            // Act
            let results = [without, with_null].map(|fields| serde_json::from_value::<PreparePackageChangeResponse>(Value::Object(fields)));

            // Assert
            assert!(removed.is_some(), "the example has no field {field}: {example}");
            assert!(results.iter().all(Result::is_err), "field: {field}, unexpected results: {results:?}");
        }
    }
}

proptest! {
    /// Covers NUGET-053, NUGET-057 and NUGET-064.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(value in any_value()) {
        // Arrange
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Act
        let round_tripped: PreparePackageChangeResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, value);
    }
}
