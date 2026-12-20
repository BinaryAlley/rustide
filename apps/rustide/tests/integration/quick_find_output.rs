//! Integration tests for Quick Find in the Output window (QUICKFIND-031, QUICKFIND-036, OUTPUT-034). What the tests had to settle:
//!
//! - The parts of the box have the same debug selectors there as in the editor.
//! - The entry of the output in `quick-find.boxes` has no `path`, and every other field that the entry of a document has.

use std::error::Error;

use gpui::{Hsla, Pixels, Point, Quad, Rgba, point, px};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{CommandDispatcher, OutputService, StatusMessage, to_color};
use rustide_workspace::{OutputEntry, OutputText};
use serde_json::{Value, json};

use crate::edit_shell::{EditShell, Place};

/// The lines of the output: a paragraph of three lines and one of a single line. `cart` is in the first, the second and the last one.
const LINES: [&str; 5] = ["a cart one", "cart two", "box", "", "my cart"];

/// The text of the document.
const SHOP: &str = "cart\nbox cart\n";

/// Lines of which the first three are a paragraph with a match in the first and in the third one.
const PARAGRAPH: [&str; 5] = ["cart one", "box", "cart two", "", "box"];

/// The whole box.
const BOX: &str = "quick-find-box";

/// The area of the text of the output.
const OUTPUT_AREA: &str = "output-text";

/// The search box of Solution Explorer.
const EXPLORER_SEARCH_BOX: &str = "solution-explorer-search-box";

/// The box for the new text.
const NEW_TEXT: &str = "quick-find-new-text";

/// The color of the border of a search text that finds nothing (THEMEDARK-327).
const RED: ThemeColor = ThemeColor::rgb(0xFF, 0x99, 0xA4);

/// What the status bar says before a step that may change it.
const UNTOUCHED: &str = "untouched";

/// The workbench with the document `Shop.txt` and the output "Example", whose window has the focus.
struct OutputShell {
    /// The workbench with its window.
    shell: EditShell,
    /// The output "Example".
    output: OutputText,
}

/// Returns the entry of an output for the line `text`.
fn line(text: &str) -> OutputEntry {
    OutputEntry { text: text.to_owned(), project_number: None, message: None }
}

impl OutputShell {
    /// Opens the document and writes `lines` to the output. The view is at its end, so it follows.
    fn new(lines: &[&str]) -> Result<Self, Box<dyn Error>> {
        let shell = EditShell::new()?;
        shell.open("Shop.txt", SHOP)?;
        let output = shell.context.update(|app| OutputService::register(app, "Example"))?;
        output.append(lines.iter().map(|text| line(text)));
        shell.settle();
        shell.run("view.output", &[]);
        shell.settle();
        Ok(Self { shell, output })
    }

    /// Opens the box over [`LINES`] with Ctrl+F and puts `text` into it.
    fn with_box(text: &str) -> Result<Self, Box<dyn Error>> {
        let mut shell = Self::new(&LINES)?;
        shell.press("ctrl-f");
        shell.choose("text", text);
        Ok(shell)
    }

    /// Presses `keys`, each to its end.
    fn press(&mut self, keys: &str) {
        for key in keys.split(' ') {
            self.shell.press(key);
            self.shell.settle();
        }
    }

    /// Types `text` where the focus is.
    fn type_text(&mut self, text: &str) {
        self.shell.window.simulate_input(text);
        self.shell.settle();
    }

    /// Gives the choice `choice` of the box the value `value`, and returns what the command says.
    fn choose(&self, choice: &str, value: &str) -> CommandOutcome {
        let outcome = self.shell.run("quick-find.set-choice", &[("choice", choice), ("value", value)]);
        self.shell.settle();
        outcome
    }

    /// Returns the entry of the output `name` in the state of the boxes, or null when it has none.
    fn entry(&self, name: &str) -> Value {
        let boxes = self.shell.state("quick-find.boxes");
        boxes.as_array().into_iter().flatten().find(|entry| entry.get("output") == Some(&json!(name))).cloned().unwrap_or_default()
    }

    /// Returns the fields `fields` of the entry of the output "Example".
    fn shown<const COUNT: usize>(&self, fields: [&str; COUNT]) -> [Value; COUNT] {
        let entry = self.entry("Example");
        fields.map(|field| entry.get(field).cloned().unwrap_or_default())
    }

