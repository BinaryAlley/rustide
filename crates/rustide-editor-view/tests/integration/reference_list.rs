//! Integration tests for the list of references that a reference hint opens (specs/editor/reference-hints.md, REFHINT-006 and REFHINT-050 to REFHINT-062), with
//! a language service that the test plays.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{Modifiers, Pixels, Point, point, px};
use rustide_commands::{CommandOutcome, CommandParameter};
use rustide_language::{
    CompletionItemKind, DescriptionPart, FoundReferences, ReferenceCount, ReferenceDefinition, ReferenceKind, ReferencePlace, ReferenceSearchStep,
    fixtures::FakeLanguageService,
};
use rustide_text::ByteOffset;
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::{
    reference_hints::count_in,
    text_surface_shell::{SurfaceShell, place_of, surface_of},
};

/// The file with the hints: `Shelf` on line 1 is used once, `Fill` on line 3 often, `Clear` on line 4 never, and of `Drop` on line 5 it is not known.
const SHELF: &str = "class Shelf\n{\n    void Fill();\n    void Clear();\n    void Drop();\n}\n";

/// A file that is not open, with three uses of `Fill`.
const USES: &str = "class Use\n{\n    void Run() { Fill(); }\n    void Again() { Fill(); Fill(); }\n}\n";

/// The main window with the file with the hints, whose searches wait for what the test tells.
struct ListShell {
    /// The window.
    shell: SurfaceShell,
    /// The language service.
    service: Arc<FakeLanguageService>,
    /// The file with the uses.
    uses: PathBuf,
}

impl ListShell {
    /// Creates the window, in which the hints have their numbers.
    ///
    /// # Errors
    ///
    /// Returns why the window could not be set up or a file could not be written or opened.
    fn new() -> Result<Self, String> {
        let mut shell = SurfaceShell::new("Start.txt", "nothing\n")?;
        let service = count_in(&shell.fixture);
        service.count_name("Clear", ReferenceCount { count: 0, has_more: false });
        service.find_references_in(Vec::new());
        let uses = shell.fixture.file("Uses.cs", USES)?;
        shell.fixture.open("Shelf.cs", SHELF)?;
        shell.fixture.wait_for_semantic_classifications();
        shell.surface = surface_of(&shell.fixture)?;
        shell.draw();
        Ok(Self { shell, service, uses })
    }

    /// Creates the window with the open list of the uses of `Fill`, all of which were found.
    ///
    /// # Errors
    ///
    /// Returns why the window could not be set up or the list did not open.
    fn with_list() -> Result<Self, String> {
        let mut created = Self::new()?;
        created.show("3")?;
        created.tell(0, created.found());
        created.finish(0);
        Ok(created)
    }

    /// Opens the list of the hint above `line`.
    ///
    /// # Errors
    ///
    /// Returns the outcome of a command that failed.
    fn show(&mut self, line: &str) -> Result<(), String> {
        let outcome = self.run("editor.show-references", &[("line", line)]);
        if outcome == CommandOutcome::Completed { Ok(()) } else { Err(format!("{outcome:?}")) }
    }

    /// Runs the command `id` and draws what came of it.
    fn run(&mut self, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.shell.fixture.run(id, arguments);
        self.shell.draw();
        outcome
    }

    /// Presses `keys` in the window.
    fn press(&mut self, keys: &str) {
        self.shell.window.simulate_keystrokes(keys);
        self.shell.draw();
    }

    /// Tells the search with the number `call` the uses `found`.
    fn tell(&mut self, call: usize, found: ReferenceSearchStep) {
        self.service.tell_references(call, Ok(found));
        self.shell.draw();
    }

    /// Ends the search with the number `call`.
    fn finish(&mut self, call: usize) {
        self.tell(call, ReferenceSearchStep::Finished { symbol: "Fill".to_owned(), has_more: false });
    }

    /// Returns the three uses of `Fill`, one of them twice, because its file is in two projects.
    fn found(&self) -> ReferenceSearchStep {
        let again = "void Again() { Fill(); Fill(); }";
        let places = [
            ("Orchard.App", (4, 28), again, 23),
            ("Orchard.App", (3, 18), "void Run() { Fill(); }", 13),
            ("Orchard.Tests", (3, 18), "void Run() { Fill(); }", 13),
            ("Orchard.App", (4, 20), again, 15),
        ];
        found_in(places.map(|(project, start, code, name)| place(project, &self.uses, start, (code, name))).to_vec())
    }

