//! Integration tests for the settings of the page Text Editor > General about the margins of the editor: which are there, and that everything placed by them
//! agrees with what is drawn (OPTEDITOR-001).

use std::{slice, sync::Arc};

use gpui::{Bounds, Modifiers, Pixels, Point, point, px};
use rustide_language::{CompletionItemKind, InheritanceMarginItem, InheritanceRelationship, InheritanceTarget, fixtures::FakeLanguageService};
use rustide_text::LineIndex;
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::click,
    text_surface_shell::{SurfaceShell, WITH_ICON, line_range, place_of, surface_of},
    track_changes::{choose, painted_marks, replace},
};

/// Whether the margin with the change marks is there.
const SELECTION_MARGIN: &str = "editor.selection-margin";

/// Whether the margin with the icons of breakpoints is there.
const INDICATOR_MARGIN: &str = "editor.indicator-margin";

/// A text with a region of three lines at its beginning.
const REGION: &str = "a {\n    b;\n}\nlast\n";

/// Returns the middle of the first character of the line `line`, counted from 1.
fn first_character(shell: &mut SurfaceShell, line: usize) -> Point<Pixels> {
    let start = line_range(&shell.fixture.text(), line).start;
    place_of(shell, start..start + 1)
}

/// Returns the part of the active document's text that is selected.
fn selected(shell: &SurfaceShell) -> String {
    let (anchor, head) = shell.fixture.selection();
    let offset = |place: u64| usize::try_from(place).unwrap_or(usize::MAX);
    shell.fixture.text().get(offset(anchor)..offset(head)).unwrap_or_default().to_owned()
}

/// Returns whether the first region of the active document is collapsed.
fn is_first_region_collapsed(fixture: &EditorFixture) -> bool {
    fixture.state().pointer("/regions/0/isCollapsed").and_then(Value::as_bool).unwrap_or_default()
}

/// Covers EDITOR-009, EDITOR-007 and EDITOR-038: without the selection margin the text moves left, the marks of the margin and their tooltips are gone, and
/// those of the scroll bar stay.
#[test]
fn selection_margin_when_changed_should_move_the_text_and_take_only_the_marks_of_the_margin_away() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "one\ntwo\n").expect("the document opens");
    replace(&mut shell, 0, 3, "ONE");
    let with = (first_character(&mut shell, 2), painted_marks(&mut shell));
    let tooltip_with = shell.window.debug_bounds("editor-change-mark-0");

    // Act
    choose(&mut shell, SELECTION_MARGIN, false);
    let without = (first_character(&mut shell, 2), painted_marks(&mut shell));
    let tooltip_without = shell.window.debug_bounds("editor-change-mark-0");
    choose(&mut shell, SELECTION_MARGIN, true);

    // Assert
    assert!(without.0.x < with.0.x && without.0.y == with.0.y, "{with:?}, {without:?}");
    assert_eq!(without.1, (0, with.1.1));
    assert!(with.1.0 > 0 && with.1.1 > 0 && tooltip_with.is_some() && tooltip_without.is_none());
    assert_eq!((first_character(&mut shell, 2), painted_marks(&mut shell)), with);
}

/// Covers OPTEDITOR-001, EDITOR-009, EDITOR-014 and EDITOR-059: whatever margins are there, a click on the text places the caret where it is drawn, one on
/// the glyph of a region collapses it, and one on the number of a line selects the line.
#[test]
fn click_when_margins_are_gone_should_meet_what_is_drawn_there() {
    for (selection_margin, indicator_margin) in [(true, true), (false, true), (true, false), (false, false)] {
        // Arrange
        let case = format!("selection margin: {selection_margin}, indicator margin: {indicator_margin}");
        let mut shell = SurfaceShell::new("Region.cs", REGION).expect("the document opens");
        shell.fixture.wait_for_structure();
        choose(&mut shell, SELECTION_MARGIN, selection_margin);
        choose(&mut shell, INDICATOR_MARGIN, indicator_margin);
        let metrics = Theme::dark().metrics;
        let text = first_character(&mut shell, 4);
        let header = first_character(&mut shell, 1);
        let character = place_of(&mut shell, 1..2).x - header.x;
        let text_left = header.x - character / 2.0;
        let glyph = point(text_left - px(metrics.editor_text_inset.get() + metrics.editor_outlining_margin.get() / 2.0), header.y);
        let number = point(glyph.x - px(metrics.editor_outlining_margin.get()) - px(metrics.editor_change_mark_width.get()), text.y);

        // Act
        click(&mut shell, text, Modifiers::default());
        let caret = shell.fixture.selection();
        click(&mut shell, number, Modifiers::default());
        let line = selected(&shell);
        click(&mut shell, glyph, Modifiers::default());

        // Assert
        let start = u64::try_from(line_range(REGION, 4).start).expect("the text is short");
        assert!(caret.0 == caret.1 && (start..=start + 1).contains(&caret.0), "{case}: {caret:?}");
        assert_eq!(line, "last\n", "{case}");
        assert!(is_first_region_collapsed(&shell.fixture), "{case}");
    }
}