    /// Returns whether the box of the document is open.
    fn is_document_box_open(&self) -> bool {
        let boxes = self.shell.state("quick-find.boxes");
        boxes.as_array().into_iter().flatten().any(|entry| entry.get("path").is_some_and(Value::is_string) && entry.get("isOpen") == Some(&json!(true)))
    }

    /// Returns the field `name` of the state of the output.
    fn output_field(&self, name: &str) -> Value {
        self.shell.state("output.text").get(name).cloned().unwrap_or_default()
    }

    /// Returns the line and the character of the caret in the output, and the selected text there, or an empty text.
    fn at(&self) -> (Value, Value, String) {
        let caret = self.output_field("caret");
        let end = |name: &str| caret.get(name).cloned().unwrap_or_default();
        self.shell.copy_to_clipboard("");
        self.shell.run("output.copy", &[]);
        self.shell.settle();
        (end("line"), end("character"), self.shell.clipboard().unwrap_or_default())
    }

    /// Returns the same as [`Self::at`] without a command, which would end an incremental search (QUICKFIND-037): the selected text is taken from the lines of
    /// the output.
    fn at_without_a_command(&self) -> (Value, Value, String) {
        let caret = self.output_field("caret");
        let end = |name: &str| caret.get(name).cloned().unwrap_or_default();
        let selected = self.shell.context.update(|app| {
            let (lines, reading) = OutputService::global(app).read(app).chosen_text();
            let (start, stop) = reading.selection(&lines)?;
            let line = lines.line(start.line).filter(|_| start.line == stop.line)?;
            line.text.get(start.offset..stop.offset).map(str::to_owned)
        });
        (end("line"), end("character"), selected.unwrap_or_default())
    }

    /// Returns what is painted behind the first letter of the line `index`, the last thing painted there first.
    fn colors_behind(&mut self, index: usize) -> Vec<Hsla> {
        let name: &'static str = Box::leak(format!("output-line-text-{index}").into_boxed_str());
        let Some(bounds) = self.shell.window.debug_bounds(name) else { return Vec::new() };
        let place: Point<Pixels> = point(bounds.left() + px(2.0), bounds.center().y);
        let (quads, scale): (Vec<Quad>, f32) = self.shell.window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
        let is_there = |quad: &&Quad| quad.bounds.contains(&place.scale(scale)) && quad.content_mask.bounds.contains(&place.scale(scale));
        quads.iter().rev().filter(is_there).filter_map(|quad| quad.background.as_solid()).collect()
    }

    /// Returns what is selected in the document, from its anchor to its head.
    fn document_selection(&self) -> [Value; 2] {
        let editor = self.shell.editor();
        ["/selection/anchor", "/selection/head"].map(|end| editor.pointer(end).cloned().unwrap_or_default())
    }
}

/// What is to be seen behind the letters of the output [`PARAGRAPH`] while the paragraph is searched and its first match is selected.
struct Surfaces {
    /// The mark of the selected match.
    selected: Rgba,
    /// The mark of the other match.
    other: Rgba,
    /// The block that is searched, where it has no match.
    block: Rgba,
    /// The background of the output.
    background: Rgba,
}

impl Surfaces {
    /// Searches the paragraph, goes to its first match, and reads the colors.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up, or that the first match is not selected then.
    fn read() -> Result<Self, Box<dyn Error>> {
        let mut shell = OutputShell::new(&PARAGRAPH)?;
        shell.press("ctrl-home ctrl-f");
        shell.choose("text", "cart");
        shell.choose("place", "current-block");
        shell.press("enter");
        let shown = shell.shown(["place", "selectedMatch", "matchCount"]);
        if shown != [json!("current-block"), json!(1), json!(2)] {
            return Err(format!("the first match of the paragraph is not selected: {shown:?}").into());
        }
        let [selected, block, other, background] = [0, 1, 2, 4].map(|index| seen_color(&shell.colors_behind(index)));
        Ok(Self { selected, other, block, background })
    }
}

/// Returns the color to be seen where `painted` lie on one another, the uppermost first.
fn seen_color(painted: &[Hsla]) -> Rgba {
    let black = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    painted.iter().rev().fold(black, |below, color| {
        let above = Rgba::from(*color);
        let mixed = |upper: f32, lower: f32| upper.mul_add(above.a, lower * (1.0 - above.a));
        Rgba { r: mixed(above.r, below.r), g: mixed(above.g, below.g), b: mixed(above.b, below.b), a: 1.0 }
    })
}