    /// Returns the state with the name `id`.
    fn state(&self, id: &str) -> Value {
        self.shell.fixture.context.read(|app| StateRegistry::read(app, id)).unwrap_or(Value::Null)
    }

    /// Returns the field `name` of the open list.
    fn field(&self, name: &str) -> Value {
        self.state("reference-list").get(name).cloned().unwrap_or(Value::Null)
    }

    /// Returns the ids, the counts and whether they are collapsed of the groups of the state `id`.
    fn groups(&self, id: &str) -> Vec<(String, u64, bool)> {
        let groups = self.state(id).get("groups").and_then(Value::as_array).cloned().unwrap_or_default();
        let told = |group: &Value| Some((group.get("id")?.as_str()?.to_owned(), group.get("count")?.as_u64()?, group.get("isCollapsed")?.as_bool()?));
        groups.iter().filter_map(told).collect()
    }

    /// Returns whether a list is open.
    fn is_open(&self) -> bool {
        self.state("reference-list") != Value::Null
    }

    /// Returns the path of the file with the uses, which is the id of its group.
    fn uses_id(&self) -> String {
        self.uses.to_string_lossy().into_owned()
    }

    /// Returns the position in the window of the first letter of the hint above the declaration that begins with `text`.
    fn hint_above(&mut self, text: &str) -> Point<Pixels> {
        let start = SHELF.find(text).unwrap_or_default();
        let letter = place_of(&mut self.shell, start..start + 1);
        // The hint is 13 px high and lies on the line, which is 17 px high.
        point(letter.x, letter.y - px(8.5) - px(6.0))
    }

    /// Clicks at `position` in the window.
    fn click(&mut self, position: Point<Pixels>) {
        self.shell.window.simulate_click(position, Modifiers::none());
        self.shell.draw();
    }
}

/// Returns a step of a search that found `places`, all of which use one method.
fn found_in(places: Vec<ReferencePlace>) -> ReferenceSearchStep {
    let code = vec![DescriptionPart { text: "void Shelf.Fill()".to_owned(), classification: None }];
    let definition = ReferenceDefinition { number: 0, code, kind: CompletionItemKind::Method, declaration: None };
    ReferenceSearchStep::Found(FoundReferences { definitions: vec![definition], places })
}

/// Returns a use of `Fill` at `line` and `column` of `path` in `project`, whose line `code` has it at `name`.
fn place(project: &str, path: &Path, (line, column): (u32, u32), (code, name): (&str, usize)) -> ReferencePlace {
    ReferencePlace {
        definition: 0,
        project: Arc::from(project),
        path: Arc::from(path),
        start_line: line,
        start_column: column,
        end_line: line,
        end_column: column + 4,
        kind: ReferenceKind::Other,
        code: vec![DescriptionPart { text: code.to_owned(), classification: None }],
        name_in_code: ByteOffset::new(name)..ByteOffset::new(name + 4),
    }
}

/// Covers REFHINT-058 and REFHINT-061: the command has its shortcut, and the file and the line as arguments.
#[test]
fn command_when_show_references_is_looked_up_should_have_its_shortcut_and_arguments() {
    // Arrange
    let list = ListShell::new().expect("the shell can be set up");

    // Act
    let command = list.shell.fixture.command("editor.show-references").expect("the command is registered");

    // Assert
    assert_eq!(command.shortcut, Some("Alt+2"));
    let told = |parameter: &CommandParameter| (parameter.name, parameter.is_required);
    assert_eq!(command.parameters.iter().map(told).collect::<Vec<_>>(), [("path", false), ("line", false)]);
}

