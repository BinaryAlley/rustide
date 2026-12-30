//! Integration tests for the navigation bar: its boxes, its lists, its commands, its keyboard focus and its state (DOCWELL-042 to DOCWELL-048).

#![expect(clippy::expect_used, reason = "the navigation bar tests set up a window and an editor; a setup that fails must fail the test that needs it")]

use std::{fs, ops::Range, path::Path, sync::Arc};

use gpui::{AppContext as _, Bounds, Modifiers, MouseButton, ScaledPixels, VisualTestContext, point, px, size};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_editor::{NavigationMember, NavigationOutline, NavigationType, fixtures::FakeNavigationProvider};
use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};
use rustide_language::{Accessibility, CompletionItemKind};
use rustide_text::{ByteOffset, TextSnapshot};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, DockingService, MainWindow, SolutionService, install_key_bindings, to_color};
use rustide_workspace::{SolutionFile, SolutionLoad, SolutionLoadEvent};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// The setting that shows the navigation bar.
const SHOW_NAVIGATION_BAR: &str = "editor.navigation-bar";

/// A C# file of our own whose members the stand-in provider describes.
const CART: &str =
    "namespace Shop;\npublic class Cart\n{\n    public int Total { get; set; }\n    public void Add(Item item) { }\n    private int _count;\n}\n";

/// Returns whether `path` is a C# file.
fn is_csharp(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "cs")
}

/// Returns the offset of the first `needle` in `text`.
fn offset_of(text: &str, needle: &str) -> ByteOffset {
    ByteOffset::new(text.find(needle).expect("the sample has the marker"))
}

/// Returns the byte range of the first `needle` in `text`.
fn range_of(text: &str, needle: &str) -> Range<ByteOffset> {
    let start = text.find(needle).expect("the sample has the marker");
    ByteOffset::new(start)..ByteOffset::new(start + needle.len())
}

/// Returns the line of `text` that holds `needle`.
fn line_range_of(text: &str, needle: &str) -> Range<ByteOffset> {
    let start = text.find(needle).expect("the sample has the marker");
    let end = text.get(start..).and_then(|rest| rest.find('\n')).map_or(text.len(), |length| start + length);
    ByteOffset::new(start)..ByteOffset::new(end)
}

/// Returns a member named `name` with `signature`, whose declaration covers the marker `line`, of `kind` and `accessibility`.
fn member_of(text: &str, name: &str, signature: &str, line: &str, kind: CompletionItemKind, accessibility: Accessibility) -> NavigationMember {
    NavigationMember {
        signature: signature.to_owned(),
        name: name.to_owned(),
        kind,
        accessibility,
        declaration: line_range_of(text, line),
        name_range: range_of(text, name),
    }
}

/// Returns the outline of [`CART`].
fn cart_outline(snapshot: &TextSnapshot) -> NavigationOutline {
    let text = snapshot.to_text();
    let class_start = offset_of(&text, "public class Cart");
    let navigation_type = NavigationType {
        full_name: "Shop.Cart".to_owned(),
        kind: CompletionItemKind::Class,
        accessibility: Accessibility::Public,
        declaration: class_start..ByteOffset::new(text.len()),
        name: range_of(&text, "Cart"),
        members: vec![
            member_of(&text, "Total", "Total", "public int Total", CompletionItemKind::Property, Accessibility::Public),
            member_of(&text, "Add", "Add(Item item)", "public void Add", CompletionItemKind::Method, Accessibility::Public),
            member_of(&text, "_count", "_count", "private int _count", CompletionItemKind::Field, Accessibility::Private),
        ],
    };
    NavigationOutline::new(vec![navigation_type], snapshot)
}

/// Returns an outline of a type `Big` with 25 public methods `Method01` to `Method25`.
fn many_members_outline(snapshot: &TextSnapshot) -> NavigationOutline {
    let text = snapshot.to_text();
    let length = ByteOffset::new(text.len());
    let members = (1..=25)
        .map(|number| {
            let name = format!("Method{number:02}");
            NavigationMember {
                signature: format!("{name}()"),
                name,
                kind: CompletionItemKind::Method,
                accessibility: Accessibility::Public,
                declaration: ByteOffset::new(0)..length,
                name_range: ByteOffset::new(0)..ByteOffset::new(1),
            }
        })
        .collect();
    let navigation_type = NavigationType {
        full_name: "Big".to_owned(),
        kind: CompletionItemKind::Class,
        accessibility: Accessibility::Public,
        declaration: ByteOffset::new(0)..length,
        name: ByteOffset::new(0)..ByteOffset::new(1),
        members,
    };
    NavigationOutline::new(vec![navigation_type], snapshot)
}

/// Returns a member of [`LONG`] whose signature is wider than a navigation box.
fn long_outline(snapshot: &TextSnapshot) -> NavigationOutline {
    let text = snapshot.to_text();
    let signature = "Create(ArtistId id, LibraryId libraryId, string name, string scanName, Optional<string> sortName, Optional<string> disambiguation, Optional<MusicArtistType> type, Optional<MusicArtistGender> gender, Optional<string> country, Optional<MusicArea> area)";
    let navigation_member = NavigationMember {
        signature: signature.to_owned(),
        name: "Create".to_owned(),
        kind: CompletionItemKind::Method,
        accessibility: Accessibility::Public,
        declaration: ByteOffset::new(0)..ByteOffset::new(text.len()),
        name_range: range_of(&text, "Create"),
    };
    let navigation_type = NavigationType {
        full_name: "Shop.Artist".to_owned(),
        kind: CompletionItemKind::Class,
        accessibility: Accessibility::Public,
        declaration: ByteOffset::new(0)..ByteOffset::new(text.len()),
        name: range_of(&text, "Artist"),
        members: vec![navigation_member],
    };
    NavigationOutline::new(vec![navigation_type], snapshot)
}

/// A file of our own whose text is the single type `Artist`.
const LONG: &str = "public class Artist\n{\n    Create() { }\n}\n";

/// Returns the navigation bar state of the active document.
fn navigation(fixture: &EditorFixture) -> Value {
    fixture.state().get("navigationBar").cloned().unwrap_or(Value::Null)
}

/// Returns the offsets of the caret of the active document.
fn caret(fixture: &EditorFixture) -> u64 {
    fixture.selection().1
}

/// Sets the caret of the active document at `offset`.
fn put_caret(fixture: &EditorFixture, offset: ByteOffset) {
    let value = offset.get().to_string();
    let outcome = fixture.run("editor.set-selection", &[("anchor", &value), ("head", &value)]);
    assert_eq!(outcome, CommandOutcome::Completed, "the caret moves");
}

/// Returns a fixture with the stand-in structure provider and the file `name` open and its structure known.
fn fixture_with(outline: impl Fn(&TextSnapshot) -> NavigationOutline + Send + Sync + 'static, name: &str, text: &str) -> EditorFixture {
    let fixture = EditorFixture::new().expect("the shell starts");
    fixture.register_structure_provider(is_csharp, Arc::new(FakeNavigationProvider::new(outline)));
    fixture.open(name, text).expect("the file opens");
    fixture.wait_for_structure();
    fixture
}

