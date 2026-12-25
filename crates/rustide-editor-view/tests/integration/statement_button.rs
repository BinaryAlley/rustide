//! Integration tests for the button left of the statement under the pointer as a feature puts it there with [`StatementButton`] (DEBUGRUN-122).

use std::{
    cell::{Cell, RefCell},
    ops::Range,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use gpui::{Bounds, Modifiers, MouseButton, Pixels, Point};
use rustide_editor::{StructureProvider, StructureRegion, fixtures::FakeStructureProvider};
use rustide_text::{ByteOffset, TextSnapshot};
use rustide_user_interface::{RegistrationError, StatementButton, register_statement_button};

use crate::text_surface_shell::{SurfaceShell, line_range, place_of, surface_of};

/// The file of the tests, in which a statement begins on the lines 1, 3, 4 and 5, on the last of them behind an indentation.
const TEXT: &str = "one;\ntwo\n    three;\n{\n        five();\n";

/// The debug selector of the button.
const BUTTON: &str = "editor-statement-button";

/// Finds what [`FakeStructureProvider`] finds, and counts how often it is asked for the places at which a program can pause.
#[derive(Debug, Default)]
struct CountingProvider {
    /// How often it was asked.
    count: AtomicUsize,
}

impl StructureProvider for CountingProvider {
    fn regions(&self, snapshot: &TextSnapshot) -> Vec<StructureRegion> {
        FakeStructureProvider.regions(snapshot)
    }

    fn knows_pause_places(&self) -> bool {
        true
    }

    fn pause_places(&self, snapshot: &TextSnapshot) -> Option<Vec<Range<ByteOffset>>> {
        self.count.fetch_add(1, Ordering::SeqCst);
        FakeStructureProvider.pause_places(snapshot)
    }
}

/// The editor with a registered button.
struct ButtonShell {
    /// The editor.
    shell: SurfaceShell,
    /// The file with [`TEXT`].
    path: PathBuf,
    /// Whether the button is to be there.
    is_shown: Rc<Cell<bool>>,
    /// The clicks of the button: the file and the line of each.
    clicks: Rc<RefCell<Vec<(PathBuf, u32)>>>,
    /// What finds the statements.
    provider: Arc<CountingProvider>,
}

impl ButtonShell {
    /// Opens the file with [`TEXT`], whose language knows where a program can pause, with a button that is to be there.
    fn new() -> Result<Self, String> {
        let mut shell = SurfaceShell::new("first.txt", "nothing")?;
        let (is_shown, clicks) = (Rc::new(Cell::new(true)), Rc::<RefCell<Vec<(PathBuf, u32)>>>::default());
        let registered = button(&is_shown, &clicks);
        shell.fixture.context.update(|app| register_statement_button(app, registered)).map_err(|error| error.to_string())?;
        let provider = Arc::new(CountingProvider::default());
        let known: Arc<dyn StructureProvider> = Arc::<CountingProvider>::clone(&provider);
        shell.fixture.register_structure_provider(|path| path.extension().is_some_and(|extension| extension == "shop"), known);
        let path = shell.fixture.open("Cart.shop", TEXT)?;
        shell.surface = surface_of(&shell.fixture)?;
        shell.draw();
        Ok(Self { shell, path, is_shown, clicks, provider })
    }

    /// Returns where the first character of what `line` of `text` says is in the window.
    fn place(&mut self, text: &str, line: usize) -> Point<Pixels> {
        let range = line_range(text, line);
        let indentation = text.get(range.clone()).map_or(0, |said| said.len().saturating_sub(said.trim_start().len()));
        let start = range.start.saturating_add(indentation);
        place_of(&mut self.shell, start..start.saturating_add(1))
    }

    /// Moves the pointer to `position` with `pressed` held, and returns where the button is then, if it is there.
    fn point(&mut self, position: Point<Pixels>, pressed: Option<MouseButton>) -> Option<Bounds<Pixels>> {
        self.shell.window.simulate_mouse_move(position, pressed, Modifiers::none());
        self.shell.draw();
        self.shell.window.debug_bounds(BUTTON)
    }
}

/// Returns a button that is there while `is_shown` says so, and notes its clicks in `clicks`.
fn button(is_shown: &Rc<Cell<bool>>, clicks: &Rc<RefCell<Vec<(PathBuf, u32)>>>) -> StatementButton {
    let (asked, noted) = (Rc::clone(is_shown), Rc::clone(clicks));
    StatementButton {
        icon: "show-next-statement",
        tooltip: "Go there",
        is_shown: Rc::new(move |_| asked.get()),
        press: Rc::new(move |path, line, _| noted.borrow_mut().push((path.to_path_buf(), line))),
    }
}

/// Covers DEBUGRUN-122: the button stands directly left of the statement of the line under the pointer, in its row, and nowhere on a line without one.
#[test]
fn button_when_the_pointer_is_on_a_line_should_stand_left_of_its_statement() {
    // Arrange
    let mut shell = ButtonShell::new().expect("the shell can be set up");
    let before = shell.shell.window.debug_bounds(BUTTON);

    for (line, has_statement) in [(1, true), (2, false), (3, true), (4, true), (5, true)] {
        // Act
        let position = shell.place(TEXT, line);
        let shown = shell.point(position, None);

        // Assert
        assert_eq!(shown.is_some(), has_statement, "line {line}");
        if let Some(bounds) = shown {
            assert!(bounds.right() <= position.x && position.x - bounds.right() < bounds.size.width, "line {line}: {bounds:?} is left of {position:?}");
            assert!(bounds.top() < position.y && position.y < bounds.bottom(), "line {line}: {bounds:?} is in the row of {position:?}");
        }
    }
    assert_eq!(before, None);
}

/// Covers DEBUGRUN-122: a click tells the file and the line, and leaves the caret and the selection alone.
#[test]
fn button_when_it_is_clicked_should_tell_the_line_and_move_no_caret() {
    // Arrange
    let mut shell = ButtonShell::new().expect("the shell can be set up");
    let caret = shell.shell.fixture.state().get("caret").cloned();

    for line in [5, 1] {
        // Act
        let position = shell.place(TEXT, line);
        let on_the_button = shell.point(position, None).map_or_default(|bounds| bounds.center());
        let is_still_there = shell.point(on_the_button, None).is_some();
        shell.shell.window.simulate_click(on_the_button, Modifiers::none());
        shell.shell.draw();

        // Assert
        assert!(is_still_there, "line {line}: the way to the button takes it away");
        assert_eq!(shell.clicks.borrow_mut().pop(), Some((shell.path.clone(), u32::try_from(line).expect("the file is short"))));
        assert_eq!(shell.shell.fixture.state().get("caret").cloned(), caret, "line {line}");
    }
}

/// Covers DEBUGRUN-122: the button goes while a mouse button is held, when the pointer leaves the text, and when it is not to be there any more, and comes back
/// without a movement when it is to be there again.
#[test]
fn button_when_it_is_not_to_be_there_should_go() {
    // Arrange
    let mut shell = ButtonShell::new().expect("the shell can be set up");
    let position = shell.place(TEXT, 5);

    // Act
    let first = shell.point(position, None).is_some();
    let held = shell.point(position, Some(MouseButton::Left)).is_some();
    let released = shell.point(position, None).is_some();
    let outside = shell.point(Point::default(), None).is_some();
    let again = shell.point(position, None).is_some();
    shell.is_shown.set(false);
    shell.shell.draw();
    let switched_off = shell.shell.window.debug_bounds(BUTTON).is_some();
    shell.is_shown.set(true);
    shell.shell.draw();
    let switched_on = shell.shell.window.debug_bounds(BUTTON).is_some();

    // Assert
    assert_eq!((first, held, released, outside, again), (true, false, true, false, true));
    assert_eq!((switched_off, switched_on), (false, true));
}

/// Covers DEBUGRUN-122: where the statements are is worked out once for each version of the text, whatever the pointer does, and never while the button is not
/// to be there.
#[test]
fn button_when_the_pointer_moves_should_look_for_the_statements_once_for_each_text() {
    // Arrange
    let mut shell = ButtonShell::new().expect("the shell can be set up");
    shell.is_shown.set(false);
    let places: Vec<Point<Pixels>> = [1, 2, 3, 4, 5].map(|line| shell.place(TEXT, line)).to_vec();
    let count = |asked: &ButtonShell| asked.provider.count.load(Ordering::SeqCst);

    // Act
    for position in &places {
        shell.point(*position, None);
    }
    let while_off = count(&shell);
    shell.is_shown.set(true);
    for position in &places {
        shell.point(*position, None);
    }
    let while_on = count(&shell);
    shell.shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    shell.shell.run("editor.insert-text", &[("text", "\n")]);
    let moved = places.get(4).copied().and_then(|position| shell.point(position, None));
    let after_the_edit = count(&shell);

    // Assert
    assert_eq!((while_off, while_on, after_the_edit), (0, 1, 2));
    assert!(moved.is_some(), "the line with the brace is under the pointer now");
}

/// Covers DEBUGRUN-122: a file whose language does not say where a program can pause has no button.
#[test]
fn button_when_the_language_knows_no_pause_places_should_not_be_there() {
    // Arrange
    let mut shell = ButtonShell::new().expect("the shell can be set up");
    let position = shell.place(TEXT, 3);
    let in_known_language = shell.point(position, None).is_some();

    // Act
    shell.shell.fixture.open("notes.txt", TEXT).expect("the file can be opened");
    let in_another = shell.point(position, None).is_some();

    // Assert
    assert_eq!((in_known_language, in_another), (true, false));
}

/// Covers [`register_statement_button`]: there is room for one button, so a second feature is refused.
#[test]
fn register_statement_button_when_one_is_registered_should_fail() {
    // Arrange
    let shell = ButtonShell::new().expect("the shell can be set up");

    // Act
    let second = shell.shell.fixture.context.update(|app| register_statement_button(app, button(&shell.is_shown, &shell.clicks)));

    // Assert
    assert!(matches!(second, Err(RegistrationError::StatementButtonTaken)), "{second:?}");
}
