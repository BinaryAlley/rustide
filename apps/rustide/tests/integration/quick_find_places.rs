//! Integration tests for the places of Quick Find that are wider than the document, which Find in Files searches (QUICKFIND-030, QUICKFIND-035).
//!
//! The list of places has rows for the current block and the selection too, so these tests look only at those that they name.

use std::{error::Error, fs, ops::Range};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StatusMessage};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::edit_shell::{EditShell, Place};

/// The files with their texts. `cart` is twice in the first one and once in each of the others, beside one `CART`.
const FILES: [(&str, &str); 5] = [
    ("Shop/App/Cart.cs", "cart one\ncart two\n"),
    ("Shop/App/Price.cs", "a cart dear\n"),
    ("Shop/App/bin/Built.cs", "cart\n"),
    ("Shop/Library/Open.txt", "CART\ncart\n"),
    ("Outside/Loose.txt", "cart\n"),
];

/// The document, and the places that Find in Files searches for Quick Find, in the order of the list.
const PLACES: [&str; 4] = ["current-document", "all-open-documents", "current-project", "entire-solution"];

/// The control that says where to search.
const PLACE: &str = "quick-find-place";

/// The rows of its list.
const PLACE_ROWS: [&str; 6] = [
    "quick-find-place-list-row-0",
    "quick-find-place-list-row-1",
    "quick-find-place-list-row-2",
    "quick-find-place-list-row-3",
    "quick-find-place-list-row-4",
    "quick-find-place-list-row-5",
];

/// What the window "Find and Replace" keeps for itself: everything but the texts and the options, which both features share (QUICKFIND-005), and the window
/// with results that is added to, which is the one that was used last (FINDFILES-073).
const CHOICES_OF_THE_WINDOW: [&str; 5] = ["lookIn", "fileTypes", "earlierFileTypes", "includeMiscellaneousFiles", "appendResults"];

/// What the status bar says before a step that may change it.
const UNTOUCHED: &str = "untouched";

