//! Integration tests for the search history of [`rustide_solution_explorer::SolutionExplorer`]: Back, Forward and Home, run by command and clicked in a real
//! window, and the toolbar's buttons for them (SETOOL-015 to SETOOL-020, SESEARCH-090 to SESEARCH-099).

use gpui::{Modifiers, MouseButton, NavigationDirection, VisualTestContext};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_testkit::DeterministicRandom;
use rustide_user_interface::{CommandDispatcher, SolutionService, StateRegistry};
use rustide_workspace::fixtures::SampleSolutionLoad;
use serde_json::{Value, json};

use crate::search_shell::{
    CLEAR_SEARCH, FOCUS_SEARCH, Focus, PAUSE, SEARCH_EXTERNAL_ITEMS, SEARCH_FOR, SOLUTION_ROW, SearchShell, bounds_of, click, row_selector, wait,
};

/// The command that shows the place before the current one (SESEARCH-093).
const BACK: &str = "solution-explorer.back";

/// The command that shows the place after the current one (SESEARCH-093).
const FORWARD: &str = "solution-explorer.forward";

/// The command that shows the full tree (SESEARCH-094).
const HOME: &str = "solution-explorer.home";

/// The button that is the first of the toolbar until the first search.
const SWITCH_VIEWS: &str = "solution-explorer.switch-views";

/// The debug selectors of the buttons of Back, Forward and Home.
const BUTTONS: [&str; 3] = ["solution-explorer.back-button", "solution-explorer.forward-button", "solution-explorer.home-button"];

/// The debug selector of the button of Switch Views.
const SWITCH_VIEWS_BUTTON: &str = "solution-explorer.switch-views-button";

/// The debug selector of the search box's button while it is a cross.
const CROSS: &str = "solution-explorer-search-clear";

/// The debug selector of the search box's button while it is a magnifier.
const MAGNIFIER: &str = "solution-explorer-search-magnifier";

/// The rows of the sample solution before anything is expanded.
const COLLAPSED_ROWS: [&str; 5] = [SOLUTION_ROW, "  docs", "  Sample.App", "  Sample.Library", "  Sample.Library.Tests"];

/// The rows of a search for `helper` in the sample solution.
const HELPER_ROWS: [&str; 4] = [SOLUTION_ROW, "  Sample.Library", "    [Helper]s", "      MyCustomer[Helper].cs"];

/// Something a user does in a window.
type UserAction = fn(&mut VisualTestContext);

/// A command and, for a search, its text.
type Step = (&'static str, &'static str);

/// The states of the places that Back and Forward go to; null for none.
type Places = (Value, Value);

/// Searching for `customer`.
const CUSTOMER: Step = (SEARCH_FOR, "customer");
/// Searching for `order`.
const ORDER: Step = (SEARCH_FOR, "order");
/// Searching for `helper`.
const HELPER: Step = (SEARCH_FOR, "helper");
/// Clearing the search.
const CLEARED: Step = (CLEAR_SEARCH, "");
/// Going back.
const WENT_BACK: Step = (BACK, "");
/// Going forward.
const WENT_FORWARD: Step = (FORWARD, "");
/// Going home.
const WENT_HOME: Step = (HOME, "");

/// Runs `steps` one after the other, each when the one before it has finished, up to the first that does not run, and returns whether all of them ran.
fn run_steps(shell: &SearchShell, steps: &[Step]) -> bool {
    let mut outcomes = steps.iter().map(|(command, text)| if *command == SEARCH_FOR { shell.search_for(text) } else { shell.run(command, &[]) });
    outcomes.all(|outcome| outcome == CommandOutcome::Completed)
}

/// Returns the state of the place that is the full tree.
fn full_tree() -> Value {
    json!({ "kind": "fullTree" })
}

/// Returns the state of the place that is a search for `text`.
fn search(text: &str) -> Value {
    json!({ "kind": "search", "text": text })
}

/// Returns the value of `name` in the search's part of the state. A field that is missing is told apart from one that is null.
fn field(shell: &SearchShell, name: &str) -> Value {
    shell.search().get(name).cloned().unwrap_or_else(|| json!(format!("the state has no field {name}")))
}

/// Returns the places that Back and Forward go to, as the state shows them; null for none.
fn places(shell: &SearchShell) -> Places {
    (field(shell, "back"), field(shell, "forward"))
}

/// Returns the text in the search box, and the text the shown results belong to.
fn texts(shell: &SearchShell) -> (Value, Value) {
    (field(shell, "text"), field(shell, "resultsFor"))
}

/// Returns [`texts`] as they are while the search for `text` is shown, or the full tree for an empty text.
fn texts_of(text: &str) -> (Value, Value) {
    (json!(text), if text.is_empty() { Value::Null } else { json!(text) })
}

/// Returns the entries of the toolbar as the state lists them.
fn toolbar(shell: &SearchShell) -> Vec<Value> {
    shell.state().get("toolbar").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the commands of the toolbar's entries in the order they are drawn, with `None` for a separator.
fn toolbar_commands(shell: &SearchShell) -> Vec<Option<String>> {
    toolbar(shell).iter().map(|entry| entry.get("command").and_then(Value::as_str).map(str::to_owned)).collect()
}

/// Returns whether the buttons of Back, Forward and Home are enabled, or `None` for one that the toolbar does not have.
fn enabled_buttons(shell: &SearchShell) -> [Option<bool>; 3] {
    let entries = toolbar(shell);
    [BACK, FORWARD, HOME].map(|id| entries.iter().find(|entry| entry.get("command") == Some(&json!(id)))?.get("isEnabled")?.as_bool())
}

/// Returns the main window's navigation history as automation reads it.
fn navigation_history(shell: &SearchShell) -> Value {
    shell.context.read(|app| StateRegistry::read(app, "shell.navigation-history")).unwrap_or_default()
}

/// Returns the shell with the sample solution loaded, and its window.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn open_shell() -> Result<(SearchShell, VisualTestContext), String> {
    let mut shell = SearchShell::with_solution()?;
    let window = shell.open_window();
    Ok((shell, window))
}

