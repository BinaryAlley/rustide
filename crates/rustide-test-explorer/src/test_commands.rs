//! The commands of the Test Explorer and of the Test menu with what an agent needs for each (TESTEXP-113), and the menus they stand in.

use std::rc::Rc;

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandOutcome, CommandParameter, MenuItem, ParameterKind, PermissionNeed};
use rustide_user_interface::{CommandDispatcher, CommandHandler, GroupPlace, MenuGroup, RUN_PROGRAMS, RegistrationError, SHOW_OPTIONS, register_menu_group};

/// The key context of the window, in which the shortcuts of its list work.
pub(crate) const TEST_EXPLORER_KEY_CONTEXT: &str = "TestExplorer";

/// The key context of a text editor, in which the shortcut of [`RUN_AT_CARET`] works. The editor names it, and a feature does not reach into the editor.
const EDITOR_KEY_CONTEXT: &str = "Editor";

/// View > Test Explorer and Test > Test Explorer.
pub(crate) const SHOW_TEST_EXPLORER: CommandId = CommandId::new("view.test-explorer");
/// Selects rows of the list.
pub(crate) const SELECT: CommandId = CommandId::new("test.select");
/// Unfolds the selected groups.
pub(crate) const EXPAND: CommandId = CommandId::new("test.expand");
/// Folds the selected groups.
pub(crate) const COLLAPSE: CommandId = CommandId::new("test.collapse");
/// Unfolds all groups.
pub(crate) const EXPAND_ALL: CommandId = CommandId::new("test.expand-all");
/// Folds all groups.
pub(crate) const COLLAPSE_ALL: CommandId = CommandId::new("test.collapse-all");
/// Makes the selected tests not run.
pub(crate) const CLEAR_RESULTS: CommandId = CommandId::new("test.clear-results");
/// Makes all tests that the filters show not run.
pub(crate) const CLEAR_ALL_RESULTS_IN_VIEW: CommandId = CommandId::new("test.clear-all-results-in-view");
/// Makes all tests not run.
pub(crate) const CLEAR_ALL_RESULTS: CommandId = CommandId::new("test.clear-all-results");
/// Opens the source of the selected test.
pub(crate) const GO_TO_TEST: CommandId = CommandId::new("test.go-to-test");
/// Opens the file that a line of the stack trace of the selected test names, at its line (TESTEXP-052).
pub(crate) const GO_TO_STACK_ENTRY: CommandId = CommandId::new("test.go-to-stack-entry");
/// Moves the border between the list and the details (TESTEXP-006).
pub(crate) const MOVE_DETAILS_BORDER: CommandId = CommandId::new("test.move-details-border");
/// Shows the output of the tests in the Output window: a click on the numbers of warnings and errors (TESTEXP-004).
pub(crate) const SHOW_OUTPUT: CommandId = CommandId::new("test.show-output");
/// Copies what is selected of the text of the details (TESTEXP-050).
pub(crate) const COPY_DETAILS: CommandId = CommandId::new("test.copy-details");
/// Selects all text of the details (TESTEXP-050).
pub(crate) const SELECT_ALL_DETAILS: CommandId = CommandId::new("test.select-all-details");
/// The mark at the right end of the toolbar: opens the bar with the controls that do not fit (SETOOL-022).
pub(crate) const TOOLBAR_OVERFLOW: CommandId = CommandId::new("test.toolbar-overflow");
/// Closes that bar.
pub(crate) const CLOSE_TOOLBAR_OVERFLOW: CommandId = CommandId::new("test.close-toolbar-overflow");
/// Opens the menu of the Run button.
pub(crate) const OPEN_RUN_MENU: CommandId = CommandId::new("test.open-run-menu");
/// Opens the menu of the Options button.
pub(crate) const OPEN_OPTIONS_MENU: CommandId = CommandId::new("test.open-options-menu");
/// Opens the context menu of the selected rows.
pub(crate) const OPEN_CONTEXT_MENU: CommandId = CommandId::new("test.open-context-menu");
/// Closes the open menu of the window.
pub(crate) const CLOSE_MENU: CommandId = CommandId::new("test.close-menu");

