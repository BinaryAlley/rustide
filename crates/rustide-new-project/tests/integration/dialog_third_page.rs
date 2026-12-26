//! Integration tests for the third page of the dialog for new projects and for creating from the dialog, by command and without a window
//! (specs/shell/new-project.md, NEWPROJ-035 to NEWPROJ-045, NEWPROJ-102, NEWPROJ-109 and NEWPROJ-111).

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_host_protocol::{ChosenProjectOption, CreateProjectOutcome, CreationRefusal, MissingOffer, OfferedProjectKind, ProjectKindOptionType};
use serde_json::{Value, json};

use crate::{
    creation_shell::{ADD_NEW, NEW},
    dialog_shell::{
        BACK, CHOOSE_OPTIONS, CLOSE, CLOSE_MESSAGE, CREATE, DIALOG, DialogShell, NEXT, SELECT_KIND, SET_FRAMEWORK, SET_LOCATION, SET_OPTION, SET_PROJECT_NAME,
        SET_SOLUTION, offered,
    },
    new_project_shell::failure,
};

/// The arguments of a command, each as its name and its value.
type Pairs = &'static [(&'static str, &'static str)];

/// The console program for C# in the list of the kinds.
const CONSOLE: &[(&str, &str)] = &[("kind", "console"), ("language", "C#")];

/// The library in the list of the kinds.
const LIBRARY: &[(&str, &str)] = &[("kind", "classlib"), ("language", "C#")];

/// Returns the third page of a dialog that the command `id` has opened over the open solution, for the kind `kind`.
///
/// # Errors
///
/// Returns what did not work.
fn third_page(id: &'static str, kind: &[(&str, &str)]) -> Result<DialogShell, String> {
    let dialog = DialogShell::new()?;
    dialog.open(id)?;
    dialog.act(SELECT_KIND, kind)?;
    dialog.go_to_options()?;
    Ok(dialog)
}

/// Returns the options `pairs` of names and values as a request has them.
fn chosen(pairs: &[(&str, &str)]) -> Vec<ChosenProjectOption> {
    pairs.iter().map(|(name, value)| ChosenProjectOption { name: (*name).to_owned(), value: (*value).to_owned() }).collect()
}

/// Returns the kinds of the tests, of which the first one demands a text.
fn demanding() -> Vec<OfferedProjectKind> {
    let mut kinds = offered();
    let port = kinds.first_mut().and_then(|kind| kind.editions.first_mut()).and_then(|edition| edition.options.iter_mut().find(|option| option.name == "port"));
    if let Some(option) = port {
        (option.option_type, option.is_required, option.default_value) = (ProjectKindOptionType::Text, true, None);
    }
    kinds
}

/// Covers NEWPROJ-035, NEWPROJ-036, NEWPROJ-037 and NEWPROJ-102: the page has the frameworks, the oldest first and the newest one chosen, and the options that
/// one can choose. One that depends on another has no effect at first, and neither ports nor containers are there.
#[test]
fn choose_options_when_the_place_is_right_should_show_what_the_kind_offers() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");
    dialog.go_to_place().expect("the second page opens");
    let before = dialog.field("/options");

    // Act
    dialog.act(CHOOSE_OPTIONS, &[]).expect("the third page opens");

    // Assert
    assert_eq!(before, Value::Null);
    assert_eq!((dialog.field("/page"), dialog.field("/heading"), dialog.field("/place")), (json!("options"), json!("Additional information"), Value::Null));
    let expected = json!({
        "framework": "net11.0",
        "frameworks": [{ "value": "net10.0", "name": ".NET 10.0" }, { "value": "net11.0", "name": ".NET 11.0" }],
        "options": [
            {
                "name": "warm", "displayName": "Warm water", "description": "What warm does.", "type": "yesNo", "choices": [],
                "value": "false", "canChange": true, "problem": null,
            },
            {
                "name": "depth", "displayName": "Depth", "description": "What depth does.", "type": "choice",
                "choices": [{ "value": "low", "displayName": "Low" }, { "value": "high", "displayName": "High" }],
                "value": "low", "canChange": false, "problem": null,
            },
        ],
    });
    assert_eq!(dialog.field("/options"), expected);
    assert_eq!((dialog.field("/canGoOn"), dialog.field("/isCreating"), dialog.field("/failure")), (json!(true), json!(false), Value::Null));
}

