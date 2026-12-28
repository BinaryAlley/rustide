//! Tests of the new name and the marks at every place in the open documents while a rename is open (specs/editor/rename.md, RENAME-011 to RENAME-018 and
//! RENAME-035).

use std::{fs, path::Path};

use gpui::{Bounds, Entity, Modifiers, Pixels, Quad, point, px};
use rustide_commands::{CommandId, CommandOrigin};
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile, EditorView};
use rustide_language::{RenameChanges, RenameConflict, SymbolRelation, Utf16Place};
use rustide_text::TextEncoding;
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{CommandDispatcher, DocumentView as _, LanguageKnowledge, active_document, to_color};
use rustide_workspace::TextFile;
use serde_json::{Value, json};

use crate::{
    peek_definition::location,
    quick_actions::{select, wait},
    rename::{CART, SHELF},
    rename_box::RenameShell,
    rename_for_agents::{AGENT, let_agent_in},
};

/// Reads a color of the theme.
type ColorOf = fn(&ThemeColors) -> ThemeColor;

impl RenameShell {
    /// Returns the boxes that are filled with `color`, from the top to the bottom.
    fn filled_with(&mut self, color: ColorOf) -> Vec<Bounds<Pixels>> {
        let wanted = to_color(color(&Theme::dark().colors));
        self.boxes_of(|quad| quad.background.as_solid() == Some(wanted))
    }

    /// Returns the boxes with a border in `color`, from the top to the bottom. The window paints the four sides of a border by themselves, and those of a line
    /// without gaps as filled strips.
    fn framed_with(&mut self, color: ColorOf) -> Vec<Bounds<Pixels>> {
        let wanted = to_color(color(&Theme::dark().colors));
        let mut boxes = self.boxes_of(|quad| quad.background.as_solid() == Some(wanted) || quad.border_color == wanted);
        boxes.dedup();
        boxes
    }

    /// Returns where the quads are that `is_wanted` accepts, from the top to the bottom.
    fn boxes_of(&mut self, is_wanted: impl Fn(&Quad) -> bool) -> Vec<Bounds<Pixels>> {
        let (quads, scale) = self.window.update(|window, _| (window.painted_quads(), window.scale_factor()));
        let in_pixels = |quad: &Quad| {
            let unscaled = |scaled: gpui::ScaledPixels| px(scaled.as_f32() / scale);
            let Bounds { origin, size } = quad.bounds;
            Bounds::new(point(unscaled(origin.x), unscaled(origin.y)), gpui::size(unscaled(size.width), unscaled(size.height)))
        };
        let mut boxes: Vec<_> = quads.iter().filter(|quad| is_wanted(quad)).map(in_pixels).collect();
        boxes.sort_by(|first, second| f32::from(first.top()).total_cmp(&f32::from(second.top())));
        boxes
    }

    /// Returns what the state tells about what is drawn: the name, the marks, and for each file its name, the places and the conflicts.
    fn drawn_for(&mut self, origin: CommandOrigin) -> Value {
        let state = self.state_for(origin);
        let files = state.get("drawnIn").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut files: Vec<Value> = files
            .iter()
            .map(|file| {
                let name =
                    file.get("path").and_then(Value::as_str).and_then(|path| Path::new(path).file_name()).map(|name| name.to_string_lossy().into_owned());
                json!([name, file.get("placeCount"), file.get("conflictCount")])
            })
            .collect();
        files.sort_by_key(ToString::to_string);
        json!([state.get("drawnName"), state.get("marks"), files])
    }

    /// Returns what the state tells a person about what is drawn.
    fn drawn(&mut self) -> Value {
        self.drawn_for(CommandOrigin::User)
    }

    /// Returns the editor of the active document.
    fn active_editor(&self) -> Option<Entity<EditorView>> {
        self.renaming.fixture.context.read(|app| active_document(app)?.main_view(app).downcast::<EditorView>().ok())
    }

    /// Returns whether the active document is marked in the tab as changed, and how many changed lines its change bars show as not saved.
    fn looks_changed(&mut self) -> (bool, bool) {
        let has_marker = self.active_editor().is_some_and(|view| self.renaming.fixture.context.read(|app| view.read(app).shows_modified_marker()));
        (has_marker, !self.filled_with(|colors| colors.change_mark).is_empty())
    }

