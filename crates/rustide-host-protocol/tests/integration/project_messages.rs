//! Lines of a host for projects as the frontend reads them: how much they can hold (NEWPROJ-088), and what is no message.

use rustide_host_protocol::{
    CreateProjectOutcome, CreateProjectResponse, CreationRefusal, LeftOutStep, ListProjectKindsOutcome, ListProjectKindsResponse, MessageFromHost,
    MissingOffer, OfferedProjectKind, ProjectCreationPlannedNotification, ProjectKindEdition, ProjectKindFramework, ProjectKindOption, ProjectKindOptionChoice,
    ProjectKindOptionType, ProjectKindOptionUse, ProjectMessageLimits, ProtocolError, RequestId, decode_message_from_host, encode_message_line,
};

/// Makes a message in which one thing has the size that is given.
type SizedMessage = Box<dyn Fn(usize) -> MessageFromHost>;

/// Returns a text of `length` characters, each of which needs four bytes: a limit counts characters, not bytes.
fn text(length: usize) -> String {
    "𝄞".repeat(length)
}

/// Returns a kind with one edition that has one framework and one option.
fn kind() -> OfferedProjectKind {
    OfferedProjectKind {
        group: "River.Console".to_owned(),
        language: Some("C#".to_owned()),
        short_names: vec!["console".to_owned()],
        name: "Console".to_owned(),
        description: None,
        labels: vec!["Common".to_owned()],
        suggested_name: None,
        editions: vec![edition()],
    }
}

/// Returns an edition with one framework and one option.
fn edition() -> ProjectKindEdition {
    ProjectKindEdition { frameworks: vec![framework()], options: vec![option()] }
}

/// Returns a framework.
fn framework() -> ProjectKindFramework {
    ProjectKindFramework { value: "net11.0".to_owned(), name: ".NET 11.0".to_owned() }
}

/// Returns a choice of one value that has an effect with one framework.
fn option() -> ProjectKindOption {
    ProjectKindOption {
        name: "System".to_owned(),
        display_name: "System".to_owned(),
        description: None,
        option_type: ProjectKindOptionType::Choice { choices: vec![choice()] },
        default_value: None,
        is_required: false,
        usable_with: Some(option_use(1)),
    }
}

/// Returns a value of a choice.
fn choice() -> ProjectKindOptionChoice {
    ProjectKindOptionChoice { value: "linux".to_owned(), display_name: "Linux".to_owned(), description: None }
}

/// Returns a use with `count` combinations of one value.
fn option_use(count: usize) -> ProjectKindOptionUse {
    ProjectKindOptionUse { option_names: vec!["Framework".to_owned()], value_combinations: vec![vec!["net11.0".to_owned()]; count] }
}

/// Returns the answer that lists `kinds`.
fn listed(kinds: Vec<OfferedProjectKind>) -> MessageFromHost {
    let outcome = ListProjectKindsOutcome::Listed { sdk_version: "11.0.101".to_owned(), kinds, left_out_kind_count: 0 };
    MessageFromHost::ListProjectKindsResponse(ListProjectKindsResponse { request_id: RequestId::new(3), outcome })
}

/// Returns the answer that lists one kind with one option.
fn listed_option(option: ProjectKindOption) -> MessageFromHost {
    listed(vec![OfferedProjectKind { editions: vec![ProjectKindEdition { frameworks: vec![framework()], options: vec![option] }], ..kind() }])
}

/// Returns the answer that lists one kind with one choice of one value.
fn listed_choice(choice: ProjectKindOptionChoice) -> MessageFromHost {
    listed_option(ProjectKindOption { option_type: ProjectKindOptionType::Choice { choices: vec![choice] }, ..option() })
}

/// Returns the answer to a creation that ended with `outcome`.
fn ended(outcome: CreateProjectOutcome) -> MessageFromHost {
    MessageFromHost::CreateProjectResponse(CreateProjectResponse { request_id: RequestId::new(3), outcome })
}

/// Returns the answer to a creation of `project_paths` that left out `left_out_steps`.
fn created(project_paths: Vec<String>, left_out_steps: Vec<LeftOutStep>) -> MessageFromHost {
    ended(CreateProjectOutcome::Created { project_paths, solution_path: None, file_to_open: None, left_out_steps })
}

/// Returns the plan of `files` and `folders`.
fn planned(files: Vec<String>, folders: Vec<String>) -> MessageFromHost {
    MessageFromHost::ProjectCreationPlannedNotification(ProjectCreationPlannedNotification { request_id: RequestId::new(3), files, folders })
}