/// Covers NEWPROJ-036: a library offers .NET Standard in front, and a kind can have frameworks and no other option.
#[test]
fn choose_options_when_the_kind_is_a_library_should_offer_net_standard_first() {
    // Act
    let dialog = third_page(NEW, LIBRARY).expect("the third page opens");

    // Assert
    let frameworks = dialog.field("/options/frameworks");
    let values: Vec<&Value> = frameworks.as_array().map_or_else(Vec::new, |all| all.iter().map(|framework| &framework["value"]).collect());
    assert_eq!(values, [&json!("netstandard2.1"), &json!("net10.0"), &json!("net11.0")]);
    assert_eq!((dialog.field("/options/framework"), dialog.field("/options/options")), (json!("net11.0"), json!([])));
}

/// Covers NEWPROJ-037 and NEWPROJ-038: what is chosen has its effect at once and is kept when one goes back, and another kind begins anew.
#[test]
fn set_option_when_another_depends_on_it_should_let_that_one_change() {
    // Arrange
    let dialog = third_page(NEW, CONSOLE).expect("the third page opens");

    // Act
    dialog.act(SET_OPTION, &[("name", "warm"), ("value", "true")]).expect("the option is there");
    dialog.act(SET_OPTION, &[("name", "depth"), ("value", "high")]).expect("the option has an effect");
    dialog.act(SET_FRAMEWORK, &[("framework", "net10.0")]).expect("the framework is there");
    let before = dialog.field("/options");
    dialog.act(BACK, &[]).expect("there is a page before");
    let second = dialog.field("/page");
    dialog.act(BACK, &[]).expect("there is a page before");
    let first = dialog.field("/page");
    dialog.go_to_options().expect("the third page opens again");
    let kept = dialog.field("/options");
    dialog.act(BACK, &[]).expect("there is a page before");
    dialog.act(BACK, &[]).expect("there is a page before");
    dialog.act(SELECT_KIND, &[("kind", "console"), ("language", "F#")]).expect("the kind is shown");
    dialog.go_to_options().expect("the third page opens for the other kind");

    // Assert
    assert_eq!((second, first), (json!("place"), json!("kind")));
    assert_eq!((&before["framework"], &before["options"][1]["value"], &before["options"][1]["canChange"]), (&json!("net10.0"), &json!("high"), &json!(true)));
    assert_eq!(kept, before);
    assert_eq!((dialog.field("/options/framework"), dialog.field("/options/options/0/value")), (json!("net11.0"), json!("false")));
}

