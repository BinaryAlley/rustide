//! Integration tests for the list of references that a reference hint opens (specs/editor/reference-hints.md, REFHINT-006 and REFHINT-050 to REFHINT-062), with
//! a language service that the test plays.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, point, px};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome, CommandParameter};
use rustide_editor_view::ComparisonWithFile;
use rustide_language::{
    CompletionItemKind, DescriptionPart, FoundReferences, ReferenceCount, ReferenceDefinition, ReferenceKind, ReferencePlace, ReferenceSearchStep,
    fixtures::FakeLanguageService,
};
use rustide_text::{ByteOffset, TextEncoding};
use rustide_theme::Theme;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, StateRegistry};
use rustide_workspace::TextFile;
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
        Self::with_uses_of_fill(ReferenceCount { count: 65, has_more: false })
    }

    /// Creates the window, in which the hint above `Fill` has the number `count`.
    ///
    /// # Errors
    ///
    /// Returns why the window could not be set up or a file could not be written or opened.
    fn with_uses_of_fill(count: ReferenceCount) -> Result<Self, String> {
        let mut shell = SurfaceShell::new("Start.txt", "nothing\n")?;
        let service = count_in(&shell.fixture);
        service.count_name("Fill", count);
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

    /// Returns the middle of the row with the number `row` of the open box, counted from 0.
    fn row_of_box(&mut self, row: u8) -> Result<Point<Pixels>, String> {
        let panel = self.shell.window.debug_bounds("reference-list").ok_or("the box is not drawn")?;
        let metrics = &Theme::dark().metrics;
        let down = metrics.reference_list_padding.get() + metrics.reference_list_row_height.get() * (f32::from(row) + 0.5);
        Ok(point(panel.center().x, panel.top() + px(1.0 + down)))
    }

    /// Clicks twice at `position` in the window.
    fn double_click(&mut self, position: Point<Pixels>) {
        for click_count in [1, 2] {
            let (button, modifiers) = (MouseButton::Left, Modifiers::none());
            self.shell.window.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
            self.shell.window.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
        }
        self.shell.draw();
    }

    /// Returns what the hint above `line` says.
    fn hint_text(&self, line: u64) -> Option<String> {
        let hints = self.shell.fixture.state().get("referenceHints").and_then(Value::as_array).cloned().unwrap_or_default();
        let hint = hints.into_iter().find(|hint| hint.get("line") == Some(&json!(line)))?;
        Some(hint.get("text")?.as_str()?.to_owned())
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
    assert_eq!(command.shortcut, Some("Alt+3"));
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

/// Covers REFHINT-006, REFHINT-058 and REFHINT-061: where there is no hint, its number is not known or nothing uses the declaration, nothing opens, and the
/// command says why.
#[test]
fn show_references_when_there_is_nothing_to_list_should_fail_and_open_nothing() {
    for line in ["4", "5", "2", "99", "0", "-1", "two", ""] {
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
    let caret = SHELF.find("Fill").unwrap_or_default().to_string();
    list.run("editor.set-selection", &[("anchor", &caret), ("head", &caret)]);

    // Act
    list.press("alt-3");

    // Assert
    assert_eq!(list.field("line"), json!(3));
}

/// Covers REFHINT-055: when the search finds none after all, the box says so.
#[test]
fn show_references_when_nothing_is_found_should_say_so() {
    // Arrange
    let mut list = ListShell::new().expect("the shell can be set up");

    // Act
    let shown = list.show("3");
    list.finish(0);

    // Assert
    assert_eq!(shown, Ok(()));
    let message = list.field("message").as_str().unwrap_or_default().to_owned();
    assert!(message.starts_with("No references to") && message.contains("Fill"), "{message}");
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

/// Covers REFHINT-006: a hint that says that nothing uses the declaration is no button. A click on it puts the caret into the line below it.
#[test]
fn click_when_nothing_uses_the_declaration_should_place_the_caret() {
    // Arrange
    let mut list = ListShell::new().expect("the shell can be set up");
    let hint = list.hint_above("void Clear");

    // Act
    list.click(hint);

    // Assert
    let line = SHELF.lines().position(|line| line.contains("Clear")).unwrap_or_default();
    let caret = usize::try_from(list.shell.fixture.selection().1).unwrap_or_default();
    assert_eq!(SHELF.get(..caret).map(|before| before.matches('\n').count()), Some(line));
    assert!(!list.is_open());
}

/// Covers REFHINT-063: a hint that is a button has a place for its tooltip, and the others have none.
#[test]
fn open_file_when_hints_are_drawn_should_have_tooltips_only_on_buttons() {
    // Arrange
    let mut list = ListShell::new().expect("the shell can be set up");

    // Act
    list.shell.draw();

    // Assert
    let drawn = ["editor-reference-hint-0", "editor-reference-hint-1", "editor-reference-hint-2", "editor-reference-hint-3"]
        .map(|selector| list.shell.window.debug_bounds(selector).is_some());
    assert_eq!(drawn, [true, true, false, false], "Shelf and Fill are used, Clear is not, and of Drop it is not known");
}

/// Covers REFHINT-006 and REFHINT-056: while the list is open, another click on its hint leaves it open, and the wheel over the text does nothing.
#[test]
fn click_and_wheel_when_the_list_is_open_should_leave_everything_as_it_is() {
    // Arrange
    let mut list = ListShell::new().expect("the shell can be set up");
    let hint = list.hint_above("void Fill");
    list.click(hint);
    let is_open = list.is_open();
    let hint_again = list.hint_above("void Fill");
    let first_line = list.shell.lines_in_view().0;

    // Act
    list.click(hint_again);
    let delta = ScrollDelta::Lines(point(0.0, -3.0));
    let below = hint + point(px(0.0), px(300.0));
    list.shell.window.simulate_event(ScrollEvent { position: below, delta, ..ScrollEvent::default() });
    list.shell.draw();

    // Assert
    assert_eq!((is_open, list.is_open(), list.shell.lines_in_view().0), (true, true, first_line));
    assert_eq!(list.service.reference_searches().len(), 1, "nothing was searched again");
}

/// Covers REFHINT-055: "99+ references" becomes the full number once the list has everything, and stays when it is closed.
#[test]
fn show_references_when_the_hint_knows_only_that_there_are_more_should_complete_its_number() {
    // Arrange
    let mut list = ListShell::with_uses_of_fill(ReferenceCount { count: 99, has_more: true }).expect("the shell can be set up");
    let before = list.hint_text(3);
    list.show("3").expect("the list opens");
    let places = (1..=150).map(|line| place("Orchard.App", &list.uses, (line, 5), ("Fill();", 0))).collect();
    list.tell(0, found_in(places));
    let while_searching = list.hint_text(3);

    // Act
    list.finish(0);
    let when_complete = list.hint_text(3);
    list.run("reference-list.close", &[]);

    // Assert
    let more = Some("99+ references".to_owned());
    let all = Some("150 references".to_owned());
    assert_eq!((before, while_searching, when_complete, list.hint_text(3)), (more.clone(), more, all.clone(), all));
}

/// Covers REFHINT-064: the list of the same member comes back with the same files folded and the same row chosen, also after the member has moved.
#[test]
fn show_references_when_the_list_was_open_before_should_have_it_as_it_was_left() {
    for should_fold in [true, false] {
        // Arrange
        let mut list = ListShell::with_list().expect("the list opens");
        if should_fold {
            list.run("symbol-results.collapse-all", &[]);
        } else {
            list.run("symbol-results.select", &[("row", "3")]);
        }
        let chosen = list.field("selectedRow");
        list.run("reference-list.close", &[]);
        list.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
        list.run("editor.insert-text", &[("text", "// one line more\n")]);
        list.shell.fixture.wait_for_structure();

        // Act
        list.show("4").expect("the list opens");
        list.tell(1, list.found());
        list.finish(1);

        // Assert
        assert_eq!(list.groups("reference-list"), [(list.uses_id(), 3, should_fold)], "folded: {should_fold}");
        assert_eq!((chosen == Value::Null, list.field("selectedRow")), (should_fold, chosen), "folded: {should_fold}");
    }
}

/// Covers REFHINT-056: a list that an agent opens leaves the keyboard to the person who types, and one that a person opens takes it.
#[test]
fn show_references_when_an_agent_opens_it_should_leave_the_keyboard_in_the_text() {
    let agent = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));
    for (origin, expected) in [(agent, format!("x{SHELF}")), (CommandOrigin::User, SHELF.to_owned())] {
        // Arrange
        let mut list = ListShell::new().expect("the shell can be set up");
        list.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
        let folder = list.uses.with_file_name("");
        list.shell.fixture.context.update(|app| AgentFolders::give(app, AgentConnectionId::new(1), vec![FolderPlace::new(&folder).follow()]));

        // Act
        let named = CommandArguments::default().with("line", "3");
        let open = |app: &mut App| CommandDispatcher::run(CommandId::new("editor.show-references"), &named, app);
        list.shell.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, open));
        list.shell.draw();
        let is_open = list.is_open();
        list.press("x");

        // Assert
        assert!(is_open, "{origin:?}");
        assert_eq!(list.shell.fixture.text(), expected, "{origin:?}");
    }
}

