//! Integration tests for Esc in the real tool windows of the [`rustide::Workbench`] (DOCK-059): it goes to the active document, after what is open in the tool
//! window, and an incremental search goes on there (QUICKFIND-037).

use std::error::Error;

use gpui::{Modifiers, MouseButton, VisualTestContext};
use rustide_automation::{AutomationResponse, RunOutcome};
use rustide_commands::CommandOutcome;
use rustide_user_interface::{ErrorListService, OutputService};
use rustide_workspace::{EntryPlace, ErrorListEntry, OutputEntry, Severity, SourcePosition};
use serde_json::{Value, json};

use crate::{
    edit_shell::{EditShell, Place},
    workbench::{git_that_reads_nothing, run_command},
};

/// The solution, which lists the document.
const SOLUTION: &str = "<Solution><Folder Name=\"/docs/\"><File Path=\"Notes.txt\" /></Folder></Solution>";

/// The text of the document.
const TEXT: &str = "one cart\ntwo cart\n";

/// The tab of the document.
const TAB: &str = "document-tab-Notes.txt";

/// The text of the output.
const OUTPUT_AREA: &str = "output-text";

/// A tool window of the workbench.
#[derive(Debug, Clone, Copy)]
struct Tool {
    /// Its identifier.
    id: &'static str,
    /// The command that shows it, and its arguments.
    show: (&'static str, &'static [(&'static str, &'static str)]),
    /// The keys that select something in it.
    select: &'static str,
    /// The state that says what is selected in it, and where in that.
    selection: (&'static str, &'static str),
}

/// The Output window.
const OUTPUT: Tool = Tool { id: "output", show: ("view.output", &[]), select: "ctrl-home shift-right", selection: ("output.text", "/caret") };

/// The Error List.
const ERROR_LIST: Tool = Tool { id: "error-list", show: ("view.error-list", &[]), select: "end", selection: ("error-list.entries", "/entries") };

/// The results of Find in Files.
const RESULTS: Tool =
    Tool { id: "find-results", show: ("find-in-files.show-results", &[("window", "1")]), select: "end", selection: ("find-in-files.results-window", "/rows") };

/// The Solution Explorer, with the focus in its tree.
const EXPLORER: Tool =
    Tool { id: "solution-explorer", show: ("view.solution-explorer", &[]), select: "down", selection: ("solution-explorer.tree", "/selectedNode") };

/// Where a tool window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stands {
    /// In a pane of the main window.
    Docked,
    /// Hidden to the edge of the main window, and slid out.
    SlidOut,
    /// In a window of its own.
    Floating,
}

/// Something in a tool window that has Esc first.
struct OpenThing {
    /// What it is.
    name: &'static str,
    /// The tool window that it is in.
    tool: Tool,
    /// Opens it.
    open: fn(&mut ToolShell),
    /// Returns whether it is open.
    is_open: fn(&mut ToolShell) -> bool,
    /// How many presses of Esc it takes. Only the next one goes to the document.
    press_count: usize,
}

/// Everything in the tool windows that has Esc first.
const OPEN_THINGS: [OpenThing; 6] = [
    OpenThing {
        name: "the context menu of the Error List",
        tool: ERROR_LIST,
        open: |shell| shell.click("error-list-row-0", MouseButton::Right),
        is_open: |shell| shell.is_drawn("menu-0"),
        press_count: 1,
    },
    OpenThing {
        name: "the list of the outputs",
        tool: OUTPUT,
        open: |shell| shell.click("output-source-box", MouseButton::Left),
        is_open: |shell| shell.is_drawn("menu-choice-0"),
        press_count: 1,
    },
    OpenThing {
        name: "the box of Quick Find over the output",
        tool: OUTPUT,
        open: |shell| {
            shell.press("ctrl-f");
            shell.type_text("cart");
        },
        is_open: |shell| shell.is_drawn("quick-find-box"),
        press_count: 1,
    },
    OpenThing {
        name: "an incremental search in the output",
        tool: OUTPUT,
        open: |shell| {
            shell.press("ctrl-i");
            shell.type_text("ca");
        },
        is_open: |shell| shell.searched().is_some(),
        press_count: 1,
    },
    OpenThing {
        name: "the text in the search box of the results, where a second Esc goes to the list (FINDFILES-072)",
        tool: RESULTS,
        open: |shell| {
            shell.click("find-in-files.search-results-button", MouseButton::Left);
            shell.type_text("two");
        },
        is_open: |shell| shell.part(("find-in-files.results-window", "/searchText")) != json!(""),
        press_count: 2,
    },
    OpenThing {
        name: "the context menu of the results",
        tool: RESULTS,
        open: |shell| shell.click("find-results-row-0", MouseButton::Right),
        is_open: |shell| shell.is_drawn("menu-0"),
        press_count: 1,
    },
];