/// Opens the menu of the Open Playlist File button.
pub(crate) const OPEN_PLAYLIST_MENU: CommandId = CommandId::new("test.open-playlist-menu");

/// Runs all tests of the solution.
pub(crate) const RUN_ALL: CommandId = CommandId::new("test.run-all");
/// Runs all tests that the filters show.
pub(crate) const RUN_ALL_IN_VIEW: CommandId = CommandId::new("test.run-all-in-view");
/// Runs the selected tests.
pub(crate) const RUN: CommandId = CommandId::new("test.run");
/// Runs the tests of the last run again.
pub(crate) const REPEAT_LAST_RUN: CommandId = CommandId::new("test.repeat-last-run");
/// Runs the failed tests.
pub(crate) const RUN_FAILED: CommandId = CommandId::new("test.run-failed");
/// Runs the tests that were not run.
pub(crate) const RUN_NOT_RUN: CommandId = CommandId::new("test.run-not-run");
/// Runs the tests that passed.
pub(crate) const RUN_PASSED: CommandId = CommandId::new("test.run-passed");
/// Runs the tests at the caret of the active document: Run Tests of the editor's context menu (TESTEXP-031, EDCTX-001).
pub(crate) const RUN_AT_CARET: CommandId = CommandId::new("editor.run-tests");
/// Cancels the run, or finding tests.
pub(crate) const CANCEL: CommandId = CommandId::new("test.cancel");

/// Opens the options window at the page of the tests.
pub(crate) const OPTIONS: CommandId = CommandId::new("test.options");

/// Opens the box of the test at a reference hint (TESTEXP-083).
pub(crate) const SHOW_TEST_AT_HINT: CommandId = CommandId::new("test.show-test-at-hint");
/// The key of [`SHOW_TEST_AT_HINT`], which the tooltip of the part names.
pub(crate) const SHOW_TEST_AT_HINT_KEY: &str = "Alt+1";
/// Opens the box of the tests that use the member at a reference hint.
pub(crate) const SHOW_TESTS_OF_MEMBER: CommandId = CommandId::new("test.show-tests-of-member");
/// The key of [`SHOW_TESTS_OF_MEMBER`].
pub(crate) const SHOW_TESTS_OF_MEMBER_KEY: &str = "Alt+5";
/// Selects a test in the open box.
pub(crate) const BOX_SELECT: CommandId = CommandId::new("test-box.select");
/// Goes to the selected test of the box.
pub(crate) const BOX_GO_TO_TEST: CommandId = CommandId::new("test-box.go-to-test");
/// Shows the selected test of the box in the Test Explorer.
pub(crate) const BOX_SHOW_IN_TEST_EXPLORER: CommandId = CommandId::new("test-box.show-in-test-explorer");
/// Runs all tests of the box.
pub(crate) const BOX_RUN_ALL: CommandId = CommandId::new("test-box.run-all");
/// Runs the selected test of the box.
pub(crate) const BOX_RUN: CommandId = CommandId::new("test-box.run");
/// Runs all tests of the box under the debugger. Not built yet.
pub(crate) const BOX_DEBUG_ALL: CommandId = CommandId::new("test-box.debug-all");
/// Runs the selected test of the box under the debugger. Not built yet.
pub(crate) const BOX_DEBUG: CommandId = CommandId::new("test-box.debug");

/// Runs the selected tests under the debugger. Not built yet, like every command below.
pub(crate) const DEBUG: CommandId = CommandId::new("test.debug");
/// Removes all filters.
pub(crate) const CLEAR_ALL_FILTERS: CommandId = CommandId::new("test.clear-all-filters");
/// Shows only the tests of some states, for a click on a counter (TESTEXP-041).
pub(crate) const FILTER_BY_STATE: CommandId = CommandId::new("test.filter-by-state");
/// Sorts the rows, for a click on a heading (TESTEXP-045).
pub(crate) const SORT: CommandId = CommandId::new("test.sort");
/// Shows the log of the selected test.
pub(crate) const OPEN_TEST_LOG: CommandId = CommandId::new("test.open-test-log");
/// Opens the window that chooses the grouping.
pub(crate) const GROUP_BY: CommandId = CommandId::new("test.group-by");
/// Searches the tests.
pub(crate) const SEARCH: CommandId = CommandId::new("test.search");