/// The list of places that SESEARCH-090 to SESEARCH-095 describe, to compare Rustide with in a long run. The full tree is an empty text.
struct ExpectedHistory {
    /// The places, oldest first.
    places: Vec<&'static str>,
    /// The index of the current place.
    current: usize,
}

impl ExpectedHistory {
    /// Creates the list of a newly opened solution (SESEARCH-090).
    fn new() -> Self {
        Self { places: vec![""], current: 0 }
    }

    /// Returns the text of the current place.
    fn shown(&self) -> &'static str {
        self.places.get(self.current).copied().unwrap_or_default()
    }

    /// Starts a search for `text` (SESEARCH-091), which does nothing when it is the one that is shown (SESEARCH-032).
    fn search(&mut self, text: &'static str) {
        if self.shown() != text {
            self.current += usize::from(self.shown().is_empty());
            self.places.truncate(self.current);
            self.places.push(text);
        }
    }

    /// Goes to the place before the current one, and returns whether there is one (SESEARCH-093).
    fn back(&mut self) -> bool {
        let can_go = self.current > 0;
        self.current -= usize::from(can_go);
        can_go
    }

    /// Goes to the place after the current one, and returns whether there is one (SESEARCH-093).
    fn forward(&mut self) -> bool {
        let can_go = self.current + 1 < self.places.len();
        self.current += usize::from(can_go);
        can_go
    }

    /// Goes home, and returns whether that did anything (SESEARCH-094, SETOOL-020).
    fn home(&mut self) -> bool {
        let is_searching = !self.shown().is_empty();
        if is_searching {
            self.current += 1;
            self.places.truncate(self.current);
            self.places.push("");
        }
        is_searching
    }

    /// Clears the search (SESEARCH-095), which does nothing without one.
    fn clear(&mut self) {
        self.current -= usize::from(!self.shown().is_empty());
    }

    /// Returns the states of the places that Back and Forward go to.
    fn neighbors(&self) -> Places {
        let state = |index: Option<usize>| match index.and_then(|known| self.places.get(known)) {
            None => Value::Null,
            Some(&"") => full_tree(),
            Some(text) => search(text),
        };
        (state(self.current.checked_sub(1)), state(Some(self.current + 1)))
    }
}

/// Covers SETOOL-015, SETOOL-016, SESEARCH-090 and SESEARCH-091: the buttons come with the start of the first search, not with its end.
#[test]
fn search_for_when_it_is_the_first_search_should_bring_the_three_buttons_before_switch_views() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let (before, places_before) = (toolbar_commands(&shell), places(&shell));

    // Act
    let outcome = shell.start(SEARCH_FOR, &[("text", "helper")]);

    // Assert
    let started = (toolbar_commands(&shell), field(&shell, "status"), places(&shell));
    shell.context.run_until_parked();
    let with_buttons: Vec<Option<String>> = [BACK, FORWARD, HOME].into_iter().map(|id| Some(id.to_owned())).chain(before.iter().cloned()).collect();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(before.first(), Some(&Some(SWITCH_VIEWS.to_owned())), "the three are missing: {before:?}");
    assert_eq!(places_before, (Value::Null, Value::Null));
    assert_eq!(started, (with_buttons.clone(), json!("running"), (full_tree(), Value::Null)), "no separator comes after Home");
    assert_eq!((toolbar_commands(&shell), places(&shell)), (with_buttons, (full_tree(), Value::Null)));
}

/// Covers SETOOL-005, SETOOL-020 and NOTDONE-006.
#[test]
fn state_when_the_three_buttons_show_should_list_them_with_their_tooltips_and_as_implemented() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");

    // Act
    shell.search_for("helper");

    // Assert
    let buttons = toolbar(&shell);
    let fields = ["kind", "command", "tooltip", "isImplemented", "isEnabled"];
    let listed: Vec<Vec<Value>> = buttons.iter().take(3).map(|button| fields.map(|name| button.get(name).cloned().unwrap_or_default()).to_vec()).collect();
    let expected = [
        [json!("button"), json!(BACK), json!("Back to the previous view"), json!(true), json!(true)],
        [json!("button"), json!(FORWARD), json!("Forward to the next view"), json!(true), json!(false)],
        [json!("button"), json!(HOME), json!("Show the whole solution"), json!(true), json!(true)],
    ];
    assert_eq!(listed, expected);
}

/// Covers every row of the table of SETOOL-017, and SETOOL-016: the buttons stay after the search was cleared.
#[test]
fn buttons_when_the_search_changes_should_be_enabled_as_the_table_says() {
    let cases: [(&str, &[Step], [bool; 3], &str); 4] = [
        ("after the first search", &[HELPER], [true, false, true], "helper"),
        ("after clearing it", &[HELPER, CLEARED], [false, true, true], ""),
        ("after Home from a search", &[HELPER, WENT_HOME], [true, false, true], ""),
        ("after Back from there, with the search shown", &[HELPER, WENT_HOME, WENT_BACK], [true, true, true], "helper"),
    ];

    for (case, steps, expected, shown) in cases {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");

        // Act
        let have_run = run_steps(&shell, steps);

        // Assert
        assert!(have_run, "case: {case}");
        assert_eq!(enabled_buttons(&shell), expected.map(Some), "case: {case}");
        assert_eq!(texts(&shell), texts_of(shown), "case: {case}");
    }
}

