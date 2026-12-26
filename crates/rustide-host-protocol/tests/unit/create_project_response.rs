//! Unit tests for [`CreateProjectResponse`].

use proptest::{collection, option, prelude::*};

use crate::{CreateProjectOutcome, CreateProjectResponse, CreationRefusal, LeftOutStep, MissingOffer, RequestId};

/// Covers NEWPROJ-060 and NEWPROJ-085: the ways a request can end, with their fields in the order of the table.
#[test]
fn serialize_when_called_should_produce_the_wire_format_of_each_outcome() {
    // Arrange
    let cases = [
        (
            CreateProjectOutcome::Created {
                project_paths: vec!["C:/Water/River.Gate/River.Gate.csproj".to_owned()],
                solution_path: Some("C:/Water/Water.slnx".to_owned()),
                file_to_open: Some("C:/Water/River.Gate/Program.cs".to_owned()),
                left_out_steps: vec![
                    LeftOutStep { description: Some("Runs a script é".to_owned()), instructions: Some("Run it yourself".to_owned()) },
                    LeftOutStep { description: None, instructions: None },
                ],
            },
            concat!(
                r#"{"kind":"created","projectPaths":["C:/Water/River.Gate/River.Gate.csproj"],"solutionPath":"C:/Water/Water.slnx","#,
                r#""fileToOpen":"C:/Water/River.Gate/Program.cs","leftOutSteps":[{"description":"Runs a script é","instructions":"Run it yourself"},"#,
                r#"{"description":null,"instructions":null}]}"#,
            ),
        ),
        (
            CreateProjectOutcome::Created { project_paths: Vec::new(), solution_path: None, file_to_open: None, left_out_steps: Vec::new() },
            r#"{"kind":"created","projectPaths":[],"solutionPath":null,"fileToOpen":null,"leftOutSteps":[]}"#,
        ),
        (CreateProjectOutcome::Refused { reason: CreationRefusal::NoProject }, r#"{"kind":"refused","reason":{"kind":"noProject"}}"#),
        (CreateProjectOutcome::Cancelled, r#"{"kind":"cancelled"}"#),
        (CreateProjectOutcome::Failed { message: "the disk is full".to_owned() }, r#"{"kind":"failed","message":"the disk is full"}"#),
    ];

    for (outcome, expected) in cases {
        let response = CreateProjectResponse { request_id: RequestId::new(3), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, format!(r#"{{"requestId":3,"outcome":{expected}}}"#));
        assert_eq!(serde_json::from_str::<CreateProjectResponse>(&json).expect("serialized output always deserializes"), response);
    }
}

/// Covers NEWPROJ-085: every reason to refuse, as the wire names it.
#[test]
fn serialize_when_the_request_was_refused_should_produce_the_wire_format_of_each_reason() {
    // Arrange
    let not_offered = |missing, global_json_path: Option<&str>| CreationRefusal::NotOffered {
        missing,
        name: "a".to_owned(),
        sdk_version: "11.0.101".to_owned(),
        global_json_path: global_json_path.map(str::to_owned),
    };
    let cases = [
        (
            CreationRefusal::NoSdk { requested_version: Some("99.0.100".to_owned()), global_json_path: Some("C:/global.json".to_owned()) },
            r#"{"kind":"noSdk","requestedVersion":"99.0.100","globalJsonPath":"C:/global.json"}"#,
        ),
        (
            CreationRefusal::SdkBroughtAlong { global_json_path: "C:/global.json".to_owned() },
            r#"{"kind":"sdkBroughtAlong","globalJsonPath":"C:/global.json"}"#,
        ),
        (
            not_offered(MissingOffer::Kind, Some("C:/global.json")),
            r#"{"kind":"notOffered","missing":"kind","name":"a","sdkVersion":"11.0.101","globalJsonPath":"C:/global.json"}"#,
        ),
        (not_offered(MissingOffer::Framework, None), r#"{"kind":"notOffered","missing":"framework","name":"a","sdkVersion":"11.0.101","globalJsonPath":null}"#),
        (not_offered(MissingOffer::Option, None), r#"{"kind":"notOffered","missing":"option","name":"a","sdkVersion":"11.0.101","globalJsonPath":null}"#),
        (CreationRefusal::InvalidOptionValue { name: "a".to_owned() }, r#"{"kind":"invalidOptionValue","name":"a"}"#),
        (CreationRefusal::MissingOption { name: "a".to_owned() }, r#"{"kind":"missingOption","name":"a"}"#),
        (CreationRefusal::InvalidName { name: "a?".to_owned() }, r#"{"kind":"invalidName","name":"a?"}"#),
        (CreationRefusal::InvalidFolder { path: "Water".to_owned() }, r#"{"kind":"invalidFolder","path":"Water"}"#),
        (CreationRefusal::OutsideFolder { path: "C:/beside/a.cs".to_owned() }, r#"{"kind":"outsideFolder","path":"C:/beside/a.cs"}"#),
        (CreationRefusal::AlreadyExists { path: "C:/a.cs".to_owned() }, r#"{"kind":"alreadyExists","path":"C:/a.cs"}"#),
        (CreationRefusal::TooManyFiles, r#"{"kind":"tooManyFiles"}"#),
        (CreationRefusal::NoProject, r#"{"kind":"noProject"}"#),
    ];

    for (reason, expected) in cases {
        // Act
        let json = serde_json::to_string(&reason).expect("a reason always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<CreationRefusal>(&json).expect("serialized output always deserializes"), reason);
    }
}

/// Covers NEWPROJ-085: what the tables do not list is rejected.
#[test]
fn deserialize_when_json_is_not_of_the_protocol_should_fail() {
    // Arrange
    let created = r#"{"kind":"created","projectPaths":["a.csproj"],"solutionPath":null,"fileToOpen":null,"leftOutSteps":[]}"#;
    let cases = [
        ("an unknown outcome", r#"{"kind":"succeeded"}"#.to_owned()),
        ("an outcome without its kind", r#"{"message":"m"}"#.to_owned()),
        ("an outcome that is a text", r#""cancelled""#.to_owned()),
        ("an unknown field", created.replace(r#""solutionPath""#, r#""extra":1,"solutionPath""#)),
        ("no projects", created.replace(r#""projectPaths":["a.csproj"],"#, "")),
        ("a project that is null", created.replace(r#"["a.csproj"]"#, "[null]")),
        ("no steps", created.replace(r#","leftOutSteps":[]"#, "")),
        ("a step that is a text", created.replace(r#""leftOutSteps":[]"#, r#""leftOutSteps":["runs"]"#)),
        ("a step with an unknown field", created.replace(r#""leftOutSteps":[]"#, r#""leftOutSteps":[{"description":null,"instructions":null,"extra":1}]"#)),
        ("a failure without its message", r#"{"kind":"failed"}"#.to_owned()),
        ("a refusal without its reason", r#"{"kind":"refused"}"#.to_owned()),
        ("a refusal with an unknown reason", r#"{"kind":"refused","reason":{"kind":"busy"}}"#.to_owned()),
        ("a refusal whose reason is a text", r#"{"kind":"refused","reason":"noProject"}"#.to_owned()),
        ("a reason without its field", r#"{"kind":"refused","reason":{"kind":"outsideFolder"}}"#.to_owned()),
        ("a reason with an unknown field", r#"{"kind":"refused","reason":{"kind":"outsideFolder","path":"a","extra":1}}"#.to_owned()),
        (
            "something unknown that is missing",
            r#"{"kind":"refused","reason":{"kind":"notOffered","missing":"language","name":"a","sdkVersion":"11","globalJsonPath":null}}"#.to_owned(),
        ),
    ];

    for (case, outcome) in cases {
        // Act
        let result = serde_json::from_str::<CreateProjectResponse>(&format!(r#"{{"requestId":3,"outcome":{outcome}}}"#));

        // Assert
        assert_ne!(outcome, created, "case: {case}: the example does not hold what the case changes");
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Covers NEWPROJ-085.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<CreateProjectResponse>(r#"{"requestId":3,"outcome":{"kind":"cancelled"},"extra":1}"#);

    // Assert
    let error = result.expect_err("a response with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Returns a strategy for the ways a request can end.
fn outcome() -> impl Strategy<Value = CreateProjectOutcome> {
    let step = (option::of("\\PC{0,16}"), option::of("\\PC{0,16}")).prop_map(|(description, instructions)| LeftOutStep { description, instructions });
    let created = (collection::vec("\\PC{0,16}", 0..=3), option::of("\\PC{0,16}"), option::of("\\PC{0,16}"), collection::vec(step, 0..=3));
    let missing = prop_oneof![Just(MissingOffer::Kind), Just(MissingOffer::Framework), Just(MissingOffer::Option)];
    let reason =
        prop_oneof![
            (option::of("\\PC{0,8}"), option::of("\\PC{0,16}"))
                .prop_map(|(requested_version, global_json_path)| CreationRefusal::NoSdk { requested_version, global_json_path }),
            (missing, "\\PC{0,8}", "\\PC{0,8}", option::of("\\PC{0,16}"))
                .prop_map(|(missing, name, sdk_version, global_json_path)| CreationRefusal::NotOffered { missing, name, sdk_version, global_json_path }),
            "\\PC{0,8}".prop_map(|name| CreationRefusal::MissingOption { name }),
            "\\PC{0,16}".prop_map(|global_json_path| CreationRefusal::SdkBroughtAlong { global_json_path }),
            "\\PC{0,16}".prop_map(|path| CreationRefusal::OutsideFolder { path }),
            Just(CreationRefusal::TooManyFiles),
        ];
    prop_oneof![
        created.prop_map(|(project_paths, solution_path, file_to_open, left_out_steps)| CreateProjectOutcome::Created {
            project_paths,
            solution_path,
            file_to_open,
            left_out_steps
        }),
        reason.prop_map(|reason| CreateProjectOutcome::Refused { reason }),
        Just(CreateProjectOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| CreateProjectOutcome::Failed { message }),
    ]
}

proptest! {
    /// Covers NEWPROJ-085.
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = CreateProjectResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: CreateProjectResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
