//! Integration tests for the dialog for new projects while an agent works beside the person who opened it: what it is refused, what it never reads, and that
//! the listings and the creations of both leave each other alone (specs/shell/new-project.md, NEWPROJ-096 to NEWPROJ-102, NEWPROJ-112 and NEWPROJ-113).

use std::collections::BTreeSet;

use rustide_commands::{AgentAccess, Command, CommandOrigin};
use rustide_host_protocol::{CreateProjectOutcome, OfferedProjectKind, ProjectKindOptionType};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::{
    creation_shell::{ADD_NEW, CANCEL, CREATIONS, KINDS, LIST_KINDS, NEW, kinds, last_of, listed},
    dialog_shell::{
        BACK, CHOOSE_OPTIONS, CLOSE, CLOSE_MESSAGE, CREATE, DIALOG, DialogShell, SEARCH, SELECT_KIND, SELECT_USED_KIND, SET_FILTER, SET_FRAMEWORK,
        SET_LOCATION, SET_OPTION, SET_PROJECT_NAME, SET_SAME_DIRECTORY, SET_SOLUTION, SET_SOLUTION_NAME, offered,
    },
    new_project_shell::{AGENT, SOLUTION, failure, succeeded},
};

/// A word that is in everything that the person types and in everything that the person's own kind says. No sentence of Rustide has it.
const SECRET: &str = "Zanzibar";

/// The commands that begin as those of the dialog do and that an agent has (NEWPROJ-102).
const FOR_AGENTS: [&str; 2] = [CANCEL, LIST_KINDS];

/// The states in which something of the dialog could show, beside its own.
const OTHER_STATES: [&str; 4] = [CREATIONS, KINDS, "shell.status-bar", "shell.question"];

/// The states with the solutions that were opened last, which name the solution of a creation because it was opened, not because the dialog remembers its place
/// (RECENTSLN-007).
const OPENED_LAST: [&str; 2] = ["shell.menus", "shell.recentSolutions"];

/// Where the person is in the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moment {
    /// The dialog is not open.
    Closed,
    /// The first page is shown.
    Kinds,
    /// The second page is shown.
    Place,
    /// The third page is shown.
    Options,
    /// The message about a failure is open over the third page.
    Message,
}

/// Returns the dialog at `moment`.
///
/// # Errors
///
/// Returns what did not work on the way there.
fn dialog_at(moment: Moment) -> Result<DialogShell, String> {
    let dialog = DialogShell::new()?;
    if moment == Moment::Closed {
        return Ok(dialog);
    }
    dialog.open(NEW)?;
    match moment {
        Moment::Closed | Moment::Kinds => {}
        Moment::Place => dialog.go_to_place()?,
        Moment::Options | Moment::Message => {
            dialog.go_to_options()?;
            dialog.looked_for_options()?;
        }
    }
    if moment == Moment::Message {
        dialog.act(CREATE, &[])?;
        dialog.creation.creating_host()?.respond(CreateProjectOutcome::Failed { message: "The river is dry.".to_owned() });
        dialog.creation.ended();
        dialog.looked_for_options()?;
    }
    Ok(dialog)
}

/// Returns the commands of the dialog as they are registered, so that one that is added later is among them.
fn dialog_commands(dialog: &DialogShell) -> Vec<Command> {
    let all = dialog.creation.shell.context.read(CommandDispatcher::commands);
    all.into_iter().filter(|command| command.id.as_str().starts_with("new-project.") && !FOR_AGENTS.contains(&command.id.as_str())).collect()
}

/// Returns a value for the parameter `parameter` of the command `id` with which the command does something for a person.
fn value_for(id: &str, parameter: &str) -> &'static str {
    match (id, parameter) {
        (_, "kind") => "classlib",
        (_, "language") => "C#",
        (SET_FILTER, "filter") => "language",
        (SET_FILTER, "value") => "F#",
        (_, "framework") => "net10.0",
        (SET_SOLUTION, "solution") => "open",
        (SET_OPTION, "name") => "warm",
        (_, "value") => "true",
        _ => "River",
    }
}