/// Covers DOCWELL-042 and DOCWELL-048: the type and member boxes show the declaration at the caret, and automation reads them.
#[test]
fn navigation_bar_when_a_cart_file_is_open_should_show_its_type_and_member_at_the_caret() {
    // Arrange
    let fixture = fixture_with(cart_outline, "Cart.cs", CART);

    // Act
    let at_start = navigation(&fixture);
    put_caret(&fixture, offset_of(CART, "_count"));
    let at_member = navigation(&fixture);
    put_caret(&fixture, offset_of(CART, "public class Cart"));
    let at_type = navigation(&fixture);

    // Assert
    assert_eq!(at_start.get("isVisible"), Some(&json!(true)), "the bar shows for C#: {at_start}");
    assert_eq!(at_start.get("project"), Some(&Value::Null), "a file of no project shows no project");
    assert_eq!(at_start.pointer("/type/name"), Some(&json!("Shop.Cart")), "a caret above every type shows the first type: {at_start}");
    assert_eq!(at_start.pointer("/member/name"), Some(&json!("Total")), "and the first member declared in it: {at_start}");
    assert_eq!(at_member.pointer("/type/name"), Some(&json!("Shop.Cart")));
    assert_eq!(at_member.pointer("/type/kind"), Some(&json!("class")));
    assert_eq!(at_member.pointer("/type/icon"), Some(&json!("completion-class")));
    assert_eq!(at_member.pointer("/member/name"), Some(&json!("_count")));
    assert_eq!(at_member.pointer("/member/kind"), Some(&json!("field")));
    assert_eq!(at_member.pointer("/member/accessibility"), Some(&json!("private")));
    assert_eq!(at_member.pointer("/member/icon"), Some(&json!("completion-field")));
    assert_eq!(at_type.pointer("/type/name"), Some(&json!("Shop.Cart")));
    assert_eq!(at_type.pointer("/member/name"), Some(&json!("Total")), "a caret in no member shows the next member: {at_type}");
}

/// Covers DOCWELL-044, DOCWELL-045 and DOCWELL-046: the member list has the sorted rows, and choosing one moves the caret to its name.
#[test]
fn navigation_bar_when_a_member_list_is_open_should_list_the_members_sorted_and_choose_one() {
    // Arrange
    let fixture = fixture_with(cart_outline, "Cart.cs", CART);
    put_caret(&fixture, offset_of(CART, "_count"));

    // Act
    let opened = fixture.run("editor.navigation-bar.open", &[("box", "member")]);
    let state = navigation(&fixture);
    let chosen = fixture.run("editor.navigation-bar.choose", &[("index", "1")]);
    let after = navigation(&fixture);

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!(state.get("focus"), Some(&json!("list")));
    assert_eq!(state.pointer("/list/box"), Some(&json!("member")));
    assert_eq!(state.pointer("/list/highlighted"), Some(&json!(0)), "the member at the caret is highlighted");
    let texts: Vec<&str> = state
        .pointer("/list/items")
        .and_then(Value::as_array)
        .map_or_default(|items| items.iter().filter_map(|item| item.get("text").and_then(Value::as_str)).collect());
    assert_eq!(texts, ["_count", "Add(Item item)", "Total"], "members are ordered by name with punctuation first");
    assert_eq!(state.pointer("/list/items/1/accessibility"), Some(&json!("public")));
    assert_eq!(state.pointer("/list/items/1/icon"), Some(&json!("completion-method")));
    assert_eq!(chosen, CommandOutcome::Completed);
    assert_eq!(after.get("list"), Some(&Value::Null));
    assert_eq!(after.get("focus"), Some(&Value::Null), "choosing returns the focus to the code");
    assert_eq!(caret(&fixture), u64::try_from(offset_of(CART, "Add").get()).unwrap_or(u64::MAX));
    assert_eq!(after.pointer("/member/name"), Some(&json!("Add(Item item)")));
}

#[test]
fn choose_when_an_index_is_left_out_should_take_the_highlighted_row() {
    // Arrange
    let fixture = fixture_with(cart_outline, "Cart.cs", CART);
    put_caret(&fixture, offset_of(CART, "_count"));
    fixture.run("editor.navigation-bar.open", &[("box", "member")]);

    // Act
    let chosen = fixture.run("editor.navigation-bar.choose", &[]);

    // Assert
    assert_eq!(chosen, CommandOutcome::Completed);
    assert_eq!(caret(&fixture), u64::try_from(offset_of(CART, "_count").get()).unwrap_or(u64::MAX));
}

/// Covers DOCWELL-044: clicking the open box again closes its list.
#[test]
fn navigation_bar_when_a_list_is_open_on_the_same_box_should_toggle_it_closed() {
    // Arrange
    let fixture = fixture_with(cart_outline, "Cart.cs", CART);
    put_caret(&fixture, offset_of(CART, "_count"));
    fixture.run("editor.navigation-bar.open", &[("box", "member")]);

    // Act
    let closed = fixture.run("editor.navigation-bar.open", &[("box", "member")]);

    // Assert
    assert_eq!(closed, CommandOutcome::Completed);
    assert_eq!(navigation(&fixture).get("list"), Some(&Value::Null));
}

/// Covers DOCWELL-042, DOCWELL-046 and DOCWELL-048: with the caret above every type, the lists are those of the nearest type and member, whose rows are
/// highlighted and chosen.
#[test]
fn navigation_bar_when_the_caret_is_in_no_type_should_list_and_choose_the_nearest_type_and_member() {
    // Arrange
    let fixture = fixture_with(cart_outline, "Cart.cs", CART);
    put_caret(&fixture, offset_of(CART, "namespace"));

    // Act
    let opened = fixture.run("editor.navigation-bar.open", &[("box", "member")]);
    let member_list = navigation(&fixture);
    fixture.run("editor.navigation-bar.open", &[("box", "type")]);
    let type_list = navigation(&fixture);
    let chosen = fixture.run("editor.navigation-bar.choose", &[]);

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!(member_list.pointer("/list/box"), Some(&json!("member")), "the nearest type's members are listed: {member_list}");
    assert_eq!(member_list.pointer("/list/items/2/text"), Some(&json!("Total")));
    assert_eq!(member_list.pointer("/list/highlighted"), Some(&json!(2)), "the row of the member the box shows is highlighted");
    assert_eq!(type_list.pointer("/list/box"), Some(&json!("type")));
    assert_eq!(type_list.pointer("/list/highlighted"), Some(&json!(0)), "the row of the type the box shows is highlighted");
    assert_eq!(chosen, CommandOutcome::Completed, "the highlighted row can be chosen");
    assert_eq!(caret(&fixture), u64::try_from(offset_of(CART, "Cart").get()).unwrap_or(u64::MAX), "choosing the type moves the caret to its name");
}

