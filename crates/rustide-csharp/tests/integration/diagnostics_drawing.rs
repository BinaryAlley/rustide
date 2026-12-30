//! Behavior tests for how errors, warnings and messages look in the text and what the box under the pointer says about them (DIAG-020 to DIAG-035 in
//! specs/editor/diagnostics.md), in a window, with a language host that the test plays.

use std::{ops::Range, slice, sync::Arc, time::Duration};

use gpui::{AppContext as _, Bounds, Hsla, Modifiers, PaddedBool32, ScaledPixels, VisualTestContext, point, px, size};
use rustide_commands::CommandOutcome;
use rustide_editor::TextMarks;
use rustide_text::ByteOffset;
use rustide_theme::{ThemeColor, ThemeColors};
use rustide_user_interface::{DockingService, MainWindow, Setting, SettingsRegistry, TextMarkKind, TextSurfaceHandle, to_color};
use serde_json::{Value, json};

use crate::diagnostics_shell::{Diagnostic, DiagnosticsShell, OTHER, SHOW_ERROR_SQUIGGLES, outcome_of, place_of, state_of};

/// Marks with which the tests find out where text is. Nothing else has their color.
static PROBE: TextMarkKind =
    TextMarkKind { id: "test.probe", order: 11, fill: probe_fill, border: None, scroll_bar: None, text: None, margin_icon: None, line_bar: None };

/// The setting that opens the box for the pointer (SYMINFO-030).
const SHOW_ON_HOVER: Setting<bool> = Setting { name: "editor.show-symbol-information-on-hover", default: true, description: "" };

/// The setting for how high the rows are (LINESPACE-001), as the settings hold it.
const LINE_SPACING: Setting<Value> = Setting { name: "editor.line-spacing", default: Value::Null, description: "" };

/// The debug selector of the box.
const BOX: &str = "symbol-information";

/// A file in which `Missing` is wrong.
const SAMPLE: &str = "class Use { Missing gone; }\n";

/// A picture: what it shows, the text, the diagnostics, and the lines that are expected below each line of the text.
type PictureCase = (&'static str, &'static str, Vec<Diagnostic>, &'static [&'static str]);

/// Returns the color of [`PROBE`].
fn probe_fill(_colors: &ThemeColors) -> ThemeColor {
    ThemeColor::rgb(0x11, 0x22, 0x33)
}

/// A wavy line on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Wave {
    /// Where it is.
    bounds: Bounds<ScaledPixels>,
    /// Its color.
    color: Hsla,
}

/// The main window with a C# file, and the language host that the test plays.
pub(crate) struct DrawnShell {
    /// The application and the host.
    pub(crate) diagnostics: DiagnosticsShell,
    /// The window.
    pub(crate) window: VisualTestContext,
}