/// Returns the kinds of the SDK and one that the user has installed, whose names, texts and option all have [`SECRET`] in them.
fn offered_with_the_users() -> Vec<OfferedProjectKind> {
    let mut all = offered();
    if let Some(mut kind) = all.first().cloned() {
        SECRET.clone_into(&mut kind.group);
        kind.short_names = vec!["zanzibar".to_owned()];
        kind.name = format!("{SECRET} App");
        kind.description = Some(format!("Made in {SECRET}."));
        kind.labels.push(SECRET.to_owned());
        kind.suggested_name = Some(format!("{SECRET}App"));
        for option in kind.editions.iter_mut().flat_map(|edition| edition.options.iter_mut()).filter(|option| option.name == "port") {
            option.display_name = format!("{SECRET} port");
            option.description = Some(format!("The port of {SECRET}."));
            option.option_type = ProjectKindOptionType::Text;
            option.is_required = true;
        }
        all.push(kind);
    }
    all
}

/// Returns whether `text` has [`SECRET`] in it, in any letter case.
fn has_secret(text: &str) -> bool {
    text.to_lowercase().contains(&SECRET.to_lowercase())
}

/// Returns what an agent reads that has [`SECRET`] in it, in any state that there is, at the moment called `moment`.
fn told_secrets(dialog: &DialogShell, moment: &str) -> Vec<String> {
    let shell = &dialog.creation.shell;
    let states = shell.context.read(StateRegistry::states).into_iter().map(|(state, _)| (state, shell.state_for_an_agent(state).to_string()));
    states.filter(|(_, value)| has_secret(value)).map(|(state, value)| format!("{moment}: {state}: {value}")).collect()
}