/// Covers NEWPROJ-102: what the page does not have cannot be chosen, and nothing changes then.
#[test]
fn set_option_when_there_is_no_such_choice_should_fail() {
    let cases: [(&str, &'static str, Pairs); 7] = [
        ("no such framework", SET_FRAMEWORK, &[("framework", "net9.0")]),
        ("no such option", SET_OPTION, &[("name", "cold"), ("value", "true")]),
        ("an option that is not shown", SET_OPTION, &[("name", "enable-docker"), ("value", "true")]),
        ("a number that is not shown", SET_OPTION, &[("name", "port"), ("value", "1")]),
        ("neither yes nor no", SET_OPTION, &[("name", "warm"), ("value", "maybe")]),
        ("no such value", SET_OPTION, &[("name", "depth"), ("value", "deep")]),
        ("an option without an effect", SET_OPTION, &[("name", "depth"), ("value", "high")]),
    ];
    for (case, id, pairs) in cases {
        // Arrange
        let dialog = third_page(NEW, CONSOLE).expect("the third page opens");
        let before = dialog.field("/options");

        // Act
        let outcome = dialog.run(id, pairs);

        // Assert
        assert!(!failure(&outcome).is_empty(), "case: {case}: {outcome:?}");
        assert_eq!(dialog.field("/options"), before, "case: {case}");
    }
}

/// Covers NEWPROJ-040, NEWPROJ-042, NEWPROJ-109 and NEWPROJ-111: "Create" asks for exactly what the three pages say, nothing can be changed meanwhile, and the
/// dialog closes once the new solution is there.
#[test]
fn create_when_everything_is_chosen_should_create_the_project_and_close_the_dialog() {
    // Arrange
    let dialog = third_page(NEW, CONSOLE).expect("the third page opens");
    dialog.act(SET_FRAMEWORK, &[("framework", "net10.0")]).expect("the framework is there");
    dialog.act(SET_OPTION, &[("name", "warm"), ("value", "true")]).expect("the option is there");
    dialog.act(SET_OPTION, &[("name", "depth"), ("value", "high")]).expect("the option has an effect");

    // Act
    dialog.act(CREATE, &[]).expect("the creation starts");
    let meanwhile = (dialog.field("/isCreating"), dialog.field("/canGoOn"), dialog.field("/page"));
    let refused = [(BACK, vec![]), (SET_FRAMEWORK, vec![("framework", "net11.0")]), (CREATE, vec![])].map(|(id, pairs)| dialog.run(id, &pairs));
    let mut host = dialog.creation.creating_host().expect("the host is asked to create");
    let request = host.request.clone();
    host.create();
    let ended = dialog.creation.ended();

    // Assert
    assert_eq!(meanwhile, (json!(true), json!(false), json!("options")));
    assert!(refused.iter().all(|outcome| *outcome != CommandOutcome::Completed), "{refused:?}");
    assert_eq!((request.framework.as_deref(), request.language.as_deref()), (Some("net10.0"), Some("C#")));
    assert_eq!(request.options, chosen(&[("warm", "true"), ("depth", "high")]));
    assert_eq!((request.project_name.as_str(), request.project_folder), ("ConsoleApp1", dialog.creation.path("Projects/ConsoleApp1/ConsoleApp1")));
    assert_eq!(ended["result"], json!("succeeded"), "{ended}");
    assert_eq!(dialog.state(), Value::Null);
    assert!(dialog.creation.open_solution().is_some_and(|path| path.ends_with("ConsoleApp1.slnx")));
}

/// Covers NEWPROJ-109: what has no effect, and what is as the kind has it by itself, is not told.
#[test]
fn create_when_an_option_has_no_effect_should_leave_it_out() {
    // Arrange
    let dialog = third_page(ADD_NEW, CONSOLE).expect("the third page opens");
    dialog.act(SET_OPTION, &[("name", "warm"), ("value", "true")]).expect("the option is there");
    dialog.act(SET_OPTION, &[("name", "depth"), ("value", "high")]).expect("the option has an effect");
    dialog.act(SET_OPTION, &[("name", "warm"), ("value", "false")]).expect("the option is there");

    // Act
    dialog.act(CREATE, &[]).expect("the creation starts");

    // Assert
    let host = dialog.creation.creating_host().expect("the host is asked to create");
    assert_eq!((host.request.options, host.request.solution), (Vec::new(), None));
}

/// Covers NEWPROJ-035: a kind without any option is created from the second page.
#[test]
fn create_when_the_kind_has_no_option_should_work_on_the_second_page() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");
    dialog.act(SELECT_KIND, &[("kind", "river")]).expect("the kind is shown");
    dialog.go_to_place().expect("the second page opens");

    // Act
    let no_third_page = dialog.run(CHOOSE_OPTIONS, &[]);
    dialog.act(CREATE, &[]).expect("the creation starts");
    dialog.tell(offered()).expect("the creation asks for the kinds");
    let mut host = dialog.creation.asked_to_create().expect("the host is asked to create");
    host.create();
    let ended = dialog.creation.ended();

    // Assert
    assert_ne!(no_third_page, CommandOutcome::Completed);
    assert_eq!((host.request.framework, host.request.options), (None, Vec::new()));
    assert_eq!((ended["result"].clone(), dialog.state()), (json!("succeeded"), Value::Null), "{ended}");
}