    /// Returns what a rename must leave alone: the text, whether it is unsaved, its version, what Undo would take back and the changed lines.
    fn document(&self) -> (Option<(String, bool)>, u64, String, Option<Value>) {
        let fixture = &self.renaming.fixture;
        let undo = fixture.context.read(|app| CommandDispatcher::label(app, CommandId::new("edit.undo-last-global-action")));
        (self.renaming.cart_document(), fixture.version(), undo.to_string(), fixture.state().get("changeMarks").cloned())
    }
}

/// Returns a conflict in the open file at the code units from `start` to `end`.
fn conflict(path: &Path, start: u32, end: u32) -> RenameConflict {
    RenameConflict { path: path.to_path_buf(), range: Utf16Place::new(start)..Utf16Place::new(end) }
}

/// Covers RENAME-012 and THEMEDARK-601: before the first key the place where the rename was started has another color than the others, the text is as it was,
/// and nothing looks changed.
#[test]
fn rename_marks_when_nothing_is_typed_should_show_the_places_in_the_text_as_it_is() {
    // Act
    let mut shell = RenameShell::with_open_box().expect("the file opens");

    // Assert
    let start = shell.filled_with(|colors| colors.renamed_start);
    let others = shell.filled_with(|colors| colors.renamed_place);
    assert_eq!((start.len(), others.len()), (1, 1), "{start:?} {others:?}");
    assert_eq!(shell.framed_with(|colors| colors.renamed_start_border), start, "it has a border too");
    assert_eq!(start[0].size.width, others[0].size.width);
    assert!(start[0].top() < others[0].top());
    assert_eq!(shell.drawn(), json!([null, "start", [["Cart.cs", 2, 0]]]));
    assert_eq!(shell.looks_changed(), (false, false));
}

/// Covers RENAME-011, RENAME-012 and RENAME-035: with every key the name stands at each place, wider or narrower than the old one, while the document stays
/// as it is and only looks changed.
#[test]
fn rename_marks_when_a_name_is_typed_should_draw_it_and_leave_the_document_alone() {
    // Arrange
    let mut shell = RenameShell::with_open_box().expect("the file opens");
    let before = shell.document();
    let old_width = shell.filled_with(|colors| colors.renamed_place).first().map(|place| place.size.width).expect("the other place is marked");

    for (name, is_wider) in [("ShoppingBasket", true), ("Bin", false)] {
        // Act
        shell.press("ctrl-a");
        shell.type_text(name);

        // Assert
        let places = [shell.filled_with(|colors| colors.renamed_start_typing), shell.filled_with(|colors| colors.renamed_place_typing)];
        assert_eq!(places.each_ref().map(Vec::len), [1, 1], "{name}");
        assert_eq!(places.iter().flatten().all(|place| place.size.width > old_width), is_wider, "{name}");
        assert_eq!(shell.drawn(), json!([name, "typing", [["Cart.cs", 2, 0]]]));
        assert_eq!(shell.document(), before);
        assert_eq!(shell.renaming.fixture.text(), CART, "an agent reads the text as it is");
        assert_eq!(shell.looks_changed(), (true, true));
    }
}

/// Covers RENAME-011 and RENAME-012: the old name again looks like no change, and keeps the colors of typing.
#[test]
fn rename_marks_when_the_old_name_is_typed_again_should_look_unchanged_with_the_colors_of_typing() {
    // Arrange
    let mut shell = RenameShell::with_open_box().expect("the file opens");
    shell.type_text("Bin");

    // Act
    shell.press("ctrl-a");
    shell.type_text("Cart");

    // Assert
    assert_eq!(shell.drawn(), json!([null, "typing", [["Cart.cs", 2, 0]]]));
    assert_eq!(shell.looks_changed(), (false, false));
    assert_eq!(shell.filled_with(|colors| colors.renamed_place_typing).len(), 1);
}

/// Covers RENAME-013: at a name that is not valid every place has a red frame, by its form at once and otherwise when the language says so.
#[test]
fn rename_marks_when_the_name_is_not_valid_should_have_red_frames() {
    for (name, is_asked) in [("1a", false), ("var", true)] {
        // Arrange
        let mut shell = RenameShell::with_open_box().expect("the file opens");

        // Act
        shell.type_text(name);
        if is_asked {
            assert_eq!(shell.framed_with(|colors| colors.renamed_invalid_border).len(), 0, "the language was not asked yet");
            shell.rest();
            shell.renaming.answer_edits(0, RenameChanges::InvalidName);
            shell.draw();
        }

        // Assert
        assert_eq!(shell.framed_with(|colors| colors.renamed_invalid_border).len(), 2, "{name}");
        assert_eq!(shell.filled_with(|colors| colors.renamed_place_typing).len(), 0);
        assert_eq!(shell.drawn(), json!([name, "invalid", [["Cart.cs", 2, 0]]]));
    }
}

