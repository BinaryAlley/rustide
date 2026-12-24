//! Integration tests for [`PathDialog`]: what the operating system's dialog is asked for, and what becomes of the answer (FINDFILES-081, FINDFILES-085,
//! EDITOR-079, GITBASE-098). gpui's test platform answers, so no dialog opens.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{PathPromptOptions, TestAppContext};
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_user_interface::{CommandDispatcher, PathDialog, StatusMessage, fail_path_dialogs};

/// What the button says that takes the file or the folder.
const BUTTON: &str = "Take It";

/// Both kinds of the dialog.
const BOTH: [PathDialog; 2] = [PathDialog::File(BUTTON), PathDialog::Folder(BUTTON)];

/// What the status bar says before a step that may change it.
const UNTOUCHED: &str = "nothing has changed this message";

/// Every path that was taken, with the origin that it was taken for.
type Taken = Rc<RefCell<Vec<(PathBuf, CommandOrigin)>>>;

/// Returns an application whose status bar says [`UNTOUCHED`].
fn application() -> TestAppContext {
    let context = TestAppContext::single();
    context.update(|app| StatusMessage::set(app, UNTOUCHED));
    context
}

/// Opens `dialog` on behalf of `origin`. What is chosen there joins the returned list, and then `outcome` is returned for it.
fn ask(context: &TestAppContext, dialog: PathDialog, origin: CommandOrigin, outcome: Result<(), String>) -> Taken {
    let taken = Taken::default();
    let taking = Rc::clone(&taken);
    context.update(|app| {
        CommandDispatcher::run_for(app, origin, |origin_app| {
            dialog.ask(origin_app, move |path, taking_app| {
                taking.borrow_mut().push((path, CommandDispatcher::origin(taking_app)));
                outcome
            });
        });
    });
    context.run_until_parked();
    taken
}

/// Answers the dialog that was opened first with `chosen` and lets what follows from it happen.
fn answer(context: &TestAppContext, chosen: Option<PathBuf>) {
    context.simulate_path_prompt_response(|_| chosen.map(|path| vec![path]));
    context.run_until_parked();
}

/// Returns the text of the status bar.
fn status(context: &TestAppContext) -> String {
    context.read(|app| StatusMessage::text(app).to_string())
}

/// Covers FINDFILES-081 and EDITOR-079: the dialog asks for one file or for one folder, as its kind says, and its button has the given text. The path is
/// taken once, when it is chosen and not before, and nothing is said about it.
#[test]
fn ask_when_a_path_is_chosen_should_give_that_one_to_its_owner() {
    for dialog in BOTH {
        // Arrange
        let context = application();
        let chosen = PathBuf::from("Shop").join("Chosen");
        let taken = ask(&context, dialog, CommandOrigin::User, Ok(()));
        let while_open = taken.borrow().clone();
        let mut asked = None;

        // Act
        context.simulate_path_prompt_response(|options: &PathPromptOptions| {
            asked = Some((options.files, options.directories, options.multiple, options.prompt.clone()));
            Some(vec![chosen.clone()])
        });
        context.run_until_parked();

        // Assert
        let is_for_files = matches!(dialog, PathDialog::File(_));
        assert_eq!(asked, Some((is_for_files, !is_for_files, false, Some(BUTTON.into()))), "{dialog:?}");
        assert_eq!(while_open, Vec::new(), "{dialog:?}");
        assert_eq!(taken.take(), [(chosen, CommandOrigin::User)], "{dialog:?}");
        assert_eq!((status(&context).as_str(), context.did_prompt_for_paths()), (UNTOUCHED, false), "{dialog:?}");
    }
}

/// Covers FINDFILES-081: when nothing is chosen, nothing is taken and nothing is said.
#[test]
fn ask_when_nothing_is_chosen_should_do_nothing() {
    for dialog in BOTH {
        // Arrange
        let context = application();
        let taken = ask(&context, dialog, CommandOrigin::User, Err("it was taken".to_owned()));

        // Act
        answer(&context, None);

        // Assert
        assert_eq!((taken.take(), status(&context).as_str()), (Vec::new(), UNTOUCHED), "{dialog:?}");
    }
}