/// Returns the contrast of `first` to `second`, from 1 to 21, as the guidelines for web pages (WCAG 2) work it out.
fn contrast(first: Rgba, second: Rgba) -> f32 {
    let linear = |share: f32| if share <= 0.040_45 { share / 12.92 } else { ((share + 0.055) / 1.055).powf(2.4) };
    let luminance = |color: Rgba| 0.2126_f32.mul_add(linear(color.r), 0.7152_f32.mul_add(linear(color.g), 0.0722 * linear(color.b)));
    let (lighter, darker) = (luminance(first).max(luminance(second)), luminance(first).min(luminance(second)));
    (lighter + 0.05) / (darker + 0.05)
}

/// Returns how far the channel apart is in which `first` and `second` differ most, from 0 to 1.
fn distance(first: Rgba, second: Rgba) -> f32 {
    [first.r - second.r, first.g - second.g, first.b - second.b].into_iter().map(f32::abs).fold(0.0, f32::max)
}

/// Covers QUICKFIND-031, QUICKFIND-036 and OUTPUT-034: Ctrl+F in the window opens the box in the upper right corner of the output, with the controls that it
/// has over an editor, and not over the document. What is typed goes into it.
#[test]
fn ctrl_f_when_the_output_has_the_focus_should_open_the_box_over_it() {
    // Arrange
    let mut shell = OutputShell::new(&LINES).expect("the workbench opens");
    let before = shell.entry("Example");

    // Act
    shell.press("ctrl-f");

    // Assert
    assert_eq!((before.get("isOpen"), before.get("path")), (Some(&json!(false)), None));
    assert_eq!(shell.shown(["isOpen", "place", "isReplaceShown"]), [json!(true), json!("current-window"), json!(false)]);
    assert!(!shell.is_document_box_open());
    let [drawn, area] = [BOX, OUTPUT_AREA].map(|part| shell.shell.window.debug_bounds(part).expect("the part is drawn"));
    assert!((drawn.top() - area.top()).abs() < px(3.0) && (drawn.right() - area.right()).abs() < px(3.0), "{drawn:?} over {area:?}");
    let parts = ["edit.quick-replace-button", "quick-find-text", "quick-find.find-next-button", "quick-find.close-button", "quick-find-place"];
    assert!(parts.iter().all(|part| shell.shell.window.debug_bounds(part).is_some_and(|bounds| bounds.intersects(&drawn))), "a control is missing");
    shell.type_text("cart");
    assert_eq!(shell.shown(["text", "matchCount"]), [json!("cart"), json!(3)]);
    assert_eq!(shell.shell.text(), SHOP);
}

/// Covers QUICKFIND-030 and QUICKFIND-036: the places of the output, with the paragraph at the caret and, while something is selected, Selection.
#[test]
fn places_when_the_box_is_over_the_output_should_begin_with_its_own() {
    for (keys, expected) in [
        ("ctrl-home", &["current-block", "current-window", "all-open-documents", "entire-solution"][..]),
        ("ctrl-home shift-down", &["current-block", "selection", "current-window", "all-open-documents", "entire-solution"]),
    ] {
        // Arrange
        let mut shell = OutputShell::new(&LINES).expect("the workbench opens");
        shell.press(keys);

        // Act
        shell.press("ctrl-f");

        // Assert
        let [places] = shell.shown(["places"]);
        let names: Vec<&str> = places.as_array().into_iter().flatten().filter_map(|place| place.get("name")?.as_str()).collect();
        assert_eq!(names, expected, "{keys}");
        assert_eq!(places.pointer("/0/label"), Some(&json!("Current block (Current Paragraph)")), "{keys}");
    }
}

/// Covers QUICKFIND-036 and QUICKFIND-038: the paragraph limits the search in the output too.
#[test]
fn current_block_when_the_output_is_searched_should_be_the_paragraph() {
    // Arrange
    let mut shell = OutputShell::new(&LINES).expect("the workbench opens");
    shell.press("ctrl-home ctrl-f");
    shell.choose("text", "cart");
    let in_the_window = shell.shown(["matchCount"]);

    // Act
    let outcome = shell.choose("place", "current-block");

    // Assert
    assert_eq!((in_the_window, outcome), ([json!(3)], CommandOutcome::Completed));
    assert_eq!(shell.shown(["place", "matchCount"]), [json!("current-block"), json!(2)]);
    let visited = [(); 3].map(|()| {
        shell.press("enter");
        shell.at().0
    });
    assert_eq!(visited, [json!(0), json!(1), json!(0)]);
}