/// Covers RENAME-014 and RENAME-015: the sign of a keyword is not drawn, and with an empty name nothing is left at the places.
#[test]
fn rename_marks_when_the_name_is_a_keyword_or_empty_should_draw_what_is_in_the_field() {
    // Arrange
    let mut shell = RenameShell::with_open_box().expect("the file opens");

    // Act
    shell.type_text("@class");
    let keyword = shell.drawn();
    shell.press("ctrl-a");
    shell.press("backspace");

    // Assert
    assert_eq!(keyword, json!(["class", "typing", [["Cart.cs", 2, 0]]]));
    assert_eq!(shell.drawn(), json!(["", "typing", [["Cart.cs", 2, 0]]]));
    assert_eq!(shell.filled_with(|colors| colors.renamed_place_typing).len(), 0, "an empty name has no width");
    assert!(shell.renaming.is_untouched());
}

/// Covers RENAME-016: the places in conflict get a dashed red frame once the language has told them, also those that are not renamed, and lose it with the
/// next key.
#[test]
fn rename_marks_when_the_name_is_taken_should_frame_the_places_in_conflict() {
    // Arrange
    let mut shell = RenameShell::with_open_box().expect("the file opens");
    let cart = shell.renaming.cart.clone();
    shell.type_text("other");
    shell.rest();
    let before = shell.framed_with(|colors| colors.renamed_conflict_border).len();

    // Act
    shell.answer(0, "other", vec![conflict(&cart, 22, 27), conflict(&cart, 17, 21)]);

    // Assert
    let framed = shell.framed_with(|colors| colors.renamed_conflict_border);
    assert_eq!((before, framed.len()), (0, 2), "{framed:?}");
    let wanted = to_color(Theme::dark().colors.renamed_conflict_border);
    let quads = shell.window.update(|window, _| window.painted_quads());
    assert!(quads.iter().filter(|quad| quad.border_color == wanted).all(|quad| quad.border_style == gpui::BorderStyle::Dashed));
    assert_eq!(shell.drawn(), json!(["other", "typing", [["Cart.cs", 2, 2]]]));
    shell.type_text("s");
    assert_eq!(shell.framed_with(|colors| colors.renamed_conflict_border).len(), 0);
}

/// Covers RENAME-018: giving up leaves no trace, whatever was typed.
#[test]
fn rename_marks_when_the_rename_is_given_up_should_leave_no_trace() {
    for name in ["ShoppingBasket", "1a", ""] {
        // Arrange
        let mut shell = RenameShell::new().expect("the file opens");
        let before = (shell.document(), shell.renaming.fixture.selection());
        shell.press("f2");
        shell.renaming.answer_all_places(0);
        shell.draw();
        shell.type_text(name);

        // Act
        shell.press("escape");

        // Assert
        assert_eq!((shell.document(), shell.renaming.fixture.selection()), before);
        assert_eq!((shell.state(), shell.looks_changed()), (Value::Null, (false, false)));
        let left: usize = [
            |colors: &ThemeColors| colors.renamed_start_typing,
            |colors: &ThemeColors| colors.renamed_place_typing,
            |colors: &ThemeColors| colors.renamed_place,
        ]
        .into_iter()
        .map(|color| shell.filled_with(color).len())
        .sum();
        assert_eq!(left, 0);
    }
}

/// Covers RENAME-011 and RENAME-018: a click behind a longer name goes to what is seen there, and the places keep the new name.
#[test]
fn rename_marks_when_the_text_is_clicked_should_put_the_caret_at_what_is_seen_there() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    // From here the box is below the last place.
    select(&shell.renaming.fixture, 18, 18);
    shell.draw();
    shell.press("f2");
    shell.renaming.answer_all_places(0);
    shell.draw();
    shell.type_text("ShoppingBasket");
    let place = shell.filled_with(|colors| colors.renamed_place_typing).first().copied().expect("the other place is marked");
    let character = place.size.width / 14.0;

    for (left, expected) in [(place.right() + character * 1.1, 22), (place.right() - character, 21), (place.left() + character, 17)] {
        // Act
        shell.window.simulate_click(point(left, place.center().y), Modifiers::none());
        shell.draw();

        // Assert
        assert_eq!(shell.renaming.fixture.selection(), (expected, expected));
        assert_eq!(shell.drawn(), json!(["ShoppingBasket", "typing", [["Cart.cs", 2, 0]]]));
    }
}