impl DrawnShell {
    /// Opens a file with the text `text` in a window. The language host finds `found` in it.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    pub(crate) fn new(text: &str, found: &[Diagnostic]) -> Result<Self, String> {
        let mut shell = Self::waiting(text)?;
        shell.diagnostics.find(text, found)?;
        shell.draw();
        Ok(shell)
    }

    /// Opens a file with the text `text` in a window. The language host has not answered yet.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    pub(crate) fn waiting(text: &str) -> Result<Self, String> {
        let mut diagnostics = DiagnosticsShell::new(text)?;
        let (solution, documents) = (diagnostics.shell.solution.clone(), diagnostics.shell.documents.clone());
        let context = &mut diagnostics.shell.context;
        let docking = context.update(|app| app.new(|_| DockingService::new(0.25)));
        let (_, opened) = context.add_window_view(move |window, view_context| MainWindow::new(solution, docking, documents, window, view_context));
        opened.simulate_resize(size(px(1_600.0), px(1_000.0)));
        let mut window = opened.clone();
        window.update(|activated, _| activated.activate_window());
        let mut shell = Self { diagnostics, window };
        shell.diagnostics.show("Use.cs")?;
        shell.draw();
        Ok(shell)
    }

    /// Lets everything that waits happen, and draws.
    pub(crate) fn draw(&mut self) {
        self.window.run_until_parked();
        self.window.update(|drawn, _| drawn.refresh());
        self.window.run_until_parked();
    }

    /// Returns the wavy lines on the screen.
    fn waves(&mut self) -> Vec<Wave> {
        let underlines = self.window.update(|drawn, _| drawn.painted_underlines());
        let is_wavy = PaddedBool32::from(true);
        underlines.into_iter().filter(|line| line.wavy == is_wavy).map(|line| Wave { bounds: line.bounds, color: line.color }).collect()
    }

    /// Returns where the bytes `range` of the text are on the screen.
    ///
    /// # Panics
    ///
    /// Panics when they are not in view, which makes the test fail.
    #[expect(clippy::expect_used, reason = "text that is not in view must fail the test that needs its place")]
    fn place(&mut self, range: Range<usize>) -> Bounds<ScaledPixels> {
        let documents = self.diagnostics.shell.documents.clone();
        let surface = self.diagnostics.shell.context.read(|app| {
            let entry = documents.read(app).active()?;
            entry.text_surface(app).ok()?
        });
        let surface: TextSurfaceHandle = surface.expect("the document shows a text");
        self.window.update(|_, app| {
            let version = surface.text_snapshot(app).expect("the document has its text").version();
            let ranges = Arc::from([ByteOffset::new(range.start)..ByteOffset::new(range.end)]);
            surface.set_marks(&PROBE, Some(TextMarks::new(ranges, version).expect("one place is in order")), app);
        });
        self.draw();
        let wanted = to_color(ThemeColor::rgb(0x11, 0x22, 0x33));
        let quads = self.window.update(|drawn, _| drawn.painted_quads());
        let place = quads.iter().find(|quad| quad.background.as_solid() == Some(wanted)).map(|quad| quad.bounds).expect("the text is in view");
        self.window.update(|_, app| surface.set_marks(&PROBE, None, app));
        self.draw();
        place
    }

    /// Returns, for each line of `text`, which line is under each of its characters: `e` for one in the color of errors, `w` of warnings, `m` of messages, `.`
    /// for none, `2` for several, and `?` for another color.
    fn picture(&mut self, text: &str) -> Vec<String> {
        let mut picture = Vec::new();
        let mut line_start = 0;
        for line in text.split_inclusive('\n') {
            let characters = line.trim_end_matches('\n').char_indices();
            picture.push(characters.map(|(place, character)| self.line_under(line_start + place..line_start + place + character.len_utf8())).collect());
            line_start += line.len();
        }
        picture
    }

    /// Returns which line is under the character at the bytes `range`, as [`DrawnShell::picture`] shows it.
    fn line_under(&mut self, range: Range<usize>) -> char {
        let place = self.place(range);
        let covering: Vec<Wave> = self.waves().into_iter().filter(|wave| is_under(wave, place)).collect();
        match covering.as_slice() {
            [] => '.',
            [wave] => severity_of(wave.color),
            _ => '2',
        }
    }

    /// Moves the pointer to the middle of the character at `offset`, and rests it there until a box can open.
    fn rest_on(&mut self, offset: usize) {
        self.rest_behind(offset, 0.0);
    }

    /// Moves the pointer to `cells` cells behind the middle of the character at `offset`, and rests it there until a box can open.
    fn rest_behind(&mut self, offset: usize, cells: f32) {
        let place = self.place(offset..offset + 1);
        let scale = self.window.update(|drawn, _| drawn.scale_factor());
        let center = place.center() + point(place.size.width * cells, ScaledPixels::default());
        self.window.simulate_mouse_move(point(px(center.x.as_f32() / scale), px(center.y.as_f32() / scale)), None, Modifiers::none());
        self.draw();
        self.diagnostics.shell.context.executor().advance_clock(Duration::from_millis(100));
        self.draw();
    }

    /// Returns the box, as agents read it.
    fn shown_box(&self) -> Value {
        self.diagnostics.shell.active_state("symbolInformation")
    }

    /// Waits until the box is `expected`, and returns whether that happened.
    fn wait_for_box(&self, expected: &Value) -> bool {
        self.diagnostics.shell.wait_until(|_| self.shown_box() == *expected)
    }
}

/// Returns whether `wave` runs below the middle of the text at `place`, on its line.
fn is_under(wave: &Wave, place: Bounds<ScaledPixels>) -> bool {
    let (center, middle) = (place.center().x.as_f32(), wave.bounds.center().y.as_f32());
    let is_across = wave.bounds.left().as_f32() <= center && center <= wave.bounds.right().as_f32();
    is_across && place.center().y.as_f32() < middle && middle < place.bottom().as_f32() + place.size.height.as_f32() / 4.0
}

/// Returns the letter of the severity whose lines are in `color`.
fn severity_of(color: Hsla) -> char {
    // THEMEDARK-590 to THEMEDARK-592.
    let colors = [('e', ThemeColor::rgb(0xFB, 0x3E, 0x37)), ('w', ThemeColor::rgb(0x95, 0xDA, 0x7C)), ('m', ThemeColor::rgb(0x51, 0xB4, 0xFF))];
    colors.into_iter().find(|(_, known)| to_color(*known) == color).map_or('?', |(letter, _)| letter)
}