/// Returns what has a limit in the list of kinds: its name, the limit and how a message of a size is made.
fn list_limits() -> Vec<(&'static str, usize, SizedMessage)> {
    type Limits = ProjectMessageLimits;
    vec![
        ("kinds", Limits::KIND_COUNT, Box::new(|size| listed(vec![OfferedProjectKind { editions: vec![edition()], ..kind() }; size]))),
        ("editions", Limits::EDITION_COUNT, Box::new(|size| listed(vec![OfferedProjectKind { editions: vec![edition(); size], ..kind() }]))),
        ("short names", Limits::LABEL_COUNT, Box::new(|size| listed(vec![OfferedProjectKind { short_names: vec!["a".to_owned(); size], ..kind() }]))),
        ("labels", Limits::LABEL_COUNT, Box::new(|size| listed(vec![OfferedProjectKind { labels: vec!["a".to_owned(); size], ..kind() }]))),
        (
            "frameworks",
            Limits::FRAMEWORK_COUNT,
            Box::new(|size| {
                listed(vec![OfferedProjectKind { editions: vec![ProjectKindEdition { frameworks: vec![framework(); size], ..edition() }], ..kind() }])
            }),
        ),
        (
            "options",
            Limits::OPTION_COUNT,
            Box::new(|size| listed(vec![OfferedProjectKind { editions: vec![ProjectKindEdition { options: vec![option(); size], ..edition() }], ..kind() }])),
        ),
        (
            "choices",
            Limits::CHOICE_COUNT,
            Box::new(|size| listed_option(ProjectKindOption { option_type: ProjectKindOptionType::Choice { choices: vec![choice(); size] }, ..option() })),
        ),
        ("combinations", Limits::CHOICE_COUNT, Box::new(|size| listed_option(ProjectKindOption { usable_with: Some(option_use(size)), ..option() }))),
        ("a group", Limits::NAME_LENGTH, Box::new(|size| listed(vec![OfferedProjectKind { group: text(size), ..kind() }]))),
        ("a language", Limits::NAME_LENGTH, Box::new(|size| listed(vec![OfferedProjectKind { language: Some(text(size)), ..kind() }]))),
        ("a short name", Limits::NAME_LENGTH, Box::new(|size| listed(vec![OfferedProjectKind { short_names: vec![text(size)], ..kind() }]))),
        ("a name", Limits::NAME_LENGTH, Box::new(|size| listed(vec![OfferedProjectKind { name: text(size), ..kind() }]))),
        ("a label", Limits::NAME_LENGTH, Box::new(|size| listed(vec![OfferedProjectKind { labels: vec![text(size)], ..kind() }]))),
        ("a suggested name", Limits::NAME_LENGTH, Box::new(|size| listed(vec![OfferedProjectKind { suggested_name: Some(text(size)), ..kind() }]))),
        ("a description", Limits::DESCRIPTION_LENGTH, Box::new(|size| listed(vec![OfferedProjectKind { description: Some(text(size)), ..kind() }]))),
        ("the name of an option", Limits::NAME_LENGTH, Box::new(|size| listed_option(ProjectKindOption { name: text(size), ..option() }))),
        ("what an option shows", Limits::NAME_LENGTH, Box::new(|size| listed_option(ProjectKindOption { display_name: text(size), ..option() }))),
        (
            "the description of an option",
            Limits::DESCRIPTION_LENGTH,
            Box::new(|size| listed_option(ProjectKindOption { description: Some(text(size)), ..option() })),
        ),
        ("a default", Limits::TEXT_LENGTH, Box::new(|size| listed_option(ProjectKindOption { default_value: Some(text(size)), ..option() }))),
        ("the value of a choice", Limits::NAME_LENGTH, Box::new(|size| listed_choice(ProjectKindOptionChoice { value: text(size), ..choice() }))),
        ("what a choice shows", Limits::NAME_LENGTH, Box::new(|size| listed_choice(ProjectKindOptionChoice { display_name: text(size), ..choice() }))),
        (
            "the description of a choice",
            Limits::DESCRIPTION_LENGTH,
            Box::new(|size| listed_choice(ProjectKindOptionChoice { description: Some(text(size)), ..choice() })),
        ),
    ]
}