/// Covers REFHINT-057: a double click on a place goes there and closes the box, and one click only chooses the row.
#[test]
fn double_click_when_it_is_on_a_place_should_go_there() {
    // Arrange
    let mut list = ListShell::with_list().expect("the list opens");
    let first_place = list.row_of_box(1).expect("the box is drawn");

    // Act
    list.click(first_place);
    let after_one = (list.is_open(), list.field("selectedRow") == Value::Null);
    list.double_click(first_place);

    // Assert
    assert_eq!(after_one, (true, false));
    assert_eq!((list.is_open(), list.shell.fixture.active_path()), (false, Some(list.uses_id())));
    let first_use = USES.find("Fill").and_then(|offset| u64::try_from(offset).ok());
    assert_eq!(Some(list.shell.fixture.selection().1), first_use);
}

/// Covers REFHINT-059: the list opens in either pane of a split editor, for a document in a window of its own and beside the text of a comparison.
#[test]
fn show_references_when_the_text_is_shown_in_another_way_should_open_the_list() {
    for way in ["upper pane", "lower pane", "floating", "comparison"] {
        // Arrange
        let mut list = ListShell::new().expect("the shell can be set up");
        match way {
            "upper pane" => {
                list.run("window.split-editor", &[]);
            }
            "lower pane" => {
                list.run("window.split-editor", &[]);
                list.run("window.next-split-pane", &[]);
            }
            "floating" => {
                list.run("window.float-document", &[]);
            }
            _ => {
                let file = list.shell.fixture.file("Compared.cs", SHELF).expect("the file can be written");
                let earlier_text = TextFile { text: SHELF.replace("Drop", "Lift"), encoding: TextEncoding::Utf8, line_ending: None }.into();
                let versions = ("a1b2c3d4".into(), "Working tree".into());
                let compared = ComparisonWithFile { earlier_path: file.clone(), file, earlier_version: versions.0, earlier_text, version: versions.1 };
                list.shell.fixture.context.update(|app| compared.open(app)).expect("the comparison opens");
                list.shell.fixture.wait_for_structure();
                list.shell.fixture.wait_for_semantic_classifications();
                list.shell.draw();
            }
        }

        // Act
        let shown = list.show("3");
        list.tell(0, list.found());

        // Assert
        assert_eq!((shown, list.field("line")), (Ok(()), json!(3)), "{way}");
        assert_eq!(list.groups("reference-list"), [(list.uses_id(), 3, false)], "{way}");
        if way != "floating" {
            assert!(list.shell.window.debug_bounds("reference-list").is_some(), "{way}");
        }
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
    let lowest = list.field("selectedRow");
    list.press("left");
    let of_heading = list.state("reference-list").pointer("/groups/0/isSelected").cloned();
    let is_open_still = list.is_open();
    list.press("end");
    list.press("enter");

    // Assert
    assert_eq!((folded, unfolded), (Some(true), Some(false)));
    assert_ne!(lowest, Value::Null, "the last row is a place");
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

/// Covers REFHINT-052: when the results of five windows are kept, the list stays in its box with what it has, and the command says why.
#[test]
fn move_to_window_when_five_windows_are_kept_should_leave_the_list_open() {
    // Arrange
    let mut list = ListShell::new().expect("the shell can be set up");
    let mut outcomes = Vec::new();

    // Act
    for index in 0..6 {
        list.show("3").expect("the list opens");
        list.tell(index, list.found());
        list.finish(index);
        outcomes.push(list.run("reference-list.move-to-window", &[]));
    }

    // Assert
    let refused = outcomes.pop();
    assert_eq!(outcomes, vec![CommandOutcome::Completed; 5]);
    assert!(matches!(refused, Some(CommandOutcome::Failed { .. })), "{refused:?}");
    assert_eq!((list.is_open(), list.groups("reference-list")), (true, vec![(list.uses_id(), 3, false)]));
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