/// Returns the section of the box about `diagnostic`.
fn section_of(diagnostic: &Diagnostic) -> Value {
    json!({ "kind": "diagnostic", "text": format!("{}: {}", diagnostic.id, diagnostic.message) })
}

/// Returns the box about `diagnostics`, the smallest of which is at `place`, where there is no symbol.
fn box_without_symbol(place: &Range<usize>, diagnostics: &[Diagnostic]) -> Value {
    json!({ "start": place.start, "end": place.end, "kind": null, "sections": diagnostics.iter().map(section_of).collect::<Vec<_>>() })
}

/// Returns the answer of a language host that knows what is at the bytes `place` of an ASCII text.
fn described(place: &Range<usize>) -> Value {
    let parts = json!([{ "text": "class Missing", "classification": null }]);
    let sections = json!([{ "kind": "signature", "parts": parts }]);
    let description = json!({ "start": place.start, "end": place.end, "entryKind": "class", "accessibility": null, "sections": sections });
    json!({ "kind": "described", "description": description })
}

/// Covers DIAG-022 to DIAG-024, THEMEDARK-590, THEMEDARK-591 and THEMEDARK-592: which text has a line, and in which color.
#[test]
fn open_file_when_diagnostics_are_found_should_draw_a_wavy_line_under_each() {
    // Arrange
    let error = |place| Diagnostic::new("error", place);
    let warning = |place| Diagnostic::new("warning", place);
    let message = |place| Diagnostic::new("message", place);
    let cases: [PictureCase; 14] = [
        ("one of each severity", "one two six .\n", vec![error(0..3), warning(4..7), message(8..11)], &["eee.www.mmm.."]),
        ("over several lines", "Take(\n    1,  \n\n    2);\n", vec![error(0..22)], &["eeeee", "....ee..", "", "....ee."]),
        ("an error inside a warning", "abcdefgh\n", vec![warning(0..8), error(2..5)], &["wweeewww"]),
        ("a message under both", "abcdefgh\n", vec![message(0..8), warning(1..6), error(2..4)], &["mweewwmm"]),
        ("two errors over each other", "abcdefgh\n", vec![error(0..4), error(2..6)], &["eeeeee.."]),
        ("empty at the end of a line", "abc\nd\n", vec![error(3..3)], &["...", "."]),
        ("empty at the beginning of a line", "abc\ndef\n", vec![error(4..4)], &["...", "e.."]),
        ("empty inside a line", "abc\n", vec![error(1..1)], &[".e."]),
        ("empty at the end of the text", "abc", vec![error(3..3)], &["..."]),
        ("only white space", "ab  cd\n", vec![error(2..4)], &["..e..."]),
        ("only a line break", "ab\ncd\n", vec![error(2..3)], &["..", ".."]),
        ("empty behind a warning", "abc\n", vec![warning(0..3), error(3..3)], &["www"]),
        ("characters of several bytes", "é𝄞b\n", vec![error(2..6)], &[".e."]),
        ("none", "abc\n", Vec::new(), &["..."]),
    ];

    for (case, text, found, expected) in cases {
        // Act
        let mut shell = DrawnShell::new(text, &found).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));

        // Assert
        assert_eq!(shell.picture(text), expected, "case: {case}");
    }
}

/// Covers DIAG-023: an empty line has no character to be under, so its line is as wide as one.
#[test]
fn open_file_when_an_empty_line_has_a_diagnostic_should_draw_a_line_of_one_character() {
    // Arrange
    let text = "ab\n\ncd\n";

    // Act
    let mut shell = DrawnShell::new(text, &[Diagnostic::new("error", 3..3)]).expect("the file opens");

    // Assert
    let (above, below) = (shell.place(0..1), shell.place(4..5));
    let waves = shell.waves();
    let [wave] = waves.as_slice() else { panic!("there is not one line: {waves:?}") };
    let (width, character) = (wave.bounds.size.width.as_f32(), above.size.width.as_f32());
    assert!((width - character).abs() <= 2.0, "the line is {width} wide, a character {character}");
    assert!((wave.bounds.left().as_f32() - above.left().as_f32()).abs() <= 2.0, "the line is not at the beginning of its line");
    let middle = wave.bounds.center().y.as_f32();
    assert!(above.bottom().as_f32() < middle && middle < below.center().y.as_f32(), "the line is not on the empty line");
}