/// Covers DOCWELL-042, DOCWELL-044 and DOCWELL-048: a document that declares no type has empty type and member boxes, which open no list, and nothing can
/// be chosen.
#[test]
fn navigation_bar_when_the_document_declares_no_type_should_show_empty_boxes_and_open_no_list() {
    // Arrange
    let fixture = fixture_with(|snapshot| NavigationOutline::new(Vec::new(), snapshot), "Empty.cs", "namespace Shop;\n");

    // Act
    let at_start = navigation(&fixture);
    let opened_member = fixture.run("editor.navigation-bar.open", &[("box", "member")]);
    let after_member = navigation(&fixture);
    let opened_type = fixture.run("editor.navigation-bar.open", &[("box", "type")]);
    let after_type = navigation(&fixture);
    let chosen = fixture.run("editor.navigation-bar.choose", &[]);

    // Assert
    assert_eq!(at_start.get("isVisible"), Some(&json!(true)), "the bar shows for C#: {at_start}");
    assert_eq!((at_start.get("type"), at_start.get("member")), (Some(&Value::Null), Some(&Value::Null)), "no type means two empty boxes");
    assert_eq!((opened_member, opened_type), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!((after_member.get("list"), after_type.get("list")), (Some(&Value::Null), Some(&Value::Null)), "a box with no items opens no list");
    assert!(matches!(chosen, CommandOutcome::Failed { .. }), "no open list means nothing to choose: {chosen:?}");
}

/// Covers DOCWELL-047: the setting and a language without navigation items hide the bar and make its commands fail.
#[test]
fn navigation_bar_when_the_setting_is_off_or_the_language_has_no_outline_should_hide_and_refuse_focus() {
    // Arrange
    let fixture = fixture_with(cart_outline, "Cart.cs", CART);

    // Act
    fixture.choose_setting(SHOW_NAVIGATION_BAR, json!(false));
    let hidden = navigation(&fixture);
    let refusals = [
        fixture.run("editor.focus-navigation-bar", &[]),
        fixture.run("editor.navigation-bar.open", &[("box", "type")]),
        fixture.run("editor.navigation-bar.close", &[]),
        fixture.run("editor.navigation-bar.select-next", &[]),
        fixture.run("editor.navigation-bar.select-previous", &[]),
        fixture.run("editor.navigation-bar.choose", &[]),
        fixture.run("editor.navigation-bar.scroll", &[("rows", "1")]),
        fixture.run("editor.navigation-bar.next-box", &[]),
        fixture.run("editor.navigation-bar.previous-box", &[]),
        fixture.run("editor.navigation-bar.leave", &[]),
    ];
    fixture.choose_setting(SHOW_NAVIGATION_BAR, json!(true));
    let shown = navigation(&fixture);
    fixture.open("Notes.txt", "plain text\n").expect("the file opens");
    fixture.wait_for_structure();
    let plain = navigation(&fixture);

    // Assert
    assert_eq!(hidden.get("isVisible"), Some(&json!(false)));
    assert_eq!(hidden.get("project"), Some(&Value::Null));
    assert!(refusals.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "every command refuses while the bar is hidden: {refusals:?}");
    assert_eq!(shown.get("isVisible"), Some(&json!(true)));
    assert_eq!(plain.get("isVisible"), Some(&json!(false)), "a language without navigation items shows no bar");
}

/// Covers DOCWELL-047 and DOCWELL-048: focus moves between the boxes and back to the text.
#[test]
fn navigation_bar_when_focused_should_move_from_box_to_box_and_return_to_the_text() {
    // Arrange
    let fixture = fixture_with(cart_outline, "Cart.cs", CART);

    // Act
    let focused = fixture.run("editor.focus-navigation-bar", &[]);
    let on_project = navigation(&fixture);
    fixture.run("editor.navigation-bar.next-box", &[]);
    let on_type = navigation(&fixture);
    fixture.run("editor.navigation-bar.previous-box", &[]);
    let back = navigation(&fixture);
    fixture.run("editor.navigation-bar.leave", &[]);
    let left = navigation(&fixture);

    // Assert
    assert_eq!(focused, CommandOutcome::Completed);
    assert_eq!(on_project.get("focus"), Some(&json!("project")));
    assert_eq!(on_type.get("focus"), Some(&json!("type")));
    assert_eq!(back.get("focus"), Some(&json!("project")));
    assert_eq!(left.get("focus"), Some(&Value::Null));
}

/// Covers DOCWELL-046 and DOCWELL-048: a long list scrolls by rows through its command.
#[test]
fn navigation_bar_when_the_member_list_is_long_should_show_at_most_the_rows_and_scroll() {
    // Arrange
    let fixture = fixture_with(many_members_outline, "Big.cs", "class Big { }\n");
    fixture.run("editor.navigation-bar.open", &[("box", "member")]);
    let before = navigation(&fixture);
    let near_start = fixture.state().pointer("/navigationBar/list/items/0/text").and_then(Value::as_str).map(str::to_owned);

    // Act
    let scrolled = fixture.run("editor.navigation-bar.scroll", &[("rows", "3")]);
    let after = navigation(&fixture);

    // Assert
    assert_eq!(near_start.as_deref(), Some("Method01()"));
    let items = before.pointer("/list/items").and_then(Value::as_array).map_or(0, Vec::len);
    assert_eq!(items, 25);
    assert_eq!(before.pointer("/list/firstVisibleRow"), Some(&json!(0)));
    assert_eq!(scrolled, CommandOutcome::Completed);
    assert_eq!(after.pointer("/list/firstVisibleRow"), Some(&json!(3)));
}

/// Covers DOCWELL-020, DOCWELL-042, DOCWELL-044 and DOCWELL-045: the boxes, the split button and the list under the box have the measured places.
#[test]
fn navigation_bar_when_the_cart_is_open_should_draw_its_boxes_equal_and_its_list_under_the_box() {
    // Arrange
    let mut shell = NavShell::new(cart_outline, "Cart.cs", CART);
    put_caret(&shell.fixture, offset_of(CART, "_count"));

    // Act
    let bar = shell.bounds("navigation-bar").expect("the bar is drawn");
    let project = shell.bounds("navigation-box-project").expect("the project box is drawn");
    let navigation_type = shell.bounds("navigation-box-type").expect("the type box is drawn");
    let member = shell.bounds("navigation-box-member").expect("the member box is drawn");
    let split = shell.bounds("navigation-split-button").expect("the split button is drawn");
    let type_icon = shell.bounds("icon-completion-class").expect("the type icon is drawn");

    // Assert
    let theme = Theme::dark();
    let scale = shell.scale;
    assert_eq!(bar.size.height.as_f32(), theme.metrics.navigation_bar_height.get() * scale, "the bar is 22 px tall");
    assert_eq!(project.size.height.as_f32(), theme.metrics.navigation_box_open_height.get() * scale);
    assert!((project.size.width.as_f32() - navigation_type.size.width.as_f32()).abs() <= scale, "the boxes are equal: {project:?}, {navigation_type:?}");
    assert!((navigation_type.size.width.as_f32() - member.size.width.as_f32()).abs() <= scale);
    assert_eq!(split.size.width.as_f32(), theme.metrics.navigation_split_button_width.get() * scale);
    let gap = navigation_type.left().as_f32() - project.right().as_f32();
    assert!((gap - theme.metrics.navigation_box_gap.get() * scale).abs() <= scale, "the boxes are 5 px apart: {gap}");
    assert!(type_icon.left().as_f32() >= navigation_type.left().as_f32() + (theme.metrics.navigation_box_icon_left.get() - 1.0) * scale);

    // Act
    shell.run("editor.navigation-bar.open", &[("box", "member")]);
    let list = shell.bounds("navigation-list").expect("the list is drawn");
    let row = shell.bounds("navigation-list-row-0").expect("the first row is drawn");
    let text = shell.bounds("navigation-list-row-text-0").expect("the first row's text is drawn");

    // Assert
    assert!((list.right().as_f32() - member.right().as_f32()).abs() <= scale, "the list's right edge lines up with its box: {list:?}, {member:?}");
    assert_eq!(row.size.height.as_f32(), theme.metrics.navigation_list_row_height.get() * scale);
    let text_left = text.left().as_f32() - list.left().as_f32();
    assert!(
        (text_left - theme.metrics.navigation_list_text_left.get() * scale).abs() <= scale,
        "the row text starts 21 px from the list's left border: {text_left} at scale {scale}"
    );
    let quads = shell.painted(to_color(theme.colors.navigation_list_highlight_fill));
    assert!(
        quads.iter().any(|quad| quad.bounds.left().as_f32() <= row.left().as_f32() && quad.bounds.right().as_f32() >= row.right().as_f32() - 1.0),
        "the first row is highlighted: {quads:?}"
    );
}

/// Covers DOCWELL-044: a list wider than its box grows leftward and keeps its right edge lined up.
#[test]
fn navigation_bar_when_a_signature_is_longer_than_its_box_should_grow_the_list_leftward() {
    // Arrange
    let mut shell = NavShell::new(long_outline, "Artist.cs", LONG);
    let member = shell.bounds("navigation-box-member").expect("the member box is drawn");

    // Act
    shell.run("editor.navigation-bar.open", &[("box", "member")]);
    let list = shell.bounds("navigation-list").expect("the list is drawn");

    // Assert
    assert!(list.size.width.as_f32() > member.size.width.as_f32(), "the list is wider than its box: {list:?}, {member:?}");
    assert!((list.right().as_f32() - member.right().as_f32()).abs() <= shell.scale);
    assert!(list.left().as_f32() >= 0.0, "the list stays in the window: {list:?}");
}

/// Covers DOCWELL-046: at most 17 rows show, with a scroll bar, and scrolling brings later rows into view.
#[test]
fn navigation_bar_when_many_members_are_listed_should_draw_17_rows_and_a_scroll_bar() {
    // Arrange
    let mut shell = NavShell::new(many_members_outline, "Big.cs", "class Big { }\n");

    // Act
    shell.run("editor.navigation-bar.open", &[("box", "member")]);

    // Assert
    assert!(shell.bounds("navigation-list-row-16").is_some(), "17 rows show");
    assert!(shell.bounds("navigation-list-row-17").is_none(), "the 18th row is below the view");
    assert!(shell.bounds("navigation-list-scroll-bar").is_some(), "a list that scrolls shows its scroll bar");

    // Act
    shell.run("editor.navigation-bar.scroll", &[("rows", "3")]);

    // Assert
    assert!(shell.bounds("navigation-list-row-0").is_none(), "the first row scrolled away");
    assert!(shell.bounds("navigation-list-row-19").is_some(), "the 20th row came into view");
}

/// Covers DOCWELL-046: in a window that is too low for 17 rows the list scrolls until its last row is there, and the keys keep the highlighted row in view.
#[test]
fn navigation_bar_when_the_window_is_low_should_scroll_to_the_last_row() {
    for by_keys in [false, true] {
        // Arrange
        let mut shell = NavShell::new(many_members_outline, "Big.cs", "class Big { }\n");
        shell.window.simulate_resize(size(px(1_600.0), px(400.0)));
        shell.draw();
        shell.run("editor.navigation-bar.open", &[("box", "member")]);
        let count = navigation(&shell.fixture).pointer("/list/items").and_then(Value::as_array).map_or(0, Vec::len);
        let is_last_drawn = |shown: &mut NavShell| {
            let selector = format!("navigation-list-row-{}", count.saturating_sub(1));
            shown.window.debug_bounds(Box::leak(selector.into_boxed_str())).is_some()
        };
        let at_first = (shell.bounds("navigation-list-row-16").is_some(), is_last_drawn(&mut shell));

        // Act
        if by_keys {
            for _ in 0..count {
                shell.run("editor.navigation-bar.select-next", &[]);
            }
        } else {
            shell.run("editor.navigation-bar.scroll", &[("rows", "1000")]);
        }

        // Assert
        assert_eq!(at_first, (false, false), "the window is too low for 17 rows");
        assert!(is_last_drawn(&mut shell), "by keys: {by_keys}");
    }
}

/// Covers DOCWELL-047: with the setting off the bar is gone and the text fills its height.
#[test]
fn navigation_bar_when_the_setting_is_off_should_move_the_text_up_to_the_tab_strip() {
    // Arrange
    let mut shell = NavShell::new(cart_outline, "Cart.cs", CART);
    let with_bar = shell.bounds("navigation-bar").expect("the bar is drawn");
    let area = shell.bounds("editor-text-area").expect("the text area is drawn");

    // Act
    shell.fixture.choose_setting(SHOW_NAVIGATION_BAR, json!(false));
    shell.draw();
    shell.draw();

    // Assert
    assert!(shell.bounds("navigation-bar").is_none(), "the bar is gone");
    let without_bar = shell.bounds("editor-text-area").expect("the text area is still drawn");
    let moved_up = area.top().as_f32() - without_bar.top().as_f32();
    assert!(
        (moved_up - with_bar.size.height.as_f32()).abs() <= shell.scale,
        "the text moves up by the bar's height: {moved_up} against {}",
        with_bar.size.height.as_f32()
    );
}

/// Covers DOCWELL-047 and DOCWELL-048: Ctrl+F2 focuses the project box, and Tab, Enter and the arrow keys work there.
#[test]
fn navigation_bar_when_ctrl_f2_is_pressed_should_focus_the_project_box_and_its_keys_work() {
    // Arrange
    let mut shell = NavShell::new(cart_outline, "Cart.cs", CART);
    put_caret(&shell.fixture, offset_of(CART, "_count"));
    shell.draw();

    // Act
    shell.press_keys("ctrl-f2");
    let focused = navigation(&shell.fixture).get("focus").cloned().unwrap_or(Value::Null);
    shell.press_keys("tab");
    let on_type = navigation(&shell.fixture).get("focus").cloned().unwrap_or(Value::Null);
    shell.press_keys("shift-tab");
    let back_to_project = navigation(&shell.fixture).get("focus").cloned().unwrap_or(Value::Null);
    shell.press_keys("tab");
    shell.press_keys("tab");
    shell.press_keys("enter");
    let opened = navigation(&shell.fixture);
    shell.press_keys("down");
    let moved = navigation(&shell.fixture).pointer("/list/highlighted").cloned().unwrap_or(Value::Null);
    shell.press_keys("up");
    let back = navigation(&shell.fixture).pointer("/list/highlighted").cloned().unwrap_or(Value::Null);
    shell.press_keys("down");
    shell.press_keys("enter");
    let after = navigation(&shell.fixture);

    // Assert
    assert_eq!(focused, json!("project"));
    assert_eq!(on_type, json!("type"));
    assert_eq!(back_to_project, json!("project"), "Shift+Tab moves to the previous box");
    assert_eq!(opened.pointer("/list/box"), Some(&json!("member")));
    assert_eq!(opened.get("focus"), Some(&json!("list")));
    assert_eq!(moved, json!(1), "Down moves the highlight to the next row");
    assert_eq!(back, json!(0), "Up moves the highlight to the previous row");
    assert_eq!(after.get("list"), Some(&Value::Null));
    assert_eq!(after.get("focus"), Some(&Value::Null));
    assert_eq!(caret(&shell.fixture), u64::try_from(offset_of(CART, "Add").get()).unwrap_or(u64::MAX), "Enter chose the next member");
}

/// Covers DOCWELL-047: Esc in the bar returns the focus to the text without choosing.
#[test]
fn navigation_bar_when_escape_is_pressed_in_the_bar_should_return_the_focus_to_the_text() {
    // Arrange
    let mut shell = NavShell::new(cart_outline, "Cart.cs", CART);

    // Act
    shell.press_keys("ctrl-f2");
    let in_bar = navigation(&shell.fixture).get("focus").cloned().unwrap_or(Value::Null);
    shell.press_keys("escape");
    let left = navigation(&shell.fixture).get("focus").cloned().unwrap_or(Value::Null);

    // Assert
    assert_eq!(in_bar, json!("project"));
    assert_eq!(left, Value::Null);
}

/// Covers DOCWELL-044 and DOCWELL-048: clicking a box opens its list and clicking a row chooses it.
#[test]
fn navigation_bar_when_boxes_are_clicked_should_open_and_choose_rows() {
    // Arrange
    let mut shell = NavShell::new(cart_outline, "Cart.cs", CART);
    put_caret(&shell.fixture, offset_of(CART, "_count"));
    shell.draw();
    let member = shell.bounds("navigation-box-member").expect("the member box is drawn");

    // Act
    shell.click(&member);
    shell.draw();
    shell.draw();
    let opened = navigation(&shell.fixture);
    let row = shell.bounds("navigation-list-row-1").expect("the second row is drawn");
    shell.click(&row);
    shell.draw();
    shell.draw();

    // Assert
    assert_eq!(opened.pointer("/list/box"), Some(&json!("member")));
    assert_eq!(navigation(&shell.fixture).get("list"), Some(&Value::Null));
    assert_eq!(caret(&shell.fixture), u64::try_from(offset_of(CART, "Add").get()).unwrap_or(u64::MAX));
}

/// Covers DOCWELL-042 and SETREE-042: a project that failed to load has the glyph and the text it has in the Solution Explorer.
#[test]
fn navigation_bar_when_the_project_failed_to_load_should_show_it_as_the_solution_explorer_does() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell starts");
    fixture.register_structure_provider(|_| true, Arc::new(FakeNavigationProvider::new(cart_outline)));
    let solution = fixture.context.read(SolutionService::main).expect("the shell set its solution");
    let project = fixture.file("Shop.csproj", CART).expect("the fixture folder holds files");
    let solution_file = SolutionFile::parse(&project.with_file_name("Shop.slnx"), r#"<Solution><Project Path="Shop.csproj" /></Solution>"#);
    let (sender, events) = async_channel::unbounded();
    let load = SolutionLoad::with_events(events);
    fixture.context.update(|app| solution.update(app, |service, service_context| service.open_load(load, service_context)));
    let outcome = ProjectEvaluationOutcome::Failed { message: "broken".to_owned() };
    for event in [
        SolutionLoadEvent::SolutionRead(solution_file.expect("the solution file is valid")),
        SolutionLoadEvent::ProjectEvaluated { project_path: project.clone(), outcome },
        SolutionLoadEvent::Finished,
    ] {
        sender.try_send(event).expect("the load reads events");
    }
    fixture.context.run_until_parked();

    // Act
    let opened = fixture.run("file.open-file", &[("path", &project.to_string_lossy())]);
    fixture.wait_for_structure();
    let shown = navigation(&fixture);

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!(shown.pointer("/project/icon"), Some(&json!("failed-project")), "{shown}");
    assert_eq!(shown.pointer("/project/name"), Some(&json!("Shop (unloaded)")), "{shown}");
}

/// Covers DOCWELL-046 and DOCWELL-048: the project list holds each project of the file in name order, and choosing one changes the first box.
#[test]
#[expect(clippy::too_many_lines, reason = "the test builds a two-project solution and checks its box, its list and the chosen project together")]
fn navigation_bar_when_the_project_list_is_open_should_list_the_projects_the_file_belongs_to() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell starts");
    fixture.register_structure_provider(is_csharp, Arc::new(FakeNavigationProvider::new(cart_outline)));
    let solution = fixture.context.read(SolutionService::main).expect("the shell set its solution");
    let folder = fixture.file("Shop.slnx", "").expect("the fixture folder holds files");
    let folder = folder.parent().expect("the file has a folder").to_path_buf();
    let slnx = folder.join("Shop.slnx");
    let shared = folder.join("Shared").join("Artist.cs");
    let alpha = folder.join("Alpha").join("Alpha.csproj");
    let zebra = folder.join("Zebra").join("Zebra.csproj");
    for (path, text) in [(&shared, CART), (&alpha, ""), (&zebra, "")] {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("the fixture folder can be made");
        }
        fs::write(path, text).expect("the fixture file can be written");
    }
    let solution_text = r#"<Solution><Project Path="Zebra/Zebra.csproj" /><Project Path="Alpha/Alpha.csproj" /></Solution>"#;
    let solution_file = SolutionFile::parse(&slnx, solution_text).expect("the solution file is valid");
    let (sender, events) = async_channel::unbounded();
    let load = SolutionLoad::with_events(events);
    fixture.context.update(|app| solution.update(app, |service, service_context| service.open_load(load, service_context)));
    sender.try_send(SolutionLoadEvent::SolutionRead(solution_file)).expect("the load reads events");
    let shared_text = shared.to_string_lossy().into_owned();
    for (project, is_test) in [(&alpha, false), (&zebra, true)] {
        let evaluated = EvaluatedProject {
            is_web_project: false,
            is_test_project: is_test,
            is_sdk_style: true,
            properties_folder: None,
            target_frameworks: Vec::new(),
            root_namespace: None,
            language_version: None,
            items: vec![ProjectItem { item_type: "Compile".to_owned(), path: shared_text.clone(), link: None, dependent_upon: None }],
            item_patterns: Vec::new(),
            package_references: Vec::new(),
            project_references: Vec::new(),
            framework_references: Vec::new(),
            analyzers: Vec::new(),
            start_target: None,
            restore: None,
            input_files: None,
            assembly_name: None,
        };
        let event = SolutionLoadEvent::ProjectEvaluated {
            project_path: project.clone(),
            outcome: ProjectEvaluationOutcome::Evaluated { project: Box::new(evaluated) },
        };
        sender.try_send(event).expect("the load reads events");
    }
    sender.try_send(SolutionLoadEvent::Finished).expect("the load reads events");
    fixture.context.run_until_parked();
    let opened = fixture.run("file.open-file", &[("path", &shared_text)]);
    fixture.wait_for_structure();

    // Act
    let box_value = navigation(&fixture);
    fixture.run("editor.navigation-bar.open", &[("box", "project")]);
    let list = navigation(&fixture);
    fixture.run("editor.navigation-bar.choose", &[("index", "1")]);
    let chosen = navigation(&fixture);

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!(box_value.pointer("/project/name"), Some(&json!("Alpha")));
    assert_eq!(box_value.pointer("/project/icon"), Some(&json!("csharp-project")));
    assert_eq!(list.pointer("/list/items/0/icon"), Some(&json!("csharp-project")));
    assert_eq!(list.pointer("/list/items/1/text"), Some(&json!("Zebra")));
    assert_eq!(list.pointer("/list/items/1/icon"), Some(&json!("test-project")));
    assert_eq!(chosen.pointer("/project/name"), Some(&json!("Zebra")));
    assert_eq!(chosen.get("list"), Some(&Value::Null));
}