/// The workbench with a document and something in each of the tool windows.
struct ToolShell {
    /// The workbench.
    shell: EditShell,
    /// The window that has the keys: the main window, or the one of a tool window that floats.
    keys: VisualTestContext,
}

impl ToolShell {
    /// Opens the workbench, with the focus in the document.
    ///
    /// # Errors
    ///
    /// Returns why it could not be set up.
    fn new() -> Result<Self, Box<dyn Error>> {
        let mut shell = EditShell::with_solution(SOLUTION, git_that_reads_nothing())?;
        let path = shell.open("Notes.txt", TEXT)?;
        let output = shell.context.update(|app| OutputService::register(app, "Example"))?;
        output.append(["first cart", "second"].map(|text| OutputEntry { text: text.to_owned(), project_number: None, message: None }));
        let source = shell.context.update(|app| ErrorListService::source(app, "Example"))?;
        for (line, description) in [(1, "one"), (2, "two")] {
            source.add(ErrorListEntry {
                severity: Severity::Error,
                code: None,
                description: description.to_owned(),
                project: None,
                place: Some(EntryPlace { path: path.clone().into(), start: Some(SourcePosition { line, column: Some(1) }), end: None }),
                tool: None,
                help_address: None,
                explanation: None,
            });
        }
        source.publish();
        shell.run("find-in-files.find-all", &[("text", "cart"), ("lookIn", "current-document")]);
        shell.settle();
        shell.focus(Place::Document);
        let keys = shell.window.clone();
        Ok(Self { shell, keys })
    }

    /// Puts `tool` where `stands` says, with the focus in it and something selected.
    ///
    /// # Panics
    ///
    /// Panics when it has no window of its own where it should float, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a tool window that does not float must fail the test that works in its window")]
    fn put(&mut self, tool: Tool, stands: Stands) {
        let before = self.shell.context.windows();
        match stands {
            Stands::Docked => {}
            Stands::SlidOut => drop(self.shell.run("window.auto-hide", &[("toolWindow", tool.id)])),
            Stands::Floating => {
                self.shell.run("window.float", &[("toolWindow", tool.id)]);
                let handle = self.shell.context.windows().into_iter().find(|window| !before.contains(window)).expect("the tool window does not float");
                self.keys = VisualTestContext::from_window(handle, &self.shell.context);
                self.keys.update(|window, _| window.activate_window());
            }
        }
        let (command, arguments) = tool.show;
        self.shell.run(command, arguments);
        self.press(tool.select);
        // Going through the results takes the caret of the document along.
        self.select_in_the_document();
    }

    /// Selects "cart" in the second line of the document, without giving it the focus.
    fn select_in_the_document(&self) {
        self.shell.run("editor.set-selection", &[("anchor", "13"), ("head", "17")]);
    }

    /// Presses `keys` in the window that has them.
    fn press(&mut self, keys: &str) {
        self.keys.simulate_keystrokes(keys);
        self.shell.settle();
    }

    /// Types `text` in the window that has the keys.
    fn type_text(&mut self, text: &str) {
        self.keys.simulate_input(text);
        self.shell.settle();
    }

    /// Clicks the middle of the element with the debug selector `selector` with `button`.
    ///
    /// # Panics
    ///
    /// Panics when it is not drawn, which makes the test fail.
    #[expect(clippy::panic, reason = "an element that is not drawn must fail the test that clicks it")]
    fn click(&mut self, selector: &'static str, button: MouseButton) {
        let position = self.keys.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not drawn")).center();
        self.keys.simulate_mouse_down(position, button, Modifiers::none());
        self.keys.simulate_mouse_up(position, button, Modifiers::none());
        self.shell.settle();
    }

    /// Returns whether the element with the debug selector `selector` is drawn in the window that has the keys.
    fn is_drawn(&mut self, selector: &'static str) -> bool {
        self.keys.debug_bounds(selector).is_some()
    }

    /// Returns whether the active document has the focus in the main window, and the main window the keys.
    fn is_in_the_document(&mut self) -> bool {
        let documents = self.shell.workbench.documents.clone();
        self.shell
            .window
            .update(|window, app| window.is_window_active() && documents.read(app).active().is_some_and(|entry| entry.focus_handle().is_focused(window)))
    }

    /// Returns the part `pointer` of the state `state`, or null when it has none.
    fn part(&self, (state, pointer): (&str, &str)) -> Value {
        self.shell.state(state).pointer(pointer).cloned().unwrap_or_default()
    }