/// The commands that will run tests and are not built yet, which need an open solution.
pub(crate) const RUNS_TESTS: [CommandId; 4] =
    [CommandId::new("test.run-until-failure"), DEBUG, CommandId::new("test.debug-all"), CommandId::new("test.debug-all-in-view")];

/// The commands that have nothing to act on yet: no run to repeat under the debugger and no filter to remove.
pub(crate) const NOTHING_TO_ACT_ON: [CommandId; 2] = [CommandId::new("test.debug-last-run"), CLEAR_ALL_FILTERS];

/// What an agent needs for whatever builds or runs tests (TESTEXP-111).
const RUNS_PROGRAMS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// Why no agent can open the options window (OPTIONS-080).
const OPENS_OPTIONS: AgentAccess = AgentAccess::UserOnly { reason: "Only the user can use the Options window." };

/// The argument that names the row a command acts on instead of the selected ones.
const ROW: CommandParameter = CommandParameter {
    name: "row",
    description: "The key of a row, as the state test-explorer.tests lists it. Without it the command acts on the selected rows.",
    kind: ParameterKind::Text,
    is_required: false,
};

/// The arguments of [`SELECT`].
const SELECT_PARAMETERS: &[CommandParameter] = &[
    ROW,
    CommandParameter {
        name: "fullNames",
        description: "The fully qualified names of the tests to select, one in a line, instead of row. Each selects every shown test and case that has it. A name must be whole: a test whose name a state had to cut is named by row.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "selection",
        description: "What becomes of the other rows: only unselects them, toggle keeps them and turns the row itself around, range selects from the row selected last in another way up to this one. It is only when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The arguments of [`EXPAND`] and [`COLLAPSE`].
const FOLD_PARAMETERS: &[CommandParameter] = &[
    ROW,
    CommandParameter {
        name: "deep",
        description: "Whether the groups in the group are unfolded or folded with it: true, which it is when left out, or false.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The arguments of a command that acts on a row or on the selected ones.
const ROW_PARAMETERS: &[CommandParameter] = &[ROW];

/// The arguments of [`GO_TO_STACK_ENTRY`].
const STACK_ENTRY_PARAMETERS: &[CommandParameter] = &[
    ROW,
    CommandParameter {
        name: "entry",
        description: "Which line of the stack trace: its place among stackTraceLines in the details of the state test-explorer.window, the first being 0. The line must be a link.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The arguments of [`MOVE_DETAILS_BORDER`].
const DETAILS_BORDER_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "share",
    description: "The share, between 0.05 and 0.95, of the room of the list and the details that the list gets: of their width side by side, of their height one below the other.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The arguments of [`SHOW_TEST_AT_HINT`] and [`SHOW_TESTS_OF_MEMBER`].
const HINT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "path",
        description: "The path of an open text document, as the state shell.documents lists it; the active document when left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    CommandParameter {
        name: "line",
        description: "The line of a member with a reference hint, counted from 1, as referenceHints in the state of the document lists it; the member that the caret is in when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The arguments of [`BOX_SELECT`].
const BOX_ROW_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "row",
    description: "The key of a test in the box, as the state test-box lists it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The command that shows the Output window, which the feature with that window registers.
const VIEW_OUTPUT: CommandId = CommandId::new("view.output");

/// The page of the options window that holds the settings of tests (OPTTEST-001).
const OPTIONS_PAGE: &str = "test.general";

/// The commands that are built, each with what an agent needs for it: nothing, but for the one that no agent can run.
const IMPLEMENTED: [Command; 27] = [
    Command::new(SHOW_TEST_AT_HINT, "Show Test Result")
        .with_shortcut(SHOW_TEST_AT_HINT_KEY)
        .with_shortcut_context(EDITOR_KEY_CONTEXT)
        .with_parameters(HINT_PARAMETERS),
    Command::new(SHOW_TESTS_OF_MEMBER, "Show Tests of Member")
        .with_shortcut(SHOW_TESTS_OF_MEMBER_KEY)
        .with_shortcut_context(EDITOR_KEY_CONTEXT)
        .with_parameters(HINT_PARAMETERS),
    Command::new(BOX_SELECT, "Select Test in Box").with_parameters(BOX_ROW_PARAMETERS),
    Command::new(BOX_GO_TO_TEST, "Go To Test of Box"),
    Command::new(BOX_SHOW_IN_TEST_EXPLORER, "Show in Test Explorer"),
    Command::new(SELECT, "Select Test").with_parameters(SELECT_PARAMETERS),
    Command::new(EXPAND, "Expand").with_shortcut("Ctrl+Right Arrow").with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT).with_parameters(FOLD_PARAMETERS),
    Command::new(COLLAPSE, "Collapse").with_shortcut("Ctrl+Left Arrow").with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT).with_parameters(FOLD_PARAMETERS),
    Command::new(EXPAND_ALL, "Expand All").with_icon("expand-all-groups"),
    Command::new(COLLAPSE_ALL, "Collapse All").with_icon("collapse-all-groups"),
    Command::new(CLEAR_RESULTS, "Clear Test Results").with_shortcut("Del").with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT).with_parameters(ROW_PARAMETERS),
    Command::new(CLEAR_ALL_RESULTS_IN_VIEW, "Clear All Test Results In View").with_shortcut("Shift+Del").with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT),
    Command::new(CLEAR_ALL_RESULTS, "Clear All Test Results").with_shortcut("Ctrl+R, Del"),
    Command::new(GO_TO_TEST, "Go To Test").with_shortcut("F12").with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT).with_parameters(ROW_PARAMETERS),
    Command::new(GO_TO_STACK_ENTRY, "Go To Stack Trace Entry").with_parameters(STACK_ENTRY_PARAMETERS),
    Command::new(MOVE_DETAILS_BORDER, "Move Details Border").with_parameters(DETAILS_BORDER_PARAMETERS),
    Command::new(SHOW_OUTPUT, "Show Test Output"),
    Command::new(COPY_DETAILS, "Copy").with_shortcut("Ctrl+C").with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT).with_icon("copy"),
    Command::new(SELECT_ALL_DETAILS, "Select All").with_shortcut("Ctrl+A").with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT),
    Command::new(OPEN_RUN_MENU, "Open Run Menu"),
    Command::new(OPEN_OPTIONS_MENU, "Open Options Menu"),
    Command::new(OPEN_PLAYLIST_MENU, "Open Playlist File").with_icon("open-playlist-file"),
    Command::new(OPEN_CONTEXT_MENU, "Open Context Menu").with_shortcut("Shift+F10").with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT),
    Command::new(CLOSE_MENU, "Close Menu"),
    Command::new(TOOLBAR_OVERFLOW, "More Test Explorer Buttons"),
    Command::new(CLOSE_TOOLBAR_OVERFLOW, "Close More Test Explorer Buttons"),
    Command::new(OPTIONS, "Options...").with_icon("gear").with_agent_access(OPENS_OPTIONS),
];