/// Covers SESEARCH-091 to SESEARCH-095, each rule with the places it leaves.
#[test]
fn history_when_searching_clearing_and_moving_should_hold_the_places_the_rules_say() {
    let none = Value::Null;
    let cases: [(&str, &[Step], &str, Places); 17] = [
        ("a search", &[CUSTOMER], "customer", (full_tree(), none.clone())),
        ("a search replaces the one before it", &[CUSTOMER, ORDER], "order", (full_tree(), none.clone())),
        ("Back goes past a replaced search", &[CUSTOMER, ORDER, WENT_BACK], "", (none.clone(), search("order"))),
        ("a search from the full tree drops what is ahead", &[CUSTOMER, CLEARED, ORDER], "order", (full_tree(), none.clone())),
        ("the same search from the full tree", &[CUSTOMER, CLEARED, CUSTOMER], "customer", (full_tree(), none.clone())),
        ("Back over Home", &[CUSTOMER, WENT_HOME, ORDER, WENT_BACK], "", (search("customer"), search("order"))),
        ("Back twice", &[CUSTOMER, WENT_HOME, ORDER, WENT_BACK, WENT_BACK], "customer", (full_tree(), full_tree())),
        ("Back to the start", &[CUSTOMER, WENT_HOME, ORDER, WENT_BACK, WENT_BACK, WENT_BACK], "", (none.clone(), search("customer"))),
        ("Forward", &[CUSTOMER, WENT_HOME, ORDER, WENT_BACK, WENT_BACK, WENT_FORWARD, WENT_FORWARD], "order", (full_tree(), none.clone())),
        ("a search from one in the middle", &[CUSTOMER, WENT_HOME, ORDER, WENT_BACK, WENT_BACK, HELPER], "helper", (full_tree(), none.clone())),
        ("a search from a full tree in the middle", &[CUSTOMER, WENT_HOME, ORDER, WENT_BACK, HELPER, WENT_BACK], "", (search("customer"), search("helper"))),
        ("Home from the middle", &[CUSTOMER, WENT_HOME, ORDER, WENT_BACK, WENT_BACK, WENT_HOME], "", (search("customer"), none.clone())),
        ("clearing in the middle", &[CUSTOMER, WENT_HOME, ORDER, WENT_BACK, WENT_BACK, CLEARED], "", (none.clone(), search("customer"))),
        ("clearing after Home and a search", &[CUSTOMER, WENT_HOME, ORDER, CLEARED], "", (search("customer"), search("order"))),
        ("clearing the full tree", &[CUSTOMER, WENT_HOME, CLEARED], "", (search("customer"), none.clone())),
        ("searching for nothing", &[CUSTOMER, (SEARCH_FOR, "")], "", (none, search("customer"))),
        ("searching for what is shown", &[CUSTOMER, WENT_HOME, WENT_BACK, (SEARCH_FOR, "customer")], "customer", (full_tree(), full_tree())),
    ];

    for (case, steps, shown, expected) in cases {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");

        // Act
        let have_run = run_steps(&shell, steps);

        // Assert
        assert!(have_run, "case: {case}");
        assert_eq!(places(&shell), expected, "case: {case}");
        assert_eq!(texts(&shell), texts_of(shown), "case: {case}");
    }
}

/// Covers SESEARCH-090 to SESEARCH-095 and SETOOL-017 in a long run of searches, clearing, Back, Forward and Home in any order.
#[test]
fn history_when_everything_is_done_in_any_order_should_always_hold_the_places_the_rules_say() {
    // Arrange
    const STEP_COUNT: usize = 600;
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut random = DeterministicRandom::default();
    let mut expected = ExpectedHistory::new();
    let mut longest = 0;

    for step in 0..STEP_COUNT {
        // Act
        let ((command, text), can_run) = match random.usize_in(0..=9) {
            0 | 1 => (CUSTOMER, true),
            2 | 3 => ((SEARCH_FOR, "he"), true),
            4 => (CLEARED, true),
            5 => (WENT_BACK, expected.back()),
            6 => (WENT_FORWARD, expected.forward()),
            _ => (WENT_HOME, expected.home()),
        };
        let has_run = run_steps(&shell, &[(command, text)]);

        // Assert
        match command {
            SEARCH_FOR => expected.search(text),
            CLEAR_SEARCH => expected.clear(),
            _ => {}
        }
        let neighbors = expected.neighbors();
        let can_go = [Some(!neighbors.0.is_null()), Some(!neighbors.1.is_null()), Some(true)];
        assert_eq!(has_run, can_run, "step {step}, {command} {text}");
        assert_eq!(places(&shell), neighbors, "step {step}, {command} {text}: {:?} at {}", expected.places, expected.current);
        assert_eq!(texts(&shell), texts_of(expected.shown()), "step {step}, {command} {text}");
        assert_eq!(enabled_buttons(&shell), if expected.places.len() > 1 { can_go } else { [None; 3] }, "step {step}, {command} {text}");
        longest = longest.max(expected.places.len());
    }
    assert!(longest > 10, "the run has long histories: {longest}");
}

/// Covers SESEARCH-099: the history has no limit.
#[test]
fn back_when_many_searches_were_made_should_return_to_the_first() {
    // Arrange
    const SEARCH_COUNT: usize = 60;
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    for index in 0..SEARCH_COUNT {
        shell.search_for(&format!("customer {index}"));
        shell.run(HOME, &[]);
    }
    let mut visited = Vec::new();

    // Act
    while visited.len() <= SEARCH_COUNT * 2 && shell.run(BACK, &[]) == CommandOutcome::Completed {
        visited.push(field(&shell, "text"));
    }

    // Assert
    let expected: Vec<Value> = (0..SEARCH_COUNT).rev().flat_map(|index| [json!(format!("customer {index}")), json!("")]).collect();
    assert_eq!(visited, expected, "every search, with the full tree between any two and at the start");
}

/// Covers SESEARCH-096 and SESEARCH-080: the text of a place is the search text, without white space at its ends, and the command does not wait for the search.
#[test]
fn forward_when_the_search_was_cleared_should_put_its_text_in_the_box_and_search_again() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("  helper ");
    shell.run(CLEAR_SEARCH, &[]);
    let cleared = (shell.rows(), texts(&shell), places(&shell));

    // Act
    let outcome = shell.start(FORWARD, &[]);

    // Assert
    let started = (field(&shell, "text"), field(&shell, "status"));
    shell.context.run_until_parked();
    assert_ne!(cleared.0, HELPER_ROWS);
    assert_eq!((cleared.1, cleared.2), (texts_of(""), (Value::Null, search("helper"))));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(started, (json!("helper"), json!("running")));
    assert_eq!((texts(&shell), field(&shell, "status")), (texts_of("helper"), json!("finished")));
    assert_eq!(shell.rows(), HELPER_ROWS);
}