/// Something that happens while a place is chosen: what it is called, how it is done, the place, and what becomes of it.
type PlaceChange = (&'static str, fn(&PlacesShell), &'static str, &'static str);

/// The workbench with the solution of [`FILES`] open.
pub(crate) struct PlacesShell {
    /// The workbench with its window.
    pub(crate) shell: EditShell,
    /// The files; removed when this is dropped.
    pub(crate) files: SolutionOnDisk,
}

impl PlacesShell {
    /// Opens the solution, whose projects hold all files but the last one, and the documents `names`, the last of which is active and has the focus.
    pub(crate) fn new(names: &[&str]) -> Result<Self, Box<dyn Error>> {
        let mut files = SolutionOnDisk::new();
        for (name, text) in FILES {
            files.write(name, text);
        }
        files.add_project("App", &["Shop/App/Cart.cs", "Shop/App/Price.cs", "Shop/App/bin/Built.cs"]);
        files.add_project("Library", &["Shop/Library/Open.txt"]);
        let shell = Self { shell: EditShell::new()?, files };
        shell.open_solution(&shell.files);
        for name in names {
            shell.open(name);
        }
        Ok(shell)
    }

    /// Opens the box over the active document with `text` and Match case, and chooses `place`. The focus is in the box.
    pub(crate) fn with_box(names: &[&str], text: &str, place: &str) -> Result<Self, Box<dyn Error>> {
        let shell = Self::new(names)?;
        shell.run("edit.quick-find", &[]);
        shell.choose("text", text);
        shell.choose("matchCase", "true");
        shell.choose("place", place);
        Ok(shell)
    }

    /// Opens the solution `files` in place of the one that is open.
    pub(crate) fn open_solution(&self, files: &SolutionOnDisk) {
        let (load, solution) = (files.load(), self.shell.workbench.solution.clone());
        self.shell.context.update(|app| solution.update(app, |service, context| service.open_load(load, context)));
        self.settle();
    }

    /// Opens the file `name`.
    pub(crate) fn open(&self, name: &str) {
        self.run("file.open-file", &[("path", &self.files.path(name).to_string_lossy())]);
    }

    /// Lets everything that waits happen, also what waits for a moment.
    pub(crate) fn settle(&self) {
        self.shell.settle();
    }

    /// Runs the command `id` with the arguments `pairs` of names and values. What it starts in the background has not run yet.
    pub(crate) fn start(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        self.shell.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app))
    }

    /// Runs the command `id` as [`Self::start`] does, to its end.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start(id, pairs);
        self.settle();
        outcome
    }

    /// Gives the choice `choice` of the box the value `value`.
    ///
    /// # Panics
    ///
    /// Panics when the command refuses, which makes the test fail.
    pub(crate) fn choose(&self, choice: &str, value: &str) {
        let outcome = self.run("quick-find.set-choice", &[("choice", choice), ("value", value)]);
        assert_eq!(outcome, CommandOutcome::Completed, "{choice} does not become {value}");
    }

    /// Gives the window "Find and Replace" choices with which nothing is found, and returns them as [`Self::of_the_window`] does.
    pub(crate) fn narrow_the_window(&self) -> [Value; 5] {
        for (choice, value) in [("lookIn", "current-document"), ("fileTypes", "*.nothing"), ("includeMiscellaneousFiles", "false")] {
            self.run("find-in-files.set-choice", &[("choice", choice), ("value", value)]);
        }
        self.of_the_window()
    }

    /// Returns what the window "Find and Replace" keeps for itself.
    pub(crate) fn of_the_window(&self) -> [Value; 5] {
        let search = self.shell.state("find-in-files.search");
        CHOICES_OF_THE_WINDOW.map(|choice| search.get(choice).cloned().unwrap_or_default())
    }

    /// Presses `keys` in the main window, each to its end.
    pub(crate) fn press(&mut self, keys: &str) {
        for key in keys.split(' ') {
            self.shell.press(key);
            self.settle();
        }
    }

    /// Returns the fields `fields` of the box of the file `name`, each null when the file is not open.
    pub(crate) fn shown<const COUNT: usize>(&self, name: &str, fields: [&str; COUNT]) -> [Value; COUNT] {
        let path = self.files.path(name).to_string_lossy().into_owned();
        let boxes = self.shell.state("quick-find.boxes");
        let of_the_file = boxes.as_array().into_iter().flatten().find(|shown| shown.get("path").and_then(Value::as_str) == Some(path.as_str()));
        fields.map(|field| of_the_file.and_then(|shown| shown.get(field)).cloned().unwrap_or_default())
    }

    /// Returns the places of [`PLACES`] that the box of the file `name` offers, in its order, each with whether it is implemented.
    pub(crate) fn offered(&self, name: &str) -> Vec<(String, bool)> {
        let [places] = self.shown(name, ["places"]);
        let read = |place: &Value| Some((place.get("name")?.as_str()?.to_owned(), place.get("isImplemented")?.as_bool()?));
        places.as_array().into_iter().flatten().filter_map(read).filter(|(place, _)| PLACES.contains(&place.as_str())).collect()
    }

    /// Returns the name that [`FILES`] has for the file at `path`.
    pub(crate) fn name_of(&self, path: &str) -> &'static str {
        FILES.iter().find(|(name, _)| self.files.path(name).to_string_lossy() == path).map_or("", |(name, _)| *name)
    }

    /// Returns the name of the active file, and what is selected there, from its start to its end.
    pub(crate) fn at(&self) -> (&'static str, Range<u64>) {
        let documents = self.shell.state("shell.documents");
        let editor = self.shell.editor();
        let end = |path: &str| editor.pointer(path).and_then(Value::as_u64).unwrap_or(u64::MAX);
        let (anchor, head) = (end("/selection/anchor"), end("/selection/head"));
        (self.name_of(documents.get("active").and_then(Value::as_str).unwrap_or_default()), anchor.min(head)..anchor.max(head))
    }

    /// Returns the files whose box is open.
    pub(crate) fn open_boxes(&self) -> Vec<&'static str> {
        FILES.iter().map(|(name, _)| *name).filter(|name| self.shown(name, ["isOpen"]) == [json!(true)]).collect()
    }

    /// Returns the file and the line of each result of Find in Files, sorted.
    pub(crate) fn results(&self) -> Vec<(&'static str, u64)> {
        let results = self.shell.state("find-in-files.results");
        let file = |item: &Value| self.name_of(item.get("path").and_then(Value::as_str).unwrap_or_default());
        let read = |item: &Value| (file(item), item.get("line").and_then(Value::as_u64).unwrap_or_default());
        let mut found: Vec<_> = results.get("results").and_then(Value::as_array).into_iter().flatten().map(read).collect();
        found.sort_unstable();
        found
    }

    /// Returns the text of the file `name` on disk.
    pub(crate) fn on_disk(&self, name: &str) -> String {
        fs::read_to_string(self.files.path(name)).unwrap_or_default()
    }

    /// Puts [`UNTOUCHED`] into the status bar.
    pub(crate) fn clear_status(&self) {
        self.shell.context.update(|app| StatusMessage::set(app, UNTOUCHED));
    }

    /// Returns the text of the status bar.
    pub(crate) fn status(&self) -> String {
        self.shell.context.read(StatusMessage::text).to_string()
    }
}