/// Covers NEWPROJ-045, NEWPROJ-057 and NEWPROJ-111: after a failure the dialog has a message and is as before, so that one can change something and try again.
#[test]
fn create_when_the_sdk_refuses_should_say_why_and_keep_everything() {
    // Arrange
    let dialog = third_page(NEW, CONSOLE).expect("the third page opens");
    dialog.act(SET_OPTION, &[("name", "warm"), ("value", "true")]).expect("the option is there");
    let before = dialog.field("/options");
    dialog.act(CREATE, &[]).expect("the creation starts");
    let mut host = dialog.creation.creating_host().expect("the host is asked to create");
    let reason = CreationRefusal::NotOffered {
        missing: MissingOffer::Framework,
        name: "net11.0".to_owned(),
        sdk_version: "10.0.100".to_owned(),
        global_json_path: Some("global.json".to_owned()),
    };

    // Act
    host.respond(CreateProjectOutcome::Refused { reason });
    dialog.creation.ended();
    dialog.looked_for_options().expect("the disk answers");
    let failed = (dialog.field("/failure"), dialog.field("/options"), dialog.field("/page"), dialog.field("/canGoOn"));
    dialog.act(CLOSE_MESSAGE, &[]).expect("the message is there");
    let closed = dialog.field("/failure");
    dialog.act(CREATE, &[]).expect("the creation starts again");
    dialog.creation.creating_host().expect("the host is asked again").create();
    dialog.creation.ended();

    // Assert
    let message = failed.0.as_str().unwrap_or_default();
    assert!(message.contains("10.0.100") && message.contains("net11.0") && message.contains("global.json"), "{message}");
    assert_eq!((failed.1, failed.2, failed.3), (before, json!("options"), json!(true)));
    assert_eq!((closed, dialog.state()), (Value::Null, Value::Null));
}

/// Covers NEWPROJ-041 and NEWPROJ-111: Cancel in the question about unsaved changes goes back to the dialog, without a message.
#[test]
fn create_when_the_question_is_cancelled_should_go_back_to_the_dialog() {
    // Arrange
    let dialog = third_page(NEW, CONSOLE).expect("the third page opens");
    dialog.creation.shell.change_solution_file(Ok(""));
    dialog.act(CREATE, &[]).expect("the creation starts");
    dialog.creation.tell_kinds().expect("the kinds are asked for");

    // Act
    let question = dialog.creation.wait_for_question();
    dialog.creation.answer(CommandOrigin::User, "cancel");
    let ended = dialog.creation.ended();
    dialog.looked_for_options().expect("the disk answers");

    // Assert
    assert!(question.is_some());
    assert_eq!(ended["result"], json!("cancelled"), "{ended}");
    let shown = (dialog.field("/page"), dialog.field("/failure"), dialog.field("/isCreating"), dialog.field("/canGoOn"));
    assert_eq!(shown, (json!("options"), Value::Null, json!(false), json!(true)));
    assert_eq!(dialog.creation.below("Projects"), [""; 0]);
}

/// Covers NEWPROJ-003 and NEWPROJ-111: closing the dialog while the project is created cancels that, and nothing is left.
#[test]
fn close_dialog_when_a_project_is_created_should_cancel_it() {
    // Arrange
    let dialog = third_page(NEW, CONSOLE).expect("the third page opens");
    dialog.act(CREATE, &[]).expect("the creation starts");
    let mut host = dialog.creation.creating_host().expect("the host is asked to create");
    host.plan_honestly();
    host.write();

    // Act
    dialog.act(CLOSE, &[]).expect("the dialog closes on every page");
    let ended = dialog.creation.ended();

    // Assert
    assert_eq!((ended["result"].clone(), dialog.state()), (json!("cancelled"), Value::Null), "{ended}");
    assert!(dialog.creation.below("Projects").is_empty(), "{:?}", dialog.creation.below("Projects"));
}

/// Covers NEWPROJ-090 and NEWPROJ-111: what is refused at once is said in the same way.
#[test]
fn create_when_another_project_is_being_created_should_say_so() {
    // Arrange
    let dialog = third_page(NEW, CONSOLE).expect("the third page opens");
    dialog.creation.begin_gate(false, true).expect("the other creation starts");

    // Act
    let outcome = dialog.run(CREATE, &[]);

    // Assert
    assert!(!failure(&outcome).is_empty(), "{outcome:?}");
    assert_eq!(dialog.field("/failure"), json!(failure(&outcome)));
    assert_eq!((dialog.field("/page"), dialog.field("/isCreating")), (json!("options"), json!(false)));
}