/// Covers SESEARCH-096 and SESEARCH-030: going to a search waits for nothing, however short its text.
#[test]
fn back_when_the_search_has_few_characters_should_search_at_once() {
    for text in ["h", "he", "hel", "help", "helpe"] {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        shell.search_for(text);
        shell.run(HOME, &[]);

        // Act
        let outcome = shell.start(BACK, &[]);

        // Assert
        let started = field(&shell, "status");
        shell.context.run_until_parked();
        assert_eq!((outcome, started), (CommandOutcome::Completed, json!("running")), "{text}");
        assert_eq!((texts(&shell), field(&shell, "status")), (texts_of(text), json!("finished")), "{text}");
    }
}

/// Covers SESEARCH-091 and SESEARCH-097: a search without matches is a place like any other.
#[test]
fn back_when_the_search_found_nothing_should_show_again_that_nothing_matches() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("invoice");
    shell.run(HOME, &[]);
    let at_home = (shell.rows(), field(&shell, "message"));

    // Act
    let outcome = shell.run(BACK, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(at_home, (COLLAPSED_ROWS.map(str::to_owned).to_vec(), Value::Null));
    assert_eq!((shell.rows(), field(&shell, "message")), (Vec::new(), json!("No matching items")));
}

/// Covers SESEARCH-096 and SESEARCH-097: the item selected when the search was left is selected again, whichever way it was left and whatever was selected
/// since.
#[test]
fn back_and_forward_when_an_item_was_selected_in_the_results_should_select_it_again() {
    for (case, leaving, returning) in [("Home", HOME, BACK), ("Back", BACK, FORWARD), ("clearing", CLEAR_SEARCH, FORWARD)] {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        shell.run("solution-explorer.preview-selected-items", &[]);
        shell.search_for("customer");
        let first_match = shell.selected();
        shell.run_on("solution-explorer.select-node", "customer.json");
        shell.run(leaving, &[]);
        let in_the_full_tree = shell.selected();
        shell.run_on("solution-explorer.select-node", "Sample.App");

        // Act
        let outcome = shell.run(returning, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(first_match.as_deref(), Some("Big Customer Notes.txt"), "case: {case}");
        assert_eq!(in_the_full_tree.as_deref(), Some("customer.json"), "case: {case}");
        assert_eq!(shell.selected().as_deref(), Some("customer.json"), "case: {case}");
        assert_eq!(shell.opened(), Vec::<String>::new(), "case: {case}: nothing is opened");
    }
}

/// Covers SESEARCH-096: each place has the item of its own results, also when the same text was searched for twice.
#[test]
fn back_when_the_same_text_was_searched_twice_should_select_the_item_of_each_place() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    for selected in ["customer.json", "Customer.cs"] {
        shell.search_for("customer");
        shell.run_on("solution-explorer.select-node", selected);
        shell.run(HOME, &[]);
    }

    // Act
    let went_to_second = run_steps(&shell, &[WENT_BACK]);
    let second = shell.selected();
    let went_to_first = run_steps(&shell, &[WENT_BACK, WENT_BACK]);
    let first = shell.selected();

    // Assert
    assert!(went_to_second && went_to_first);
    assert_eq!((second.as_deref(), first.as_deref()), (Some("Customer.cs"), Some("customer.json")));
}

/// Covers SESEARCH-096: the search covers the solution as it is now, and when the item selected before is gone its first match is selected.
#[test]
fn back_when_the_solution_changed_since_should_search_it_as_it_is_now() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("helper");
    shell.run_on("solution-explorer.select-node", "MyCustomerHelper.cs");
    shell.run(HOME, &[]);
    shell.load.evaluate_project_with("Sample.Library", &["Helpers/OtherHelper.cs", "Totals.txt"]);
    shell.context.run_until_parked();

    // Act
    let outcome = shell.run(BACK, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.rows(), [SOLUTION_ROW, "  Sample.Library", "    [Helper]s", "      Other[Helper].cs"]);
    assert_eq!(shell.selected().as_deref(), Some("Helpers"), "the first match");
}

/// Covers SESEARCH-096 and SESEARCH-051: all parents of matches are expanded again.
#[test]
fn back_when_nodes_were_collapsed_in_the_results_should_show_every_match_again() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("helper");
    shell.run("solution-explorer.collapse-all", &[]);
    let collapsed = shell.rows();
    shell.run(HOME, &[]);

    // Act
    let outcome = shell.run(BACK, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(collapsed, [SOLUTION_ROW, "  Sample.Library"]);
    assert_eq!(shell.rows(), HELPER_ROWS);
}

/// Covers SESEARCH-097, SESEARCH-060 and SESEARCH-061: Back, Forward and Home bring the full tree back as clearing does.
#[test]
fn full_tree_when_shown_by_back_forward_or_home_should_come_back_as_after_clearing() {
    let cases: [(&str, &[Step]); 4] =
        [("clearing", &[CLEARED]), ("Back", &[WENT_BACK]), ("Home", &[WENT_HOME]), ("Forward", &[WENT_HOME, WENT_BACK, WENT_FORWARD])];

    for (case, steps) in cases {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        shell.run_on("solution-explorer.expand-node", "docs");
        shell.search_for("helper");
        shell.run_on("solution-explorer.select-node", "MyCustomerHelper.cs");

        // Act
        let have_run = run_steps(&shell, steps);

        // Assert
        let expected = [
            SOLUTION_ROW,
            "  docs",
            "    Big Customer Notes.txt",
            "    readme.md",
            "  Sample.App",
            "  Sample.Library",
            "    Dependencies",
            "    Helpers",
            "      MyCustomerHelper.cs",
            "    Services",
            "    customer.json",
            "    CUSTOMERUPPER.txt",
            "  Sample.Library.Tests",
        ];
        assert!(have_run, "case: {case}");
        assert_eq!(shell.rows(), expected, "case: {case}");
        assert_eq!(shell.selected().as_deref(), Some("MyCustomerHelper.cs"), "case: {case}");
        assert_eq!((texts(&shell), field(&shell, "status")), (texts_of(""), json!("idle")), "case: {case}");
    }
}