/// Marks the second line with an icon, and returns where the first character of the text is, how much of the indicator margin is painted, and whether the icon
/// is drawn.
fn indicator_margin_of(shell: &mut SurfaceShell) -> (Point<Pixels>, usize, bool) {
    let text = first_character(shell, 1);
    shell.mark(&WITH_ICON, slice::from_ref(&(4..7)));
    let strip = shell.painted(|colors| colors.indicator_margin).iter().filter(|quad| quad.bounds.size.width.as_f32() > 0.0).count();
    (text, strip, shell.window.debug_bounds("editor-mark-icon-2").is_some())
}

/// Returns where the inheritance icon of the first line, the bottom bar and the first character of the text are, or `None` when the icon is not drawn.
fn inheritance_icon_of(shell: &mut SurfaceShell) -> Option<(Bounds<Pixels>, Bounds<Pixels>, Point<Pixels>)> {
    let text = first_character(shell, 1);
    Some((shell.window.debug_bounds("editor-inheritance-icon-1")?, shell.window.debug_bounds("editor-bottom-bar")?, text))
}

/// Covers EDITOR-003 and DEBUGRUN-040: without the indicator margin its strip and the icons of marks in it are gone, and everything else moves left.
#[test]
fn indicator_margin_when_changed_should_take_its_strip_and_icons_away_and_move_the_text() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "one\ntwo\n").expect("the document opens");
    let with = indicator_margin_of(&mut shell);

    // Act
    choose(&mut shell, INDICATOR_MARGIN, false);
    let without = indicator_margin_of(&mut shell);
    choose(&mut shell, INDICATOR_MARGIN, true);

    // Assert
    let strip = px(Theme::dark().metrics.editor_indicator_margin.get());
    assert!((with.0.x - without.0.x - strip).abs() < px(1.0), "{with:?}, {without:?}");
    assert_eq!(((with.1 > 0, with.2), (without.1, without.2)), ((true, true), (0, false)));
    assert_eq!(indicator_margin_of(&mut shell), with);
}

/// Covers EDITOR-003 and INHERIT-008: inheritance icons that are combined with the indicator margin get a strip of their own when that margin is gone.
#[test]
fn indicator_margin_when_off_should_leave_combined_inheritance_icons_beside_the_numbers() {
    // Arrange
    let mut shell = SurfaceShell::new("Other.txt", "x").expect("the document opens");
    let service = Arc::new(FakeLanguageService::default());
    let base = InheritanceTarget { relationship: InheritanceRelationship::BaseType, name: "Base".to_owned(), kind: CompletionItemKind::Class, place: None };
    let item = InheritanceMarginItem { line: LineIndex::new(0), name: "Item".to_owned(), kind: CompletionItemKind::Class, title: None, targets: vec![base] };
    service.inherit(vec![item]);
    shell.fixture.classify_csharp_semantically_with(&service);
    shell.fixture.choose_setting("editor.combine-inheritance-margin-with-indicator-margin", json!(true));
    shell.fixture.open("Item.cs", "class Item : Base { }\n").expect("the file opens");
    shell.fixture.settle();
    shell.draw();
    shell.surface = surface_of(&shell.fixture).expect("the document shows a text");
    let (_, _, text_with) = inheritance_icon_of(&mut shell).expect("the icon is shown in the indicator margin");

    // Act
    choose(&mut shell, INDICATOR_MARGIN, false);
    let (icon, editor, text) = inheritance_icon_of(&mut shell).expect("the icon is still shown");

    // Assert
    assert!(icon.left() >= editor.left() && icon.right() < text.x, "{icon:?} is beside the text at {text:?}");
    assert_ne!(text, text_with, "the text moved");
}