/// Covers DIAG-023: what is missing behind a word is shown in the cell behind it, one character wide.
#[test]
fn open_file_when_something_is_missing_behind_the_text_should_draw_a_line_of_one_character_there() {
    for (case, text) in [("another line follows", "abc\nd\n"), ("the end of the file", "abc")] {
        // Act
        let mut shell = DrawnShell::new(text, &[Diagnostic::new("error", 3..3)]).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));

        // Assert
        let last = shell.place(2..3);
        let waves = shell.waves();
        let [wave] = waves.as_slice() else { panic!("case: {case}: there is not one line: {waves:?}") };
        let (left, width) = (wave.bounds.left().as_f32(), wave.bounds.size.width.as_f32());
        assert!((left - last.right().as_f32()).abs() <= 2.0, "case: {case}: the line begins at {left}, the text ends at {:?}", last.right());
        assert!((width - last.size.width.as_f32()).abs() <= 2.0, "case: {case}: the line is {width} wide");
        assert!(last.center().y < wave.bounds.center().y && wave.bounds.top() < last.bottom(), "case: {case}: the line is on another line of the text");
    }
}

/// Covers DIAG-020: the line follows its text and grows with it in the frame of the edit, without an answer.
#[test]
fn insert_text_when_a_line_is_drawn_should_move_it_with_its_text() {
    // Arrange
    let mut shell = DrawnShell::new("one two\n", &[Diagnostic::new("error", 4..7)]).expect("the file opens");

    // Act
    shell.diagnostics.replace(&(5..5), "x");
    shell.diagnostics.replace(&(0..0), "y");
    shell.draw();

    // Assert
    assert_eq!(shell.picture("yone txwo\n"), [".....eeee"]);
}

/// Covers DIAG-025 and DIAG-042: a file with as many errors as an answer may have draws only those in view, wherever the view is.
#[test]
fn open_file_when_a_thousand_lines_have_errors_should_draw_only_those_in_view() {
    // Arrange
    let text = "wrong\n".repeat(1_000);
    let found: Vec<Diagnostic> = (0..1_000).map(|line| Diagnostic::new("error", line * 6..line * 6 + 5)).collect();
    let mut shell = DrawnShell::new(&text, &found).expect("the file opens");
    let row_count = shell.diagnostics.shell.active_state("visibleRowCount").as_u64().and_then(|count| usize::try_from(count).ok()).expect("rows are in view");
    let at_the_top = shell.waves().len();

    // Act
    shell.diagnostics.select(&(900 * 6..900 * 6));
    shell.draw();

    // Assert
    assert!((1..=row_count + 2).contains(&at_the_top), "{at_the_top} lines are drawn at the top, {row_count} rows are in view");
    let further_down = shell.waves().len();
    assert!((1..=row_count + 2).contains(&further_down), "{further_down} lines are drawn further down, {row_count} rows are in view");
    assert_eq!(shell.line_under(900 * 6..900 * 6 + 1), 'e');
}

/// Covers DIAG-035: the setting hides the lines and shows them again at once, without a new request.
#[test]
fn set_when_the_setting_of_the_lines_changes_should_hide_and_show_them_at_once() {
    // Arrange
    let mut shell = DrawnShell::new("one two\n", &[Diagnostic::new("error", 4..7)]).expect("the file opens");

    for (is_on, expected) in [(false, "......."), (true, "....eee")] {
        // Act
        shell.diagnostics.choose(&SHOW_ERROR_SQUIGGLES, is_on);
        shell.draw();

        // Assert
        assert_eq!(shell.picture("one two\n"), [expected], "the setting is {is_on}");
    }
    assert_eq!(shell.diagnostics.requests().len(), 1);
}

/// Covers DIAG-026 and DIAG-035: both panes of a split editor show the lines and follow the setting.
#[test]
fn split_when_a_line_is_drawn_should_draw_it_in_both_panes() {
    // Arrange
    let mut shell = DrawnShell::new("one two\n", &[Diagnostic::new("error", 4..7)]).expect("the file opens");
    let count_before = shell.waves().len();

    // Act
    let outcome = shell.diagnostics.shell.run("window.split-editor");
    shell.draw();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(count_before > 0, "the editor had no line");
    assert_eq!(shell.waves().len(), count_before * 2);
    shell.diagnostics.choose(&SHOW_ERROR_SQUIGGLES, false);
    shell.draw();
    assert_eq!(shell.waves(), []);
}