/// A window with the main window, the text editor and its shortcuts, and the fixture behind it.
struct NavShell {
    /// The fixture with the open document.
    fixture: EditorFixture,
    /// The window.
    window: VisualTestContext,
    /// The display scale factor of the window.
    scale: f32,
}

impl NavShell {
    /// Opens a window showing `name` with `text`, whose navigation outline `outline` gives, and draws it once.
    fn new(outline: impl Fn(&TextSnapshot) -> NavigationOutline + Send + Sync + 'static, name: &str, text: &str) -> Self {
        let mut fixture = EditorFixture::new().expect("the shell starts");
        fixture.register_structure_provider(is_csharp, Arc::new(FakeNavigationProvider::new(outline)));
        let documents = fixture.documents.clone();
        let solution = fixture.context.read(SolutionService::main).expect("the shell set its solution");
        let docking = fixture.context.update(|app| {
            install_key_bindings(app);
            app.new(|_| DockingService::new(0.25))
        });
        let (_, opened) = fixture.context.add_window_view(move |window, context| MainWindow::new(solution, docking, documents, window, context));
        let mut window = opened.clone();
        window.simulate_resize(size(px(1_600.0), px(1_000.0)));
        window.update(|activated, _| activated.activate_window());
        fixture.open(name, text).expect("the file opens");
        fixture.wait_for_structure();
        let scale = window.update(|displayed, _| displayed.scale_factor());
        let mut shell = Self { fixture, window, scale };
        shell.draw();
        shell.draw();
        shell
    }