/// Returns what has a limit in the other messages: its name, the limit and how a message of a size is made.
fn creation_limits() -> Vec<(&'static str, usize, SizedMessage)> {
    type Limits = ProjectMessageLimits;
    let step = |description: Option<String>, instructions: Option<String>| LeftOutStep { description, instructions };
    let refused = |reason| ended(CreateProjectOutcome::Refused { reason });
    vec![
        ("planned files", Limits::PLANNED_PATH_COUNT, Box::new(|size| planned(vec!["C:/a".to_owned(); size], Vec::new()))),
        ("planned folders", Limits::PLANNED_PATH_COUNT, Box::new(|size| planned(Vec::new(), vec!["C:/a".to_owned(); size]))),
        (
            "planned files and folders",
            Limits::PLANNED_PATH_COUNT,
            Box::new(|size| planned(vec!["C:/a".to_owned(); size / 2], vec!["C:/a".to_owned(); size - size / 2])),
        ),
        ("a planned file", Limits::PATH_LENGTH, Box::new(|size| planned(vec![text(size)], Vec::new()))),
        ("a planned folder", Limits::PATH_LENGTH, Box::new(|size| planned(Vec::new(), vec![text(size)]))),
        ("projects", Limits::PROJECT_COUNT, Box::new(|size| created(vec!["C:/a".to_owned(); size], Vec::new()))),
        ("a project", Limits::PATH_LENGTH, Box::new(|size| created(vec![text(size)], Vec::new()))),
        ("steps", Limits::LEFT_OUT_STEP_COUNT, Box::new(move |size| created(vec!["C:/a".to_owned()], vec![step(None, None); size]))),
        ("the description of a step", Limits::DESCRIPTION_LENGTH, Box::new(move |size| created(vec!["C:/a".to_owned()], vec![step(Some(text(size)), None)]))),
        ("the instructions of a step", Limits::DESCRIPTION_LENGTH, Box::new(move |size| created(vec!["C:/a".to_owned()], vec![step(None, Some(text(size)))]))),
        ("a message", Limits::TEXT_LENGTH, Box::new(|size| ended(CreateProjectOutcome::Failed { message: text(size) }))),
        ("the name in a refusal", Limits::NAME_LENGTH, Box::new(move |size| refused(CreationRefusal::InvalidName { name: text(size) }))),
        ("the path in a refusal", Limits::PATH_LENGTH, Box::new(move |size| refused(CreationRefusal::OutsideFolder { path: text(size) }))),
        (
            "what is not offered",
            Limits::NAME_LENGTH,
            Box::new(move |size| {
                refused(CreationRefusal::NotOffered {
                    missing: MissingOffer::Kind,
                    name: text(size),
                    sdk_version: "11.0.101".to_owned(),
                    global_json_path: None,
                })
            }),
        ),
        (
            "a requested version",
            Limits::NAME_LENGTH,
            Box::new(move |size| refused(CreationRefusal::NoSdk { requested_version: Some(text(size)), global_json_path: None })),
        ),
        (
            "the file that brings an SDK along",
            Limits::PATH_LENGTH,
            Box::new(move |size| refused(CreationRefusal::SdkBroughtAlong { global_json_path: text(size) })),
        ),
    ]
}

/// Covers NEWPROJ-088: what is exactly as large as the limit is read, with every value.
#[test]
fn decode_message_from_host_when_a_message_about_projects_is_at_a_limit_should_return_it() {
    for (case, limit, message) in list_limits().into_iter().chain(creation_limits()) {
        // Arrange
        let message = message(limit);
        let line = encode_message_line(&message).expect("a message always encodes");

        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        assert!(decoded.as_ref() == Ok(&message), "case: {case}: the message was not read, or changed");
    }
}

/// Covers NEWPROJ-088: what is larger by one is no message, whichever of the limits it is.
#[test]
fn decode_message_from_host_when_a_message_about_projects_is_past_a_limit_should_refuse_it() {
    // Arrange
    let mut read = Vec::new();
    for (case, limit, message) in list_limits().into_iter().chain(creation_limits()) {
        let line = encode_message_line(&message(limit + 1)).expect("a message always encodes");

        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        if !matches!(decoded, Err(ProtocolError::InvalidMessage { .. })) {
            read.push(case);
        }
    }
    assert!(read.is_empty(), "read although they are past their limit: {read:?}");
}