/// Covers NEWPROJ-102: no command of the dialog runs for an agent, whatever its permissions, wherever the person is. The list is that of the registry.
#[test]
fn dialog_commands_when_an_agent_with_every_permission_runs_them_should_be_refused() {
    let mut problems = Vec::new();
    for moment in [Moment::Closed, Moment::Kinds, Moment::Place, Moment::Options, Moment::Message] {
        // Arrange
        let dialog = dialog_at(moment).expect("the dialog gets there");
        let commands = dialog_commands(&dialog);
        let before = (dialog.state(), dialog.creation.shell.state(CREATIONS), dialog.creation.shell.status());

        for command in &commands {
            let id = command.id.as_str();
            let filled: Vec<(&str, &str)> = command.parameters.iter().map(|parameter| (parameter.name, value_for(id, parameter.name))).collect();
            for pairs in [&filled[..], &[]] {
                // Act
                let outcome = dialog.creation.shell.run_for(AGENT, id, pairs);

                // Assert
                let is_refused = matches!(command.agent_access, AgentAccess::UserOnly { reason } if failure(&outcome).contains(reason));
                let after = (dialog.state(), dialog.creation.shell.state(CREATIONS), dialog.creation.shell.status());
                if !is_refused || after != before {
                    problems.push(format!("{moment:?}: {id} {pairs:?}: {outcome:?}, the same as before: {}", after == before));
                }
            }
        }
        let ids: BTreeSet<&str> = commands.iter().map(|command| command.id.as_str()).collect();
        assert!([SELECT_USED_KIND, SET_FRAMEWORK, SET_OPTION, CLOSE_MESSAGE, CLOSE].iter().all(|id| ids.contains(id)), "the registry has them: {ids:?}");
        assert!(dialog.creation.starts_no_host(), "case: {moment:?}");
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-099, NEWPROJ-100 and NEWPROJ-102: whatever the person types, chooses or is told, from the first page to the failure, no state has it for an
/// agent. The person reads it each time.
#[test]
fn dialog_when_a_person_works_in_it_should_tell_an_agent_nothing_of_it() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.creation.shell.files.write("Outside/Zanzibar/Zanzibar/Zanzibar/notes.txt", "mine");
    dialog.creation.shell.change_solution_file(Ok(SOLUTION));
    let place = dialog.creation.path("Outside/Zanzibar");
    let mut problems = Vec::new();
    let mut look = |moment: &str, pointer: &str| {
        if !has_secret(&dialog.field(pointer).to_string()) {
            problems.push(format!("{moment}: the person does not read it in {pointer}: {}", dialog.state()));
        }
        problems.extend(told_secrets(&dialog, moment));
    };
    let states: BTreeSet<&str> = dialog.creation.shell.context.read(StateRegistry::states).into_iter().map(|(state, _)| state).collect();

    // Act
    dialog.run(NEW, &[]);
    dialog.tell(offered_with_the_users()).expect("the kinds are asked for");
    look("the list", "/kinds");
    dialog.act(SEARCH, &[("text", SECRET)]).expect("the first page is shown");
    look("the search", "/search");
    dialog.act(SELECT_KIND, &[("kind", "zanzibar"), ("language", "C#")]).expect("the kind is shown");
    look("the kind", "/selectedKind");
    dialog.go_to_place().expect("the second page opens");
    look("the suggested name", "/place/projectName");
    dialog.act(SET_PROJECT_NAME, &[("text", SECRET)]).expect("the box is there");
    dialog.act(SET_LOCATION, &[("text", &place)]).expect("the box is there");
    dialog.act(SET_SOLUTION_NAME, &[("text", SECRET)]).expect("the box is there");
    dialog.looked().expect("the disk answers");
    look("the location", "/place/location");
    let is_in_the_way = dialog.field("/place/folderProblem").is_string();
    dialog.act(SET_SOLUTION_NAME, &[("text", "ZanzibarTwo")]).expect("the box is there");
    dialog.looked().expect("the disk answers");
    look("the solution", "/place/solutionName");
    dialog.act(CHOOSE_OPTIONS, &[]).expect("the third page opens");
    dialog.act(SET_OPTION, &[("name", "port"), ("value", SECRET)]).expect("the option is there");
    look("the options", "/options");
    dialog.looked_for_options().expect("the place is right");
    dialog.act(CREATE, &[]).expect("the creation starts");
    let (mut listing, request) = dialog.creation.listing_host().expect("the kinds are asked for");
    listing.send(&listed(request.request_id, offered_with_the_users())).expect("the host is heard");
    let question = dialog.creation.wait_for_question();
    look("the question", "/options");
    dialog.creation.answer(CommandOrigin::User, "save");
    let mut host = dialog.creation.asked_to_create().expect("the host is asked to create");
    look("the creation", "/options");
    host.respond(CreateProjectOutcome::Failed { message: format!("{SECRET} is full.") });
    drop(host);
    dialog.creation.ended();
    look("the failure", "/failure");
    dialog.act(CLOSE, &[]).expect("the dialog closes");
    problems.extend(told_secrets(&dialog, "closed"));

    // Assert
    assert!(is_in_the_way && question.is_some(), "the disk and the question are told of: {is_in_the_way}, {question:?}");
    assert!(OTHER_STATES.iter().all(|state| states.contains(state)), "the states are looked at: {states:?}");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-097, NEWPROJ-102, NEWPROJ-112 and NEWPROJ-113: a kind of the user that was used last and the places that are remembered are the person's to
/// read alone.
#[test]
fn dialog_when_it_remembers_kinds_and_places_should_not_tell_an_agent() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    let place = dialog.creation.path("Outside/Zanzibar");
    dialog.creation.begin(false, NEW, &[("kind", "zanzibar"), ("name", "Gate"), ("location", &place)]).expect("the creation starts");
    let (mut listing, request) = dialog.creation.listing_host().expect("the kinds are asked for");
    listing.send(&listed(request.request_id, offered_with_the_users())).expect("the host is heard");
    dialog.creation.asked_to_create().expect("the host is asked to create").create();
    let ended = dialog.creation.ended();
    dialog.creation.open_the_solution_again();

    // Act
    dialog.run(NEW, &[]);
    dialog.tell(offered_with_the_users()).expect("the kinds are asked for");
    let used = dialog.used();
    let mut told = told_secrets(&dialog, "the kinds used last");
    dialog.go_to_place().expect("the second page opens");
    let locations = dialog.field("/place/locations");
    told.extend(told_secrets(&dialog, "the places"));
    told.retain(|line| !OPENED_LAST.iter().any(|state| line.contains(&format!(": {state}: "))));

    // Assert
    assert_eq!(ended["result"], succeeded(), "{ended}");
    assert_eq!((used, locations), (vec!["zanzibar C#".to_owned()], json!([place])), "the person reads both");
    assert!(told.is_empty(), "{}", told.join("\n"));
}

/// Covers NEWPROJ-102: on every page an agent reads the page, its heading, the purpose and whether something goes on, and whether one can go on only on the
/// first page. Everything else is empty or null.
#[test]
fn dialog_when_an_agent_reads_any_page_should_have_only_what_the_spec_names() {
    let mut problems = Vec::new();
    for moment in [Moment::Kinds, Moment::Place, Moment::Options, Moment::Message] {
        // Arrange
        let dialog = dialog_at(moment).expect("the dialog gets there");
        let of_the_person = dialog.state();

        // Act
        let told = dialog.creation.shell.state_for_an_agent(DIALOG);

        // Assert
        let mut readable = vec!["page", "heading", "purpose", "isListing", "isCreating"];
        if moment == Moment::Kinds {
            readable.push("canGoOn");
        }
        problems.extend(
            readable
                .iter()
                .filter(|name| told.get(**name).is_none_or(Value::is_null) || told[**name] != of_the_person[**name])
                .map(|name| format!("{moment:?}: {name} is missing: {told}")),
        );
        let rest = told.as_object().into_iter().flatten().filter(|(name, _)| !readable.contains(&name.as_str()));
        problems.extend(rest.filter(|(_, value)| !is_empty(value)).map(|(name, value)| format!("{moment:?}: {name} is told: {value}")));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Returns whether `value` is empty: null, zero, an empty text or list, or an object of such values.
fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(_) => false,
        Value::Number(number) => number.as_u64() == Some(0),
        Value::String(text) => text.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(fields) => fields.values().all(is_empty),
    }
}

/// Covers NEWPROJ-097, NEWPROJ-102 and NEWPROJ-103: an agent lists while the dialog asks. Neither ends the other, not by cancelling and not by closing the
/// dialog, and each has its own answer.
#[test]
fn list_kinds_when_the_dialog_asks_too_should_leave_both_listings_alone() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    let creation = &dialog.creation;
    dialog.run(NEW, &[]);
    let (mut for_the_dialog, of_the_dialog) = creation.listing_host().expect("the dialog asks for the kinds");

    // Act
    creation.begin(true, LIST_KINDS, &[]).expect("the listing starts");
    let (for_the_agent, _) = creation.listing_host().expect("the agent's listing asks for the kinds");
    let cancelled = creation.shell.run_as_an_agent(CANCEL, &[("listing", "true")]);
    creation.settle();
    let after_cancelling = (dialog.field("/isListing"), creation.shell.state_for_an_agent(KINDS)["result"].clone());
    drop(for_the_agent);
    for_the_dialog.send(&listed(of_the_dialog.request_id, offered())).expect("the host is heard");
    let is_answered = creation.wait_until(|| dialog.field("/isListing") == false);
    let shown = dialog.shown().len();
    creation.begin(true, LIST_KINDS, &[]).expect("the listing starts");
    let (mut again, request) = creation.listing_host().expect("the agent's listing asks for the kinds");
    dialog.act(CLOSE, &[]).expect("the dialog closes");
    creation.settle();
    let after_closing = creation.shell.state_for_an_agent(KINDS)["result"].clone();
    again.send(&listed(request.request_id, kinds())).expect("the host is heard");
    let has_ended = creation.wait_until(|| creation.shell.state_for_an_agent(KINDS)["result"] == succeeded());

    // Assert
    assert_eq!((failure(&cancelled), after_cancelling), ("", (json!(true), json!("cancelled"))));
    assert!(is_answered && shown == offered().len(), "the dialog has its kinds: {shown}");
    assert_eq!(after_closing, json!("running"));
    assert!(has_ended && creation.shell.state_for_an_agent(KINDS)["kindCount"] == json!(kinds().len()), "{}", creation.shell.state_for_an_agent(KINDS));
}