/// Covers SESEARCH-097: the history remembers neither an earlier selection nor earlier expanded nodes for the full tree.
#[test]
fn back_when_the_full_tree_changed_since_should_show_it_as_it_is_now() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.select-node", "docs");
    shell.search_for("helper");
    shell.run(HOME, &[]);
    shell.run("solution-explorer.collapse-all", &[]);
    shell.run_on("solution-explorer.expand-node", "docs");
    shell.run_on("solution-explorer.select-node", "readme.md");
    let now = shell.rows();
    shell.run(BACK, &[]);
    shell.run_on("solution-explorer.select-node", "Sample.Library");

    // Act
    let outcome = shell.run(BACK, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(places(&shell), (Value::Null, search("helper")), "the first place, where docs was selected and collapsed");
    assert_eq!(shell.rows(), now);
    assert_eq!(shell.selected().as_deref(), Some("Sample.Library"));
}

/// Covers SESEARCH-095, SESEARCH-097 and SESEARCH-066: going to the full tree stops a running search, whose results are never shown, and the search is a place
/// already, which starts it again.
#[test]
fn back_home_and_clear_when_the_search_runs_should_stop_it_and_keep_its_place() {
    let cases = [
        ("Back", BACK, (Value::Null, search("helper")), FORWARD),
        ("Home", HOME, (search("helper"), Value::Null), BACK),
        ("clearing", CLEAR_SEARCH, (Value::Null, search("helper")), FORWARD),
    ];

    for (case, leaving, expected, returning) in cases {
        for steps_before in 0..4 {
            // Arrange
            let shell = SearchShell::with_solution().expect("the shell can be set up");
            shell.start(SEARCH_FOR, &[("text", "helper")]);
            for _ in 0..steps_before {
                shell.context.executor().tick();
            }

            // Act
            let outcome = shell.start(leaving, &[]);

            // Assert
            let left = (texts(&shell), field(&shell, "status"), places(&shell));
            shell.at_each_step(|state| assert_eq!(state.pointer("/search/resultsFor"), Some(&Value::Null), "case: {case}, {steps_before} steps"));
            let returned = shell.run(returning, &[]);
            assert_eq!((outcome, returned), (CommandOutcome::Completed, CommandOutcome::Completed), "case: {case}, {steps_before} steps");
            assert_eq!(left, (texts_of(""), json!("idle"), expected.clone()), "case: {case}, {steps_before} steps");
            assert_eq!(shell.rows(), HELPER_ROWS, "case: {case}, {steps_before} steps");
        }
    }
}

/// Covers SESEARCH-093 and SESEARCH-066: Back and Forward run faster than the searches finish show only the place reached last.
#[test]
fn back_and_forward_when_run_faster_than_the_searches_finish_should_show_only_the_last_place() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    run_steps(&shell, &[CUSTOMER, WENT_HOME, HELPER, WENT_HOME]);

    // Act
    let outcomes = [BACK, BACK, BACK, FORWARD, FORWARD].map(|command| shell.start(command, &[]));

    // Assert
    assert!(outcomes.iter().all(|outcome| *outcome == CommandOutcome::Completed), "{outcomes:?}");
    shell.at_each_step(|state| {
        let shown = state.pointer("/search/resultsFor");
        assert!(shown == Some(&Value::Null) || shown == Some(&json!("helper")), "state: {state}");
    });
    assert_eq!(shell.rows(), HELPER_ROWS);
    assert_eq!(places(&shell), (full_tree(), full_tree()));
}

/// Covers SETOOL-020: a command with nowhere to go says so to an agent, shows a person nothing, and changes nothing.
#[test]
fn back_forward_and_home_when_there_is_nowhere_to_go_should_fail_without_a_message_or_a_change() {
    let cases: [(&str, &[Step], &str); 6] = [
        ("Back before the first search", &[], BACK),
        ("Forward before the first search", &[], FORWARD),
        ("Home before the first search", &[], HOME),
        ("Back in the first full tree", &[HELPER, CLEARED], BACK),
        ("Forward in the last place", &[HELPER], FORWARD),
        ("Home in the full tree", &[HELPER, WENT_HOME], HOME),
    ];

    for (case, steps, command) in cases {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        let have_run = run_steps(&shell, steps);
        let before = (shell.state(), shell.status());

        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert!(have_run, "case: {case}");
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "case: {case}: {outcome:?}");
        assert_eq!((shell.state(), shell.status()), before, "case: {case}");
    }
}

/// Covers SESEARCH-094: going home changes nothing that the rest of the toolbar shows.
#[test]
fn home_when_run_from_a_search_should_leave_the_rest_of_the_toolbar_as_it_is() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    // Something in a project is selected before the search as after it, which is what Show All Files goes by.
    shell.run_on("solution-explorer.select-node", "Sample.Library");
    let at_first = toolbar(&shell);
    shell.search_for("helper");

    // Act
    let outcome = shell.run(HOME, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(toolbar(&shell).get(3..), Some(at_first.as_slice()));
}

/// Covers SESEARCH-099, SETOOL-002, SETOOL-016 and SESEARCH-058: closing the solution or opening another empties the history and takes the buttons away.
#[test]
fn close_when_there_is_a_search_history_should_empty_it_and_take_the_buttons_away() {
    let cases: [(&str, &[Step], bool); 4] = [
        ("closing during a search", &[HELPER], false),
        ("closing in the full tree", &[HELPER, WENT_HOME], false),
        ("opening another during a search", &[HELPER], true),
        ("opening another in the full tree", &[HELPER, WENT_HOME], true),
    ];

    for (case, steps, opens_another) in cases {
        // Arrange
        let mut shell = SearchShell::with_solution().expect("the shell can be set up");
        run_steps(&shell, steps);
        let shown_before = enabled_buttons(&shell);

        // Act
        if opens_another {
            shell.load = SampleSolutionLoad::new();
            shell.open_solution();
            shell.load.finish_everything();
        } else {
            let solution = shell.solution.clone();
            solution.update(&mut shell.context, SolutionService::close);
        }
        shell.context.run_until_parked();

        // Assert
        assert!(shown_before.iter().all(Option::is_some), "case: {case}");
        assert_eq!((enabled_buttons(&shell), places(&shell)), ([None; 3], (Value::Null, Value::Null)), "case: {case}");
        // Without a solution only Properties is there (SETOOL-002).
        let first_button = if opens_another { SWITCH_VIEWS } else { "solution-explorer.properties" };
        assert_eq!(toolbar_commands(&shell).first(), Some(&Some(first_button.to_owned())), "case: {case}");
        for command in [BACK, FORWARD, HOME] {
            assert!(matches!(shell.run(command, &[]), CommandOutcome::Failed { .. }), "case: {case}: {command}");
        }
        if opens_another {
            shell.search_for("helper");
            assert_eq!(enabled_buttons(&shell), [Some(true), Some(false), Some(true)], "case: {case}: the next search brings them back");
            assert_eq!(places(&shell), (full_tree(), Value::Null), "case: {case}");
        }
    }
}

