//! Integration tests for the parts that a feature puts into the line of the reference hints, and for the box of one (REFHINT-034, REFHINT-041, REFHINT-070,
//! REFHINT-071), with a feature and a language service that the test plays.

use std::{cell::Cell, path::PathBuf, rc::Rc, sync::Arc};

use gpui::{AppContext as _, Context, IntoElement, Modifiers, ParentElement as _, Render, Window, div, point, px};
use rustide_commands::{Command, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::{DeclaredName, NavigationMember, NavigationOutline, NavigationType, StructureProvider, StructureRegion, fixtures::FakeStructureProvider};
use rustide_language::{Accessibility, CallingMethod, CompletionItemKind, fixtures::FakeLanguageService};
use rustide_text::{ByteOffset, LineIndex, TextSnapshot};
use rustide_user_interface::{CommandDispatcher, HintBox, HintPart, HintPartPlace, HintParts, RegistrationError, hint_parts_changed, register_hint_parts};
use serde_json::{Value, json};

use crate::{
    reference_hints::count_with,
    text_surface_shell::{SurfaceShell, surface_of},
};

/// The file with the hints.
const SHELF: &str = "class Shelf\n{\n    void Fill();\n    void Clear();\n}\n";

/// The command of the part that the feature adds.
const SHOW: CommandId = CommandId::new("sample.show-callers");

/// Knows the declarations of [`SHELF`], and which of them are members.
#[derive(Debug)]
struct ShelfProvider;

impl StructureProvider for ShelfProvider {
    fn regions(&self, snapshot: &TextSnapshot) -> Vec<StructureRegion> {
        FakeStructureProvider.regions(snapshot)
    }

    fn declared_names(&self, snapshot: &TextSnapshot) -> Vec<DeclaredName> {
        FakeStructureProvider.declared_names(snapshot)
    }

    fn navigation_outline(&self, snapshot: &TextSnapshot) -> Option<NavigationOutline> {
        let text = snapshot.to_text();
        let range_of = |part: &str| text.find(part).map(|start| ByteOffset::new(start)..ByteOffset::new(start + part.len()));
        let member = |name: &str| {
            Some(NavigationMember {
                signature: format!("{name}()"),
                name: name.to_owned(),
                kind: CompletionItemKind::Method,
                accessibility: Accessibility::Private,
                declaration: range_of(&format!("void {name}();"))?,
                name_range: range_of(name)?,
            })
        };
        let class = NavigationType {
            full_name: "Shelf".to_owned(),
            kind: CompletionItemKind::Class,
            accessibility: Accessibility::Internal,
            declaration: range_of("class Shelf")?.start..ByteOffset::new(text.len()),
            name: range_of("Shelf")?,
            members: ["Fill", "Clear"].into_iter().filter_map(member).collect(),
        };
        Some(NavigationOutline::new(vec![class], snapshot))
    }
}

/// What the box of the feature shows.
struct SampleView;

impl Render for SampleView {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div().child("the callers")
    }
}

/// The feature: a part with the number of callers behind the members that have some, and a box.
#[derive(Clone)]
struct SampleFeature {
    /// The project it is about.
    project: PathBuf,
    /// Whether it names the project.
    has_project: Rc<Cell<bool>>,
    /// How often it was told that its box has closed.
    closed: Rc<Cell<usize>>,
}

impl SampleFeature {
    /// Returns what it registers.
    fn parts(&self) -> HintParts {
        let (named, closed) = (self.clone(), Rc::clone(&self.closed));
        HintParts {
            caller_projects: Rc::new(move |_| if named.has_project.get() { Arc::from([named.project.clone()]) } else { Arc::default() }),
            parts_of: Rc::new(|declaration, _| {
                let part = HintPart {
                    id: "callers",
                    place: HintPartPlace::After,
                    icon: "test-passed",
                    text: Some(format!("{} in {}", declaration.callers.len(), declaration.type_name)),
                    tooltip: format!("Callers of {}", declaration.member_name),
                    command: SHOW,
                };
                if declaration.callers.is_empty() { Vec::new() } else { vec![part] }
            }),
            box_view: Rc::new(|_, _, app| {
                Some(HintBox { view: app.new(|_| SampleView).into(), height: Rc::new(|_| px(60.0)), key_down: Rc::new(|_, _, _| false) })
            }),
            box_closed: Rc::new(move |_| closed.set(closed.get() + 1)),
        }
    }
}