/// The arguments of [`RUN`].
const RUN_PARAMETERS: &[CommandParameter] = &[
    ROW,
    CommandParameter {
        name: "fullNames",
        description: "The fully qualified names of the tests to run, one in a line, instead of row. Each runs every test and case that has it, shown or in a folded group. A name must be whole: a test whose name a state had to cut is named by row.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "project",
        description: "The absolute path of the project file whose tests to run, instead of row, also those in folded groups.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    CommandParameter {
        name: "file",
        description: "The absolute path of the source file whose tests to run, instead of row, also those in folded groups.",
        kind: ParameterKind::Path,
        is_required: false,
    },
];

/// The commands that start a run, each with what an agent needs for it (TESTEXP-113), and the one that cancels, which is harmless. A run goes on after
/// its command has returned (TESTEXP-110).
pub(crate) const RUNNING: [Command; 11] = [
    Command::new(BOX_RUN_ALL, "Run All").with_long_label("Run All Tests of Box").with_agent_access(RUNS_PROGRAMS),
    Command::new(BOX_RUN, "Run").with_long_label("Run Test of Box").with_agent_access(RUNS_PROGRAMS),
    Command::new(RUN_ALL, "Run All Tests").with_shortcut("Ctrl+R, A").with_icon("run-all-tests-in-view").with_agent_access(RUNS_PROGRAMS),
    Command::new(RUN_ALL_IN_VIEW, "Run All Tests In View")
        .with_shortcut("Ctrl+R, V")
        .with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT)
        .with_icon("run-all-tests-in-view")
        .with_agent_access(RUNS_PROGRAMS),
    Command::new(RUN, "Run")
        .with_shortcut("Ctrl+R, T")
        .with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT)
        .with_icon("run-tests")
        .with_parameters(RUN_PARAMETERS)
        .with_agent_access(RUNS_PROGRAMS),
    Command::new(RUN_FAILED, "Run Failed Tests")
        .with_shortcut("Ctrl+R, F")
        .with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT)
        .with_icon("run-failed-tests")
        .with_agent_access(RUNS_PROGRAMS),
    Command::new(RUN_NOT_RUN, "Run Not Run Tests").with_shortcut("Ctrl+R, N").with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT).with_agent_access(RUNS_PROGRAMS),
    Command::new(RUN_PASSED, "Run Passed Tests").with_shortcut("Ctrl+R, P").with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT).with_agent_access(RUNS_PROGRAMS),
    Command::new(REPEAT_LAST_RUN, "Repeat Last Run").with_shortcut("Ctrl+R, L").with_icon("repeat-last-run").with_agent_access(RUNS_PROGRAMS),
    Command::new(RUN_AT_CARET, "Run Tests")
        .with_shortcut("Ctrl+R, T")
        .with_shortcut_context(EDITOR_KEY_CONTEXT)
        .with_icon("run-tests")
        .with_agent_access(RUNS_PROGRAMS),
    Command::new(CANCEL, "Cancel").with_icon("cancel-build"),
];

