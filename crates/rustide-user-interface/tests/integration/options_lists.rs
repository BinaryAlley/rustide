//! Integration tests for lists, boxes for texts and drafts of features in the options window (OPTIONS-041, OPTIONS-046, OPTIONS-077), through the commands, the
//! state and the keys.

use std::rc::Rc;

use gpui::{App, Global, VisualTestContext};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome, CommandParameter, ParameterKind};
use rustide_user_interface::{
    CommandDispatcher, GroupPlace, OptionsDraft, OptionsEntry, OptionsItem, OptionsList, OptionsListRow, OptionsListTool, OptionsPage, OptionsTextBox,
    refresh_options_page, register_options_draft, register_options_page,
};
use serde_json::{Value, json};

use crate::options_shell::{OptionsShell, click, drawn, press};

/// The page with the list.
const PAGE: &str = "test-lists";
/// Another page, which has no draft.
const OTHER_PAGE: &str = "alpha.general";

/// What the commands of the test feature take.
const PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "row", description: "The row.", kind: ParameterKind::Text, is_required: false },
    CommandParameter { name: "text", description: "The text.", kind: ParameterKind::Text, is_required: false },
];

/// What the test feature keeps for its page, with what the window has called.
#[derive(Debug, Default)]
struct Draft {
    /// The rows, each with whether it is ticked.
    rows: Vec<(&'static str, bool)>,
    /// The selected row.
    selected: Option<String>,
    /// What stands in the box.
    text: String,
    /// What the window has called, in this order.
    calls: Vec<&'static str>,
}

impl Global for Draft {}

/// Changes the draft with `change` and shows the page anew.
fn change(app: &mut App, change: impl FnOnce(&mut Draft)) {
    change(app.default_global::<Draft>());
    refresh_options_page(app);
}

/// Returns what is on the page.
fn contents(app: &App) -> Vec<OptionsItem> {
    let Some(draft) = app.try_global::<Draft>() else { return Vec::new() };
    let row = |(id, is_checked): &(&'static str, bool)| OptionsListRow {
        id: (*id).to_owned(),
        text: format!("Row {id}").into(),
        detail: Some("hidden-from-agents".into()),
        told: format!("Told {id}").into(),
        is_checked: *is_checked,
    };
    let list = OptionsList {
        name: "rows",
        label: "Rows:",
        rows: draft.rows.iter().map(row).collect(),
        selected: draft.selected.clone(),
        visible_rows: 2,
        select: CommandId::new("test.select-row"),
        switch: Some(CommandId::new("test.switch-row")),
        reorder: Some((CommandId::new("test.move-up"), CommandId::new("test.move-down"))),
        tools: vec![OptionsListTool { icon: "remove", label: "Remove Row", command: CommandId::new("test.remove-row") }],
    };
    let text_box = OptionsTextBox {
        name: "text",
        label: "Text:",
        text: draft.text.clone(),
        told: (!draft.text.contains("secret")).then(|| draft.text.clone()),
        is_enabled: draft.selected.is_some(),
        command: CommandId::new("test.set-text"),
        buttons: vec![("Take", CommandId::new("test.take"))],
        message: None,
    };
    vec![OptionsItem::List(list), OptionsItem::TextBox(text_box)]
}

/// Changes the draft with the row or the text of a command.
type DraftChange = fn(&mut Draft, &str);

/// Registers the page with its commands and its draft.
#[expect(clippy::expect_used, reason = "a page that cannot be registered must fail the test that shows it")]
fn register(app: &mut App) {
    let commands: [(&'static str, DraftChange); 7] = [
        ("test.select-row", |draft, row| draft.selected = Some(row.to_owned())),
        ("test.switch-row", |draft, row| draft.rows.iter_mut().filter(|(id, _)| *id == row).for_each(|(_, is_checked)| *is_checked = !*is_checked)),
        ("test.move-up", |draft, _| draft.calls.push("up")),
        ("test.move-down", |draft, _| draft.calls.push("down")),
        ("test.remove-row", |draft, _| draft.rows.retain(|(id, _)| Some(*id) != draft.selected.as_deref())),
        ("test.set-text", |draft, text| text.clone_into(&mut draft.text)),
        ("test.take", |draft, _| draft.calls.push("take")),
    ];
    for (id, act) in commands {
        let handler = Rc::new(move |arguments: &CommandArguments, handler_app: &mut App| {
            let argument = arguments.get("row").or_else(|| arguments.get("text")).unwrap_or_default().to_owned();
            change(handler_app, |draft| act(draft, &argument));
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(CommandId::new(id), "Test").with_parameters(PARAMETERS), Some(handler)).expect("the command is new");
    }
    let entry = OptionsEntry { id: PAGE, name: "Lists", parent: None, place: Some(GroupPlace::new(900)), search_words: &[] };
    register_options_page(app, OptionsPage { entry, contents: vec![OptionsItem::Following(Rc::new(contents))] }).expect("the page is new");
    register_options_draft(
        app,
        OptionsDraft {
            page: PAGE,
            other_pages: &[],
            begin: |begin_app| {
                change(begin_app, |draft| {
                    draft.rows = vec![("a", true), ("b", false), ("c", false), ("d", false)];
                    draft.selected = None;
                    draft.calls.push("begin");
                });
            },
            check: |check_app| if check_app.global::<Draft>().text == "wrong" { Err("The text is wrong.".to_owned()) } else { Ok(()) },
            accept: |accept_app| accept_app.default_global::<Draft>().calls.push("accept"),
            cancel: |cancel_app| cancel_app.default_global::<Draft>().calls.push("cancel"),
        },
    );
}

/// Returns the shell with the page.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that works in it")]
fn shell() -> OptionsShell {
    let shell = OptionsShell::with_boxes().expect("the shell can be set up");
    shell.shell.context.update(register);
    shell
}

/// Returns what the window has called.
fn calls(shell: &OptionsShell) -> Vec<&'static str> {
    shell.shell.context.read(|app| app.try_global::<Draft>().map_or_default(|draft| draft.calls.clone()))
}

/// Returns the state of the item number `index` of the page.
fn item(shell: &OptionsShell, index: usize) -> Value {
    shell.window_field("contents").get(index).cloned().unwrap_or_default()
}

/// Covers OPTIONS-046 and OPTIONS-083: agents read of a list what the feature tells them, and which row is selected and ticked.
#[test]
fn state_when_a_page_has_a_list_should_tell_only_what_the_feature_tells() {
    // Arrange
    let shell = shell();
    shell.open_at(PAGE);

    // Act
    shell.run("test.select-row", &[("row", "b")]);
    shell.run("test.switch-row", &[("row", "b")]);
    let list = item(&shell, 0);

    // Assert
    assert_eq!(list.pointer("/rows/1"), Some(&json!({ "id": "b", "text": "Told b", "isChecked": true, "isSelected": true })));
    assert_eq!(list.pointer("/rows/0/isSelected"), Some(&json!(false)));
    assert_eq!(list.pointer("/tools/0/label"), Some(&json!("Remove Row")));
    assert!(!shell.window_state().to_string().contains("hidden-from-agents"));
}

/// Covers OPTIONS-041 and OPTIONS-083: a text that agents may not read is said to be withheld.
#[test]
fn state_when_a_text_is_withheld_should_say_so_without_it() {
    for (typed, value, is_withheld) in [("plain", json!("plain"), false), ("a secret", Value::Null, true)] {
        // Arrange
        let shell = shell();
        shell.open_at(PAGE);

        // Act
        shell.run("test.set-text", &[("text", typed)]);
        let shown = item(&shell, 1);

        // Assert
        assert_eq!((shown.get("value"), shown.get("isWithheld")), (Some(&value), Some(&json!(is_withheld))), "typed: {typed}");
    }
}

/// Covers OPTIONS-077: the feature hears of its page once per opening, and of OK or Cancel only when it was shown.
#[test]
fn draft_when_the_window_closes_should_hear_how() {
    let cases: [(&str, &str, &[&str]); 3] =
        [(PAGE, "options.accept", &["begin", "accept"]), (PAGE, "options.cancel", &["begin", "cancel"]), (OTHER_PAGE, "options.accept", &[])];
    for (page, command, expected) in cases {
        // Arrange
        let shell = shell();
        shell.open_at(page);
        if page == PAGE {
            shell.run("options.select-page", &[("page", OTHER_PAGE)]);
            shell.run("options.select-page", &[("page", PAGE)]);
        }

        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert_eq!((outcome, calls(&shell).as_slice()), (CommandOutcome::Completed, expected), "page: {page}, command: {command}");
        assert!(shell.window_state().is_null(), "page: {page}, command: {command}");
    }
}

/// Covers OPTIONS-054 and OPTIONS-077: OK with something wrong in a box of the feature saves nothing, and goes to its page.
#[test]
fn accept_when_the_draft_is_wrong_should_keep_the_window_open() {
    // Arrange
    let shell = shell();
    shell.open_at(PAGE);
    shell.run("test.set-text", &[("text", "wrong")]);
    shell.run("options.select-page", &[("page", OTHER_PAGE)]);

    // Act
    let refused = shell.run("options.accept", &[]);

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains("The text is wrong.")), "{refused:?}");
    assert_eq!(shell.window_field("page"), json!(PAGE));
    assert_eq!(calls(&shell), ["begin"]);
}

