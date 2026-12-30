//! Integration tests for Compare With... of the Solution Explorer (COMPARE-066, SECTX-023), with a stand-in for the feature that compares files.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::VisualTestContext;
use rustide_commands::{Command, CommandId, CommandOutcome, CommandParameter, ParameterKind};
use rustide_user_interface::CommandDispatcher;

use crate::search_shell::SearchShell;

/// The command of a file's context menu.
const COMPARE_WITH: &str = "solution-explorer.compare-with";

/// The command of the feature that compares files.
const COMPARE_FILES: &str = "comparison.compare-files";

/// The parameters of the stand-in, which are those that the feature gives its command.
const PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "leftPath", description: "The left file.", kind: ParameterKind::Text, is_required: true },
    CommandParameter { name: "rightPath", description: "The right file.", kind: ParameterKind::Text, is_required: true },
];

/// The left and the right path of each comparison.
pub(crate) type Compared = Rc<RefCell<Vec<(String, String)>>>;

/// Returns the shell with the sample solution loaded and every node of it expanded, and the window.
fn open_shell() -> Result<(SearchShell, VisualTestContext), String> {
    let mut shell = SearchShell::with_solution()?;
    let window = shell.open_window();
    for project in ["Sample.App", "Sample.Library"] {
        shell.run_on("solution-explorer.expand-all-descendants", project);
    }
    Ok((shell, window))
}

/// Registers a stand-in for the command that compares files, which ends as `result` says, and returns what it was run with.
pub(crate) fn register_comparing(shell: &SearchShell, result: Result<(), String>) -> Compared {
    let compared = Compared::default();
    let recorded = Rc::clone(&compared);
    let registered = shell.context.update(|app| {
        CommandDispatcher::register(
            app,
            Command::new(CommandId::new(COMPARE_FILES), "Compare Two Files").with_parameters(PARAMETERS),
            Some(Rc::new(move |arguments, _| {
                let path = |name: &str| arguments.get(name).unwrap_or_default().to_owned();
                recorded.borrow_mut().push((path("leftPath"), path("rightPath")));
                result.clone()
            })),
        )
    });
    assert_eq!(registered.map_err(|error| error.to_string()), Ok(()), "the stand-in registers");
    compared
}

/// Answers the operating system's dialog, which has to be open for one file, with `file`, or closes it without one.
fn answer_dialog(shell: &SearchShell, file: Option<PathBuf>) {
    assert!(shell.context.did_prompt_for_paths(), "nobody is asked for a file");
    shell.context.simulate_path_prompt_response(|options| {
        assert_eq!((options.files, options.directories, options.multiple), (true, false, false), "the dialog does not ask for one file");
        file.map(|path| vec![path])
    });
    shell.context.run_until_parked();
}

/// Covers COMPARE-066: the file that is chosen is the left one, and the one the command was run on the right one.
#[test]
fn compare_with_when_a_file_is_chosen_should_compare_it_with_the_selected_one() {
    // Arrange
    let (shell, _window) = open_shell().expect("the shell can be set up");
    let compared = register_comparing(&shell, Ok(()));
    let chosen = PathBuf::from("Chosen.cs");
    shell.run_on("solution-explorer.select-node", "Customer.cs");

    // Act
    let outcome = shell.run(COMPARE_WITH, &[]);
    assert_eq!(outcome, CommandOutcome::Completed);
    answer_dialog(&shell, Some(chosen));

    // Assert
    let compared = compared.borrow();
    let names: Vec<_> = compared.iter().map(|(left, right)| (left.as_str(), Path::new(right).file_name().and_then(|name| name.to_str()))).collect();
    assert_eq!(names, [("Chosen.cs", Some("Customer.cs"))]);
}

/// Covers COMPARE-066: nothing is compared when the user chooses no file, and what the comparison refuses is said.
#[test]
fn compare_with_when_nothing_comes_of_it_should_compare_nothing_or_say_why() {
    // Arrange
    let (shell, _window) = open_shell().expect("the shell can be set up");
    let compared = register_comparing(&shell, Err("Both are the same file.".to_owned()));

    // Act
    shell.run_on(COMPARE_WITH, "Customer.cs");
    answer_dialog(&shell, None);
    let after_closing = compared.borrow().len();
    shell.run_on(COMPARE_WITH, "Customer.cs");
    answer_dialog(&shell, Some(PathBuf::from("Customer.cs")));

    // Assert
    assert_eq!((after_closing, compared.borrow().len()), (0, 1));
    assert_eq!(shell.status(), "Both are the same file.");
}

/// Covers COMPARE-066: what is no file cannot be compared, the reason names the node, and nobody is asked for a file.
#[test]
fn compare_with_when_the_node_is_no_file_should_refuse_it() {
    // Arrange
    let (shell, _window) = open_shell().expect("the shell can be set up");
    register_comparing(&shell, Ok(()));

    // Act
    let outcome = shell.run_on(COMPARE_WITH, "Sample.App");

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Sample.App")), "{outcome:?}");
    assert!(!shell.context.did_prompt_for_paths());
}

/// Covers COMPARE-066 and AGENTS.md rule 30: without the feature that compares files nobody is asked for one.
#[test]
fn compare_with_when_nothing_compares_files_should_not_ask_for_one() {
    // Arrange
    let (shell, _window) = open_shell().expect("the shell can be set up");

    // Act
    let is_enabled = shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(COMPARE_WITH)));
    let outcome = shell.run_on(COMPARE_WITH, "Customer.cs");

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert!(!is_enabled, "its row in the menu is not dimmed");
    assert!(!shell.context.did_prompt_for_paths());
}