/// Covers NEWPROJ-030, NEWPROJ-089, NEWPROJ-102 and NEWPROJ-112: an agent creates a project while a person fills in the dialog. What was typed stays, nothing
/// of the agent's is remembered, and closing the dialog does not cancel the agent's creation.
#[test]
fn new_project_when_an_agent_creates_beside_the_dialog_should_leave_the_dialog_alone() {
    for is_closed in [false, true] {
        // Arrange
        let dialog = DialogShell::new().expect("the shell can be set up");
        dialog.open(NEW).expect("the dialog opens");
        dialog.go_to_place().expect("the second page opens");
        dialog.act(SET_PROJECT_NAME, &[("text", "River")]).expect("the box is there");
        dialog.act(SET_SAME_DIRECTORY, &[("value", "true")]).expect("the box is there");
        dialog.looked().expect("the disk answers");
        let typed = || {
            ["/page", "/selectedKind", "/usedKinds", "/place/projectName", "/place/location", "/place/locations", "/place/isSameDirectory", "/failure"]
                .map(|field| dialog.field(field))
        };
        let before = typed();

        // Act
        dialog.creation.begin_gate(true, false).expect("the creation starts");
        let mut host = dialog.creation.creating_host().expect("the host is asked to create");
        let is_creating = dialog.field("/isCreating");
        if is_closed {
            dialog.act(CLOSE, &[]).expect("the dialog closes");
            dialog.creation.settle();
        }
        let is_cancelled = host.is_cancelled();
        host.create();
        drop(host);
        let ended = dialog.creation.ended();

        // Assert
        assert!(!is_cancelled, "case: closed: {is_closed}: closing the dialog cancels only its own creation");
        assert_eq!(ended["result"], succeeded(), "case: closed: {is_closed}: {ended}");
        if !is_closed {
            assert_eq!((is_creating, typed()), (json!(false), before));
            dialog.act(BACK, &[]).expect("the dialog can still be used");
        }
    }
}