/// Covers REFHINT-050, REFHINT-054, REFHINT-055 and REFHINT-062: the box opens before anything is found, asks at the name of the declaration and fills while
/// the search goes on. A place in two projects stands there once.
#[test]
fn show_references_when_places_come_should_list_them_by_file_while_the_search_goes_on() {
    // Arrange
    let mut list = ListShell::new().expect("the shell can be set up");

    // Act
    let shown = list.show("3");
    let at_once = (list.is_open(), list.field("isSearching"), list.field("line"), list.groups("reference-list"));
    let is_drawn = list.shell.window.debug_bounds("reference-list").is_some();
    list.tell(0, list.found());
    let meanwhile = (list.field("isSearching"), list.groups("reference-list"));
    list.finish(0);

    // Assert
    assert_eq!(shown, Ok(()));
    assert_eq!(at_once, (true, json!(true), json!(3), Vec::new()));
    assert!(is_drawn, "the box is there at once");
    let asked: Vec<ByteOffset> = list.service.reference_searches().into_iter().map(|(_, _, position)| position).collect();
    assert_eq!(asked, [ByteOffset::new(SHELF.find("Fill").unwrap_or_default())]);
    let groups = vec![(list.uses_id(), 3, false)];
    assert_eq!(meanwhile, (json!(true), groups.clone()));
    assert_eq!((list.field("isSearching"), list.groups("reference-list"), list.field("message")), (json!(false), groups, Value::Null));
    let title = list.field("title").as_str().unwrap_or_default().to_owned();
    assert!(title.starts_with("References - ") && title.ends_with("Fill"), "{title}");
}

/// Covers REFHINT-006, REFHINT-058 and REFHINT-061: where there is no hint or its number is not known nothing opens, and the command says why.
#[test]
fn show_references_when_there_is_nothing_to_list_should_fail_and_open_nothing() {
    for line in ["5", "2", "99", "0", "-1", "two", ""] {
        // Arrange
        let mut list = ListShell::new().expect("the shell can be set up");

        // Act
        let shown = list.show(line);

        // Assert
        assert!(shown.is_err(), "line {line}: {shown:?}");
        assert_eq!((list.is_open(), list.service.reference_searches().len()), (false, 0), "line {line}");
    }
}

/// Covers REFHINT-058: without a line it is the declaration that the caret is in.
#[test]
fn show_references_when_no_line_is_given_should_take_the_declaration_at_the_caret() {
    // Arrange
    let mut list = ListShell::new().expect("the shell can be set up");
    let caret = SHELF.find("Clear").unwrap_or_default().to_string();
    list.run("editor.set-selection", &[("anchor", &caret), ("head", &caret)]);

    // Act
    list.press("alt-2");

    // Assert
    assert_eq!(list.field("line"), json!(4));
}

/// Covers REFHINT-050: a declaration without uses has a box that says so.
#[test]
fn show_references_when_nothing_is_found_should_say_so() {
    // Arrange
    let mut list = ListShell::new().expect("the shell can be set up");

    // Act
    let shown = list.show("4");
    list.tell(0, ReferenceSearchStep::Finished { symbol: "Clear".to_owned(), has_more: false });

    // Assert
    assert_eq!(shown, Ok(()));
    let message = list.field("message").as_str().unwrap_or_default().to_owned();
    assert!(message.starts_with("No references to") && message.contains("Clear"), "{message}");
}

/// Covers REFHINT-006: a click on the text of a hint opens its list. Beside the text, and on a hint without a number, it does nothing.
#[test]
fn click_when_it_is_on_the_text_of_a_hint_should_open_its_list() {
    for (declaration, right, expected) in [("class Shelf", 0.0, json!(1)), ("class Shelf", 400.0, Value::Null), ("void Drop", 0.0, Value::Null)] {
        // Arrange
        let mut list = ListShell::new().expect("the shell can be set up");
        let hint = list.hint_above(declaration);
        let caret = list.shell.fixture.selection();

        // Act
        list.click(hint + point(px(right), px(0.0)));

        // Assert
        assert_eq!(list.field("line"), expected, "{declaration}, {right} px to the right");
        assert_eq!(list.shell.fixture.selection(), caret, "{declaration}, {right} px to the right: the caret stays");
    }
}

/// Covers REFHINT-055 and REFHINT-056: Esc, a press beside the box and the command close it, which ends its search.
#[test]
fn close_when_the_search_goes_on_should_cancel_it() {
    for way in ["escape", "press", "command"] {
        // Arrange
        let mut list = ListShell::new().expect("the shell can be set up");
        list.show("3").expect("the list opens");
        list.tell(0, list.found());
        let panel = list.shell.window.debug_bounds("reference-list").expect("the box is drawn");

        // Act
        match way {
            "escape" => list.press("escape"),
            "press" => list.click(point(panel.right() + px(40.0), panel.bottom() + px(200.0))),
            _ => {
                list.run("reference-list.close", &[]);
            }
        }

        // Assert
        assert!(!list.is_open(), "{way}");
        assert!(list.service.is_reference_search_cancelled(0), "{way}");
        assert_eq!(list.shell.window.debug_bounds("reference-list"), None, "{way}");
        let again = list.run("reference-list.close", &[]);
        assert_ne!(again, CommandOutcome::Completed, "{way}: nothing is open any more");
    }
}