/// Covers NEWPROJ-036, NEWPROJ-037 and NEWPROJ-109: what a person has created with is the first choice the next time: the framework for every kind that offers
/// it, the options for the same kind.
#[test]
fn choose_options_when_a_project_was_created_should_begin_with_its_choices() {
    // Arrange
    let dialog = third_page(ADD_NEW, CONSOLE).expect("the third page opens");
    dialog.act(SET_FRAMEWORK, &[("framework", "net10.0")]).expect("the framework is there");
    dialog.act(SET_OPTION, &[("name", "warm"), ("value", "true")]).expect("the option is there");
    dialog.act(CREATE, &[]).expect("the creation starts");
    dialog.creation.creating_host().expect("the host is asked to create").create();
    dialog.creation.ended();

    // Act
    dialog.open(NEW).expect("the dialog opens again");
    dialog.go_to_options().expect("the third page opens");
    let same = (dialog.field("/options/framework"), dialog.field("/options/options/0/value"));
    dialog.act(BACK, &[]).expect("there is a page before");
    dialog.act(BACK, &[]).expect("there is a page before");
    dialog.act(SELECT_KIND, &[("kind", "console"), ("language", "F#")]).expect("the kind is shown");
    dialog.go_to_options().expect("the third page opens");

    // Assert
    assert_eq!(same, (json!("net10.0"), json!("true")));
    assert_eq!((dialog.field("/options/framework"), dialog.field("/options/options/0/value")), (json!("net10.0"), json!("false")));
}

/// Covers NEWPROJ-037 and NEWPROJ-109: a text that the kind demands has to be filled in before anything can be created.
#[test]
fn set_option_when_the_kind_demands_a_text_should_let_one_create_once_it_is_there() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.run(NEW, &[]);
    dialog.tell(demanding()).expect("the kinds are asked for");
    dialog.go_to_options().expect("the third page opens");
    let text_of = |field: &str| dialog.field(&format!("/options/options/2/{field}"));

    // Act
    let empty = (text_of("value"), text_of("problem"), dialog.field("/canGoOn"));
    let refused = dialog.run(CREATE, &[]);
    dialog.act(SET_OPTION, &[("name", "port"), ("value", "a=b\nc")]).expect("the option is there");
    let filled = (text_of("problem"), dialog.field("/canGoOn"));
    dialog.act(CREATE, &[]).expect("the creation starts");
    let host = dialog.creation.creating_host().expect("the host is asked to create");

    // Assert
    assert_eq!((empty.0, empty.2), (Value::Null, json!(false)));
    assert!(empty.1.is_string() && refused != CommandOutcome::Completed, "{refused:?}");
    assert_eq!(filled, (Value::Null, json!(true)));
    assert_eq!(host.request.options, chosen(&[("port", "a=b\nc")]), "the text is told as it is");
}

/// Covers NEWPROJ-102: a command of the third page fails on the others, and one of the others on the third.
#[test]
fn dialog_commands_when_the_third_page_is_not_shown_should_fail() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");
    let option_commands: [(&'static str, Pairs); 4] =
        [(SET_FRAMEWORK, &[("framework", "net10.0")]), (SET_OPTION, &[("name", "warm"), ("value", "true")]), (CREATE, &[]), (CLOSE_MESSAGE, &[])];

    // Act
    let on_first = option_commands.map(|(id, pairs)| dialog.run(id, pairs));
    dialog.go_to_place().expect("the second page opens");
    let on_second = option_commands.map(|(id, pairs)| dialog.run(id, pairs));
    dialog.act(CHOOSE_OPTIONS, &[]).expect("the third page opens");
    let on_third = [(NEXT, vec![]), (CHOOSE_OPTIONS, vec![]), (SET_PROJECT_NAME, vec![("text", "River")])].map(|(id, pairs)| dialog.run(id, &pairs));

    // Assert
    for outcomes in [&on_first[..], &on_second[..], &on_third[..]] {
        assert!(outcomes.iter().all(|outcome| *outcome != CommandOutcome::Completed), "{outcomes:?}");
    }
    assert_eq!(dialog.field("/page"), json!("options"));
}

/// Covers NEWPROJ-108 and NEWPROJ-111: when the open solution that the project was to go to closes, the dialog goes back to the second page.
#[test]
fn dialog_when_the_chosen_solution_closes_on_the_third_page_should_go_back_to_the_second() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");
    dialog.go_to_place().expect("the second page opens");
    dialog.act(SET_SOLUTION, &[("solution", "open")]).expect("a solution is open");
    dialog.looked().expect("the disk answers");
    dialog.act(CHOOSE_OPTIONS, &[]).expect("the third page opens");

    // Act
    dialog.creation.shell.run("file.close-solution", &[]);
    dialog.looked().expect("the disk answers");

    // Assert
    assert_eq!((dialog.field("/page"), dialog.field("/place/solution")), (json!("place"), json!("new")));
}