/// Covers NEWPROJ-090 and NEWPROJ-102: while the dialog creates, an agent begins nothing, is not told what goes on, and what it wanted leaves no trace.
#[test]
fn new_project_when_the_dialog_creates_should_refuse_an_agent_and_go_on() {
    // Arrange
    let dialog = dialog_at(Moment::Options).expect("the third page opens");
    dialog.act(CREATE, &[]).expect("the creation starts");
    let mut host = dialog.creation.creating_host().expect("the host is asked to create");
    let before = dialog.state();

    // Act
    let refused = [NEW, ADD_NEW].map(|id| {
        let location = dialog.creation.path("Shop/New");
        dialog.creation.run(true, id, &[("kind", "console"), ("name", "Gate"), ("location", &location)])
    });
    let after = dialog.state();
    host.create();
    drop(host);
    let ended = dialog.creation.ended();

    // Assert
    assert!(refused.iter().all(|outcome| !failure(outcome).is_empty() && !failure(outcome).contains("ConsoleApp1")), "{refused:?}");
    assert_eq!(after, before);
    assert_eq!((&ended["result"], &last_of(&dialog.creation.shell.state(CREATIONS))["number"]), (&succeeded(), &json!(1)), "{ended}");
    assert_eq!(dialog.state(), Value::Null, "the dialog closes after its own creation");
}