/// Covers REFHINT-059: with the document the list goes from the screen, so that the commands for results act on the window again.
#[test]
fn open_file_when_a_list_is_open_should_close_it() {
    // Arrange
    let mut list = ListShell::new().expect("the shell can be set up");
    list.show("3").expect("the list opens");

    // Act
    list.shell.fixture.open("Other.cs", "class Other { }\n").expect("the file opens");
    list.shell.draw();

    // Assert
    assert_eq!((list.is_open(), list.service.is_reference_search_cancelled(0)), (false, true));
}

/// Covers REFHINT-056 and REFHINT-057: the arrows fold, unfold and move, and Enter goes to the place, closes the box and records the jump.
#[test]
fn keys_when_the_list_is_open_should_fold_move_and_go_to_a_place() {
    // Arrange
    let mut list = ListShell::with_list().expect("the list opens");
    let is_folded = |shown: &ListShell| shown.groups("reference-list").first().map(|(_, _, is_collapsed)| *is_collapsed);
    let before = list.shell.fixture.navigation_history();

    // Act
    list.press("home");
    list.press("left");
    let folded = is_folded(&list);
    list.press("right");
    let unfolded = is_folded(&list);
    list.press("end");
    let last = list.field("selectedRow");
    list.press("left");
    let of_heading = list.state("reference-list").pointer("/groups/0/isSelected").cloned();
    let is_open_still = list.is_open();
    list.press("end");
    list.press("enter");

    // Assert
    assert_eq!((folded, unfolded), (Some(true), Some(false)));
    assert_ne!(last, Value::Null, "the last row is a place");
    assert_eq!((of_heading, is_open_still), (Some(json!(true)), true));
    assert!(!list.is_open(), "going to a place closes the box");
    assert_eq!(list.shell.fixture.active_path(), Some(list.uses_id()));
    let last_use = USES.rfind("Fill").and_then(|offset| u64::try_from(offset).ok());
    assert_eq!(Some(list.shell.fixture.selection().1), last_use);
    assert_ne!(list.shell.fixture.navigation_history(), before, "the jump is recorded");
}

/// Covers REFHINT-050: the link at the lower edge folds every file, and one press on a heading's arrow or the command unfolds it.
#[test]
fn collapse_all_when_it_is_pressed_should_fold_every_file() {
    // Arrange
    let mut list = ListShell::with_list().expect("the list opens");
    let link = list.shell.window.debug_bounds("reference-list-collapse-all").expect("the link is drawn");

    // Act
    list.click(link.center());
    let folded = list.groups("reference-list");
    let file = list.uses_id();
    let toggled = list.run("symbol-results.toggle-group", &[("project", &file)]);

    // Assert
    assert_eq!(folded, [(file.clone(), 3, true)]);
    assert_eq!((toggled, list.groups("reference-list")), (CommandOutcome::Completed, vec![(file, 3, false)]));
}

/// Covers REFHINT-050 and REFHINT-053: a list of more than 99 places has them all, and the box is no higher than one with seven rows.
#[test]
fn show_references_when_there_are_many_should_list_all_in_a_box_of_the_same_height() {
    // Arrange
    let mut list = ListShell::new().expect("the shell can be set up");
    list.show("3").expect("the list opens");
    let empty = list.shell.window.debug_bounds("reference-list").expect("the box is drawn");
    let of_line = |line: u32| place("Orchard.App", &list.uses, (line, 5), ("Fill();", 0));

    // Act
    let heights = [7, 150].map(|count| {
        let places = (1..=count).map(of_line).collect();
        list.service.tell_references(0, Ok(found_in(places)));
        list.shell.draw();
        list.shell.window.debug_bounds("reference-list").map(|bounds| bounds.size.height)
    });

    // Assert
    assert_eq!(heights[0], heights[1]);
    assert!(heights[0] > Some(empty.size.height), "{heights:?}");
    assert_eq!(list.groups("reference-list"), [(list.uses_id(), 150, false)], "a place that is told again stands there once");
}

