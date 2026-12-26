//! Integration tests for what an agent reads of a creation (specs/shell/new-project.md, NEWPROJ-099 and NEWPROJ-100): never the name or the place of a project
//! outside of its folders, never a kind that can be the user's, and never what the SDK says about other places.

use rustide_host_protocol::{CreateProjectOutcome, CreationRefusal, LeftOutStep, MissingOffer};
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::{
    creation_shell::{CANCEL, CREATIONS, CreatingHost, CreationShell, NEW, last_of},
    new_project_shell::{OUTSIDE, succeeded},
};

/// A word that is in every name and text that an agent must not read. No sentence of Rustide has it.
const SECRET: &str = "Zanzibar";

/// What an agent reads in the place of the name of a project outside of its folders.
const SOMEWHERE: &str = "a project outside the folders AI agents may use";

/// What an agent reads in the place of the words of the SDK.
const NOT_REPEATED: &str =
    "The .NET SDK could not do this. Only the user can read what it said, because it can name places outside the folders AI agents may use.";

/// Returns what an agent reads that has [`SECRET`] in it, in any state that there is, at the moment called `moment`.
fn told_secrets(creation: &CreationShell, moment: &str) -> Vec<String> {
    let states = creation.shell.context.read(StateRegistry::states).into_iter().map(|(state, _)| (state, creation.shell.state_for_an_agent(state).to_string()));
    states.filter(|(_, value)| value.contains(SECRET)).map(|(state, value)| format!("{moment}: {state}: {value}")).collect()
}

/// Lets a person begin the creation of the project [`SECRET`] outside of the agent's folders, and returns the host that is to create it.
///
/// # Errors
///
/// Returns why it did not begin.
fn asked_for_the_secret(creation: &CreationShell) -> Result<CreatingHost, String> {
    let location = creation.path("Outside");
    creation.begin(false, NEW, &[("kind", "console"), ("name", SECRET), ("location", &location)])?;
    creation.creating_host()
}