/// Covers NEWPROJ-082, NEWPROJ-085 and NEWPROJ-088: a list that needs an entry has one, and a combination has a value for each option.
#[test]
fn decode_message_from_host_when_a_message_about_projects_leaves_out_what_there_must_be_should_refuse_it() {
    // Arrange
    let combination_of_two =
        ProjectKindOptionUse { option_names: vec!["Framework".to_owned()], value_combinations: vec![vec!["net11.0".to_owned(), "true".to_owned()]] };
    let cases = [
        ("a kind without a short name", listed(vec![OfferedProjectKind { short_names: Vec::new(), ..kind() }])),
        ("a kind without an edition", listed(vec![OfferedProjectKind { editions: Vec::new(), ..kind() }])),
        ("an option that shows nothing", listed_option(ProjectKindOption { display_name: String::new(), ..option() })),
        ("a combination of two values for one option", listed_option(ProjectKindOption { usable_with: Some(combination_of_two), ..option() })),
        ("a creation without a project", created(Vec::new(), Vec::new())),
    ];
    let mut read = Vec::new();

    for (case, message) in cases {
        let line = encode_message_line(&message).expect("a message always encodes");

        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        if !matches!(decoded, Err(ProtocolError::InvalidMessage { .. })) {
            read.push(case);
        }
    }
    assert!(read.is_empty(), "read although something is missing: {read:?}");
}

/// Returns the answer that lists an option that depends on `name_count` others, with one combination if `has_combination` says so, and with none otherwise.
fn listed_dependent_option(name_count: usize, has_combination: bool) -> MessageFromHost {
    let combination = vec!["true".to_owned(); name_count];
    let option_use =
        ProjectKindOptionUse { option_names: vec!["Other".to_owned(); name_count], value_combinations: vec![combination; usize::from(has_combination)] };
    listed_option(ProjectKindOption { usable_with: Some(option_use), ..option() })
}

/// Covers NEWPROJ-082 and NEWPROJ-088: an option depends on at most 100 others, and one that can never be used has no combination.
#[test]
fn decode_message_from_host_when_an_option_depends_on_as_many_as_it_may_should_return_it() {
    for (name_count, has_combination) in [(1, false), (100, true), (100, false)] {
        // Arrange
        let message = listed_dependent_option(name_count, has_combination);
        let line = encode_message_line(&message).expect("a message always encodes");

        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        assert!(decoded.as_ref() == Ok(&message), "case: {name_count} names, with a combination: {has_combination}");
    }
}

/// Covers NEWPROJ-082 and NEWPROJ-088: more than 100 names, or none, are no message. Without this a host could send names without end.
#[test]
fn decode_message_from_host_when_an_option_depends_on_too_many_or_on_none_should_refuse_it() {
    // Arrange
    let mut read = Vec::new();
    for (name_count, has_combination) in [(101, true), (101, false), (0, false), (0, true)] {
        let line = encode_message_line(&listed_dependent_option(name_count, has_combination)).expect("a message always encodes");

        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        if !matches!(decoded, Err(ProtocolError::InvalidMessage { .. })) {
            read.push(format!("{name_count} names, with a combination: {has_combination}"));
        }
    }
    assert!(read.is_empty(), "read although the names are too many or missing: {read:?}");
}

/// Covers NEWPROJ-081 to NEWPROJ-085: a line that is cut off, says something twice or belongs to the other direction is no message.
#[test]
fn decode_message_from_host_when_a_line_about_projects_is_malformed_should_refuse_it() {
    // Arrange
    let cases = [
        ("a line that is cut off", r#"{"type":"createProjectResponse","body":{"requestId":3,"outcome":{"kind":"cancelled"}"#),
        ("an outcome twice", r#"{"type":"createProjectResponse","body":{"requestId":3,"outcome":{"kind":"cancelled"},"outcome":{"kind":"cancelled"}}}"#),
        ("files twice", r#"{"type":"projectCreationPlannedNotification","body":{"requestId":3,"files":[],"files":[],"folders":[]}}"#),
        ("two messages in one line", concat!(r#"{"type":"projectCreationPlannedNotification","body":{"requestId":3,"files":[],"folders":[]}}"#, "{}")),
        ("the body of another message", r#"{"type":"createProjectResponse","body":{"requestId":3,"files":[],"folders":[]}}"#),
        ("the outcome of a list for a creation", r#"{"type":"createProjectResponse","body":{"requestId":3,"outcome":{"kind":"noSdk"}}}"#),
        ("a request", r#"{"type":"listProjectKindsRequest","body":{"requestId":3,"folder":"a","cacheFolder":"b","userSettingsFolder":null}}"#),
        ("a type that does not exist", r#"{"type":"projectCreatedNotification","body":{"requestId":3}}"#),
    ];

    for (case, line) in cases {
        // Act
        let decoded = decode_message_from_host(line);

        // Assert
        assert!(matches!(decoded, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {decoded:?}");
    }
}
