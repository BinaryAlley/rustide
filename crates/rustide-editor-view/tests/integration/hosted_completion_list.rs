//! Integration tests for the completion list of views outside the editor: which commands come to them, and completing a text that is in no document
//! (specs/debugger/immediate.md, IMMEDIATE-034 and IMMEDIATE-036).

use std::{cell::RefCell, rc::Rc, sync::Arc};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::{CompletionAction, editor_of, is_command_of_list, register_completion_host};
use rustide_language::{CompletionItemId, CompletionTrigger, fixtures::FakeLanguageService};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_user_interface::{CommandDispatcher, active_document};

use crate::editor_fixture::EditorFixture;

/// The file of the tests.
const GARDEN: &str = "class Garden\n{\n}\n";

/// Covers IMMEDIATE-036: a command of the open list that names no document comes to the first view that has a list, for a person. With a document, for an
/// agent, and when no view has a list, it is the editor's, as the commands always are that work without a list.
#[test]
fn list_commands_when_a_view_outside_the_editor_has_a_list_should_go_there_for_a_person_only() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.open("Garden.cs", GARDEN).expect("the file opens").to_string_lossy().into_owned();
    let taken: Rc<RefCell<Vec<(&str, CompletionAction)>>> = Rc::default();
    fixture.context.update(|app| {
        for name in ["without a list", "with a list", "behind it"] {
            let host_taken = Rc::clone(&taken);
            let host = move |action, _: &CommandArguments, _: &mut _| {
                (name != "without a list" && action != CompletionAction::Close).then(|| {
                    host_taken.borrow_mut().push((name, action));
                    if action == CompletionAction::Commit { Err("nothing is chosen".to_owned()) } else { Ok(()) }
                })
            };
            register_completion_host(app, Rc::new(host));
        }
    });
    let as_an_agent = || {
        fixture.context.update(|app| {
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
                CommandDispatcher::run(CommandId::new("completion.select-next"), &CommandArguments::default(), agent_app)
            })
        })
    };

    // Act
    let to_view = [fixture.run("completion.select-next", &[]), fixture.run("completion.commit", &[])];
    let to_editor = [
        fixture.run("completion.select-next", &[("path", &path)]),
        as_an_agent(),
        fixture.run("completion.close", &[]),
        fixture.run("edit.complete-word", &[]),
        fixture.run("edit.list-members", &[]),
    ];

    // Assert
    assert_eq!(to_view, [CommandOutcome::Completed, CommandOutcome::Failed { message: "nothing is chosen".to_owned() }]);
    assert!(to_editor.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "the editor has no list: {to_editor:?}");
    assert_eq!(*taken.borrow(), [("with a list", CompletionAction::SelectNext), ("with a list", CompletionAction::Commit)]);
}

/// Covers IMMEDIATE-034 with AGENTS.md rule 25: the place goes with its text, and a version that the text never had is refused. A file without a language
/// service has no names to offer.
#[test]
fn complete_input_when_the_document_was_edited_should_ask_at_the_moved_place() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Garden.cs", GARDEN).expect("the file opens");
    let version = TextVersion::new(fixture.version());
    let place = GARDEN.find('{').unwrap_or_default();
    fixture.run("editor.set-selection", &[("anchor", "0")]);
    fixture.run("editor.insert-text", &[("text", "// é\n")]);
    let ask = |given: TextVersion| {
        fixture.context.update(|app| {
            let editor = editor_of(&active_document(app).ok_or("no document is open")?)?;
            let input = TextSnapshot::new("de", TextVersion::new(4));
            editor.update(app, |view, _| {
                let described = view.describe_completion_item(CompletionItemId::new(0)).is_some();
                let place_then = (ByteOffset::new(place), given);
                view.complete_input(place_then, &input, ByteOffset::new(2), CompletionTrigger::Invoked).map(|_| described)
            })
        })
    };

    // Act
    let asked = ask(version);
    let unknown = ask(TextVersion::new(9_999));
    fixture.open("notes.txt", GARDEN).expect("the file opens");
    let without_language = ask(version);

    // Assert
    assert_eq!(asked, Ok(true));
    assert!(unknown.is_err() && without_language.is_err(), "{unknown:?}, {without_language:?}");
    let calls: Vec<_> = service.input_completions().into_iter().map(|call| (call.snapshot.to_text(), call.place.get(), call.input.to_text())).collect();
    assert_eq!(calls, [(format!("// é\n{GARDEN}"), place + "// é\n".len(), "de".to_owned())]);
}

/// Covers VARIABLES-137: the commands that work on an open list are told from those that ask for one and from every other command.
#[test]
fn is_command_of_list_when_a_command_needs_an_open_list_should_say_so() {
    // Arrange
    let of_list = ["completion.select-next", "completion.select-previous", "completion.commit", "completion.commit-or-new-line", "completion.close"];
    let others = ["edit.complete-word", "edit.list-members", "edit.undo", "completion", ""];

    // Act
    let answers = of_list.iter().chain(&others).map(|command| is_command_of_list(CommandId::new(command)));

    // Assert
    assert_eq!(answers.filter(|is_of_list| *is_of_list).count(), of_list.len());
    assert!(of_list.iter().all(|command| is_command_of_list(CommandId::new(command))));
}