/// Returns the draft as `read` sees it.
fn read<Seen>(window: &VisualTestContext, read: impl FnOnce(&Draft) -> Seen) -> Seen {
    window.read(|app| read(app.global::<Draft>()))
}

/// Covers OPTIONS-046: a click selects a row, one on its check box switches it without selecting it, and the keys do the same.
#[test]
fn list_when_used_with_mouse_and_keys_should_select_switch_and_move() {
    // Arrange
    let (_main_window, mut window) = shell().open_windows(PAGE);
    // Act
    click(&mut window, "options-row-check-box-rows-b");
    let after_check_box = read(&window, |draft| (draft.selected.clone(), draft.rows.get(1).copied()));
    click(&mut window, "options-row-rows-a");
    let after_click = read(&window, |draft| draft.selected.clone());
    // The click gives the focus to the list.
    press(&mut window, "down space secondary-down secondary-up end");
    // Assert
    assert_eq!(after_check_box, (None, Some(("b", true))));
    assert_eq!(after_click.as_deref(), Some("a"));
    read(&window, |draft| {
        assert_eq!(draft.rows.get(1), Some(&("b", false)));
        assert_eq!(draft.calls, ["begin", "down", "up"]);
        assert_eq!(draft.selected.as_deref(), Some("d"));
    });
}

/// Covers OPTIONS-046: only rows in view are drawn, and the selected one is brought into view.
#[test]
fn list_when_a_row_out_of_view_is_selected_should_scroll_to_it() {
    // Arrange
    let (_main_window, mut window) = shell().open_windows(PAGE);
    let list = drawn(&mut window, "options-list-rows");

    // Act
    window.update(|_, app| change(app, |draft| draft.selected = Some("d".to_owned())));
    window.run_until_parked();
    let row = drawn(&mut window, "options-row-rows-d");

    // Assert
    assert!(row.top() >= list.top() && row.bottom() <= list.bottom(), "row: {row:?}, list: {list:?}");
}