/// The commands that do nothing yet, each with what an agent will need for it (TESTEXP-113). Those of stage 4 that are not decided yet are
/// the user's alone until they are (MCPOPTIONS-064).
const LATER: [Command; 25] = [
    Command::new(BOX_DEBUG_ALL, "Debug All").with_long_label("Debug All Tests of Box").with_agent_access(RUNS_PROGRAMS),
    Command::new(BOX_DEBUG, "Debug").with_long_label("Debug Test of Box").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("test.run-until-failure"), "Run Until Failure")
        .with_shortcut("Ctrl+R, U")
        .with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT)
        .with_agent_access(RUNS_PROGRAMS),
    Command::new(DEBUG, "Debug")
        .with_shortcut("Ctrl+R, Ctrl+T")
        .with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT)
        .with_icon("debug-tests")
        .with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("test.debug-all"), "Debug All Tests").with_shortcut("Ctrl+R, Ctrl+A").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("test.debug-all-in-view"), "Debug All Tests In View")
        .with_shortcut("Ctrl+R, Ctrl+V")
        .with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT)
        .with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("test.debug-last-run"), "Debug Last Run").with_shortcut("Ctrl+R, D").with_agent_access(RUNS_PROGRAMS),
    Command::new(CLEAR_ALL_FILTERS, "Clear All Filters")
        .with_shortcut("Ctrl+D, Ctrl+F")
        .with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT)
        .with_icon("clear-all-filters"),
    Command::new(FILTER_BY_STATE, "Filter Tests by State"),
    Command::new(SORT, "Sort Tests"),
    Command::new(GROUP_BY, "Group By").with_icon("group-by"),
    Command::new(SEARCH, "Search Test Explorer").with_shortcut("Ctrl+I").with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT),
    Command::new(CommandId::new("test.toggle-wrap-text"), "Wrap Text in Summary Pane"),
    Command::new(CommandId::new("test.toggle-auto-detect-run-settings"), "Auto Detect runsettings Files").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("test.select-run-settings-file"), "Select Solution Wide runsettings File")
        .with_icon("gear")
        .with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("test.toggle-run-after-build"), "Run Tests After Build").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("test.toggle-run-in-parallel"), "Run Tests In Parallel").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("test.set-processor-architecture-auto"), "Auto")
        .with_long_label("Processor Architecture: Auto")
        .with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("test.set-processor-architecture-x86"), "x86")
        .with_long_label("Processor Architecture: x86")
        .with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("test.set-processor-architecture-x64"), "x64")
        .with_long_label("Processor Architecture: x64")
        .with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("test.set-processor-architecture-arm64"), "ARM64")
        .with_long_label("Processor Architecture: ARM64")
        .with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("test.toggle-play-sound"), "Play a Sound When Tests Finish Running")
        .with_shortcut("Ctrl+R, S")
        .with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("test.open-playlist-file"), "Open Playlist File...").with_icon("open-playlist-file").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("test.add-to-playlist"), "New Playlist").with_long_label("Add to New Playlist").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(OPEN_TEST_LOG, "Open Test Log")
        .with_shortcut("Ctrl+L")
        .with_shortcut_context(TEST_EXPLORER_KEY_CONTEXT)
        .with_agent_access(AgentAccess::UNDECIDED),
];

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_TEST_EXPLORER, "Test Explorer").with_shortcut("Ctrl+E, T").with_icon("test-explorer")
}