/// Covers DIAG-026 and DIAG-035: the editor inside a peek view shows the lines of its own document and follows the setting.
#[test]
fn peek_definition_when_the_file_has_an_error_should_draw_its_line_in_the_view() {
    // Arrange
    let mut shell = DrawnShell::new("class Use { Other other; }\n", &[]).expect("the file opens");
    let path = shell.diagnostics.shell.path_of("Other.cs");
    shell.diagnostics.select(&(13..13));
    shell.diagnostics.shell.run("edit.peek-definition");
    let asked = |drawn: &DrawnShell| drawn.diagnostics.host.received("symbolLocationRequest").last().cloned();
    assert!(shell.diagnostics.shell.wait_until(|_| asked(&shell).is_some()), "the definition was not asked for");
    let request = asked(&shell).expect("the definition was asked for");
    let location = json!({ "path": path, "startLine": 1, "startColumn": 7, "endLine": 1, "endColumn": 12, "code": [] });
    let outcome = json!({ "kind": "completed", "symbol": "Other", "locations": [location] });
    shell.diagnostics.host.respond("symbolLocationResponse", &request, &outcome).expect("the application reads");

    // Act
    let about_the_view = shell.diagnostics.request_about("Other.cs", 1).expect("the file in the view is asked about");
    shell.diagnostics.answer(&about_the_view, &outcome_of("class Other;\n", &[Diagnostic::new("error", 6..11)])).expect("the application reads");

    // Assert
    shell.diagnostics.shell.settle();
    shell.draw();
    let colors: Vec<char> = shell.waves().iter().map(|wave| severity_of(wave.color)).collect();
    assert_eq!(colors, ['e'], "the view does not have the one line");
    shell.diagnostics.choose(&SHOW_ERROR_SQUIGGLES, false);
    shell.draw();
    assert_eq!(shell.waves(), []);
}

/// Covers DIAG-022 and LINESPACE-003: the line stays directly under the text, whose place is the middle of the row, however high the row is.
#[test]
fn set_when_the_line_spacing_grows_should_keep_the_line_at_its_text() {
    // Arrange
    let mut shell = DrawnShell::new("one two\n", &[Diagnostic::new("error", 4..7)]).expect("the file opens");
    let single = shell.place(4..5);
    let distance = |waves: &[Wave], row: Bounds<ScaledPixels>| waves.first().map(|wave| wave.bounds.center().y.as_f32() - row.center().y.as_f32());
    let expected = distance(&shell.waves(), single).expect("the line is drawn");

    for spacing in ["1.15", "1.5", "2.0", "2.5", "3.0"] {
        // Act
        shell.diagnostics.shell.context.update(|app| SettingsRegistry::set(app, &LINE_SPACING, json!(spacing)));
        shell.draw();

        // Assert
        let row = shell.place(4..5);
        assert!(row.size.height > single.size.height, "the row is not higher at {spacing}");
        let found = distance(&shell.waves(), row).expect("the line is drawn");
        assert!((found - expected).abs() <= 1.0, "at {spacing} the line is {found} below the middle of the row, and {expected} at 1.0");
    }
}

/// Covers DIAG-012, DIAG-026 and SYNTAX-087: a peek view on a file that is open shows what its document is told, and the language host is asked once.
#[test]
fn peek_definition_when_the_document_has_the_file_open_should_draw_its_lines_and_ask_once() {
    // Arrange
    let text = "class Use { Use again; }\n";
    let mut shell = DrawnShell::new(text, &[Diagnostic::new("error", place_of(text, "again"))]).expect("the file opens");
    let counts = |drawn: &DrawnShell| (drawn.diagnostics.requests().len(), drawn.diagnostics.host.received("unnecessaryCodeRequest").len());
    let colors = |drawn: &mut DrawnShell| drawn.waves().iter().map(|wave| severity_of(wave.color)).collect::<Vec<char>>();

    // Act
    shell.diagnostics.peek_at(13, "Use.cs", 7..10).expect("the view opens");

    // Assert
    shell.draw();
    assert_eq!(counts(&shell), (1, 1), "the view asked again for the diagnostics or the unnecessary code");
    assert_eq!(colors(&mut shell), ['e', 'e'], "the document and the view do not have one line each");
    assert_eq!(shell.diagnostics.type_into_document("x"), CommandOutcome::Completed);
    let request = shell.diagnostics.request(2).expect("the edited text is asked about");
    let edited = "class Use { Uxse again; }\n";
    let found = [Diagnostic::new("message", place_of(edited, "Uxse"))];
    shell.diagnostics.answer(&request, &outcome_of(edited, &found)).expect("the application reads");
    shell.diagnostics.wait_for(&state_of(&found, true)).expect("the answer is taken");
    shell.diagnostics.shell.settle();
    shell.draw();
    assert_eq!(colors(&mut shell), ['m', 'm'], "the view does not follow the answer");
    assert_eq!(counts(&shell), (2, 2), "the edited text was asked about more than once");
}

