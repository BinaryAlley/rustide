//! Integration tests for what lies over the text, the completion list and the box about a symbol, when a menu opens or the keyboard goes elsewhere
//! (specs/editor/completion-list.md, COMPLETION-070, and specs/editor/symbol-information.md, SYMINFO-002).

use gpui::{AppContext as _, Entity, Modifiers, point, px};
use rustide_language::fixtures::{CompletionItemFixture, CompletionItemOverrides};
use rustide_testkit::Override;
use rustide_user_interface::MenuPopup;
use serde_json::Value;

use crate::symbol_information::{CART, PointerShell, open_box};

/// The debug selector of the completion list.
const LIST: &str = "completion-list";

/// The debug selector of the box about a symbol.
const BOX: &str = "symbol-information";

/// The debug selector of an open menu.
const MENU: &str = "menu-0";

/// Returns a window with a document whose caret is at the end of the name `Cart`, for which the language offers two names.
fn shell_with_names() -> PointerShell {
    let mut shell = PointerShell::with_sample();
    let mut items = CompletionItemFixture::default();
    let named = |name: &str| CompletionItemOverrides { display_text: Override::Fixed(name.to_owned()), ..CompletionItemOverrides::default() };
    shell.service.offer_completions(vec![items.create_with(named("Cart")), items.create_with(named("Carton"))]);
    shell.put_caret(CART.1);
    shell
}

/// Opens the File menu as a click on its title does.
#[expect(clippy::expect_used, reason = "a main menu that is not drawn must fail the test")]
fn open_menu(shell: &mut PointerShell) {
    let title = shell.drawn("menu-strip-File").expect("the main menu is drawn").center();
    shell.shell.window.simulate_click(title, Modifiers::none());
    shell.shell.draw();
}

/// Opens a menu as a key or a command does, without a press, which would close the box about a symbol by itself. The menu is open as long as it is kept.
fn open_menu_without_press(shell: &mut PointerShell) -> Entity<MenuPopup> {
    let origin = point(px(0.0), px(0.0));
    let menu = shell.shell.window.update(|window, app| app.new(|context| MenuPopup::new(Vec::new(), origin, window, context)));
    shell.shell.draw();
    menu
}

/// Returns the completion list of the document, as automation reads it.
fn list(shell: &PointerShell) -> Value {
    shell.shell.fixture.completion_list()
}

/// Covers COMPLETION-070: the list never lies above a menu, and is not there again when the menu is closed.
#[test]
fn completion_list_when_a_menu_opens_should_close() {
    // Arrange
    let mut shell = shell_with_names();
    shell.shell.run("edit.complete-word", &[]);
    assert!(shell.drawn(LIST).is_some(), "the list is open");

    // Act
    open_menu(&mut shell);
    let with_menu = (shell.drawn(MENU).is_some(), shell.drawn(LIST), list(&shell));
    shell.press_keys("escape");

    // Assert
    assert_eq!(with_menu, (true, None, Value::Null));
    assert_eq!((shell.drawn(MENU), shell.drawn(LIST), list(&shell)), (None, None, Value::Null));
}

/// Covers COMPLETION-070: a list that was asked for before the menu opened, or while it is open, opens nothing.
#[test]
fn completion_list_when_it_arrives_while_a_menu_is_open_should_not_open() {
    for is_asked_first in [true, false] {
        // Arrange
        let mut shell = shell_with_names();
        shell.service.hold_completions();
        if is_asked_first {
            shell.shell.run("edit.complete-word", &[]);
            open_menu(&mut shell);
        } else {
            open_menu(&mut shell);
            shell.shell.run("edit.complete-word", &[]);
        }

        // Act
        shell.service.answer_completion(0);
        shell.shell.draw();

        // Assert
        assert!(shell.drawn(MENU).is_some(), "the menu stays, asked first: {is_asked_first}");
        assert_eq!((shell.drawn(LIST), list(&shell)), (None, Value::Null), "asked first: {is_asked_first}");
    }
}

/// Covers COMPLETION-070: the keyboard goes to something that is no menu.
#[test]
fn completion_list_when_the_editor_loses_the_keyboard_should_close() {
    // Arrange
    let mut shell = shell_with_names();
    let elsewhere = shell.shell.put_box();
    shell.shell.run("edit.complete-word", &[]);
    assert!(shell.drawn(LIST).is_some(), "the list is open");

    // Act
    shell.shell.window.update(|window, app| window.focus(&elsewhere, app));
    shell.shell.draw();

    // Assert
    assert_eq!((shell.drawn(LIST), list(&shell)), (None, Value::Null));
}

/// Covers SYMINFO-002: the box that the command opened stays wherever the pointer goes, but not above a menu.
#[test]
fn box_about_a_symbol_when_a_menu_opens_should_close() {
    // Arrange
    let mut shell = shell_with_names();
    shell.shell.run("edit.quick-info", &[]);
    assert_eq!(shell.shown(), open_box(CART, "class Cart"));

    // Act
    let menu = open_menu_without_press(&mut shell);

    // Assert
    assert_eq!((shell.drawn(BOX), shell.shown()), (None, Value::Null));
    drop(menu);
}

/// Covers SYMINFO-002: an answer that comes while a menu is open opens no box.
#[test]
fn box_about_a_symbol_when_its_answer_arrives_while_a_menu_is_open_should_not_open() {
    for is_asked_first in [true, false] {
        // Arrange
        let mut shell = shell_with_names();
        shell.service.hold_information();
        let menu = if is_asked_first {
            shell.shell.run("edit.quick-info", &[]);
            Some(open_menu_without_press(&mut shell))
        } else {
            open_menu(&mut shell);
            shell.shell.run("edit.quick-info", &[]);
            None
        };

        // Act
        shell.service.answer_information(0);
        shell.shell.draw();

        // Assert
        assert_eq!((shell.drawn(BOX), shell.shown()), (None, Value::Null), "asked first: {is_asked_first}");
        drop(menu);
    }
}

/// Covers SPLIT-038: in a narrow left pane the list moves to the left as far as it takes to end at the right edge of the pane, but not beyond its left edge,
/// and in the right pane it does not stick out over the left one.
#[test]
fn completion_list_when_the_panes_are_side_by_side_should_begin_in_its_own_pane() {
    for (pane, share) in [("editor-pane-left", "0.3"), ("editor-pane-right", "0.7")] {
        // Arrange
        let mut shell = shell_with_names();
        shell.shell.run("window.split-editor", &[("direction", "side-by-side"), ("share", share)]);
        if pane == "editor-pane-right" {
            shell.shell.run("window.next-split-pane", &[]);
        }
        shell.put_caret(CART.1);
        shell.shell.draw();

        // Act
        shell.shell.run("edit.complete-word", &[]);
        shell.shell.draw();

        // Assert
        let (list, area) = (shell.drawn(LIST).unwrap_or_default(), shell.drawn(pane).unwrap_or_default());
        assert!(list.size.width > px(0.0) && area.size.width > px(0.0), "{pane}: {list:?} in {area:?}");
        assert!(list.left() >= area.left() && list.left() < area.right(), "{pane}: {list:?} in {area:?}");
        assert!(
            list.right() <= area.right() || list.size.width > area.size.width * 0.5,
            "{pane}: only a list that has no room sticks out: {list:?} in {area:?}"
        );
    }
}