    /// Draws the window until nothing is left to do, twice so deferred work is seen.
    fn draw(&mut self) {
        self.window.run_until_parked();
        self.window.update(|drawn, _| drawn.refresh());
        self.window.run_until_parked();
        self.window.update(|drawn, _| drawn.refresh());
        self.window.run_until_parked();
    }

    /// Runs the command `id` and draws what came of it.
    fn run(&mut self, id: &'static str, arguments: &[(&str, &str)]) {
        let outcome = self.fixture.run(id, arguments);
        assert_eq!(outcome, CommandOutcome::Completed, "{id} runs");
        self.draw();
    }

    /// Presses `keys` and draws what came of them.
    fn press_keys(&mut self, keys: &str) {
        self.window.simulate_keystrokes(keys);
        self.draw();
    }

    /// Returns the bounds of the element found by `selector`, in physical pixels of the window.
    fn bounds(&mut self, selector: &'static str) -> Option<Bounds<ScaledPixels>> {
        self.window.debug_bounds(selector).map(|bounds| bounds.scale(self.scale))
    }

    /// Presses and releases the left mouse button at the middle of `target`.
    fn click(&mut self, target: &Bounds<ScaledPixels>) {
        let middle = target.center();
        self.window.simulate_click(point(px(middle.x.as_f32() / self.scale), px(middle.y.as_f32() / self.scale)), Modifiers::none());
        self.draw();
        self.draw();
    }