/// Covers DIAG-011, DIAG-012 and DIAG-026: a document in a tab that is not shown is asked for while a peek view shows it, and no longer.
#[test]
fn peek_definition_when_the_file_is_open_in_a_hidden_tab_should_ask_for_that_document() {
    // Arrange
    let mut shell = DrawnShell::new("class Use { Other other; }\n", &[]).expect("the file opens");
    shell.diagnostics.show("Other.cs").expect("the other file opens");
    shell.draw();
    let first = shell.diagnostics.request_about("Other.cs", 1).expect("the other file is asked about");
    shell.diagnostics.answer(&first, &outcome_of(OTHER, &[])).expect("the application reads");
    shell.diagnostics.shell.settle();
    shell.diagnostics.show("Use.cs").expect("the file is shown again");
    shell.draw();
    shell.diagnostics.peek_at(13, "Other.cs", 7..12).expect("the view opens");
    assert_eq!(shell.diagnostics.requests_about("Other.cs").len(), 1, "the view asked again for what its document knows");

    // Act
    assert_eq!(shell.diagnostics.type_into_document("x"), CommandOutcome::Completed);

    // Assert
    let second = shell.diagnostics.request_about("Other.cs", 2).expect("the document in the view is asked about again");
    shell.diagnostics.answer(&second, &outcome_of(OTHER, &[Diagnostic::new("error", 6..11)])).expect("the application reads");
    shell.diagnostics.shell.settle();
    shell.draw();
    let colors: Vec<char> = shell.waves().iter().map(|wave| severity_of(wave.color)).collect();
    assert_eq!(colors, ['e'], "the view does not have the one line");
    assert_eq!(shell.diagnostics.shell.run("editor.peek-close"), CommandOutcome::Completed);
    let edited = shell.diagnostics.requests().len();
    assert_eq!(shell.diagnostics.type_into_document("x"), CommandOutcome::Completed);
    shell.diagnostics.request(edited + 1).expect("the edited document is asked about");
    shell.diagnostics.shell.settle();
    assert_eq!(shell.diagnostics.requests_about("Other.cs").len(), 2, "a document that nobody sees was asked for");
}

/// Covers DIAG-031: what is found while the pointer rests on its text already opens the box, also when the host has not said what the text means.
#[test]
fn answer_when_the_pointer_rests_there_already_should_open_the_box() {
    // Arrange
    let error = Diagnostic::new("error", place_of(SAMPLE, "Missing"));
    let cases = [("no symbol", Some(json!({ "kind": "described", "description": null }))), ("no answer about the symbol", None)];

    for (case, outcome) in cases {
        let mut shell = DrawnShell::new(SAMPLE, &[]).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        shell.diagnostics.host.describe(outcome);
        shell.rest_on(error.place.start + 2);
        let is_asked = shell.diagnostics.shell.wait_until(|_| !shell.diagnostics.host.received("describeSymbolRequest").is_empty());
        shell.diagnostics.shell.settle();
        assert!(is_asked && shell.shown_box().is_null(), "case: {case}: {}", shell.shown_box());
        shell.diagnostics.host.send(&json!({ "type": "languageKnowledgeChangedNotification", "body": {} })).expect("the application reads");
        let request = shell.diagnostics.request(2).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));

        // Act
        shell.diagnostics.answer(&request, &outcome_of(SAMPLE, slice::from_ref(&error))).expect("the application reads");

        // Assert
        assert!(shell.wait_for_box(&box_without_symbol(&error.place, slice::from_ref(&error))), "case: {case}: {}", shell.shown_box());
    }
}

/// Covers DIAG-031: what is found opens no box when the pointer has left its text.
#[test]
fn answer_when_the_pointer_has_left_should_open_no_box() {
    // Arrange
    let error = Diagnostic::new("error", place_of(SAMPLE, "Missing"));
    let mut shell = DrawnShell::new(SAMPLE, &[]).expect("the file opens");
    shell.diagnostics.host.describe(Some(json!({ "kind": "described", "description": null })));
    shell.rest_on(error.place.start + 2);
    shell.diagnostics.shell.settle();
    shell.rest_on(place_of(SAMPLE, "gone").start);
    shell.diagnostics.shell.settle();
    shell.diagnostics.host.send(&json!({ "type": "languageKnowledgeChangedNotification", "body": {} })).expect("the application reads");
    let request = shell.diagnostics.request(2).expect("the document is asked about again");

    // Act
    shell.diagnostics.answer(&request, &outcome_of(SAMPLE, slice::from_ref(&error))).expect("the application reads");

    // Assert
    shell.diagnostics.wait_for(&state_of(slice::from_ref(&error), true)).expect("the answer is taken");
    shell.diagnostics.shell.settle();
    assert_eq!(shell.shown_box(), Value::Null);
}