/// Returns what runs for [`OPTIONS`]: it opens the options window at the page of the tests (TESTEXP-070). That window is not this feature's, so it is
/// asked with its command, and says itself what keeps it from opening.
pub(crate) fn options_handler() -> (CommandId, CommandHandler) {
    let show: CommandHandler = Rc::new(|_, app| {
        show_window_with(SHOW_OPTIONS, &CommandArguments::default().with("page", OPTIONS_PAGE), "Rustide runs without the options window here.", app)
    });
    (OPTIONS, show)
}

/// Shows the Output window, which is not this feature's either, with its command.
///
/// # Errors
///
/// Returns what kept the window from being shown.
pub(crate) fn show_output_window(app: &mut App) -> Result<(), String> {
    show_window_with(VIEW_OUTPUT, &CommandArguments::default(), "Rustide runs without the Output window here.", app)
}

/// Shows a window of another feature with its `command` and `arguments`. Without that feature, `missing` says so.
pub(crate) fn show_window_with(command: CommandId, arguments: &CommandArguments, missing: &str, app: &mut App) -> Result<(), String> {
    match CommandDispatcher::run(command, arguments, app) {
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
        CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => Err(message),
        CommandOutcome::Unknown => Err(missing.to_owned()),
    }
}

/// Registers the commands that are built, each with the one of `handlers` that has its identifier. One without a handler is registered as not implemented.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when a command with the same identifier is registered already.
pub(crate) fn register_implemented(app: &mut App, handlers: &[(CommandId, CommandHandler)]) -> Result<(), RegistrationError> {
    for command in IMPLEMENTED {
        let handler = handlers.iter().find(|(id, _)| *id == command.id).map(|(_, handler)| Rc::clone(handler));
        CommandDispatcher::register(app, command, handler)?;
    }
    Ok(())
}

/// Returns the row of a menu that runs the command `id`.
fn row(id: &'static str) -> MenuItem {
    MenuItem::Command(CommandId::new(id))
}

/// Returns the submenu Configure Run Settings (TESTEXP-070).
fn run_settings_menu() -> MenuItem {
    MenuItem::Submenu { label: "Configure Run Settings", items: vec![row("test.toggle-auto-detect-run-settings"), row("test.select-run-settings-file")] }
}