/// Covers NEWPROJ-111: when the folder has been filled by the time the creation fails, the dialog goes back to the second page, which says so.
#[test]
fn create_when_the_folder_is_in_the_way_by_now_should_go_back_to_the_second_page() {
    // Arrange
    let dialog = third_page(NEW, CONSOLE).expect("the third page opens");
    dialog.creation.shell.files.write("Projects/ConsoleApp1/ConsoleApp1/River.txt", "water");

    // Act
    dialog.act(CREATE, &[]).expect("the creation starts");
    let ended = dialog.creation.ended();
    dialog.looked().expect("the disk answers");

    // Assert
    assert_eq!(ended["result"], json!("failed"), "{ended}");
    assert_eq!((dialog.field("/page"), dialog.field("/canGoOn")), (json!("place"), json!(false)));
    assert!(dialog.field("/failure").is_string() && dialog.field("/place/folderProblem").is_string(), "{}", dialog.state());
}

/// Covers NEWPROJ-102: an agent reads that the third page is shown and whether a project is created, and nothing of what is chosen or said there.
#[test]
fn dialog_when_an_agent_reads_the_third_page_should_keep_the_options() {
    // Arrange
    let dialog = third_page(NEW, CONSOLE).expect("the third page opens");
    let elsewhere = dialog.creation.shell.state_for_an_agent(DIALOG);
    dialog.act(CREATE, &[]).expect("the creation starts");
    let mut host = dialog.creation.creating_host().expect("the host is asked to create");

    // Act
    let creating = dialog.creation.shell.state_for_an_agent(DIALOG);
    host.respond(CreateProjectOutcome::Failed { message: "The river is dry.".to_owned() });
    dialog.creation.ended();
    let is_said = dialog.field("/failure").is_string();
    let failed = dialog.creation.shell.state_for_an_agent(DIALOG);

    // Assert
    assert_eq!((&elsewhere["page"], &elsewhere["heading"], &elsewhere["isCreating"]), (&json!("options"), &json!("Additional information"), &json!(false)));
    assert_eq!((&elsewhere["options"], &elsewhere["canGoOn"], &elsewhere["place"]), (&Value::Null, &Value::Null, &Value::Null));
    assert_eq!((&creating["isCreating"], &failed["isCreating"], &failed["failure"]), (&json!(true), &json!(false), &Value::Null));
    assert!(is_said, "a person reads why: {}", dialog.state());
}

/// Covers NEWPROJ-038: the place that was typed is still there after the third page.
#[test]
fn back_when_the_third_page_is_shown_should_keep_the_place() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");
    dialog.go_to_place().expect("the second page opens");
    dialog.act(SET_PROJECT_NAME, &[("text", "River")]).expect("the box is there");
    dialog.act(SET_LOCATION, &[("text", &dialog.creation.path("Elsewhere"))]).expect("the box is there");
    dialog.looked().expect("the disk answers");
    let before = dialog.field("/place");

    // Act
    dialog.act(CHOOSE_OPTIONS, &[]).expect("the third page opens");
    dialog.act(BACK, &[]).expect("there is a page before");

    // Assert
    assert_eq!(dialog.field("/place"), before);
}
