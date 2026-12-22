//! Integration tests for what the close button of a tool window's title bar closes (OPTENV-022, with DOCK-025): the window in front, or every open window of
//! its tab group when the user has chosen that.

use gpui::TestAppContext;
use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_user_interface::{AUTO_HIDE, CLOSE_TOOL_WINDOW, CommandDispatcher, DockSide, SHOW_TOOL_WINDOW, Setting, SettingsRegistry, ToolWindowId};
use serde_json::{Value, json};

use crate::auto_hidden_windows::{FIRST, GroupShell, TOOL_WINDOWS};

/// Where the icon of the close button is drawn: every icon can be found by `icon-` and its name.
const CLOSE_ICON: &str = "icon-close";

/// The setting of the page Environment > General, as the settings file names it.
const AFFECTS_ACTIVE_ONLY: &str = "docking.close-button-affects-active-tool-window-only";

/// Returns the application of `shell`, for what needs no window.
fn app_of(shell: &GroupShell) -> &TestAppContext {
    &shell.window
}

/// Gives the setting the value `value`, as the options window does.
fn choose(shell: &GroupShell, value: Value) {
    let setting = Setting { name: AFFECTS_ACTIVE_ONLY, default: Value::Null, description: "" };
    app_of(shell).update(|app| SettingsRegistry::set(app, &setting, value));
    shell.window.run_until_parked();
}

/// Returns which of the tool windows are open, in the order of their tabs.
fn open_windows(shell: &GroupShell) -> Vec<ToolWindowId> {
    shell.window.read(|app| {
        let layout = shell.docking.read(app).layout();
        TOOL_WINDOWS.into_iter().map(|(id, ..)| id).filter(|id| layout.is_open(*id)).collect()
    })
}

/// Clicks the close button of the title bar that is drawn. Returns whether there is one.
fn click_close_button(shell: &mut GroupShell) -> bool {
    let button = shell.window.debug_bounds(CLOSE_ICON);
    if let Some(bounds) = button {
        shell.click(bounds.center());
    }
    button.is_some()
}

/// Covers OPTENV-022 and DOCK-025: the button closes the window in front while the setting is on, as it is at first and with any value that is none of it,
/// and every open window of the tab group while it is off.
#[test]
fn simulate_click_when_the_close_button_is_clicked_should_close_what_the_setting_says() {
    let [first, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
    let cases = [
        ("at first", None, vec![second, third]),
        ("on", Some(json!(true)), vec![second, third]),
        ("off", Some(json!(false)), vec![]),
        ("a value that is none of the setting", Some(json!("no")), vec![second, third]),
    ];
    for (case, value, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = GroupShell::new(&mut context, DockSide::Left, 3).expect("the group can be set up");
        if let Some(value) = value {
            choose(&shell, value);
        }
        let before = open_windows(&shell);

        // Act
        let is_clicked = click_close_button(&mut shell);

        // Assert
        assert!(is_clicked, "{case}: a title bar with a close button is drawn");
        assert_eq!(before, vec![first, second, third], "{case}");
        assert_eq!(open_windows(&shell), expected, "{case}");
    }
}

/// Covers OPTENV-022: the setting is followed at once, and a window of the group that was closed before stays closed and comes back alone.
#[test]
fn simulate_click_when_the_setting_changes_while_rustide_runs_should_follow_it_at_the_next_click() {
    // Arrange
    let [first, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
    let mut context = TestAppContext::single();
    let mut shell = GroupShell::new(&mut context, DockSide::Bottom, 3).expect("the group can be set up");

    // Act
    let is_clicked_first = click_close_button(&mut shell);
    let after_the_first_click = open_windows(&shell);
    choose(&shell, json!(false));
    let is_clicked_again = click_close_button(&mut shell);
    let after_the_second_click = open_windows(&shell);
    shell.run(SHOW_TOOL_WINDOW, third);

    // Assert
    assert!(is_clicked_first && is_clicked_again, "a title bar with a close button is drawn both times");
    assert_eq!(after_the_first_click, vec![second, third]);
    assert_eq!(after_the_second_click, vec![]);
    assert_eq!(open_windows(&shell), vec![third], "showing one window of a closed group opens that one only");
    assert!(!open_windows(&shell).contains(&first));
}

/// Covers OPTENV-022 and DOCK-048: an auto-hidden window that is slid into view is alone in its pane, so the button closes it alone whatever the setting is.
#[test]
fn simulate_click_when_the_window_is_slid_into_view_should_close_that_window_only() {
    // Arrange
    let [first, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
    let mut context = TestAppContext::single();
    let mut shell = GroupShell::new(&mut context, DockSide::Right, 3).expect("the group can be set up");
    choose(&shell, json!(false));
    shell.run(AUTO_HIDE, FIRST);
    shell.run(SHOW_TOOL_WINDOW, second);
    let slid_out = shell.slid_out();

    // Act
    let is_clicked = click_close_button(&mut shell);

    // Assert
    assert!(is_clicked, "the pane that is slid into view has a close button");
    assert_eq!(slid_out, Some(second));
    assert_eq!(open_windows(&shell), vec![first, third]);
    assert_eq!(shell.slid_out(), None);
}

/// Covers OPTENV-022 and AGENTS.md rule 22: the command closes one window, or the whole group when `wholeGroup` says so, whatever the setting is, and says
/// what is wrong with another value.
#[test]
fn run_when_close_is_given_the_whole_group_should_close_every_open_window_of_it() {
    let [first, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
    let cases = [
        ("without it", None, Some(vec![first, third])),
        ("false", Some("false"), Some(vec![first, third])),
        ("true", Some("true"), Some(vec![])),
        ("neither", Some("all"), None),
    ];
    for (case, whole_group, expected) in cases {
        for is_setting_on in [true, false] {
            // Arrange
            let mut context = TestAppContext::single();
            let shell = GroupShell::new(&mut context, DockSide::Left, 3).expect("the group can be set up");
            choose(&shell, json!(is_setting_on));
            let arguments = CommandArguments::default().with("toolWindow", second.as_str());
            let arguments = whole_group.map_or_else(|| arguments.clone(), |value| arguments.clone().with("wholeGroup", value));

            // Act
            let outcome = app_of(&shell).update(|app| CommandDispatcher::run(CLOSE_TOOL_WINDOW, &arguments, app));

            // Assert
            if let Some(open) = &expected {
                assert_eq!(outcome, CommandOutcome::Completed, "{case}, setting {is_setting_on}");
                assert_eq!(&open_windows(&shell), open, "{case}, setting {is_setting_on}");
            } else {
                assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("wholeGroup")), "{case}: {outcome:?}");
                assert_eq!(open_windows(&shell), vec![first, second, third], "{case}: nothing closes");
            }
        }
    }
}

/// Covers OPTENV-022: closing the whole group of a window that is not registered says so, as closing it alone does.
#[test]
fn run_when_the_whole_group_of_an_unknown_window_shall_close_should_say_that_it_is_unknown() {
    // Arrange
    let mut context = TestAppContext::single();
    let shell = GroupShell::new(&mut context, DockSide::Left, 2).expect("the group can be set up");
    let arguments = CommandArguments::default().with("toolWindow", "nowhere").with("wholeGroup", "true");

    // Act
    let outcome = app_of(&shell).update(|app| CommandDispatcher::run(CLOSE_TOOL_WINDOW, &arguments, app));

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{outcome:?}");
    assert_eq!(open_windows(&shell).len(), 2);
}