/// Returns the submenu "Processor Architecture for `AnyCPU` Projects" (TESTEXP-070).
fn processor_architecture_menu() -> MenuItem {
    let items = [
        "test.set-processor-architecture-auto",
        "test.set-processor-architecture-x86",
        "test.set-processor-architecture-x64",
        "test.set-processor-architecture-arm64",
    ];
    MenuItem::Submenu { label: "Processor Architecture for AnyCPU Projects", items: items.map(row).to_vec() }
}

/// Returns the menu of the Run button (TESTEXP-030).
pub(crate) fn run_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::Command(RUN),
        MenuItem::Command(RUN_ALL_IN_VIEW),
        MenuItem::Command(RUN_FAILED),
        row("test.run-not-run"),
        row("test.run-passed"),
        MenuItem::Command(REPEAT_LAST_RUN),
        row("test.run-until-failure"),
        MenuItem::Separator,
        MenuItem::Command(DEBUG),
        row("test.debug-all-in-view"),
        row("test.debug-last-run"),
        MenuItem::Separator,
        MenuItem::Command(CLEAR_RESULTS),
        MenuItem::Command(CLEAR_ALL_RESULTS_IN_VIEW),
    ]
}

/// Returns the menu of the Options button (TESTEXP-070). Columns has no rows until the columns can be chosen (TESTEXP-048).
pub(crate) fn options_menu() -> Vec<MenuItem> {
    vec![
        run_settings_menu(),
        row("test.toggle-run-after-build"),
        processor_architecture_menu(),
        row("test.toggle-run-in-parallel"),
        row("test.toggle-play-sound"),
        MenuItem::Submenu { label: "Columns", items: Vec::new() },
        row("test.toggle-wrap-text"),
        MenuItem::Command(OPTIONS),
    ]
}

/// Returns the menu of the Open Playlist File button (TESTEXP-002).
pub(crate) fn playlist_menu() -> Vec<MenuItem> {
    vec![row("test.open-playlist-file")]
}

/// Returns the context menu of a row (TESTEXP-060). `is_group` says whether a group is among the selected rows, which adds Expand and Collapse.
pub(crate) fn context_menu(is_group: bool) -> Vec<MenuItem> {
    let mut rows = vec![
        MenuItem::Command(RUN),
        MenuItem::Command(DEBUG),
        row("test.run-until-failure"),
        MenuItem::Command(CLEAR_RESULTS),
        MenuItem::Separator,
        MenuItem::Submenu { label: "Add to Playlist", items: vec![row("test.add-to-playlist")] },
        MenuItem::Separator,
    ];
    if is_group {
        rows.extend([MenuItem::Command(EXPAND), MenuItem::Command(COLLAPSE), MenuItem::Separator]);
    }
    rows.extend([MenuItem::Command(OPEN_TEST_LOG), MenuItem::Separator, MenuItem::Command(GO_TO_TEST)]);
    rows
}

/// Registers the commands that do nothing yet as not implemented, and adds the rows of the Test menu (TESTEXP-071).
///
/// # Errors
///
/// Returns a [`RegistrationError`] when a command or a group of rows with the same identifier is registered already.
pub(crate) fn register_test_menu(app: &mut App) -> Result<(), RegistrationError> {
    for command in LATER {
        CommandDispatcher::register_placeholder(app, command)?;
    }
    let groups: [(&'static str, Vec<MenuItem>); 4] = [
        (
            "test.runs",
            vec![
                row("test.run-all"),
                MenuItem::Command(REPEAT_LAST_RUN),
                row("test.debug-all"),
                row("test.debug-last-run"),
                MenuItem::Command(CLEAR_ALL_RESULTS),
            ],
        ),
        ("test.settings", vec![run_settings_menu(), processor_architecture_menu(), row("test.toggle-play-sound")]),
        ("test.window", vec![MenuItem::Command(SHOW_TEST_EXPLORER)]),
        ("test.options", vec![MenuItem::Command(OPTIONS)]),
    ];
    for (place, (id, items)) in (1_u32..).zip(groups) {
        register_menu_group(app, MenuGroup { id, menu: &["Test"], place: GroupPlace::new(place.saturating_mul(100)), items })?;
    }
    Ok(())
}