/// Covers SESEARCH-092: a solution that goes on loading, or changes, records nothing and is still the same solution.
#[test]
fn history_when_the_solution_changes_should_stay_as_it_is() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    shell.open_solution();
    shell.load.read_solution();
    shell.context.run_until_parked();
    run_steps(&shell, &[CUSTOMER, WENT_HOME, WENT_BACK]);
    let before = (places(&shell), enabled_buttons(&shell));

    // Act
    for project in SampleSolutionLoad::PROJECTS {
        shell.load.evaluate_project(project);
        shell.context.run_until_parked();
    }
    shell.load.finish();
    shell.context.run_until_parked();

    // Assert
    assert_eq!(before, ((full_tree(), full_tree()), [Some(true); 3]));
    assert_eq!((places(&shell), enabled_buttons(&shell)), before);
    assert_eq!(field(&shell, "matchCount"), json!(7), "the results followed the solution");
}

/// Covers SETOOL-016 and SESEARCH-058: without a solution nothing is searched, so nothing is recorded.
#[test]
fn search_for_when_no_solution_is_open_should_record_no_place_and_show_no_buttons() {
    // Arrange
    let shell = SearchShell::new().expect("the shell can be set up");

    // Act
    let outcome = shell.search_for("helper");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((enabled_buttons(&shell), places(&shell)), ([None; 3], (Value::Null, Value::Null)));
}

/// Covers SESEARCH-092, SESEARCH-013 and SESEARCH-096: turning an option on or off records nothing, with or without a search shown.
#[test]
fn search_option_when_changed_between_two_visits_should_change_no_place() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    run_steps(&shell, &[CUSTOMER, WENT_HOME, HELPER, WENT_BACK]);
    let in_the_full_tree = places(&shell);

    // Act
    let turned_on = shell.run(SEARCH_EXTERNAL_ITEMS, &[]);

    // Assert
    let after_turning_on = places(&shell);
    let went_forward = shell.run(FORWARD, &[]);
    let in_the_search = (shell.rows(), places(&shell));
    let turned_off = shell.run(SEARCH_EXTERNAL_ITEMS, &[]);
    assert_eq!([turned_on, went_forward, turned_off], [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(in_the_full_tree, (search("customer"), search("helper")));
    assert_eq!(after_turning_on, in_the_full_tree);
    assert_eq!(in_the_search, (HELPER_ROWS.map(str::to_owned).to_vec(), (full_tree(), Value::Null)));
    assert_eq!((shell.rows(), places(&shell)), in_the_search, "the search that ran again is the same place");
}

/// Covers SESEARCH-092: what is done in the results records nothing.
#[test]
fn history_when_working_in_the_results_should_stay_as_it_is() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    run_steps(&shell, &[CUSTOMER, WENT_HOME, WENT_BACK]);
    let before = places(&shell);
    let actions = [
        ("solution-explorer.collapse-node", "Models"),
        ("solution-explorer.expand-node", "Models"),
        ("solution-explorer.select-node", "Customer.cs"),
        ("solution-explorer.open", "Customer.cs"),
    ];

    for (command, text) in actions {
        // Act
        let outcome = shell.run_on(command, text);

        // Assert
        assert_eq!((outcome, places(&shell)), (CommandOutcome::Completed, before.clone()), "{command}");
    }
    assert_eq!(before, (full_tree(), full_tree()));
}

/// Covers the first paragraph of the search history: using Back, Forward or Home records no place in the navigation history and does not move through it.
#[test]
fn back_forward_and_home_when_run_should_leave_the_navigation_history_alone() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.expand-node", "docs");
    for file in ["readme.md", "Big Customer Notes.txt"] {
        shell.run_on("solution-explorer.open", file);
    }
    shell.search_for("customer");
    let before = navigation_history(&shell);

    // Act
    let have_run = run_steps(&shell, &[WENT_HOME, WENT_BACK, WENT_BACK, WENT_FORWARD, WENT_HOME]);

    // Assert
    assert!(have_run);
    assert_eq!(navigation_history(&shell), before);
    assert_eq!(before.get("canNavigateBackward"), Some(&json!(true)), "there are places to confuse them with: {before}");
}

/// Covers the first paragraph of the search history: Navigate Backward and Navigate Forward never move through it.
#[test]
fn navigate_backward_and_forward_when_only_the_search_history_has_places_should_do_nothing() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    run_steps(&shell, &[HELPER, WENT_HOME, WENT_BACK]);
    let before = (shell.state(), places(&shell));

    for command in ["view.navigate-backward", "view.navigate-forward"] {
        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command}: {outcome:?}");
        assert_eq!((shell.state(), places(&shell)), before, "{command}");
    }
    assert_eq!(before.1, (full_tree(), full_tree()));
}

/// Covers SETOOL-019 and SETOOL-020: the three are commands that work, take no input and have no shortcut.
#[test]
fn create_when_called_should_register_back_forward_and_home_without_shortcuts() {
    // Arrange
    let shell = SearchShell::new().expect("the shell can be set up");

    for id in [BACK, FORWARD, HOME] {
        // Act
        let (command, is_implemented) =
            shell.context.read(|app| (CommandDispatcher::command(app, CommandId::new(id)), CommandDispatcher::is_implemented(app, CommandId::new(id))));

        // Assert
        assert_eq!(command.map(|registered| (registered.shortcut, registered.parameters.len())), Some((None, 0)), "{id}");
        assert!(is_implemented, "{id}");
    }
}