/// Returns the text that the file `name` has at first.
fn text_of(name: &str) -> &'static str {
    FILES.iter().find(|(known, _)| *known == name).map_or("", |(_, text)| *text)
}

/// Covers QUICKFIND-030 and QUICKFIND-035: all places work, and the project and the solution are offered only while there is one.
#[test]
fn places_when_a_document_has_no_project_or_no_solution_should_offer_only_what_is_there() {
    // Arrange
    let shell = PlacesShell::new(&["Shop/App/Cart.cs"]).expect("the workbench opens");
    shell.run("edit.quick-find", &[]);
    shell.open("Outside/Loose.txt");
    shell.run("edit.quick-find", &[]);
    let with_solution = ["Shop/App/Cart.cs", "Outside/Loose.txt"].map(|name| shell.offered(name));

    // Act
    shell.run("file.close-solution", &[]);

    // Assert
    let all_of = |names: &[&str]| names.iter().map(|name| ((*name).to_owned(), true)).collect::<Vec<_>>();
    assert_eq!(with_solution, [all_of(&PLACES), all_of(&["current-document", "all-open-documents", "entire-solution"])]);
    assert_eq!(shell.offered("Outside/Loose.txt"), all_of(&PLACES[..2]));
}

/// Covers QUICKFIND-030 and QUICKFIND-052: a click on a row chooses its place. That alone searches no file, and the marks and the number stay those of the
/// document.
#[test]
fn place_list_when_a_row_is_clicked_should_choose_its_place() {
    for place in PLACES {
        // Arrange
        let mut shell = PlacesShell::new(&["Shop/App/Cart.cs"]).expect("the workbench opens");
        shell.run("edit.quick-find", &[]);
        let [places] = shell.shown("Shop/App/Cart.cs", ["places"]);
        let row = places.as_array().into_iter().flatten().position(|known| known["name"] == place).expect("the place is offered");
        let before = shell.of_the_window();
        let was_open = shell.shell.click(PLACE);

        // Act
        let was_listed = shell.shell.click(PLACE_ROWS[row]);
        shell.settle();

        // Assert
        assert!(was_open && was_listed, "{place}");
        let shown = shell.shown("Shop/App/Cart.cs", ["place", "openList", "matchCount", "numberText"]);
        assert_eq!(shown, [json!(place), Value::Null, json!(2), json!("2 matches")], "{place}");
        assert_eq!((shell.at(), shell.results()), (("Shop/App/Cart.cs", 0..0), Vec::new()), "{place}");
        assert_eq!(shell.of_the_window(), before, "{place}");
    }
}

/// Covers QUICKFIND-006, QUICKFIND-030 and QUICKFIND-035: a box begins with the place that was chosen last, in another document too. An open box keeps its
/// own, also with Ctrl+F.
#[test]
fn place_when_a_box_opens_should_be_the_one_that_was_chosen_last() {
    // Arrange
    let (cart, loose) = ("Shop/App/Cart.cs", "Outside/Loose.txt");
    let mut shell = PlacesShell::with_box(&[loose, cart], "cart", "entire-solution").expect("the workbench opens");

    // Act
    shell.press("ctrl-f");
    let after_ctrl_f = shell.shown(cart, ["isOpen", "place"]);
    shell.open(loose);
    shell.run("edit.quick-find", &[]);
    let in_the_other = shell.shown(loose, ["isOpen", "place"]);
    shell.choose("place", "all-open-documents");
    let in_the_open_box = shell.shown(cart, ["isOpen", "place"]);
    shell.open(cart);
    shell.run("quick-find.close", &[]);
    shell.run("edit.quick-find", &[]);
    let after_closing = shell.shown(cart, ["isOpen", "place"]);

    // Assert
    let solution = [json!(true), json!("entire-solution")];
    assert_eq!([after_ctrl_f, in_the_other, in_the_open_box], [solution.clone(), solution.clone(), solution]);
    assert_eq!(after_closing, [json!(true), json!("all-open-documents")]);
}