/// Covers AGENTS.md rule 30: when the chosen path cannot be taken, the status bar says why, in the words of whoever took it.
#[test]
fn ask_when_the_chosen_path_cannot_be_taken_should_say_why() {
    for dialog in BOTH {
        // Arrange
        let context = application();
        let reason = "The folder Chosen is closed.";
        let taken = ask(&context, dialog, CommandOrigin::User, Err(reason.to_owned()));

        // Act
        answer(&context, Some(PathBuf::from("Chosen")));

        // Assert
        assert_eq!((taken.borrow().len(), status(&context).as_str()), (1, reason), "{dialog:?}");
    }
}

/// Covers GITBASE-098: the path is taken on behalf of whoever wanted the dialog, also when somebody else has wanted one since. It lends nobody the rights of
/// another, and is over afterwards.
#[test]
fn ask_when_several_want_a_dialog_should_take_each_path_for_its_own() {
    // Arrange
    let context = application();
    let agents = [1, 2].map(|number| CommandOrigin::Agent(Some(AgentConnectionId::new(number))));
    let origins = [agents[0], CommandOrigin::User, agents[1], CommandOrigin::Rustide];
    let all_taken = origins.map(|origin| ask(&context, PathDialog::File(BUTTON), origin, Ok(())));

    // Act
    for number in 0..origins.len() {
        answer(&context, Some(PathBuf::from(format!("Chosen{number}"))));
    }

    // Assert
    for (number, (taken, origin)) in all_taken.iter().zip(origins).enumerate() {
        assert_eq!(taken.take(), [(PathBuf::from(format!("Chosen{number}")), origin)]);
    }
    assert_eq!(context.read(CommandDispatcher::origin), CommandOrigin::Rustide);
}

/// Covers BREAKPOINT-071: the dialog for a new file starts in the given folder, and gives the path that is chosen there once, or nothing when none is.
#[test]
fn ask_for_new_file_when_it_is_answered_should_give_the_path_to_its_owner() {
    for chosen in [Some(PathBuf::from("Shop").join("Kept.json")), None] {
        // Arrange
        let context = application();
        let taken = Taken::default();
        let taking = Rc::clone(&taken);
        let mut started_in = None;
        context.update(|app| {
            CommandDispatcher::run_for(app, CommandOrigin::User, |origin_app| {
                PathDialog::ask_for_new_file(origin_app, Path::new("Shop"), "Shop.json", move |path, taking_app| {
                    taking.borrow_mut().push((path, CommandDispatcher::origin(taking_app)));
                    Ok(())
                });
            });
        });
        context.run_until_parked();
        let is_open = context.did_prompt_for_new_path();

        // Act
        context.simulate_new_path_selection(|folder| {
            started_in = Some(folder.to_path_buf());
            chosen.clone()
        });
        context.run_until_parked();

        // Assert
        assert_eq!((is_open, started_in), (true, Some(PathBuf::from("Shop"))));
        assert_eq!(taken.take(), chosen.map(|path| (path, CommandOrigin::User)).into_iter().collect::<Vec<_>>());
        assert_eq!(status(&context), UNTOUCHED);
    }
}

/// Covers BREAKPOINT-071 and FINDFILES-085: when the dialog for a new file cannot be opened, the status bar says so.
#[test]
fn ask_for_new_file_when_the_dialog_cannot_be_opened_should_say_why() {
    // Arrange
    let context = application();
    context.update(|app| fail_path_dialogs(app, "no portal"));

    // Act
    context.update(|app| PathDialog::ask_for_new_file(app, Path::new("Shop"), "Shop.json", |_, _| Err("it was taken".to_owned())));
    context.run_until_parked();

    // Assert
    let message = status(&context);
    assert!(message.contains("file") && message.contains("no portal"), "{message:?}");
    assert!(!context.did_prompt_for_new_path());
}

/// Covers FINDFILES-085: when the dialog cannot be opened, the status bar says which one and why, in one line, and nothing is taken.
#[test]
fn ask_when_the_dialog_cannot_be_opened_should_say_which_and_why() {
    for (dialog, sought) in BOTH.into_iter().zip(["file", "folder"]) {
        // Arrange
        let context = application();
        context.update(|app| fail_path_dialogs(app, "no portal\nanswers"));

        // Act
        let taken = ask(&context, dialog, CommandOrigin::User, Ok(()));

        // Assert
        let message = status(&context);
        assert_eq!((taken.take(), context.did_prompt_for_paths()), (Vec::new(), false), "{dialog:?}");
        assert!([sought, "no portal", "answers"].iter().all(|part| message.contains(part)) && !message.contains('\n'), "{dialog:?}: {message:?}");
    }
}