/// Covers SETOOL-015: the three stand directly next to each other at the left end, each as wide as Switch Views, which moves by their width.
#[test]
fn render_when_the_first_search_starts_should_draw_the_three_buttons_before_the_others() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    let switch_views_before = bounds_of(&mut window, SWITCH_VIEWS_BUTTON);
    let drawn_before = BUTTONS.map(|selector| window.debug_bounds(selector).is_some());

    // Act
    shell.search_for("helper");

    // Assert
    let [back, forward, home] = BUTTONS.map(|selector| bounds_of(&mut window, selector));
    let switch_views = bounds_of(&mut window, SWITCH_VIEWS_BUTTON);
    assert_eq!(drawn_before, [false; 3]);
    assert_eq!(back.origin, switch_views_before.origin);
    assert_eq!([back.right(), forward.right(), home.right()], [forward.left(), home.left(), switch_views.left()], "nothing is between them");
    assert_eq!([back.size, forward.size, home.size], [switch_views.size; 3]);
    assert_eq!(switch_views.left() - switch_views_before.left(), switch_views.size.width * 3.0);
}

/// Covers SETOOL-016: the buttons stay when the search is cleared, and go when the solution is closed.
#[test]
fn render_when_the_search_is_cleared_should_keep_the_buttons_until_the_solution_is_closed() {
    // Arrange
    let (mut shell, mut window) = open_shell().expect("the shell can be set up");
    let switch_views_before = bounds_of(&mut window, SWITCH_VIEWS_BUTTON);
    shell.search_for("helper");

    // Act
    shell.run(CLEAR_SEARCH, &[]);

    // Assert
    let after_clearing = BUTTONS.map(|selector| window.debug_bounds(selector).is_some());
    let switch_views = bounds_of(&mut window, SWITCH_VIEWS_BUTTON);
    let solution = shell.solution.clone();
    solution.update(&mut shell.context, SolutionService::close);
    shell.context.run_until_parked();
    let after_closing = BUTTONS.map(|selector| window.debug_bounds(selector).is_some());
    assert_eq!((after_clearing, after_closing), ([true; 3], [false; 3]));
    assert_eq!(switch_views.left() - switch_views_before.left(), switch_views.size.width * 3.0, "the three keep their places");
    let first_button = bounds_of(&mut window, "solution-explorer.properties-button");
    assert_eq!(first_button.origin, switch_views_before.origin, "the three leave no gap: what is there without a solution begins at the left end again");
}

/// Covers SETOOL-018, SESEARCH-009, SESEARCH-096 and SESEARCH-097: a click does what the command does, and the box follows with its text and its cross.
#[test]
fn buttons_when_clicked_should_move_through_the_history() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    shell.search_for("he");
    let status = shell.status();
    let [back, forward, home] = BUTTONS;
    let steps = [
        ("Home", home, "", (search("he"), Value::Null)),
        ("Home again, where it has nothing to do", home, "", (search("he"), Value::Null)),
        ("Forward while it is disabled", forward, "", (search("he"), Value::Null)),
        ("Back to the search", back, "he", (full_tree(), full_tree())),
        ("Back to the start", back, "", (Value::Null, search("he"))),
        ("Back while it is disabled", back, "", (Value::Null, search("he"))),
        ("Forward to the search", forward, "he", (full_tree(), full_tree())),
        ("Forward to the end", forward, "", (search("he"), Value::Null)),
    ];

    for (case, button, shown, expected) in steps {
        // Act
        click(&mut window, button);

        // Assert
        let is_drawn = [CROSS, MAGNIFIER].map(|selector| window.debug_bounds(selector).is_some());
        assert_eq!((texts(&shell), places(&shell)), (texts_of(shown), expected), "case: {case}");
        assert_eq!(is_drawn, [!shown.is_empty(), shown.is_empty()], "case: {case}: the cross or the magnifier");
        assert_eq!(shell.status(), status, "case: {case}: no message");
    }
}

/// Covers SETOOL-018 and the first paragraph of the search history: a click leaves the focus where it was and records no place in the navigation history.
#[test]
fn buttons_when_clicked_should_leave_the_focus_and_the_navigation_history_as_they_were() {
    let cases: [(&str, UserAction, Focus); 3] = [
        ("the document", |window| window.simulate_keystrokes("enter"), Focus::Document("Helpers.txt".to_owned())),
        ("the tree", |window| window.simulate_keystrokes("down"), Focus::Tree),
        ("the search box", |_| {}, Focus::SearchBox),
    ];

    for (case, move_focus, expected) in cases {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        shell.load.evaluate_project_with("Sample.App", &["Helpers.txt", "Other.txt"]);
        shell.context.run_until_parked();
        window.simulate_keystrokes("ctrl-;");
        window.simulate_input("helpers");
        window.run_until_parked();
        move_focus(&mut window);
        window.run_until_parked();
        let before = (shell.focus(&mut window), navigation_history(&shell));
        let [back, forward, home] = BUTTONS;

        for (name, button) in [("Home", home), ("Back", back), ("Back again", back), ("Back while it is disabled", back), ("Forward", forward)] {
            // Act
            click(&mut window, button);

            // Assert
            assert_eq!(before.0, expected, "case: {case}");
            assert_eq!((shell.focus(&mut window), navigation_history(&shell)), before, "case: {case}, {name}");
        }
        assert_eq!((texts(&shell), places(&shell)), (texts_of("helpers"), (full_tree(), full_tree())), "case: {case}: the clicks did something");
    }
}

/// Covers SESEARCH-095: every way to clear a search keeps it ahead.
#[test]
fn clearing_when_done_in_any_way_should_keep_the_search_ahead() {
    let cases: [(&str, UserAction); 5] = [
        ("the cross", |window| click(window, CROSS)),
        ("Esc in the box", |window| window.simulate_keystrokes("escape")),
        ("Esc in the tree", |window| window.simulate_keystrokes("tab escape")),
        ("deleting the text", |window| window.simulate_keystrokes("ctrl-a delete")),
        ("leaving only white space", |window| {
            window.simulate_keystrokes("ctrl-a");
            window.simulate_input(" ");
        }),
    ];

    for (case, clear) in cases {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        window.simulate_keystrokes("ctrl-;");
        window.simulate_input("helper");
        window.run_until_parked();

        // Act
        clear(&mut window);
        window.run_until_parked();

        // Assert
        let cleared = (field(&shell, "resultsFor"), places(&shell), enabled_buttons(&shell));
        let outcome = shell.run(FORWARD, &[]);
        assert_eq!(cleared, (Value::Null, (Value::Null, search("helper")), [Some(false), Some(true), Some(true)]), "case: {case}");
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!((texts(&shell), shell.rows()), (texts_of("helper"), HELPER_ROWS.map(str::to_owned).to_vec()), "case: {case}");
    }
}