/// Covers QUICKFIND-036: the search begins at the caret. That is at the end while the output follows it, so Find Next begins again and says so, and Find
/// Previous goes to the latest match. Going to a match ends the following.
#[test]
fn steps_when_the_output_follows_its_end_should_begin_there() {
    for (key, place, begins_again, two_steps_later) in [("enter", (0, 6), true, 4), ("shift-enter", (4, 7), false, 1)] {
        // Arrange
        let mut shell = OutputShell::with_box("cart").expect("the workbench opens");
        shell.shell.context.update(|app| StatusMessage::set(app, UNTOUCHED));

        // Act
        shell.press(key);

        // Assert
        assert_eq!(shell.at(), (json!(place.0), json!(place.1), "cart".to_owned()), "{key}");
        assert_eq!(shell.output_field("isFollowing"), false, "{key}");
        let said = shell.shell.context.read(StatusMessage::text).to_string();
        assert_eq!(said != UNTOUCHED, begins_again, "{key}: {said}");
        shell.press("enter enter");
        assert_eq!(shell.at().0, two_steps_later, "{key}, then two steps");
    }
}

/// Covers QUICKFIND-036: typing ends the following only when it brings the view to a match.
#[test]
fn following_when_text_is_typed_should_end_only_with_a_match() {
    for (text, is_following) in [("zebra", true), ("cart", false)] {
        // Arrange
        let mut shell = OutputShell::new(&LINES).expect("the workbench opens");
        shell.press("ctrl-f");
        shell.choose("text", "");
        let before = shell.output_field("isFollowing");

        // Act
        shell.type_text(text);

        // Assert
        assert_eq!(shell.shown(["text"]), [json!(text)]);
        assert_eq!((before, shell.output_field("isFollowing")), (json!(true), json!(is_following)), "{text}");
    }
}

/// Covers QUICKFIND-036 and OUTPUT-034: lines that arrive are searched too, and those that are gone do not count any more. The box stays.
#[test]
fn match_count_when_lines_come_and_go_should_follow_them() {
    // Arrange
    let shell = OutputShell::with_box("cart").expect("the workbench opens");
    let mut counts = vec![shell.shown(["isOpen", "matchCount"])];

    // Act
    shell.output.append([line("cart and cart"), line("box")]);
    shell.shell.settle();
    counts.push(shell.shown(["isOpen", "matchCount"]));
    drop(shell.output.clear());
    shell.output.append([line("a new cart")]);
    shell.shell.settle();
    counts.push(shell.shown(["isOpen", "matchCount"]));

    // Assert
    assert_eq!(counts, [3, 5, 1].map(|count| [json!(true), json!(count)]));
}

/// Covers QUICKFIND-036: there is one box for the window. With another output it stays open with its text and searches that one.
#[test]
fn box_when_another_output_is_shown_should_search_that() {
    // Arrange
    let shell = OutputShell::with_box("cart").expect("the workbench opens");
    let other = shell.shell.context.update(|app| OutputService::register(app, "Another")).expect("the name is new");
    other.append([line("one cart")]);
    shell.shell.settle();

    // Act
    shell.shell.run("output.select-source", &[("name", "Another")]);
    shell.shell.settle();

    // Assert
    let entry = shell.entry("Another");
    assert_eq!([&entry["isOpen"], &entry["text"], &entry["matchCount"]], [&json!(true), &json!("cart"), &json!(1)]);
    assert_eq!(shell.entry("Example"), Value::Null);
}

/// Covers QUICKFIND-036: without an output that is shown, Ctrl+F in the window opens the box of the active document, and there is no entry for an output.
#[test]
fn ctrl_f_when_no_output_is_chosen_should_open_the_box_of_the_document() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.run("view.output", &[]);

    // Act
    shell.press("ctrl-f");
    shell.settle();

    // Assert
    let boxes = shell.state("quick-find.boxes").as_array().cloned().unwrap_or_default();
    assert_eq!(boxes.len(), 1, "{boxes:?}");
    assert!(boxes.iter().all(|entry| entry["path"].is_string() && entry["isOpen"] == true), "{boxes:?}");
}

