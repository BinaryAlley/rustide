//! Integration tests for what the editor inside a peek view keeps when its text is put in place anew (specs/editor/peek-definition.md, PEEK-006): a tab
//! opens on its file, so that it shows the text of that tab, or the tab closes, so that it reads the file again. Everything that is not its text stays:
//! the regions that are collapsed, the lines in view, and every caret and selection.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::ClipboardItem;
use rustide_commands::CommandOutcome;
use rustide_editor::BraceStructureProvider;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{peeking_fixture_on, run_peek},
    peek_definition_followed_text::inside,
};

/// The text of the document that is peeked from: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\nclass Other;\n";

/// What the editor inside shows of `Target.cs`, as the fixture writes it, from the line above the definition on, while the block of the definition is
/// collapsed.
const COLLAPSED: &str = "// second\nclass Target {\n// after\n";

/// What the editor inside shows of `Target.cs` while the block of the definition is collapsed and the line below the block is at the top.
const BELOW_COLLAPSED: &str = "// after\n";

/// The name `Target` and the name `Deeper` in `Target.cs`, as the fixture writes it: where each begins and ends.
const NAMES: [(&str, &str); 2] = [("25", "31"), ("38", "44")];

/// Returns a fixture with a peek view from `Use.cs` on the definition in `Target.cs`, whose blocks can be collapsed, with the paths of both files. The
/// editor inside has the keyboard. With `has_tab`, a tab is open on `Target.cs` behind that of `Use.cs`, and the editor inside shows the text of that
/// tab.
///
/// # Errors
///
/// Returns why the shell could not be set up or a file could not be written or opened.
fn peeking(has_tab: bool) -> Result<(EditorFixture, String, PathBuf), String> {
    let (fixture, _service, target) = peeking_fixture_on(USE)?;
    fixture.register_structure_provider(|path| path.extension().is_some_and(|extension| extension == "cs"), Arc::new(BraceStructureProvider));
    let use_path = fixture.active_path().ok_or("no document is active")?;
    if has_tab {
        open_tab_behind(&fixture, &target, &use_path);
    }
    run_peek(&fixture);
    fixture.wait_for_structure();
    Ok((fixture, use_path, target))
}

/// Opens a tab on `target` and comes back to the tab of `host`.
fn open_tab_behind(fixture: &EditorFixture, target: &Path, host: &str) {
    fixture.run("file.open-file", &[("path", &target.to_string_lossy())]);
    fixture.settle();
    fixture.run("file.open-file", &[("path", host)]);
    fixture.settle();
}