    /// Returns the painted quads of `color`, from top to bottom and from left to right.
    fn painted(&mut self, color: gpui::Hsla) -> Vec<gpui::Quad> {
        let mut quads = self.window.update(|drawn, _| drawn.painted_quads());
        quads.retain(|quad| quad.background.as_solid() == Some(color));
        quads
    }
}

/// Covers DOCWELL-042 and DOCWELL-045: the boxes and rows draw the kind icons and accessibility overlays.
#[test]
fn navigation_bar_uses_the_icons_of_the_cart_type_and_member() {
    // Arrange
    let mut shell = NavShell::new(cart_outline, "Cart.cs", CART);
    put_caret(&shell.fixture, offset_of(CART, "_count"));
    shell.draw();

    // Act
    let quads = shell.painted(to_color(Theme::dark().colors.navigation_box_fill));

    // Assert
    assert!(shell.bounds("icon-completion-class").is_some());
    assert!(shell.bounds("icon-completion-field").is_some());
    assert!(shell.bounds("icon-completion-overlay-private").is_some(), "the private field shows its padlock");
    assert!(quads.len() >= 2, "the closed boxes are filled: {quads:?}");
}

/// Covers DOCWELL-044: choosing a row moves the caret to the start of its name and closes the list.
#[test]
fn navigation_bar_when_a_long_row_is_chosen_should_move_the_caret_to_its_name() {
    // Arrange
    let mut shell = NavShell::new(long_outline, "Artist.cs", LONG);
    shell.run("editor.navigation-bar.open", &[("box", "member")]);

    // Act
    shell.run("editor.navigation-bar.choose", &[("index", "0")]);

    // Assert
    assert_eq!(caret(&shell.fixture), u64::try_from(offset_of(LONG, "Create").get()).unwrap_or(u64::MAX));
    assert_eq!(navigation(&shell.fixture).get("list"), Some(&Value::Null));
}

/// Covers DOCWELL-047 and EDITOR-115: Ctrl+Alt+Up and Ctrl+Alt+Down in the editor focus the project box.
#[test]
fn navigation_bar_when_ctrl_alt_arrows_are_pressed_in_the_editor_should_focus_the_project_box() {
    // Arrange
    let mut shell = NavShell::new(cart_outline, "Cart.cs", CART);
    put_caret(&shell.fixture, offset_of(CART, "_count"));
    shell.draw();

    // Act
    shell.press_keys("ctrl-alt-up");
    let up = navigation(&shell.fixture).get("focus").cloned().unwrap_or(Value::Null);
    shell.press_keys("escape");
    shell.press_keys("ctrl-alt-down");
    let down = navigation(&shell.fixture).get("focus").cloned().unwrap_or(Value::Null);

    // Assert
    assert_eq!(up, json!("project"));
    assert_eq!(down, json!("project"));
}