    /// Returns whether the tool window `id` is open.
    fn is_open(&self, id: &str) -> bool {
        let windows = self.part(("shell.docking", "/toolWindows"));
        windows.as_array().into_iter().flatten().any(|window| window.get("id") == Some(&json!(id)) && window.get("isOpen") == Some(&json!(true)))
    }

    /// Returns the text of the incremental search, or `None` when none runs.
    fn searched(&self) -> Option<Value> {
        self.shell.state("quick-find.incremental-search").get("text").cloned()
    }

    /// Returns what is selected in the document, from its anchor to its head.
    fn document_selection(&self) -> [Value; 2] {
        let editor = self.shell.editor();
        ["/selection/anchor", "/selection/head"].map(|end| editor.pointer(end).cloned().unwrap_or_default())
    }

    /// Begins an incremental search at the start of the document and types "ca", which selects the first two letters of the first "cart".
    fn search_the_document(&mut self) {
        self.shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
        self.press("ctrl-i");
        self.type_text("ca");
    }
}

/// Covers DOCK-038 and DOCK-059: from each tool window, wherever it is, Esc goes to the document, whose selection is as it was, so that typing goes on there.
/// The tool window stays open with its own selection.
#[test]
fn escape_when_a_tool_window_has_the_focus_should_go_to_the_document_and_keep_both_selections() {
    for tool in [OUTPUT, ERROR_LIST, RESULTS, EXPLORER] {
        for stands in [Stands::Docked, Stands::SlidOut, Stands::Floating] {
            // Arrange
            let mut shell = ToolShell::new().expect("the workbench opens");
            shell.put(tool, stands);
            let before = (shell.part(tool.selection), shell.document_selection());
            let (active, was_in_the_document) = (shell.part(("shell.docking", "/active")), shell.is_in_the_document());

            // Act
            shell.press("escape");

            // Assert
            let case = format!("{}, {stands:?}", tool.id);
            assert_eq!((active, was_in_the_document), (json!(tool.id), false), "{case}");
            assert!(before.0 != Value::Null && before.1 == [json!(13), json!(17)], "{case}: nothing is selected");
            assert!(shell.is_in_the_document(), "{case}: the focus is elsewhere");
            assert_eq!(shell.document_selection(), before.1, "{case}");
            assert_eq!((shell.is_open(tool.id), shell.part(("shell.docking", "/slidOut"))), (true, Value::Null), "{case}");
            // The state of a list has only the rows that are on the screen, so the window has to be shown again.
            shell.shell.run(tool.show.0, tool.show.1);
            shell.shell.settle();
            assert_eq!(shell.part(tool.selection), before.0, "{case}: shown again");
            shell.press("escape");
            shell.shell.window.simulate_input("x");
            shell.shell.window.run_until_parked();
            assert_eq!(shell.shell.text(), "one cart\ntwo x\n", "{case}");
        }
    }
}

/// Covers DOCK-059: what is open in the tool window has Esc first, one thing with each press, and only then it goes to the document.
#[test]
fn escape_when_something_is_open_in_the_tool_window_should_close_that_first() {
    for OpenThing { name, tool, open, is_open, press_count } in OPEN_THINGS {
        // Arrange
        let mut shell = ToolShell::new().expect("the workbench opens");
        shell.put(tool, Stands::Docked);
        let was_open = is_open(&mut shell);
        open(&mut shell);
        assert_eq!((was_open, is_open(&mut shell)), (false, true), "{name}");

        for press in 1..=press_count {
            // Act
            shell.press("escape");

            // Assert
            assert_eq!((is_open(&mut shell), shell.is_in_the_document()), (false, false), "{name}, press {press}");
        }
        shell.press("escape");
        assert!(shell.is_in_the_document(), "{name}: the last press does not go to the document");
        assert_eq!(shell.document_selection(), [json!(13), json!(17)], "{name}");
    }
}

/// Covers SESEARCH-022 and SESEARCH-023, which DOCK-059 leaves as they are: in the Solution Explorer one press takes the search away, from the box and from the
/// searched tree, which goes to the document at once. From the empty box Esc goes there too.
#[test]
fn escape_when_the_solution_explorer_is_searched_should_clear_the_search_as_before() {
    for is_in_the_tree in [false, true] {
        // Arrange
        let mut shell = ToolShell::new().expect("the workbench opens");
        shell.select_in_the_document();
        shell.shell.focus(Place::SearchBox);
        shell.type_text("notes");
        if is_in_the_tree {
            shell.press("down");
        }
        let before = (shell.shell.search_text(), shell.is_in_the_document());

        // Act
        shell.press("escape");
        let after_one = (shell.shell.search_text(), shell.is_in_the_document());
        if !is_in_the_tree {
            shell.press("escape");
        }

        // Assert
        assert_eq!(before, ("notes".to_owned(), false), "in the tree: {is_in_the_tree}");
        assert_eq!(after_one, (String::new(), is_in_the_tree), "in the tree: {is_in_the_tree}");
        assert!(shell.is_in_the_document(), "in the tree: {is_in_the_tree}");
        assert_eq!(shell.document_selection(), [json!(13), json!(17)], "in the tree: {is_in_the_tree}");
    }
}