/// Covers RENAME-011 and RENAME-035: a text that is opened meanwhile in Peek Definition follows, unless it is another one than the text searched, and is left
/// out when it is closed.
#[test]
fn rename_marks_when_a_definition_is_peeked_at_should_be_in_its_text() {
    for (text, count) in [(SHELF, 1), ("class Shelf { Cart  cart; }\n", 0)] {
        // Arrange
        let mut shell = RenameShell::new().expect("the file opens");
        let_agent_in(&shell.renaming);
        fs::write(&shell.renaming.shelf, text).expect("the file is written");
        shell.renaming.service.set_symbol_locations(SymbolRelation::Definition, vec![location(&shell.renaming.shelf, 0, 14, 18)]);
        shell.run_for(AGENT, "edit.rename", &[]);
        shell.renaming.answer_all_places(0);
        shell.run_for(AGENT, "edit.set-new-name", &[("name", "Hamper")]);

        // Act
        shell.run_for(CommandOrigin::User, "edit.peek-definition", &[]);
        shell.renaming.fixture.settle();
        shell.draw();
        let peeked = shell.drawn();
        let marked = shell.filled_with(|colors| colors.renamed_place_typing).len();
        shell.run_for(CommandOrigin::User, "editor.peek-close", &[]);

        // Assert
        let files = if count == 0 { json!([["Cart.cs", 2, 0]]) } else { json!([["Cart.cs", 2, 0], ["Shelf.cs", 1, 0]]) };
        assert_eq!(peeked, json!(["Hamper", "typing", files]), "{text}");
        assert_eq!(marked, 1 + count);
        assert_eq!(shell.drawn(), json!(["Hamper", "typing", [["Cart.cs", 2, 0]]]));
        assert_eq!(fs::read_to_string(&shell.renaming.shelf).ok().as_deref(), Some(text));
    }
}

/// Covers RENAME-011: a document that is open behind the one with the box follows too, and its tab is marked, until it is closed.
#[test]
fn rename_marks_when_another_document_is_open_should_be_in_it_until_it_is_closed() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    let closed_later = shell.renaming.fixture.open("Shelf.cs", SHELF).expect("the file opens");
    let view = shell.active_editor().expect("the file is open in an editor");
    shell.renaming.fixture.open("Cart.cs", CART).expect("the file opens");
    select(&shell.renaming.fixture, 8, 8);
    shell.draw();
    shell.press("f2");
    shell.renaming.answer_all_places(0);
    shell.draw();

    // Act
    shell.type_text("Hamper");
    let opened = shell.drawn();
    let (has_marker, is_dirty) = shell.renaming.fixture.context.read(|app| (view.read(app).shows_modified_marker(), view.read(app).is_dirty()));
    drop(view);
    shell.run_for(CommandOrigin::User, "window.close-document", &[("path", &closed_later.to_string_lossy())]);

    // Assert
    assert_eq!(opened, json!(["Hamper", "typing", [["Cart.cs", 2, 0], ["Shelf.cs", 1, 0]]]));
    assert_eq!((has_marker, is_dirty), (true, false));
    assert_eq!(shell.drawn(), json!(["Hamper", "typing", [["Cart.cs", 2, 0]]]));
}

/// Covers RENAME-011: both panes of a split document take part.
#[test]
fn rename_marks_when_the_editor_is_split_should_be_in_both_panes() {
    // Arrange
    let mut shell = RenameShell::with_open_box().expect("the file opens");
    shell.type_text("Hamper");

    // Act
    shell.run_for(CommandOrigin::User, "window.split-editor", &[]);

    // Assert
    assert_eq!(shell.filled_with(|colors| colors.renamed_place_typing).len(), 2);
}