/// Covers QUICKFIND-036: the second row shows with Ctrl+H and with the button, but nothing can be typed into the new text, and nothing can be replaced.
#[test]
fn ctrl_h_when_the_output_has_the_focus_should_show_a_row_that_replaces_nothing() {
    for uses_the_button in [false, true] {
        // Arrange
        let mut shell = OutputShell::with_box("cart").expect("the workbench opens");
        let before = shell.shown(["newText"]);

        // Act
        if uses_the_button {
            assert!(shell.shell.click("edit.quick-replace-button"), "the button is not drawn");
            shell.shell.settle();
        } else {
            shell.press("ctrl-h");
        }

        // Assert
        assert_eq!(shell.shown(["isReplaceShown"]), [json!(true)], "button: {uses_the_button}");
        assert!(shell.shell.click(NEW_TEXT), "the new text is not drawn");
        shell.type_text("bag");
        assert_eq!(shell.shown(["newText"]), before, "button: {uses_the_button}");
        let enabled = ["quick-find.replace-next", "quick-find.replace-all"]
            .map(|command| shell.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(command))));
        assert_eq!(enabled, [false; 2], "button: {uses_the_button}");
        shell.press("alt-r alt-a");
        let texts: Vec<Value> = shell.output_field("lines").as_array().into_iter().flatten().map(|shown| shown["text"].clone()).collect();
        assert_eq!((texts, shell.shell.text().as_str()), (LINES.map(Value::from).to_vec(), SHOP), "button: {uses_the_button}");
    }
}

/// Covers QUICKFIND-036: Find All lists the matches of the output without a file and without groups, and calls the place "Current document".
#[test]
fn find_all_when_the_output_is_searched_should_list_its_matches_without_a_file() {
    // Arrange
    let shell = OutputShell::with_box("cart").expect("the workbench opens");

    // Act
    shell.shell.run("quick-find.find-all", &[]);
    shell.shell.settle();

    // Assert
    let window = shell.shell.state("find-in-files.results-window");
    let rows = window["rows"].as_array().cloned().unwrap_or_default();
    let shown: Vec<[Value; 4]> = rows.iter().map(|row| ["kind", "code", "file", "line"].map(|field| row[field].clone())).collect();
    let expected = [(LINES[0], "1"), (LINES[1], "2"), (LINES[4], "5")].map(|(code, number)| ["result", code, "", number].map(Value::from));
    assert_eq!(shown, expected);
    assert_eq!(window["description"], "Find all \"cart\", Current document");
}

/// Covers QUICKFIND-011 and QUICKFIND-036: F3 goes by the focus, and by the active document when that is in neither of them. The box of the output stays.
#[test]
fn f3_when_the_box_is_over_the_output_should_go_by_the_focus() {
    for (focus, reaches_the_output) in [(None, true), (Some(Place::Document), false), (Some(Place::Tree), false)] {
        // Arrange
        let mut shell = OutputShell::with_box("cart").expect("the workbench opens");
        shell.press("enter");
        let before = (shell.at().0, shell.document_selection());
        match focus {
            Some(place) => shell.shell.focus(place),
            None => drop(shell.shell.run("view.output", &[])),
        }

        // Act
        shell.press("f3");

        // Assert
        let after = (shell.at().0, shell.document_selection());
        assert_eq!(before.0, 0, "{focus:?}");
        assert_eq!((after.0 != before.0, after.1 != before.1), (reaches_the_output, !reaches_the_output), "{focus:?}");
        assert_eq!(shell.shown(["isOpen"]), [json!(true)], "{focus:?}");
    }
}

/// Covers QUICKFIND-036: the steps of agents go through the active document, whatever the user does in the output.
#[test]
fn find_next_when_an_agent_runs_it_should_go_through_the_document() {
    // Arrange
    let shell = OutputShell::with_box("cart").expect("the workbench opens");
    let before = (shell.shown(["isOpen", "text", "matchCount"]), shell.at());
    let arguments = CommandArguments::default().with("text", "box");

    // Act
    shell.shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
            CommandDispatcher::run(CommandId::new("quick-find.find-next"), &arguments, agent_app)
        })
    });
    shell.shell.settle();

    // Assert
    assert_eq!(shell.document_selection(), [json!(5), json!(8)]);
    assert_eq!((shell.shown(["isOpen", "text", "matchCount"]), shell.at()), before);
    assert_eq!(before.0, [json!(true), json!("cart"), json!(3)]);
}