/// Covers DOCK-059 and AGENTS.md rules 61 and 62: an agent can run the command, which changes nothing but the focus.
#[test]
fn go_to_active_document_when_an_agent_runs_it_should_go_to_the_document() {
    // Arrange
    let mut shell = ToolShell::new().expect("the workbench opens");
    shell.put(OUTPUT, Stands::SlidOut);
    let before = (shell.part(("shell.docking", "/slidOut")), shell.is_in_the_document());
    let kept = |read: &ToolShell| (read.part(("shell.docking", "/layout")), read.part(OUTPUT.selection), read.document_selection());
    let kept_before = kept(&shell);

    // Act
    let response = run_command(&shell.shell.context, "window.go-to-active-document", &[]);

    // Assert
    assert_eq!(before, (json!("output"), false));
    assert!(matches!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "{response:?}");
    assert!(shell.is_in_the_document());
    assert_eq!((shell.part(("shell.docking", "/slidOut")), kept(&shell)), (Value::Null, kept_before));
}

/// Begins an incremental search in the document, goes to the Output window when `goes_to_the_output`, and back with `go_back`. Checks that typing goes on with
/// the search then. `case` says which check this is.
///
/// # Panics
///
/// Panics when the search does not go on, which makes the test fail.
#[expect(clippy::expect_used, reason = "a workbench that does not open must fail the test")]
fn check_search_goes_on(case: &str, goes_to_the_output: bool, go_back: fn(&mut ToolShell)) {
    // Arrange
    let mut shell = ToolShell::new().expect("the workbench opens");
    shell.shell.run("view.output", &[]);
    shell.shell.focus(Place::Document);
    shell.search_the_document();
    if goes_to_the_output {
        shell.click(OUTPUT_AREA, MouseButton::Left);
    }
    let before = (shell.searched(), shell.document_selection(), shell.is_in_the_document());

    // Act
    go_back(&mut shell);
    let is_back = shell.is_in_the_document();
    shell.type_text("r");

    // Assert
    assert_eq!(before, (Some(json!("ca")), [json!(4), json!(6)], !goes_to_the_output), "{case}");
    assert!(is_back, "{case}: the focus is elsewhere");
    assert_eq!((shell.searched(), shell.document_selection()), (Some(json!("car")), [json!(4), json!(7)]), "{case}");
    assert_eq!(shell.shell.text(), TEXT, "{case}");
}

/// Covers QUICKFIND-037 and DOCK-059: Esc in the Output window only leads back to the text, where typing goes on with the search.
#[test]
fn letters_when_escape_led_back_to_the_text_should_go_on_with_the_search() {
    check_search_goes_on("Esc", true, |shell| shell.press("escape"));
}

/// Covers QUICKFIND-037: a click on the tab of the same document, from the Output window or from the text, only leads back to the text too.
#[test]
fn letters_when_the_tab_of_the_same_document_was_clicked_should_go_on_with_the_search() {
    for goes_to_the_output in [false, true] {
        check_search_goes_on(&format!("from the output: {goes_to_the_output}"), goes_to_the_output, |shell| shell.click(TAB, MouseButton::Left));
    }
}

/// Covers QUICKFIND-037: a click on the tab of another document is no way back to the text, so it ends the search and leaves the match selected.
#[test]
fn click_when_on_the_tab_of_another_document_should_end_the_search() {
    // Arrange
    let mut shell = ToolShell::new().expect("the workbench opens");
    let notes = shell.part(("shell.documents", "/active")).as_str().unwrap_or_default().to_owned();
    shell.shell.open("Other.txt", "other cart\n").expect("the file opens");
    shell.shell.run("window.activate-document", &[("path", &notes)]);
    shell.search_the_document();
    let before = shell.searched();

    // Act
    shell.click("document-tab-Other.txt", MouseButton::Left);
    let after = (shell.searched(), shell.shell.text());
    let outcome = shell.shell.run("window.activate-document", &[("path", &notes)]);

    // Assert
    assert_eq!((before, after), (Some(json!("ca")), (None, "other cart\n".to_owned())));
    assert_eq!((outcome, shell.searched(), shell.document_selection()), (CommandOutcome::Completed, None, [json!(4), json!(6)]));
}