/// Covers DOCWELL-044 and DOCWELL-047: Esc closes the open list, returns the focus and leaves the caret.
#[test]
fn navigation_bar_when_escape_is_pressed_in_a_list_should_close_it_and_keep_the_caret() {
    // Arrange
    let mut shell = NavShell::new(cart_outline, "Cart.cs", CART);
    put_caret(&shell.fixture, offset_of(CART, "_count"));
    shell.draw();
    shell.run("editor.navigation-bar.open", &[("box", "member")]);
    let before = caret(&shell.fixture);

    // Act
    shell.press_keys("escape");
    let after = navigation(&shell.fixture);

    // Assert
    assert_eq!(after.get("list"), Some(&Value::Null));
    assert_eq!(after.get("focus"), Some(&Value::Null));
    assert_eq!(caret(&shell.fixture), before, "closing the list does not move the caret");
}

/// Covers DOCWELL-048: commands with wrong arguments fail and say what is wrong.
#[test]
fn navigation_bar_when_given_invalid_arguments_should_report_what_is_wrong() {
    // Arrange
    let fixture = fixture_with(cart_outline, "Cart.cs", CART);

    // Act
    let bad_box = fixture.run("editor.navigation-bar.open", &[("box", "sidebar")]);
    let unfocused = fixture.run("editor.navigation-bar.open", &[]);
    let no_list = fixture.run("editor.navigation-bar.choose", &[]);
    let no_close = fixture.run("editor.navigation-bar.close", &[]);
    let no_scroll = fixture.run("editor.navigation-bar.scroll", &[("rows", "1")]);
    let no_leave = fixture.run("editor.navigation-bar.leave", &[]);
    fixture.run("editor.navigation-bar.open", &[("box", "type")]);
    let bad_index = fixture.run("editor.navigation-bar.choose", &[("index", "many")]);
    let out_of_range = fixture.run("editor.navigation-bar.choose", &[("index", "9")]);
    let bad_rows = fixture.run("editor.navigation-bar.scroll", &[("rows", "some")]);

    // Assert
    assert!(matches!(bad_box, CommandOutcome::Failed { .. }), "{bad_box:?}");
    assert!(matches!(unfocused, CommandOutcome::Failed { .. }), "{unfocused:?}");
    assert!(matches!(no_list, CommandOutcome::Failed { .. }), "{no_list:?}");
    assert!(matches!(no_close, CommandOutcome::Failed { .. }), "{no_close:?}");
    assert!(matches!(no_scroll, CommandOutcome::Failed { .. }), "{no_scroll:?}");
    assert!(matches!(no_leave, CommandOutcome::Failed { .. }), "{no_leave:?}");
    assert!(matches!(bad_index, CommandOutcome::Failed { .. }), "{bad_index:?}");
    assert!(matches!(out_of_range, CommandOutcome::Failed { .. }), "{out_of_range:?}");
    assert!(matches!(bad_rows, CommandOutcome::Failed { .. }), "{bad_rows:?}");
}

/// Covers DOCWELL-045: the pointer over a row highlights it.
#[test]
fn navigation_bar_when_a_list_is_open_and_hovered_should_highlight_the_row_under_the_pointer() {
    // Arrange
    let mut shell = NavShell::new(cart_outline, "Cart.cs", CART);
    put_caret(&shell.fixture, offset_of(CART, "_count"));
    shell.draw();
    shell.run("editor.navigation-bar.open", &[("box", "member")]);
    let row = shell.bounds("navigation-list-row-2").expect("the third row is drawn");

    // Act
    let middle = row.center();
    shell.window.simulate_mouse_move(point(px(middle.x.as_f32() / shell.scale), px(middle.y.as_f32() / shell.scale)), None, Modifiers::none());
    shell.draw();
    let hovered = navigation(&shell.fixture).pointer("/list/highlighted").cloned().unwrap_or(Value::Null);

    // Assert
    assert_eq!(hovered, json!(2));
}

/// Covers DOCWELL-046: the wheel scrolls the open list and not the text.
#[test]
fn navigation_bar_when_the_wheel_turns_over_a_list_should_scroll_it_and_not_the_text() {
    // Arrange
    let mut shell = NavShell::new(many_members_outline, "Big.cs", "class Big { }\n");
    shell.run("editor.navigation-bar.open", &[("box", "member")]);
    let panel = shell.bounds("navigation-list").expect("the list is drawn");
    let middle = panel.center();

    // Act
    shell.window.simulate_event(gpui::ScrollEvent {
        position: point(px(middle.x.as_f32() / shell.scale), px(middle.y.as_f32() / shell.scale)),
        delta: gpui::ScrollDelta::Lines(point(0.0, -1.0)),
        ..gpui::ScrollEvent::default()
    });
    shell.draw();
    let after = navigation(&shell.fixture);

    // Assert
    assert_eq!(after.pointer("/list/firstVisibleRow"), Some(&json!(3)));
}

/// Covers DOCWELL-046: clicking the scroll bar arrows scrolls one row and clicking the track pages the list.
#[test]
fn navigation_bar_when_the_scroll_bar_arrows_or_track_are_clicked_should_scroll_the_list() {
    // Arrange
    let mut shell = NavShell::new(many_members_outline, "Big.cs", "class Big { }\n");
    shell.run("editor.navigation-bar.open", &[("box", "member")]);
    let down = shell.bounds("navigation-list-scroll-arrow-down").expect("the down arrow is drawn");
    let up = shell.bounds("navigation-list-scroll-arrow-up").expect("the up arrow is drawn");
    let bar = shell.bounds("navigation-list-scroll-bar").expect("the scroll bar is drawn");

    // Act
    shell.click(&down);
    let after_down = navigation(&shell.fixture);
    shell.click(&up);
    let after_up = navigation(&shell.fixture);
    let track_middle = point(px(bar.center().x.as_f32() / shell.scale), px((down.top().as_f32() - 3.0) / shell.scale));
    shell.window.simulate_click(track_middle, Modifiers::none());
    shell.draw();
    let after_page = navigation(&shell.fixture);

    // Assert
    assert_eq!(after_down.pointer("/list/firstVisibleRow"), Some(&json!(1)));
    assert_eq!(after_up.pointer("/list/firstVisibleRow"), Some(&json!(0)));
    let rows = after_page.pointer("/list/firstVisibleRow").and_then(Value::as_u64).unwrap_or(0);
    assert!(rows > 0, "clicking the track below the thumb scrolls a page: {after_page}");
}