/// Covers QUICKFIND-004 and QUICKFIND-036: Esc closes the box and gives the focus back to the output, where the match stays selected.
#[test]
fn escape_when_pressed_in_the_box_should_go_back_to_the_output() {
    // Arrange
    let mut shell = OutputShell::with_box("cart").expect("the workbench opens");
    shell.press("enter");
    let before = shell.at();

    // Act
    shell.press("escape");

    // Assert
    assert_eq!((shell.shown(["isOpen"]), shell.at()), ([json!(false)], before));
    assert!(shell.shell.window.debug_bounds(BOX).is_none());
    shell.press("shift-right");
    assert_eq!(shell.at().2, "cart ", "the keys do not go to the output");
}

/// Covers QUICKFIND-014 and QUICKFIND-036: a match has a mark behind its letters, whose color is not that in the editor.
#[test]
fn marks_when_the_output_has_matches_should_have_a_color_of_their_own() {
    // Arrange
    let mut shell = OutputShell::with_box("zebra").expect("the workbench opens");
    let before = shell.colors_behind(1);

    // Act
    shell.choose("text", "cart");

    // Assert
    let after = shell.colors_behind(1);
    assert!(after.len() > before.len(), "no mark is painted: {before:?}, {after:?}");
    assert_ne!(after.first(), Some(&to_color(Theme::dark().colors.find_match)), "the mark looks as in the editor");
}

/// Covers QUICKFIND-036: the text of the output can be read on the mark of the selected match, whatever kind of line it is in. The plain and the gray text have
/// a contrast of 4.5 to it at least, the lines in other colors one of 3.
#[test]
fn selected_match_when_the_output_has_it_should_leave_the_text_readable() {
    // Arrange
    let colors = Theme::dark().colors;
    let texts = [
        ("without colors", colors.output_text, 4.5),
        ("Build Message", colors.output_build_message, 3.0),
        ("Build Text", colors.output_build_text, 4.5),
        ("Error", colors.output_error, 3.0),
        ("Warning", colors.output_warning, 3.0),
        ("Information", colors.output_information, 3.0),
        ("Custom 1", colors.output_first_custom, 3.0),
        ("Custom 2", colors.output_second_custom, 3.0),
        ("Custom 3", colors.output_third_custom, 3.0),
        ("Custom 4", colors.output_fourth_custom, 3.0),
    ];

    // Act
    let surfaces = Surfaces::read().expect("the workbench opens");

    // Assert
    let contrasts = texts.map(|(kind, text, least)| (kind, contrast(Rgba::from(to_color(text)), surfaces.selected), least));
    assert!(contrasts.iter().all(|(_, actual, least)| actual >= least), "the contrast is too low on {:?}: {contrasts:?}", surfaces.selected);
}

/// Covers QUICKFIND-036: the mark of the selected match differs clearly from those of the other matches, from the block that is searched and from the
/// background. The block, which is to stay behind the text, is the measure: the mark is at least three times as far from each as the block is from the
/// background.
#[test]
fn selected_match_when_the_output_has_it_should_stand_out() {
    // Act
    let Surfaces { selected, other, block, background } = Surfaces::read().expect("the workbench opens");

    // Assert
    let measure = distance(block, background);
    assert!(measure > 0.0, "the block cannot be seen: {block:?}");
    for (surface, color) in [("the other match", other), ("the block", block), ("the background", background)] {
        let actual = distance(selected, color);
        assert!(actual >= 3.0 * measure, "{surface}: {selected:?} is {actual} from {color:?}, the block {measure} from the background");
    }
}

/// Covers QUICKFIND-013 and QUICKFIND-036: when the output does not have the text, the search text has the red border and the box says so.
#[test]
fn search_text_when_the_output_does_not_have_it_should_get_a_red_border() {
    for (text, number, is_red) in [("zebra", "No matches", true), ("cart", "3 matches", false)] {
        // Arrange
        let mut shell = OutputShell::new(&LINES).expect("the workbench opens");
        shell.press("ctrl-f");

        // Act
        shell.choose("text", text);

        // Assert
        let quads = shell.shell.window.update(|drawn, _| drawn.painted_quads());
        // With square corners gpui paints a border as strips in its color, which have no widths.
        let is_red_border =
            |quad: &Quad| quad.border_color == to_color(RED) && (quad.border_widths.top.as_f32() > 0.0 || quad.background.as_solid() == Some(to_color(RED)));
        let has_red_border = quads.iter().any(is_red_border);
        assert_eq!((has_red_border, shell.shown(["numberText"])), (is_red, [json!(number)]), "{text}");
    }
}

