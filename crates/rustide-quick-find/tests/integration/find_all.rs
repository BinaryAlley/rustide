//! Integration tests for Find All of Quick Find, which is the search of another feature: Find in Files (QUICKFIND-017). It is there only by its command, and
//! `rustide` has the test with the feature itself.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOutcome, CommandParameter, ParameterKind};
use rustide_user_interface::CommandDispatcher;

use crate::quick_find_shell::{FIND_ALL, QuickFindShell};

/// The names of what the command of Find in Files takes and the tests look at.
const NAMES: [&str; 5] = ["text", "matchCase", "matchWholeWord", "useRegularExpressions", "lookIn"];

/// What the command of Find in Files takes. With `isApart` it leaves the window "Find and Replace" alone (QUICKFIND-035), which is tested in `rustide`.
const PARAMETERS: &[CommandParameter] =
    &[parameter(NAMES[0]), parameter(NAMES[1]), parameter(NAMES[2]), parameter(NAMES[3]), parameter(NAMES[4]), parameter("isApart")];

/// Returns the parameter `name`.
const fn parameter(name: &'static str) -> CommandParameter {
    CommandParameter { name, description: "", kind: ParameterKind::Text, is_required: false }
}

/// The arguments of each search that was started.
type Searches = Rc<RefCell<Vec<BTreeMap<&'static str, String>>>>;

/// Registers the command `find-in-files.find-all` of a feature that only notes what it is asked for.
///
/// # Errors
///
/// Returns that there is such a command already.
fn register_find_in_files(shell: &QuickFindShell) -> Result<Searches, CommandError> {
    let searches = Searches::default();
    let noted = Rc::clone(&searches);
    let handler = Rc::new(move |arguments: &CommandArguments, _: &mut _| {
        let given = NAMES.into_iter().filter_map(|name| Some((name, arguments.get(name)?.to_owned()))).collect();
        noted.borrow_mut().push(given);
        Ok(())
    });
    let command = Command::new(CommandId::new("find-in-files.find-all"), "Find All in Files").with_parameters(PARAMETERS);
    shell.context.update(|app| CommandDispatcher::register(app, command, Some(handler)))?;
    Ok(searches)
}

/// Covers QUICKFIND-005 and QUICKFIND-017: the same text and options, in the document only, and the text joins the earlier ones.
#[test]
fn find_all_when_find_in_files_is_there_should_search_the_document_with_it() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let searches = register_find_in_files(&shell).expect("the command is free");
    shell.open("Shop.txt", "cart one\ncart two\n").expect("the file opens");
    shell.find("c.rt");
    shell.choose("matchCase", "true");
    shell.choose("useRegularExpressions", "true");

    // Act
    shell.run(FIND_ALL, &[]);

    // Assert
    let expected = [("text", "c.rt"), ("matchCase", "true"), ("matchWholeWord", "false"), ("useRegularExpressions", "true"), ("lookIn", "current-document")];
    assert_eq!(*searches.borrow(), [expected.into_iter().map(|(name, value)| (name, value.to_owned())).collect()]);
    assert_eq!(shell.earlier_texts(), ["c.rt"]);
}

/// Covers QUICKFIND-017 and AGENTS.md rule 60: without the feature the command is off and says so, and everything else works.
#[test]
fn find_all_when_find_in_files_is_missing_should_be_disabled() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", "cart one\ncart two\n").expect("the file opens");
    shell.find("cart");
    let without = shell.is_enabled(FIND_ALL);

    // Act
    let outcome = shell.run(FIND_ALL, &[]);

    // Assert
    assert!(!without);
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    register_find_in_files(&shell).expect("the command is free");
    assert!(shell.is_enabled(FIND_ALL), "the feature is there now");
}