/// Covers NEWPROJ-099: a person creates a project outside. While it goes on and however it ends, an agent reads that there is one, its number and its result,
/// with the sentences of the spec; a person reads all of it.
#[test]
fn creations_when_a_person_creates_outside_should_not_name_it_to_an_agent() {
    let endings = [
        ("failed", "The project could not be created."),
        ("cancelled", "The project was not created."),
        ("succeeded", "A project outside the folders AI agents may use was created."),
    ];
    let mut problems = Vec::new();
    for (result, sentence) in endings {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        let mut host = asked_for_the_secret(&creation).expect("the host is asked to create");
        let running = last_of(&creation.shell.state_for_an_agent(CREATIONS));
        problems.extend(told_secrets(&creation, "going on"));

        // Act
        host.plan_honestly();
        host.write();
        match result {
            "failed" => host.respond(CreateProjectOutcome::Failed { message: format!("{SECRET} is full") }),
            "cancelled" => {
                creation.run(false, CANCEL, &[]);
                host.respond(CreateProjectOutcome::Cancelled);
            }
            _ => {
                let step = LeftOutStep { description: Some(format!("Runs {SECRET}")), instructions: None };
                let outcome = host.created(vec![step]);
                host.respond(outcome);
            }
        }
        drop(host);
        let by_a_person = creation.ended();

        // Assert
        assert_eq!((&by_a_person["result"], &by_a_person["name"]), (&json!(result), &json!(SECRET)), "case: {result}: {by_a_person}");
        assert_eq!(running["message"], json!("A project outside the folders AI agents may use is being created..."), "case: {result}: {running}");
        // The new solution is open after a success, so its folder is the agent's then, and it reads the project.
        if result != "succeeded" {
            let told = last_of(&creation.shell.state_for_an_agent(CREATIONS));
            let expected = json!({
                "number": 1, "kind": null, "language": null, "name": SOMEWHERE, "projectFolder": null, "solution": null, "result": result, "message": sentence,
                "leftOutSteps": [], "keptFiles": [], "keptFileCount": 0,
            });
            if told != expected {
                problems.push(format!("case: {result}: {told}"));
            }
            problems.extend(told_secrets(&creation, result));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-099: a person's creation in the agent's folders. The agent reads the project, but not which kind it is nor what the kind says, because the
/// user can have installed it.
#[test]
fn creations_when_a_person_creates_inside_should_not_tell_an_agent_the_kind() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.begin_gate(false, false).expect("the creation starts");
    let mut host = creation.creating_host().expect("the host is asked to create");
    host.plan_honestly();
    host.write();
    let step = LeftOutStep { description: Some(format!("Runs {SECRET}")), instructions: Some(SECRET.to_owned()) };

    // Act
    let outcome = host.created(vec![step]);
    host.respond(outcome);
    let by_a_person = creation.ended();
    let told = last_of(&creation.shell.state_for_an_agent(CREATIONS));

    // Assert
    assert_eq!((&by_a_person["result"], &by_a_person["kind"]), (&succeeded(), &json!("console")), "{by_a_person}");
    assert!(by_a_person.to_string().contains(SECRET), "a person reads the step: {by_a_person}");
    assert_eq!((&told["name"], &told["projectFolder"]), (&json!("Gate"), &by_a_person["projectFolder"]), "{told}");
    assert_eq!((&told["kind"], &told["leftOutSteps"]), (&Value::Null, &json!([])), "{told}");
    assert_eq!(told_secrets(&creation, "at the end"), Vec::<String>::new());
}

/// Covers NEWPROJ-046, NEWPROJ-057 and NEWPROJ-100: what the host says about an agent's creation can name places that are not the agent's. The agent reads why
/// it failed without them, and the person reads everything.
#[test]
fn creations_when_the_host_names_a_place_outside_should_not_tell_it_to_an_agent() {
    let global_json = Some(format!("C:/{SECRET}/global.json"));
    let not_offered = CreationRefusal::NotOffered {
        missing: MissingOffer::Framework,
        name: "net99.0".to_owned(),
        sdk_version: "11.0.101".to_owned(),
        global_json_path: global_json.clone(),
    };
    let cases = [
        (CreateProjectOutcome::Failed { message: format!("C:/{SECRET}/a.dll cannot be read") }, NOT_REPEATED),
        (
            CreateProjectOutcome::Refused { reason: CreationRefusal::NoSdk { requested_version: Some("99.0.100".to_owned()), global_json_path: global_json } },
            "99.0.100",
        ),
        (CreateProjectOutcome::Refused { reason: not_offered }, "net99.0"),
        (CreateProjectOutcome::Refused { reason: CreationRefusal::OutsideFolder { path: format!("C:/{SECRET}/a.cs") } }, "outside"),
        (CreateProjectOutcome::Refused { reason: CreationRefusal::AlreadyExists { path: format!("C:/{SECRET}/a.cs") } }, "already"),
    ];
    let mut problems = Vec::new();
    for (outcome, expected) in cases {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.begin_gate(true, true).expect("the creation starts");
        let mut host = creation.creating_host().expect("the host is asked to create");

        // Act
        host.respond(outcome.clone());
        drop(host);
        let by_a_person = creation.ended();

        // Assert
        let told = last_of(&creation.shell.state_for_an_agent(CREATIONS));
        assert!(by_a_person["message"].as_str().unwrap_or_default().contains(SECRET), "case: {outcome:?}: a person reads it: {by_a_person}");
        if told["result"] != json!("failed") || !told["message"].as_str().unwrap_or_default().contains(expected) {
            problems.push(format!("case: {outcome:?}: {told}"));
        }
        problems.extend(told_secrets(&creation, &format!("{outcome:?}")));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-100: a `global.json` in the agent's own folders is told to it, because it can change that file.
#[test]
fn creations_when_the_host_names_a_file_of_the_agent_should_tell_it() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let global_json = creation.path("Shop/global.json");
    creation.begin_gate(true, true).expect("the creation starts");
    let mut host = creation.creating_host().expect("the host is asked to create");
    let reason = CreationRefusal::NoSdk { requested_version: Some("99.0.100".to_owned()), global_json_path: Some(global_json.clone()) };

    // Act
    host.respond(CreateProjectOutcome::Refused { reason });
    creation.ended();
    let told = last_of(&creation.shell.state_for_an_agent(CREATIONS));

    // Assert
    assert!(told["message"].as_str().unwrap_or_default().contains(&global_json), "{told}");
}

/// Covers NEWPROJ-099 and MCPOPTIONS-062: a creation of an agent that was stopped at a link says only the sentence, and names nothing behind the link.
#[test]
fn creations_when_a_link_led_an_agent_out_should_say_only_the_sentence() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.shell.files.write(&format!("Outside/{SECRET}/Gate/notes.txt"), "mine");
    creation.shell.files.link_folder("Shop/Linked", &format!("Outside/{SECRET}"));

    // Act
    creation.begin(true, NEW, &[("kind", "console"), ("name", "Gate"), ("location", &creation.path("Shop/Linked"))]).expect("the creation starts");
    creation.ended();
    let told = last_of(&creation.shell.state_for_an_agent(CREATIONS));

    // Assert
    assert_eq!((&told["result"], &told["message"]), (&json!("failed"), &json!(OUTSIDE)), "{told}");
    assert_eq!(told_secrets(&creation, "at the end"), Vec::<String>::new());
}