/// Covers QUICKFIND-036 and QUICKFIND-037: incremental search works in the output too, from the caret, and leaves the document alone.
#[test]
fn ctrl_i_when_the_output_has_the_focus_should_search_it() {
    // Arrange
    let mut shell = OutputShell::new(&LINES).expect("the workbench opens");
    shell.press("ctrl-home");
    let of_the_document = shell.document_selection();

    // Act
    shell.press("ctrl-i");
    shell.type_text("cart");
    let first = (shell.shell.state("quick-find.incremental-search").get("text").cloned(), shell.at_without_a_command());
    shell.press("ctrl-i");
    let second = shell.at_without_a_command();
    shell.press("enter");

    // Assert
    assert_eq!(first, (Some(json!("cart")), (json!(0), json!(6), "cart".to_owned())));
    assert_eq!(second, (json!(1), json!(4), "cart".to_owned()));
    assert_eq!((shell.shell.state("quick-find.incremental-search"), shell.at()), (Value::Null, second));
    assert!(shell.shell.window.debug_bounds(BOX).is_none());
    assert_eq!((shell.document_selection(), shell.shell.text().as_str()), (of_the_document, SHOP));
}

/// Covers QUICKFIND-037: Copy ends the search, as every other command of the user does, and copies the match, in the output as in a document.
#[test]
fn copy_when_an_incremental_search_runs_should_end_it_and_copy_the_match() {
    for (command, is_in_output) in [("output.copy", true), ("edit.copy", false)] {
        // Arrange
        let mut shell = OutputShell::new(&LINES).expect("the workbench opens");
        if is_in_output {
            shell.press("ctrl-home");
        } else {
            shell.shell.focus(Place::Document);
        }
        shell.press("ctrl-i");
        shell.type_text("cart");
        shell.shell.copy_to_clipboard("before");
        let before = shell.shell.state("quick-find.incremental-search").get("isFound").cloned();

        // Act
        shell.shell.run(command, &[]);
        shell.shell.settle();

        // Assert
        assert_eq!((before, shell.shell.state("quick-find.incremental-search")), (Some(json!(true)), Value::Null), "{command}");
        assert_eq!(shell.shell.clipboard().as_deref(), Some("cart"), "{command}");
    }
}

/// Covers QUICKFIND-037: clicks into other tool windows do not end the search in the document, and what is typed there goes there, Backspace too. Back in the
/// text, typing goes on with the search. The way back is Esc in the empty search box (SESEARCH-022), which is no command: one would end the search.
#[test]
fn letters_when_the_focus_was_in_other_tool_windows_should_go_on_with_the_search() {
    // Arrange
    let mut shell = OutputShell::new(&LINES).expect("the workbench opens");
    shell.shell.focus(Place::Document);
    shell.press("ctrl-i");
    shell.type_text("ca");
    let before = (shell.shell.state("quick-find.incremental-search"), shell.document_selection());

    // Act
    let mut meanwhile = Vec::new();
    for (window_part, typed_there) in [(OUTPUT_AREA, ""), (EXPLORER_SEARCH_BOX, "box")] {
        assert!(shell.shell.click(window_part), "{window_part} is not drawn");
        shell.type_text("box");
        assert_eq!(shell.shell.search_text(), typed_there, "{window_part}");
        meanwhile.push((shell.shell.state("quick-find.incremental-search"), shell.document_selection()));
    }
    shell.press("backspace backspace backspace");
    meanwhile.push((shell.shell.state("quick-find.incremental-search"), shell.document_selection()));
    shell.press("escape");
    shell.type_text("r");

    // Assert
    assert_eq!((before.0.get("text"), &before.1), (Some(&json!("ca")), &[json!(0), json!(2)]));
    assert_eq!(meanwhile, [before.clone(), before.clone(), before]);
    let state = shell.shell.state("quick-find.incremental-search");
    assert_eq!((state.get("text"), shell.document_selection()), (Some(&json!("car")), [json!(0), json!(3)]), "back in the text");
    assert_eq!((shell.shell.search_text().as_str(), shell.shell.text().as_str()), ("", SHOP));
    shell.press("ctrl-i");
    assert_eq!(shell.document_selection(), [json!(9), json!(12)], "the next match");
}