/// Returns the state of the editor inside right now, and again once the regions of its text were found anew.
fn inside_now_and_later(fixture: &EditorFixture) -> [(&'static str, Value); 2] {
    let now = inside(fixture);
    fixture.wait_for_structure();
    [("at once", now), ("once the regions were found anew", inside(fixture))]
}

/// Collapses the block of the definition in the editor inside and scrolls it down by two rows, so that the line below the block is at the top. Returns
/// the state of the editor inside then.
fn scrolled_below_the_collapsed_block(fixture: &EditorFixture) -> Value {
    fixture.run("editor.toggle-outlining-at-line", &[("line", "3")]);
    fixture.run("editor.scroll-line-down", &[]);
    fixture.run("editor.scroll-line-down", &[]);
    inside(fixture)
}

/// Selects both of [`NAMES`] in the part of the active document that has the keyboard, the second one last.
fn select_both_names(fixture: &EditorFixture) {
    let [first, second] = NAMES;
    fixture.run("editor.set-selection", &[("anchor", first.0), ("head", first.1)]);
    fixture.run("edit.insert-caret", &[("anchor", second.0), ("head", second.1)]);
}

/// Returns what Copy takes from the part of the active document that has the keyboard, or `None` when it takes nothing.
fn copied(fixture: &EditorFixture) -> Option<String> {
    fixture.context.write_to_clipboard(ClipboardItem::new_string(String::new()));
    fixture.run("edit.copy", &[]);
    fixture.context.read_from_clipboard().and_then(|item| item.text()).filter(|text| !text.is_empty())
}

/// Covers PEEK-006 and the edge case of the document that is hidden behind another tab and shown again: when a tab opens on the file of the editor
/// inside, the block that was collapsed there stays collapsed, and the same lines stay in view.
#[test]
fn peek_view_when_a_tab_opens_on_its_file_should_keep_the_collapsed_regions_of_the_editor_inside() {
    // Arrange
    let (fixture, use_path, target) = peeking(false).expect("the fixture can be set up");
    let collapsed = fixture.run("editor.toggle-outlining-at-line", &[("line", "3")]);
    let before = inside(&fixture);

    // Act
    open_tab_behind(&fixture, &target, &use_path);

    // Assert
    assert_eq!(collapsed, CommandOutcome::Completed);
    assert_eq!((&before["textFrom"], &before["visibleText"]), (&json!("file"), &json!(COLLAPSED)), "the block was collapsed in the editor inside: {before}");
    for (moment, after) in inside_now_and_later(&fixture) {
        assert_eq!(after["textFrom"], json!("document"), "{moment}: the editor inside shows the text of the tab: {after}");
        assert_eq!(after["visibleText"], before["visibleText"], "{moment}: the block stays collapsed: {after}");
        assert_eq!(after["firstVisibleLine"], before["firstVisibleLine"], "{moment}: the line at the top stays where it is: {after}");
        assert_eq!(after["definitionLines"], before["definitionLines"], "{moment}: the bar stays beside the definition: {after}");
    }
}

/// Covers PEEK-006: when the tab closes whose text the editor inside showed, the block that was collapsed there stays collapsed in the text that is read
/// from the file, and the same lines stay in view.
#[test]
fn peek_view_when_the_tab_of_its_file_closes_should_keep_the_collapsed_regions_of_the_editor_inside() {
    // Arrange
    let (fixture, _use_path, target) = peeking(true).expect("the fixture can be set up");
    let collapsed = fixture.run("editor.toggle-outlining-at-line", &[("line", "3")]);
    let before = inside(&fixture);

    // Act
    let closed = fixture.run("window.close-document", &[("path", &target.to_string_lossy())]);
    fixture.settle();

    // Assert
    assert_eq!((collapsed, closed), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(
        (&before["textFrom"], &before["visibleText"]),
        (&json!("document"), &json!(COLLAPSED)),
        "the block was collapsed in the editor inside: {before}"
    );
    for (moment, after) in inside_now_and_later(&fixture) {
        assert_eq!((&after["textFrom"], &after["status"]), (&json!("file"), &json!("ready")), "{moment}: the file was read again: {after}");
        assert_eq!(after["visibleText"], before["visibleText"], "{moment}: the block stays collapsed: {after}");
        assert_eq!(after["firstVisibleLine"], before["firstVisibleLine"], "{moment}: the line at the top stays where it is: {after}");
        assert_eq!(after["definitionLines"], before["definitionLines"], "{moment}: the bar stays beside the definition: {after}");
    }
}

/// Covers PEEK-006 and the edge case of the document that is hidden behind another tab and shown again: when a tab opens on the file of the editor
/// inside, which is scrolled to below a collapsed block, the same lines stay in view.
#[test]
fn peek_view_when_a_tab_opens_on_its_file_should_keep_the_lines_in_view_of_the_editor_inside() {
    // Arrange
    let (fixture, use_path, target) = peeking(false).expect("the fixture can be set up");
    let before = scrolled_below_the_collapsed_block(&fixture);

    // Act
    open_tab_behind(&fixture, &target, &use_path);

    // Assert
    assert_eq!((&before["textFrom"], &before["visibleText"]), (&json!("file"), &json!(BELOW_COLLAPSED)), "the line below the block was at the top: {before}");
    for (moment, after) in inside_now_and_later(&fixture) {
        assert_eq!(after["textFrom"], json!("document"), "{moment}: the editor inside shows the text of the tab: {after}");
        assert_eq!(after["firstVisibleLine"], before["firstVisibleLine"], "{moment}: the line at the top stays where it is: {after}");
        assert_eq!(after["visibleText"], before["visibleText"], "{moment}: the same lines are in view: {after}");
    }
}

/// Covers PEEK-006: when the tab closes whose text the editor inside showed, which is scrolled to below a collapsed block, the same lines stay in view
/// of the text that is read from the file.
#[test]
fn peek_view_when_the_tab_of_its_file_closes_should_keep_the_lines_in_view_of_the_editor_inside() {
    // Arrange
    let (fixture, _use_path, target) = peeking(true).expect("the fixture can be set up");
    let before = scrolled_below_the_collapsed_block(&fixture);

    // Act
    let closed = fixture.run("window.close-document", &[("path", &target.to_string_lossy())]);
    fixture.settle();

    // Assert
    assert_eq!(closed, CommandOutcome::Completed);
    assert_eq!(
        (&before["textFrom"], &before["visibleText"]),
        (&json!("document"), &json!(BELOW_COLLAPSED)),
        "the line below the block was at the top: {before}"
    );
    for (moment, after) in inside_now_and_later(&fixture) {
        assert_eq!((&after["textFrom"], &after["status"]), (&json!("file"), &json!("ready")), "{moment}: the file was read again: {after}");
        assert_eq!(after["firstVisibleLine"], before["firstVisibleLine"], "{moment}: the line at the top stays where it is: {after}");
        assert_eq!(after["visibleText"], before["visibleText"], "{moment}: the same lines are in view: {after}");
    }
}

/// Covers PEEK-006 and the edge case of the document that is hidden behind another tab and shown again: when a tab opens on the file of the editor
/// inside, every selection of the editor inside stays, not only the main one.
#[test]
fn peek_view_when_a_tab_opens_on_its_file_should_keep_the_further_selections_of_the_editor_inside() {
    // Arrange
    let (fixture, use_path, target) = peeking(false).expect("the fixture can be set up");
    select_both_names(&fixture);
    let (before, copied_before) = (inside(&fixture), copied(&fixture));

    // Act
    open_tab_behind(&fixture, &target, &use_path);

    // Assert
    let after = inside(&fixture);
    assert_eq!(copied_before.as_deref(), Some("Target\nDeeper"), "both names were selected in the editor inside");
    assert_eq!(after["textFrom"], json!("document"), "the editor inside shows the text of the tab: {after}");
    assert_eq!(after["selection"], before["selection"], "the main selection stays: {after}");
    assert_eq!(copied(&fixture), copied_before, "and so does the other one: Copy takes both names as before");
}

/// Covers PEEK-006: when the tab closes whose text the editor inside showed, every selection of the editor inside stays in the text that is read from the
/// file, not only the main one.
#[test]
fn peek_view_when_the_tab_of_its_file_closes_should_keep_the_further_selections_of_the_editor_inside() {
    // Arrange
    let (fixture, _use_path, target) = peeking(true).expect("the fixture can be set up");
    select_both_names(&fixture);
    let (before, copied_before) = (inside(&fixture), copied(&fixture));

    // Act
    let closed = fixture.run("window.close-document", &[("path", &target.to_string_lossy())]);
    fixture.settle();

    // Assert
    let after = inside(&fixture);
    assert_eq!(closed, CommandOutcome::Completed);
    assert_eq!(copied_before.as_deref(), Some("Target\nDeeper"), "both names were selected in the editor inside");
    assert_eq!((&after["textFrom"], &after["status"]), (&json!("file"), &json!("ready")), "the file was read again: {after}");
    assert_eq!(after["selection"], before["selection"], "the main selection stays: {after}");
    assert_eq!(copied(&fixture), copied_before, "and so does the other one: Copy takes both names as before");
}