/// Covers DIAG-030 and SYMINFO-032: the box of a symbol tells what is wrong with it, behind what it is.
#[test]
fn pointer_move_when_a_wrong_name_is_a_symbol_should_tell_both_in_one_box() {
    // Arrange
    let error = Diagnostic::new("error", place_of(SAMPLE, "Missing"));
    let mut shell = DrawnShell::new(SAMPLE, slice::from_ref(&error)).expect("the file opens");
    shell.diagnostics.host.describe(Some(described(&error.place)));
    let signature = json!({ "kind": "signature", "text": "class Missing" });
    let expected = json!({ "start": error.place.start, "end": error.place.end, "kind": "class", "sections": [signature, section_of(&error)] });

    // Act
    shell.rest_on(error.place.start + 2);

    // Assert
    assert!(shell.wait_for_box(&expected), "{}", shell.shown_box());
    shell.draw();
    assert!(shell.window.debug_bounds(BOX).is_some(), "the box is not drawn");
}

/// Covers DIAG-031 and SYMINFO-004: what is wrong is told also where there is no symbol, and when the language host fails or says nothing at all.
#[test]
fn pointer_move_when_the_host_describes_no_symbol_should_tell_the_diagnostics_alone() {
    // Arrange
    let error = Diagnostic::new("error", place_of(SAMPLE, "Missing"));
    let cases = [
        ("no symbol", Some(json!({ "kind": "described", "description": null }))),
        ("a failure", Some(json!({ "kind": "failed", "message": "no description" }))),
        ("cancelled", Some(json!({ "kind": "cancelled" }))),
        ("no answer", None),
    ];

    for (case, outcome) in cases {
        let mut shell = DrawnShell::new(SAMPLE, slice::from_ref(&error)).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        shell.diagnostics.host.describe(outcome);

        // Act
        shell.rest_on(error.place.start + 2);

        // Assert
        let expected = box_without_symbol(&error.place, slice::from_ref(&error));
        assert!(shell.wait_for_box(&expected), "case: {case}: {}", shell.shown_box());
        shell.diagnostics.shell.settle();
        assert_eq!(shell.shown_box(), expected, "case: {case}: the box did not stay");
        shell.draw();
        assert!(shell.window.debug_bounds(BOX).is_some(), "case: {case}: the box is not drawn");
    }
}

/// Covers DIAG-031: the box does not wait for the symbol, whose part joins it when it comes.
#[test]
fn pointer_move_when_the_symbol_comes_later_should_put_it_before_the_diagnostics() {
    // Arrange
    let error = Diagnostic::new("error", place_of(SAMPLE, "Missing"));
    let mut shell = DrawnShell::new(SAMPLE, slice::from_ref(&error)).expect("the file opens");
    shell.rest_on(error.place.start + 2);
    assert!(shell.wait_for_box(&box_without_symbol(&error.place, slice::from_ref(&error))), "{}", shell.shown_box());
    let asked = shell.diagnostics.shell.wait_until(|_| !shell.diagnostics.host.received("describeSymbolRequest").is_empty());
    assert!(asked, "the symbol was not asked for");
    let request = shell.diagnostics.host.received("describeSymbolRequest").last().cloned().expect("the symbol was asked for");

    // Act
    shell.diagnostics.host.respond("describeSymbolResponse", &request, &described(&error.place)).expect("the application reads");

    // Assert
    let kinds = |drawn: &DrawnShell| {
        let sections = drawn.shown_box().get("sections").and_then(Value::as_array).cloned().unwrap_or_default();
        sections.iter().filter_map(|section| section.get("kind")?.as_str().map(str::to_owned)).collect::<Vec<_>>()
    };
    assert!(shell.diagnostics.shell.wait_until(|_| kinds(&shell) == ["signature", "diagnostic"]), "{}", shell.shown_box());
}