/// The main window with the file with the hints and the feature.
struct PartsShell {
    /// The window.
    shell: SurfaceShell,
    /// The language service, for which `Fill` has a caller.
    service: Arc<FakeLanguageService>,
    /// The feature.
    feature: SampleFeature,
}

impl PartsShell {
    /// Creates the window. The feature names its project if `has_project` says so.
    ///
    /// # Errors
    ///
    /// Returns why the window could not be set up or the file could not be opened.
    fn new(has_project: bool) -> Result<Self, String> {
        let mut shell = SurfaceShell::new("Start.txt", "nothing\n")?;
        let service = count_with(&shell.fixture, Arc::new(ShelfProvider));
        let project = PathBuf::from("Sample.Tests.csproj");
        let caller = CallingMethod { project_path: project.clone(), type_name: "Sample.ShelfTests".to_owned(), method_name: "Fills".to_owned() };
        service.call_name("Fill", vec![caller]);
        let feature = SampleFeature { project, has_project: Rc::new(Cell::new(has_project)), closed: Rc::default() };
        let parts = feature.parts();
        shell.fixture.context.update(|app| {
            register_hint_parts(app, parts).map_err(|error| error.to_string())?;
            let show = Rc::new(|_: &_, _: &mut _| Ok(()));
            CommandDispatcher::register(app, Command::new(SHOW, "Show Callers"), Some(show)).map_err(|error| error.to_string())
        })?;
        shell.fixture.open("Shelf.cs", SHELF)?;
        shell.fixture.wait_for_semantic_classifications();
        shell.surface = surface_of(&shell.fixture)?;
        shell.draw();
        Ok(Self { shell, service, feature })
    }

    /// Returns the parts of the hint above `line` as the state of the document has them.
    fn parts_above(&self, line: u64) -> Value {
        let hints = self.shell.fixture.state().get("referenceHints").and_then(Value::as_array).cloned().unwrap_or_default();
        hints.iter().find(|hint| hint.get("line") == Some(&json!(line))).and_then(|hint| hint.get("parts")).cloned().unwrap_or(Value::Null)
    }

    /// Opens the box at the hint above the line with the index `line`, and draws it.
    ///
    /// # Errors
    ///
    /// Returns why it did not open.
    fn open_box(&mut self, line: usize) -> Result<(), String> {
        let surface = self.shell.surface.clone();
        let opened = self.shell.fixture.context.update(|app| surface.open_hint_box(LineIndex::new(line), "callers", app));
        self.shell.draw();
        self.shell.draw();
        opened
    }

    /// Returns whether the box is drawn.
    fn is_box_drawn(&mut self) -> bool {
        self.shell.window.debug_bounds("hint-box").is_some()
    }
}

/// Covers REFHINT-034, REFHINT-041 and REFHINT-070: only a member with callers has the part.
#[test]
fn parts_when_a_feature_names_a_project_should_stand_beside_members_with_callers() {
    // Act
    let shell = PartsShell::new(true).expect("the window opens");

    // Assert
    let expected = json!([{ "id": "callers", "place": "after", "text": "1 in Shelf", "tooltip": "Callers of Fill", "command": SHOW.as_str() }]);
    assert_eq!(shell.parts_above(3), expected);
    assert_eq!(shell.parts_above(4), json!([]));
    let asked: Vec<String> = shell.service.caller_calls().into_iter().map(|(name, _)| name).collect();
    assert!(asked.contains(&"Fill".to_owned()) && !asked.contains(&"Shelf".to_owned()), "a type is not asked about: {asked:?}");
}

/// Covers REFHINT-034: nothing is asked while no project is named, and once one is, the members in view are asked about.
#[test]
fn hint_parts_changed_when_a_project_is_named_should_ask_for_the_callers() {
    // Arrange
    let mut shell = PartsShell::new(false).expect("the window opens");
    let before = shell.service.caller_calls().len();

    // Act
    shell.feature.has_project.set(true);
    shell.shell.fixture.context.update(hint_parts_changed);
    shell.shell.draw();

    // Assert
    assert_eq!(before, 0);
    assert!(shell.service.caller_calls().iter().all(|(_, projects)| *projects == [shell.feature.project.clone()]));
    assert_ne!(shell.parts_above(3), json!([]));
}