/// Covers REFHINT-052: the button moves the list into a window, where it is kept and still can be folded.
#[test]
fn move_to_window_when_the_search_is_over_should_keep_the_list_there() {
    // Arrange
    let mut list = ListShell::with_list().expect("the list opens");
    let title = list.field("title");
    let button = list.shell.window.debug_bounds("reference-list-move-to-window").expect("the button is drawn");

    // Act
    list.click(button.center());
    let moved = list.state("symbol-results.window");
    let groups = list.groups("symbol-results.window");
    let collapsed = list.run("symbol-results.collapse-all", &[]);

    // Assert
    assert!(!list.is_open());
    let expected = [("tabTitle", title), ("isKept", json!(true)), ("isShown", json!(true)), ("toolbar", json!([])), ("isSearching", json!(false))];
    for (name, value) in expected {
        assert_eq!(moved.get(name), Some(&value), "{name}");
    }
    let file = list.uses_id();
    assert_eq!(groups, [(file.clone(), 3, false)]);
    assert_eq!((collapsed, list.groups("symbol-results.window")), (CommandOutcome::Completed, vec![(file, 3, true)]));
    assert_eq!(list.service.reference_searches().len(), 1, "what was found is not searched for again");
}

/// Covers REFHINT-052: a search that still runs begins anew in the window, and that of the box ends.
#[test]
fn move_to_window_when_the_search_goes_on_should_search_there() {
    // Arrange
    let mut list = ListShell::new().expect("the shell can be set up");
    list.show("3").expect("the list opens");
    list.tell(0, list.found());

    // Act
    let moved = list.run("reference-list.move-to-window", &[]);
    list.tell(1, list.found());
    list.finish(1);

    // Assert
    assert_eq!(moved, CommandOutcome::Completed);
    assert!(list.service.is_reference_search_cancelled(0));
    assert!(!list.service.is_reference_search_cancelled(1));
    assert_eq!(list.groups("symbol-results.window"), [(list.uses_id(), 3, false)]);
}

/// Covers REFHINT-060: Refresh asks again where the declaration is after the edits, and leaves folded files folded.
#[test]
fn refresh_when_the_declaration_has_moved_should_ask_at_its_new_place() {
    // Arrange
    let mut list = ListShell::with_list().expect("the list opens");
    list.run("reference-list.move-to-window", &[]);
    list.run("symbol-results.collapse-all", &[]);
    let path = list.shell.fixture.active_path().unwrap_or_default();
    let inserted = "// one line more\n";
    list.run("editor.set-selection", &[("path", &path), ("anchor", "0"), ("head", "0")]);
    list.run("editor.insert-text", &[("path", &path), ("text", inserted)]);

    // Act
    let refreshed = list.run("symbol-results.refresh", &[]);
    list.tell(1, list.found());
    list.finish(1);

    // Assert
    assert_eq!(refreshed, CommandOutcome::Completed);
    let asked = list.service.reference_searches().into_iter().map(|(_, _, position)| position).next_back();
    assert_eq!(asked, SHELF.find("Fill").map(|offset| ByteOffset::new(offset + inserted.len())));
    assert_eq!(list.groups("symbol-results.window"), [(list.uses_id(), 3, true)]);
}

/// Covers REFHINT-061: what the toolbar of the other results does is refused for a list of references, and Refresh for the other results.
#[test]
fn commands_when_they_do_not_fit_the_results_should_be_refused() {
    // Arrange
    let mut list = ListShell::with_list().expect("the list opens");
    let commands: [(&'static str, &[(&str, &str)]); 4] = [
        ("symbol-results.search", &[("text", "x")]),
        ("symbol-results.scope", &[("scope", "entire-solution")]),
        ("symbol-results.group-by", &[("grouping", "project-only")]),
        ("symbol-results.list-view", &[]),
    ];

    for (id, arguments) in commands {
        // Act
        let outcome = list.run(id, arguments);

        // Assert
        assert_ne!(outcome, CommandOutcome::Completed, "{id}");
        assert_eq!(list.groups("reference-list"), [(list.uses_id(), 3, false)], "{id}");
    }
    list.run("reference-list.close", &[]);
    list.run("edit.find-all-references", &[]);
    assert_ne!(list.run("symbol-results.refresh", &[]), CommandOutcome::Completed);
}