/// Covers QUICKFIND-030 and QUICKFIND-035: where the place that was chosen last is not offered, a box begins with the document.
#[test]
fn place_when_a_box_opens_where_the_last_one_is_not_offered_should_be_the_document() {
    for (place, closes_the_solution) in [("current-project", false), ("entire-solution", true)] {
        // Arrange
        let shell = PlacesShell::with_box(&["Outside/Loose.txt", "Shop/App/Cart.cs"], "cart", place).expect("the workbench opens");
        shell.run("quick-find.close", &[]);
        if closes_the_solution {
            shell.run("file.close-solution", &[]);
        }
        shell.open("Outside/Loose.txt");

        // Act
        shell.run("edit.quick-find", &[]);

        // Assert
        assert_eq!(shell.shown("Outside/Loose.txt", ["isOpen", "place", "text"]), [json!(true), json!("current-document"), json!("cart")], "{place}");
    }
}

/// Covers QUICKFIND-035: a place that is not offered is refused and changes nothing.
#[test]
fn set_choice_when_the_place_is_not_offered_should_refuse() {
    // Arrange
    let shell = PlacesShell::with_box(&["Outside/Loose.txt"], "cart", "all-open-documents").expect("the workbench opens");
    let fields = ["place", "text", "isOpen", "matchCount"];
    let before = shell.shown("Outside/Loose.txt", fields);

    for (place, closes_the_solution) in [("current-project", false), ("nowhere", false), ("entire-solution", true), ("current-project", true)] {
        if closes_the_solution {
            shell.run("file.close-solution", &[]);
        }

        // Act
        let outcome = shell.run("quick-find.set-choice", &[("choice", "place"), ("value", place)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{place}: {outcome:?}");
        assert_eq!(shell.shown("Outside/Loose.txt", fields), before, "{place}");
    }
}

/// Covers QUICKFIND-035: a chosen place that is gone becomes the document, and one that is still there stays.
#[test]
fn place_when_it_is_gone_should_become_the_document() {
    let close: fn(&PlacesShell) = |open_shell| drop(open_shell.run("file.close-solution", &[]));
    let open_another: fn(&PlacesShell) = |open_shell| {
        let mut others = SolutionOnDisk::new();
        others.write("Shop/Other/Other.cs", "cart\n");
        others.add_project("Other", &["Shop/Other/Other.cs"]);
        open_shell.open_solution(&others);
    };
    let cases: [PlaceChange; 4] = [
        ("the solution is closed", close, "entire-solution", "current-document"),
        ("the solution is closed", close, "current-project", "current-document"),
        ("the solution is closed", close, "all-open-documents", "all-open-documents"),
        ("the document has no project any more", open_another, "current-project", "current-document"),
    ];
    for (case, change, place, expected) in cases {
        // Arrange
        let shell = PlacesShell::with_box(&["Shop/App/Cart.cs"], "cart", place).expect("the workbench opens");

        // Act
        change(&shell);

        // Assert
        assert_eq!(shell.shown("Shop/App/Cart.cs", ["isOpen", "place", "text"]), [json!(true), json!(expected), json!("cart")], "{case}, {place}");
    }
}

/// Covers QUICKFIND-030, QUICKFIND-035 and FINDFILES-023: Enter goes through the files of the place, and the box goes along with its text, its options, its
/// place and the focus. It begins again after the last match, and only then the status bar changes. What the window "Find and Replace" has does not count and
/// stays.
#[test]
fn enter_when_a_wider_place_is_chosen_should_take_the_box_from_file_to_file() {
    let (cart, price, open) = ("Shop/App/Cart.cs", "Shop/App/Price.cs", "Shop/Library/Open.txt");
    for (place, places) in [
        ("entire-solution", &[(cart, 0..4), (cart, 9..13), (price, 2..6), (open, 5..9)][..]),
        ("current-project", &[(cart, 0..4), (cart, 9..13), (price, 2..6)]),
        ("current-document", &[(cart, 0..4), (cart, 9..13)]),
    ] {
        // Arrange
        let mut shell = PlacesShell::with_box(&[cart], "cart", place).expect("the workbench opens");
        let before = shell.narrow_the_window();

        for (number, expected) in places.iter().cycle().take(places.len() + 2).enumerate() {
            shell.clear_status();

            // Act
            shell.press("enter");

            // Assert
            let case = format!("{place}, step {number}");
            assert_eq!(shell.at(), expected.clone(), "{case}");
            assert_eq!(shell.open_boxes(), [expected.0], "{case}");
            let shown = shell.shown(expected.0, ["text", "matchCase", "matchWholeWord", "useRegularExpressions", "place"]);
            assert_eq!(shown, [json!("cart"), json!(true), json!(false), json!(false), json!(place)], "{case}");
            assert_eq!(shell.shell.text(), text_of(expected.0), "{case}: the key went into the text");
            assert_eq!(shell.status() != UNTOUCHED, number == places.len(), "{case}: {}", shell.status());
        }
        assert_eq!(shell.of_the_window(), before, "{place}");
        assert_eq!(shell.results(), Vec::new(), "{place}");
    }
}

/// Covers QUICKFIND-035 and FINDFILES-023: the other way round, from the first match to the last one of all.
#[test]
fn shift_enter_when_a_wider_place_is_chosen_should_go_back_from_file_to_file() {
    // Arrange
    let mut shell = PlacesShell::with_box(&["Shop/App/Cart.cs"], "cart", "entire-solution").expect("the workbench opens");
    let places = [("Shop/Library/Open.txt", 5..9), ("Shop/App/Price.cs", 2..6), ("Shop/App/Cart.cs", 9..13), ("Shop/App/Cart.cs", 0..4)];

    for (number, expected) in places.into_iter().enumerate() {
        shell.clear_status();

        // Act
        shell.press("shift-enter");

        // Assert
        assert_eq!((shell.open_boxes(), shell.at()), (vec![expected.0], expected), "step {number}");
        assert_eq!(shell.status() != UNTOUCHED, number == 0, "step {number}: {}", shell.status());
    }
}

/// Covers QUICKFIND-030 and FINDFILES-011: All open documents goes from one open document to the other, with their texts as they are in the editor, and opens
/// no file.
#[test]
fn enter_when_all_open_documents_are_searched_should_open_no_other_file() {
    // Arrange
    let mut shell = PlacesShell::new(&["Outside/Loose.txt"]).expect("the workbench opens");
    shell.run("editor.insert-text", &[("text", "new ")]);
    shell.open("Shop/App/Price.cs");
    shell.run("edit.quick-find", &[]);
    shell.choose("text", "cart");
    shell.choose("place", "all-open-documents");

    for expected in [("Shop/App/Price.cs", 2..6), ("Outside/Loose.txt", 4..8), ("Shop/App/Price.cs", 2..6)] {
        // Act
        shell.press("enter");

        // Assert
        assert_eq!((shell.open_boxes(), shell.at()), (vec![expected.0], expected));
    }
    let documents = shell.shell.state("shell.documents");
    assert_eq!(documents["documents"].as_array().map(Vec::len), Some(2), "{documents}");
}

/// Covers QUICKFIND-011 and QUICKFIND-035: F3 takes the box along too. The focus goes from the text to the text, and stays in a tool window.
#[test]
fn f3_when_the_focus_is_not_in_the_box_should_leave_it_where_it_is() {
    for (place, expected) in [(Place::Document, "a x dear\n"), (Place::Tree, "a cart dear\n")] {
        // Arrange
        let mut shell = PlacesShell::with_box(&["Shop/App/Cart.cs"], "cart", "entire-solution").expect("the workbench opens");
        shell.press("enter enter");
        shell.shell.focus(place);

        // Act
        shell.press("f3");
        let found = shell.at();
        shell.shell.window.simulate_input("x");
        shell.settle();

        // Assert
        assert_eq!(found, ("Shop/App/Price.cs", 2..6), "{place:?}");
        assert_eq!(shell.shell.text(), expected, "{place:?}");
        assert_eq!(shell.shown("Shop/App/Price.cs", ["isOpen", "text", "place"]), [json!(true), json!("cart"), json!("entire-solution")], "{place:?}");
    }
}

/// Covers QUICKFIND-035: a box that is open already in the document of the match takes over the text and the place.
#[test]
fn enter_when_the_other_document_has_a_box_should_give_it_the_text_and_the_place() {
    // Arrange
    let mut shell = PlacesShell::with_box(&["Shop/App/Price.cs"], "dear", "all-open-documents").expect("the workbench opens");
    shell.open("Shop/App/Cart.cs");
    shell.run("edit.quick-find", &[]);
    shell.choose("text", "cart");
    shell.choose("place", "entire-solution");
    let before = shell.shown("Shop/App/Price.cs", ["text", "place"]);

    // Act
    shell.press("enter enter enter");

    // Assert
    assert_eq!(before, [json!("dear"), json!("all-open-documents")]);
    assert_eq!((shell.at(), shell.open_boxes()), (("Shop/App/Price.cs", 2..6), vec!["Shop/App/Price.cs"]));
    assert_eq!(shell.shown("Shop/App/Price.cs", ["text", "place", "matchCount"]), [json!("cart"), json!("entire-solution"), json!(1)]);
}

/// Covers QUICKFIND-013 and QUICKFIND-035: in a wider place the number says that this document has no match, and that there is none at all only after a command
/// found none, until the text, an option or the place changes. While the user types, no other file is searched.
#[test]
fn number_text_when_the_document_has_no_match_should_say_whether_others_may_have_some() {
    let (here, nowhere) = (json!("No matches in this document"), json!("No matches"));
    for command in ["quick-find.find-next", "quick-find.find-previous", "quick-find.find-all", "quick-find.replace-all"] {
        for (choice, value) in [("text", "unicorn"), ("matchCase", "false"), ("place", "all-open-documents")] {
            // Arrange
            let shell = PlacesShell::with_box(&["Shop/App/Cart.cs"], "dear", "current-document").expect("the workbench opens");
            shell.choose("isReplaceShown", "true");
            let number = || {
                let [text] = shell.shown("Shop/App/Cart.cs", ["numberText"]);
                text
            };
            let of_the_document = number();
            shell.choose("place", "entire-solution");
            let while_others_have_some = number();
            shell.choose("text", "bicycle");
            let before = number();

            // Act
            shell.run(command, &[]);
            let after = number();
            shell.choose(choice, value);

            // Assert
            assert_eq!([&of_the_document, &while_others_have_some, &before], [&nowhere, &here, &here], "{command}");
            assert_eq!([&after, &number()], [&nowhere, &here], "{command}, then {choice}");
            assert_eq!(shell.at().0, "Shop/App/Cart.cs", "{command}");
        }
    }
}

/// Covers QUICKFIND-013 and QUICKFIND-035: when nothing is found anywhere, the status bar says so, and the box and the selection stay.
#[test]
fn enter_when_nothing_is_found_anywhere_should_say_so_and_stay() {
    // Arrange
    let mut shell = PlacesShell::with_box(&["Shop/App/Cart.cs"], "bicycle", "entire-solution").expect("the workbench opens");
    let before = shell.at();
    shell.clear_status();

    // Act
    shell.press("enter");

    // Assert
    assert_ne!(shell.status(), UNTOUCHED);
    assert_eq!((shell.at(), shell.open_boxes()), (before, vec!["Shop/App/Cart.cs"]));
    assert_eq!(shell.shown("Shop/App/Cart.cs", ["text", "place"]), [json!("bicycle"), json!("entire-solution")]);
    assert_eq!(shell.shell.text(), text_of("Shop/App/Cart.cs"));
}

/// Covers QUICKFIND-035: closing the box stops a step that runs, which then opens nothing and selects nothing.
#[test]
fn close_when_a_step_runs_should_stop_it() {
    for (closes, expected) in [(false, ("Shop/App/Price.cs", 7..11)), (true, ("Shop/App/Cart.cs", 0..0))] {
        // Arrange
        let shell = PlacesShell::with_box(&["Shop/App/Cart.cs"], "dear", "entire-solution").expect("the workbench opens");
        let started = shell.start("quick-find.find-next", &[]);

        // Act
        if closes {
            shell.start("quick-find.close", &[]);
        }
        shell.settle();

        // Assert
        assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
        assert_eq!(shell.at(), expected, "closed: {closes}");
        assert_eq!(shell.open_boxes().len(), usize::from(!closes), "closed: {closes}");
    }
}

/// Covers QUICKFIND-035: F3 without a box searches the document, whatever place the box had.
#[test]
fn f3_when_the_box_is_closed_should_search_the_document_only() {
    // Arrange
    let mut shell = PlacesShell::with_box(&["Shop/App/Cart.cs"], "dear", "entire-solution").expect("the workbench opens");
    shell.press("escape");
    shell.clear_status();

    // Act
    shell.press("f3");

    // Assert
    assert_eq!((shell.at(), shell.open_boxes()), (("Shop/App/Cart.cs", 0..0), Vec::new()));
    assert!(shell.status().contains("dear"), "{}", shell.status());
}

/// Covers QUICKFIND-017, QUICKFIND-030 and QUICKFIND-035: Find All searches the place with the text and the options of the box, the default file types and
/// miscellaneous files, whatever the window "Find and Replace" has, which stays.
#[test]
fn find_all_when_a_wider_place_is_chosen_should_search_it_and_leave_the_window_alone() {
    let (cart, price, open, loose) = ("Shop/App/Cart.cs", "Shop/App/Price.cs", "Shop/Library/Open.txt", "Outside/Loose.txt");
    for (place, expected) in [
        ("entire-solution", &[(loose, 1), (cart, 1), (cart, 2), (price, 1), (open, 2)][..]),
        ("current-project", &[(cart, 1), (cart, 2), (price, 1)]),
        ("all-open-documents", &[(loose, 1), (cart, 1), (cart, 2)]),
    ] {
        // Arrange
        let shell = PlacesShell::with_box(&[loose, cart], "cart", place).expect("the workbench opens");
        let before = shell.narrow_the_window();

        // Act
        shell.run("quick-find.find-all", &[]);

        // Assert
        assert_eq!(shell.results(), expected, "{place}");
        let results = shell.shell.state("find-in-files.results");
        assert_eq!([&results["search"]["text"], &results["search"]["lookIn"]], [&json!("cart"), &json!(place)]);
        assert_eq!(shell.of_the_window(), before, "{place}");
        assert_eq!(shell.shown(cart, ["isOpen", "place"]), [json!(true), json!(place)], "{place}");
    }
}

/// Covers QUICKFIND-017 and QUICKFIND-035: Find All in the document leaves the window "Find and Replace" alone too, and does not append.
#[test]
fn find_all_when_the_document_is_searched_should_leave_the_window_alone() {
    // Arrange
    let shell = PlacesShell::with_box(&["Shop/App/Cart.cs"], "cart", "current-document").expect("the workbench opens");
    shell.run("find-in-files.find-all", &[("text", "dear"), ("lookIn", "entire-solution")]);
    let first = shell.results();
    shell.run("find-in-files.set-choice", &[("choice", "appendResults"), ("value", "true")]);
    let before = shell.of_the_window();

    // Act
    shell.run("quick-find.find-all", &[]);

    // Assert
    assert_eq!((first, shell.results()), (vec![("Shop/App/Price.cs", 1)], vec![("Shop/App/Cart.cs", 1), ("Shop/App/Cart.cs", 2)]));
    assert_eq!((&before[0], shell.of_the_window()), (&json!("entire-solution"), before.clone()));
}

/// Covers QUICKFIND-035: Append Results of the window does not count for the box, and stays on.
#[test]
fn find_all_when_append_results_is_on_should_not_append() {
    for command in ["quick-find.find-all", "quick-find.replace-all"] {
        // Arrange
        let shell = PlacesShell::new(&["Shop/App/Cart.cs"]).expect("the workbench opens");
        shell.run("find-in-files.find-all", &[("text", "one"), ("lookIn", "entire-solution")]);
        let first = shell.results();
        shell.run("find-in-files.set-choice", &[("choice", "appendResults"), ("value", "true")]);
        shell.run("edit.quick-replace", &[]);
        for (choice, value) in [("text", "dear"), ("newText", "cheap"), ("place", "entire-solution")] {
            shell.choose(choice, value);
        }
        let before = shell.of_the_window();

        // Act
        shell.run(command, &[]);

        // Assert
        assert_eq!((first, shell.results()), (vec![("Shop/App/Cart.cs", 1)], vec![("Shop/App/Price.cs", 1)]), "{command}");
        assert!(before.contains(&json!(true)), "Append Results is not on: {before:?}");
        assert_eq!(shell.of_the_window(), before, "{command}");
    }
}

/// Covers QUICKFIND-030, QUICKFIND-035 and FINDFILES-050 to FINDFILES-054: Replace All changes open documents in the editor and the other files of the place on
/// disk, lists them in the results, and all of it is one global action.
#[test]
fn replace_all_when_a_wider_place_is_chosen_should_replace_in_its_files_as_one_action() {
    let (cart, price, open, built) = ("Shop/App/Cart.cs", "Shop/App/Price.cs", "Shop/Library/Open.txt", "Shop/App/bin/Built.cs");
    for (place, reaches_the_library) in [("entire-solution", true), ("current-project", false)] {
        // Arrange
        let mut shell = PlacesShell::with_box(&[cart], "cart", place).expect("the workbench opens");
        shell.press("ctrl-h");
        shell.choose("newText", "bag");
        let before = shell.narrow_the_window();
        let after_ctrl_h = shell.shown(cart, ["isReplaceShown", "place"]);

        // Act
        shell.press("alt-a");
        let in_editor = shell.shell.text();
        let on_disk = [cart, price, open, built].map(|name| shell.on_disk(name));
        let results = shell.results();
        let undone = shell.run("edit.undo-last-global-action", &[]);

        // Assert
        assert_eq!(after_ctrl_h, [json!(true), json!(place)]);
        assert_eq!(in_editor, "bag one\nbag two\n", "{place}");
        let library = if reaches_the_library { "CART\nbag\n" } else { text_of(open) };
        assert_eq!(on_disk, [text_of(cart), "a bag dear\n", library, text_of(built)], "{place}");
        assert_eq!(results.len(), 3 + usize::from(reaches_the_library), "{place}: {results:?}");
        assert_eq!(shell.of_the_window(), before, "{place}");
        assert!(matches!(undone, CommandOutcome::Completed | CommandOutcome::Started { .. }), "{place}: {undone:?}");
        assert_eq!(shell.shell.text(), text_of(cart), "{place}");
        assert_eq!([price, open].map(|name| shell.on_disk(name)), [price, open].map(text_of), "{place}");
    }
}

/// Covers QUICKFIND-024 and QUICKFIND-035: closing the box does not stop a Replace All that runs.
#[test]
fn close_when_replace_all_runs_should_let_it_end() {
    // Arrange
    let shell = PlacesShell::with_box(&["Shop/App/Cart.cs"], "dear", "entire-solution").expect("the workbench opens");
    shell.choose("isReplaceShown", "true");
    shell.choose("newText", "cheap");
    let started = shell.start("quick-find.replace-all", &[]);

    // Act
    shell.start("quick-find.close", &[]);
    shell.settle();

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
    assert_eq!(shell.on_disk("Shop/App/Price.cs"), "a cart cheap\n");
    assert_eq!(shell.open_boxes(), Vec::<&str>::new());
}

/// Covers QUICKFIND-020, QUICKFIND-030 and QUICKFIND-035: Replace Next replaces the selected match and goes on to the next file, where the box has the row for
/// the new text, the new text and Preserve case too, so that the next press goes on. No file is written.
#[test]
fn alt_r_when_a_wider_place_is_chosen_should_go_on_in_the_next_file() {
    // Arrange
    let (cart, price) = ("Shop/App/Cart.cs", "Shop/App/Price.cs");
    let mut shell = PlacesShell::with_box(&[cart], "cart", "current-project").expect("the workbench opens");
    for (choice, value) in [("isReplaceShown", "true"), ("newText", "bag"), ("preserveCase", "true")] {
        shell.choose(choice, value);
    }

    // Act
    let steps = [(); 4].map(|()| {
        shell.press("alt-r");
        (shell.at(), shell.shell.text())
    });

    // Assert
    assert_eq!(steps[0], ((cart, 0..4), text_of(cart).to_owned()));
    assert_eq!(steps[1], ((cart, 8..12), "bag one\ncart two\n".to_owned()));
    assert_eq!(steps[2], ((price, 2..6), text_of(price).to_owned()));
    assert_eq!((steps[3].0.0, steps[3].1.as_str()), (price, "a bag dear\n"), "the box of the next file cannot replace");
    let fields = ["isOpen", "isReplaceShown", "newText", "preserveCase", "place"];
    assert_eq!(shell.shown(price, fields), [json!(true), json!(true), json!("bag"), json!(true), json!("current-project")]);
    assert_eq!([cart, price].map(|name| shell.on_disk(name)), [cart, price].map(text_of));
    shell.open(cart);
    assert_eq!(shell.shell.text(), "bag one\nbag two\n");
}