/// Covers DIAG-030, DIAG-031 and DIAG-033: the worst is told first, a long message is cut, at most ten are told, and the box is about the smallest place.
#[test]
fn pointer_move_when_many_diagnostics_are_at_one_place_should_tell_the_worst_ten() {
    // Arrange
    let name = place_of(SAMPLE, "Missing");
    let warnings = (0..12).map(|start| Diagnostic { message: format!("warning {start}"), ..Diagnostic::new("warning", start..name.end) });
    let warnings: Vec<Diagnostic> = warnings.collect();
    let error = Diagnostic { message: "m".repeat(1_001), ..Diagnostic::new("error", name.clone()) };
    let found: Vec<Diagnostic> = warnings.iter().cloned().chain([error.clone()]).collect();
    let mut shell = DrawnShell::new(SAMPLE, &found).expect("the file opens");
    let cut = Diagnostic { message: format!("{}…", "m".repeat(1_000)), ..error };
    let expected: Vec<Diagnostic> = [cut].into_iter().chain(warnings.into_iter().take(9)).collect();

    // Act
    shell.rest_on(name.start + 2);

    // Assert
    assert!(shell.wait_for_box(&box_without_symbol(&name, &expected)), "{}", shell.shown_box());
}

/// Covers DIAG-033: an empty place is reached in the cell that has its line, also behind the last character, and nowhere else.
#[test]
fn pointer_move_when_the_place_is_empty_should_tell_it_in_the_cell_with_the_line() {
    // Arrange
    let text = "int late = 1\nint more;\n";
    let error = Diagnostic::new("error", 12..12);
    let mut shell = DrawnShell::new(text, slice::from_ref(&error)).expect("the file opens");

    // Act
    shell.rest_behind(11, 1.0);

    // Assert
    assert!(shell.wait_for_box(&box_without_symbol(&error.place, slice::from_ref(&error))), "{}", shell.shown_box());
    for (beside, cells) in [("on the last character", 0.0), ("two cells behind it", 2.0)] {
        shell.rest_behind(11, cells);
        shell.diagnostics.shell.settle();
        assert_eq!(shell.shown_box(), Value::Null, "the box is there {beside} too");
    }
}

/// Covers DIAG-032 and SYMINFO-030: the option for the pointer switches this box off too, and the command opens it all the same.
#[test]
fn quick_info_when_the_box_for_the_pointer_is_off_should_open_it_at_the_caret() {
    // Arrange
    let error = Diagnostic::new("error", place_of(SAMPLE, "Missing"));
    let mut shell = DrawnShell::new(SAMPLE, slice::from_ref(&error)).expect("the file opens");
    shell.diagnostics.host.describe(Some(json!({ "kind": "described", "description": null })));
    shell.diagnostics.choose(&SHOW_ON_HOVER, false);
    shell.rest_on(error.place.start + 2);
    shell.diagnostics.shell.settle();
    assert_eq!(shell.shown_box(), Value::Null, "the pointer opened the box although it is off");
    shell.diagnostics.select(&(error.place.start + 2..error.place.start + 2));

    // Act
    let outcome = shell.diagnostics.shell.run("edit.quick-info");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(shell.wait_for_box(&box_without_symbol(&error.place, slice::from_ref(&error))), "{}", shell.shown_box());
}

/// Covers DIAG-035: without the lines the box still tells what is wrong.
#[test]
fn pointer_move_when_the_lines_are_off_should_tell_the_diagnostics_all_the_same() {
    // Arrange
    let error = Diagnostic::new("error", place_of(SAMPLE, "Missing"));
    let mut shell = DrawnShell::new(SAMPLE, slice::from_ref(&error)).expect("the file opens");
    shell.diagnostics.choose(&SHOW_ERROR_SQUIGGLES, false);

    // Act
    shell.rest_on(error.place.start + 2);

    // Assert
    assert!(shell.wait_for_box(&box_without_symbol(&error.place, slice::from_ref(&error))), "{}", shell.shown_box());
}

/// Covers DIAG-032: the box does not go on to tell what is no longer wrong.
#[test]
fn answer_when_the_box_tells_something_else_should_close_it() {
    // Arrange
    let error = Diagnostic::new("error", place_of(SAMPLE, "Missing"));
    let mut shell = DrawnShell::new(SAMPLE, slice::from_ref(&error)).expect("the file opens");
    shell.rest_on(error.place.start + 2);
    assert!(shell.wait_for_box(&box_without_symbol(&error.place, slice::from_ref(&error))), "{}", shell.shown_box());
    shell.diagnostics.host.send(&json!({ "type": "languageKnowledgeChangedNotification", "body": {} })).expect("the application reads");
    let request = shell.diagnostics.request(2).expect("the document is asked about again");

    // Act
    shell.diagnostics.answer(&request, &outcome_of(SAMPLE, &[])).expect("the application reads");

    // Assert
    shell.diagnostics.wait_for(&state_of(&[], true)).expect("the answer is taken");
    assert_eq!(shell.shown_box(), Value::Null);
}