/// Covers SESEARCH-091, SESEARCH-092 and SETOOL-016: typing on leaves one place, and text that was not searched for yet leaves none.
#[test]
fn typing_when_searches_start_at_every_letter_should_leave_one_place() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    window.simulate_keystrokes("ctrl-;");
    window.simulate_input("custo");
    window.run_until_parked();
    let while_waiting = (enabled_buttons(&shell), places(&shell));

    // Act
    window.simulate_input("mer.cs");
    window.run_until_parked();

    // Assert
    let after_typing = (field(&shell, "resultsFor"), places(&shell));
    let outcome = shell.run(BACK, &[]);
    assert_eq!(while_waiting, ([None; 3], (Value::Null, Value::Null)), "nothing was searched for yet");
    assert_eq!(after_typing, (json!("customer.cs"), (full_tree(), Value::Null)));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((texts(&shell), places(&shell)), (texts_of(""), (Value::Null, search("customer.cs"))));
}

/// Covers SESEARCH-098 and SESEARCH-092: text that was not searched for yet is dropped, its wait ends, and the box takes the text of the place shown.
#[test]
fn back_forward_and_home_when_text_waits_to_be_searched_should_drop_it() {
    let cases: [(&str, &[Step], &str, &str, Places); 7] = [
        ("Back from a search", &[HELPER], BACK, "", (Value::Null, search("helper"))),
        ("Back from the full tree", &[HELPER, WENT_HOME], BACK, "helper", (full_tree(), full_tree())),
        ("Forward from a search", &[HELPER, WENT_HOME, WENT_BACK], FORWARD, "", (search("helper"), Value::Null)),
        ("Forward from the full tree", &[HELPER, CLEARED], FORWARD, "helper", (full_tree(), Value::Null)),
        ("Home from a search", &[HELPER], HOME, "", (search("helper"), Value::Null)),
        ("Home in the full tree", &[HELPER, CLEARED], HOME, "", (Value::Null, search("helper"))),
        ("Home before any search", &[], HOME, "", (Value::Null, Value::Null)),
    ];

    for (case, steps, command, shown, expected) in cases {
        for (typed, status) in [("cus", "waitingForEnter"), ("cust", "waiting")] {
            // Arrange
            let (shell, mut window) = open_shell().expect("the shell can be set up");
            run_steps(&shell, steps);
            let places_before = places(&shell);
            window.simulate_keystrokes("ctrl-;");
            window.simulate_input(typed);
            window.run_until_parked();
            let waiting = (field(&shell, "text"), field(&shell, "status"), places(&shell));

            // Act
            let outcome = shell.run(command, &[]);

            // Assert
            let after = (texts(&shell), field(&shell, "status"), places(&shell));
            wait(&window, PAUSE * 2);
            let later = (texts(&shell), field(&shell, "status"), places(&shell));
            let status_after = if shown.is_empty() { "idle" } else { "finished" };
            assert_eq!(waiting, (json!(typed), json!(status), places_before), "case: {case}, {typed}");
            assert_eq!(outcome, CommandOutcome::Completed, "case: {case}, {typed}");
            assert_eq!(after, (texts_of(shown), json!(status_after), expected.clone()), "case: {case}, {typed}");
            assert_eq!(later, after, "case: {case}, {typed}: nothing is searched for later");
        }
    }
}

/// Covers SESEARCH-096 and SESEARCH-021: the text that Back put in the box has been searched for, so Enter opens the selected item.
#[test]
fn enter_when_back_showed_a_search_again_should_open_its_selected_item() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    shell.search_for("customer");
    shell.run_on("solution-explorer.select-node", "customer.json");
    shell.run(HOME, &[]);
    window.simulate_keystrokes("ctrl-;");
    click(&mut window, BUTTONS[0]);

    // Act
    window.simulate_keystrokes("enter");
    window.run_until_parked();

    // Assert
    assert_eq!(shell.opened(), ["customer.json"]);
    assert_eq!(texts(&shell), texts_of("customer"));
}

/// Covers SETOOL-019 and NAVHIST-039: neither the arrow keys with Alt nor the mouse's side buttons move through the search history.
#[test]
fn keys_and_side_buttons_when_used_in_the_solution_explorer_should_not_move_through_the_search_history() {
    let cases: [(&str, UserAction); 6] = [
        ("Alt+Left Arrow in the tree", |window| window.simulate_keystrokes("tab alt-left")),
        ("Alt+Right Arrow in the tree", |window| window.simulate_keystrokes("tab alt-right")),
        ("Alt+Left Arrow in the box", |window| window.simulate_keystrokes("alt-left")),
        ("Alt+Right Arrow in the box", |window| window.simulate_keystrokes("alt-right")),
        ("the back button over the tree", |window| press_side_button(window, NavigationDirection::Back)),
        ("the forward button over the tree", |window| press_side_button(window, NavigationDirection::Forward)),
    ];

    for (case, act) in cases {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        run_steps(&shell, &[HELPER, WENT_HOME, WENT_BACK, (FOCUS_SEARCH, "")]);
        window.run_until_parked();
        let before = (shell.rows(), texts(&shell), places(&shell));

        // Act
        act(&mut window);
        window.run_until_parked();

        // Assert
        assert_eq!((shell.rows(), texts(&shell), places(&shell)), before, "case: {case}");
        assert_eq!(before.2, (full_tree(), full_tree()), "case: {case}: there is somewhere to go both ways");
    }
}

/// Presses and releases the mouse's side button for `direction` over a row of the tree.
fn press_side_button(window: &mut VisualTestContext, direction: NavigationDirection) {
    let position = bounds_of(window, row_selector(1)).center();
    window.simulate_mouse_down(position, MouseButton::Navigate(direction), Modifiers::none());
    window.simulate_mouse_up(position, MouseButton::Navigate(direction), Modifiers::none());
}