/// Covers REFHINT-071: the command and Esc close the box, and the feature is told once.
#[test]
fn close_hint_box_when_a_box_is_open_should_close_it_and_tell_the_feature() {
    // Arrange
    let mut shell = PartsShell::new(true).expect("the window opens");
    shell.open_box(2).expect("Fill has a hint");
    let was_drawn = shell.is_box_drawn();

    // Act
    shell.shell.window.simulate_keystrokes("escape");
    shell.shell.draw();

    // Assert
    assert!(was_drawn && !shell.is_box_drawn());
    assert_eq!(shell.feature.closed.get(), 1);
    let again = shell.shell.fixture.run("editor.close-hint-box", &[]);
    assert_ne!(again, CommandOutcome::Completed, "nothing is open any more");
}

/// Covers REFHINT-071: a box that an agent opens leaves the keyboard to the person who types, until they click into it. That of a person has it at once.
#[test]
fn open_hint_box_when_an_agent_opens_it_should_leave_the_keyboard_where_it_is() {
    for (origin, has_keyboard) in [(CommandOrigin::User, true), (CommandOrigin::Agent(None), false)] {
        // Arrange
        let mut shell = PartsShell::new(true).expect("the window opens");
        let surface = shell.shell.surface.clone();

        // Act
        let opened = shell
            .shell
            .fixture
            .context
            .update(|app| CommandDispatcher::run_for(app, origin, |opening_app| surface.open_hint_box(LineIndex::new(2), "callers", opening_app)));
        shell.shell.draw();
        shell.shell.draw();
        let was_drawn = shell.is_box_drawn();
        shell.shell.window.simulate_keystrokes("escape");
        shell.shell.draw();
        let is_closed_by_key = !shell.is_box_drawn();
        if let Some(place) = shell.shell.window.debug_bounds("hint-box") {
            shell.shell.window.simulate_click(place.center(), Modifiers::none());
            shell.shell.window.simulate_keystrokes("escape");
            shell.shell.draw();
        }

        // Assert
        assert_eq!((opened, was_drawn), (Ok(()), true), "{origin:?}");
        assert_eq!(is_closed_by_key, has_keyboard, "{origin:?}");
        assert!(!shell.is_box_drawn(), "{origin:?}: it has the keyboard after a click into it");
    }
}

/// Covers REFHINT-071: another press on the part leaves its box open, and one beside it closes it.
#[test]
fn simulate_click_when_the_part_is_pressed_again_should_leave_its_box_open() {
    // Arrange
    let mut shell = PartsShell::new(true).expect("the window opens");
    shell.open_box(2).expect("Fill has a hint");
    let part = shell.shell.window.debug_bounds("reference-hint-callers-3").expect("the part is drawn");
    let text = shell.shell.window.debug_bounds("editor-text-area").expect("the text is drawn");

    // Act
    shell.shell.window.simulate_click(part.center(), Modifiers::none());
    shell.shell.draw();
    let after_the_part = shell.is_box_drawn();
    shell.shell.window.simulate_click(point(text.center().x, text.bottom() - px(30.0)), Modifiers::none());
    shell.shell.draw();

    // Assert
    assert_eq!((after_the_part, shell.is_box_drawn()), (true, false));
}

/// Covers REFHINT-071: one box is open at a time, that of the references included.
#[test]
fn show_references_when_a_box_is_open_should_take_its_place() {
    // Arrange
    let mut shell = PartsShell::new(true).expect("the window opens");
    shell.open_box(2).expect("Fill has a hint");

    // Act
    let outcome = shell.shell.fixture.run("editor.show-references", &[("line", "3")]);
    shell.shell.draw();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(!shell.is_box_drawn());
    assert_eq!(shell.feature.closed.get(), 1);
}

/// Covers REFHINT-071.
#[test]
fn open_hint_box_when_no_hint_is_above_the_line_should_fail() {
    // Arrange
    let mut shell = PartsShell::new(true).expect("the window opens");

    // Act
    let result = shell.open_box(1);

    // Assert
    let message = result.expect_err("line 2 has no hint");
    assert!(message.contains("line 2"), "unexpected message: {message}");
}

/// Covers [`register_hint_parts`]: there is one box, so a second feature is refused.
#[test]
fn register_hint_parts_when_some_are_registered_should_fail() {
    // Arrange
    let shell = PartsShell::new(true).expect("the window opens");
    let parts = shell.feature.parts();

    // Act
    let second = shell.shell.fixture.context.update(|app| register_hint_parts(app, parts));

    // Assert
    assert_eq!(second, Err(RegistrationError::HintPartsTaken));
}