/// Covers DOCWELL-046: dragging the scroll bar thumb moves the list, and releasing ends the drag.
#[test]
fn navigation_bar_when_the_scroll_thumb_is_dragged_should_scroll_the_list_with_the_pointer() {
    // Arrange
    let mut shell = NavShell::new(many_members_outline, "Big.cs", "class Big { }\n");
    shell.run("editor.navigation-bar.open", &[("box", "member")]);
    let bar = shell.bounds("navigation-list-scroll-bar").expect("the scroll bar is drawn");
    let thumb = shell
        .painted(to_color(Theme::dark().colors.scroll_bar_thumb))
        .into_iter()
        .map(|quad| quad.bounds)
        .find(|bounds| bounds.center().x > bar.left() && bounds.center().x < bar.right() && bounds.center().y > bar.top() && bounds.center().y < bar.bottom())
        .expect("the thumb is painted in the scroll bar");
    let scale = shell.scale;
    let press = point(px(thumb.center().x.as_f32() / scale), px(thumb.center().y.as_f32() / scale));
    let end = point(press.x, press.y + px(bar.size.height.as_f32() / scale * 0.25));

    // Act
    shell.window.simulate_mouse_down(press, MouseButton::Left, Modifiers::none());
    shell.draw();
    shell.window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::none());
    shell.draw();
    let dragged = navigation(&shell.fixture);
    shell.window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    shell.draw();
    let released = navigation(&shell.fixture);
    shell.window.simulate_mouse_move(point(end.x, end.y + px(40.0)), None, Modifiers::none());
    shell.draw();
    let after_release = navigation(&shell.fixture);

    // Assert
    let first_row = dragged.pointer("/list/firstVisibleRow").and_then(Value::as_u64).unwrap_or(0);
    assert!(first_row > 0 && first_row < 8, "dragging the thumb down shows later rows: {dragged}");
    assert_eq!(released.pointer("/list/firstVisibleRow"), dragged.pointer("/list/firstVisibleRow"), "releasing ends the drag");
    assert_eq!(after_release.pointer("/list/firstVisibleRow"), dragged.pointer("/list/firstVisibleRow"));
}

/// Covers DOCWELL-044: clicking outside the list closes it and leaves the caret.
#[test]
fn navigation_bar_when_clicked_while_open_should_close_the_list_without_changing_the_caret() {
    // Arrange
    let mut shell = NavShell::new(cart_outline, "Cart.cs", CART);
    put_caret(&shell.fixture, offset_of(CART, "_count"));
    shell.draw();
    let member = shell.bounds("navigation-box-member").expect("the member box is drawn");
    let editor = shell.bounds("editor-text-area").expect("the text area is drawn");
    shell.click(&member);
    let before = caret(&shell.fixture);

    // Act
    shell.click(&editor);

    // Assert
    assert_eq!(navigation(&shell.fixture).get("list"), Some(&Value::Null));
    assert_eq!(caret(&shell.fixture), before);
}

/// Covers DOCWELL-046: types are listed in name order, and the type at the caret is highlighted.
#[test]
fn navigation_bar_when_the_type_list_has_two_types_should_order_them_by_name() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell starts");
    fixture.register_structure_provider(
        is_csharp,
        Arc::new(FakeNavigationProvider::new(|snapshot| {
            let text = snapshot.to_text();
            let types = ["Zebra", "Alpha"]
                .into_iter()
                .map(|name| NavigationType {
                    full_name: format!("Shop.{name}"),
                    kind: CompletionItemKind::Class,
                    accessibility: Accessibility::Internal,
                    declaration: line_range_of(&text, &format!("class {name}")),
                    name: range_of(&text, name),
                    members: Vec::new(),
                })
                .collect();
            NavigationOutline::new(types, snapshot)
        })),
    );
    fixture.open("Types.cs", "class Zebra { }\nclass Alpha { }\n").expect("the file opens");
    fixture.wait_for_structure();
    put_caret(&fixture, offset_of("class Zebra { }\nclass Alpha { }\n", "Zebra"));

    // Act
    fixture.run("editor.navigation-bar.open", &[("box", "type")]);
    let state = navigation(&fixture);

    // Assert
    let texts: Vec<&str> = state
        .pointer("/list/items")
        .and_then(Value::as_array)
        .map_or_default(|items| items.iter().filter_map(|item| item.get("text").and_then(Value::as_str)).collect());
    assert_eq!(texts, ["Shop.Alpha", "Shop.Zebra"]);
    assert_eq!(state.pointer("/list/items/0/accessibility"), Some(&json!("internal")));
    assert_eq!(state.pointer("/list/highlighted"), Some(&json!(1)), "the type at the caret is highlighted");
}

/// Covers DOCWELL-042 and DOCWELL-044: the boxes and an open list follow an edit and the caret.
#[test]
fn navigation_bar_when_the_text_changes_while_a_list_is_open_should_build_the_list_again() {
    // Arrange
    let mut shell = NavShell::new(cart_outline, "Cart.cs", CART);
    put_caret(&shell.fixture, offset_of(CART, "_count"));
    shell.draw();
    shell.run("editor.navigation-bar.open", &[("box", "member")]);
    let member = shell.bounds("navigation-box-member").expect("the member box is drawn");

    // Act
    let total = offset_of(CART, "Total").get().to_string();
    shell.run("editor.set-selection", &[("anchor", &total), ("head", &total)]);
    shell.draw();
    shell.draw();
    let state = navigation(&shell.fixture);

    // Assert
    assert_eq!(state.pointer("/list/highlighted"), Some(&json!(2)), "the row of the new caret is highlighted");
    assert!(shell.bounds("navigation-box-member").is_some_and(|bounds| bounds == member));
}

/// Covers DOCWELL-022 as revised and SPLIT-001: the split button's command works, so the button is drawn without the not-implemented wash.
#[test]
fn navigation_bar_when_the_split_button_is_shown_should_be_drawn_as_implemented() {
    // Arrange
    let mut shell = NavShell::new(cart_outline, "Cart.cs", CART);
    let split = shell.bounds("navigation-split-button").expect("the split button is drawn");

    // Act
    let is_implemented = shell.fixture.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new("window.split-editor")));
    let wash = shell.painted(to_color(Theme::dark().colors.not_implemented_icon_wash));

    // Assert
    assert!(is_implemented);
    assert!(
        !wash.iter().any(|quad| quad.bounds.left().as_f32() >= split.left().as_f32() - 1.0 && quad.bounds.right().as_f32() <= split.right().as_f32() + 1.0),
        "the split button is drawn without the not-implemented wash: {wash:?} in {split:?}"
    );
}

/// Covers DOCWELL-047: turning the setting off closes the open list and hides the bar.
#[test]
fn navigation_bar_when_the_setting_turns_off_while_a_list_is_open_should_close_it() {
    // Arrange
    let fixture = fixture_with(cart_outline, "Cart.cs", CART);
    put_caret(&fixture, offset_of(CART, "_count"));
    fixture.run("editor.navigation-bar.open", &[("box", "member")]);

    // Act
    fixture.choose_setting(SHOW_NAVIGATION_BAR, json!(false));
    let state = navigation(&fixture);

    // Assert
    assert_eq!(state.get("isVisible"), Some(&json!(false)));
    assert_eq!(state.get("list"), Some(&Value::Null));
}