/// Covers RENAME-034 and RENAME-035: an agent is not told of places in a file that it may not read.
#[test]
fn rename_marks_when_an_agent_reads_should_leave_out_files_that_are_closed_to_it() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    let_agent_in(&shell.renaming);
    let outside = tempfile::tempdir().expect("a folder is made");
    shell.renaming.shelf = outside.path().join("Shelf.cs");
    fs::write(&shell.renaming.shelf, SHELF).expect("the file is written");
    let (outer, inner) = (shell.renaming.shelf.to_string_lossy().into_owned(), shell.renaming.cart.to_string_lossy().into_owned());
    for path in [&outer, &inner] {
        shell.run_for(CommandOrigin::User, "file.open-file", &[("path", path)]);
    }
    shell.press("f2");
    shell.renaming.answer_all_places(0);
    shell.draw();

    // Act
    let (as_person, as_agent) = (shell.drawn(), shell.drawn_for(AGENT));

    // Assert
    assert_eq!(as_person, json!([null, "start", [["Cart.cs", 2, 0], ["Shelf.cs", 1, 0]]]));
    assert_eq!(as_agent, json!([null, "start", [["Cart.cs", 2, 0]]]));
}

/// Covers RENAME-035 and SYNTAX-083: the marks stay while the places are asked for again, because the language services know more.
#[test]
fn rename_marks_when_the_places_are_asked_for_again_should_stay() {
    // Arrange
    let mut shell = RenameShell::with_open_box().expect("the file opens");
    shell.type_text("Hamper");

    // Act
    shell.renaming.fixture.context.update(LanguageKnowledge::mark_changed);
    shell.draw();
    let meanwhile = shell.filled_with(|colors| colors.renamed_place_typing).len();
    shell.renaming.answer_all_places(1);
    shell.draw();

    // Assert
    assert_eq!((meanwhile, shell.filled_with(|colors| colors.renamed_place_typing).len()), (1, 1));
    assert_eq!(shell.drawn(), json!(["Hamper", "typing", [["Cart.cs", 2, 0]]]));
}

/// Covers RENAME-012 and SYMHIGH-001: the marks of the symbol at the caret make way for those of the rename, and come back.
#[test]
fn rename_marks_when_the_symbol_at_the_caret_is_marked_should_take_its_place() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    shell.renaming.service.highlight_name("Cart");
    let symbol_marks = |shown: &mut RenameShell| {
        wait(&shown.renaming.fixture, 1_000);
        shown.renaming.fixture.state().pointer("/symbolHighlights/symbol").and_then(Value::as_array).map(Vec::len)
    };
    select(&shell.renaming.fixture, 18, 18);
    let before = symbol_marks(&mut shell);

    // Act
    shell.press("f2");
    shell.renaming.answer_all_places(0);
    let meanwhile = symbol_marks(&mut shell);
    shell.press("escape");

    // Assert
    assert_eq!((before, meanwhile, symbol_marks(&mut shell)), (Some(2), Some(0), Some(2)));
}

/// Covers RENAME-011: the document's side of a comparison takes part, and the names of the comparison are marked too, until the rename is given up.
#[test]
fn rename_marks_when_a_document_is_compared_should_mark_the_comparison_too() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    let compared = shell.renaming.shelf.clone();
    let comparison = ComparisonWithFile {
        earlier_path: compared.clone(),
        file: compared,
        earlier_version: "a1b2c3d4".into(),
        earlier_text: TextFile { text: "class Shelf { }\n".to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
        version: "Working tree".into(),
    };
    shell.renaming.fixture.context.update(|app| comparison.open(app)).expect("the comparison opens");
    shell.renaming.fixture.settle();
    let view = shell.renaming.fixture.context.read(|app| active_document(app)?.main_view(app).downcast::<ComparisonDocument>().ok());
    let view = view.expect("the comparison is the active document");
    let title = |shown: &RenameShell| shown.renaming.fixture.context.read(|app| view.read(app).title().to_string());
    let before = title(&shell);
    let renamed_file = shell.renaming.cart.to_string_lossy().into_owned();
    shell.run_for(CommandOrigin::User, "file.open-file", &[("path", &renamed_file)]);
    shell.press("f2");
    shell.renaming.answer_all_places(0);
    shell.draw();

    // Act
    shell.type_text("Hamper");
    let (drawn, meanwhile) = (shell.drawn(), title(&shell));
    shell.press("escape");

    // Assert
    assert_eq!(drawn, json!(["Hamper", "typing", [["Cart.cs", 2, 0], ["Shelf.cs", 1, 0]]]));
    assert_eq!((meanwhile, title(&shell)), (format!("{before}*"), before));
}
