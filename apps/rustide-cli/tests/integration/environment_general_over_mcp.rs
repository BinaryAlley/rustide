//! The behavior test of AGENTS.md rule 62 for the page Environment > General of the options window: an agent reads the settings of the page and what follows
//! from them, and closes a whole tab group as the close button does, through MCP alone, against a real workbench.

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_in_files_over_mcp::SharedWorkbench;

/// The tool that reads every setting.
const SETTINGS: &str = "state_options_settings";

/// The tool that reads the menus of the menu strip.
const MENUS: &str = "state_shell_menus";

/// The tool that reads where the tool windows are.
const DOCKING: &str = "state_shell_docking";

/// The tool that closes a tool window.
const CLOSE_TOOL_WINDOW: &str = "command_window_close-tool-window";

/// The identifier of the page.
const PAGE: &str = "environment.general";

/// The settings of the page that do something, as the settings file names them.
const PAGE_SETTINGS: [&str; 4] =
    ["environment.recent-item-count", "environment.title-case-menu-bar", "docking.close-button-affects-active-tool-window-only", "environment.tooltip-colors"];

/// Returns a workbench with a small solution, in which a person works and to which an agent is connected.
fn workbench() -> Result<SharedWorkbench, String> {
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "class Cart;\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    SharedWorkbench::new(&files, Vec::new())
}

/// Returns the fields `fields` of each setting of the page, as the agent reads them.
fn read_settings<const COUNT: usize>(shared: &SharedWorkbench, fields: [&str; COUNT]) -> Vec<[Value; COUNT]> {
    let (settings, _) = shared.agent_call(SETTINGS, json!({}));
    let of = |name: &str| settings.as_array().and_then(|all| all.iter().find(|setting| setting.get("name") == Some(&json!(name)))).cloned().unwrap_or_default();
    PAGE_SETTINGS.iter().map(|name| fields.map(|field| of(name).get(field).cloned().unwrap_or_default())).collect()
}

/// Returns the label and the title of each menu of the menu strip, as the agent reads them.
fn read_titles(shared: &SharedWorkbench) -> Vec<(String, String)> {
    let (menus, _) = shared.agent_call(MENUS, json!({}));
    let text = |menu: &Value, field: &str| menu.get(field).and_then(Value::as_str).unwrap_or_default().to_owned();
    menus.as_array().into_iter().flatten().map(|menu| (text(menu, "label"), text(menu, "title"))).collect()
}

/// Covers OPTENV-020 to OPTENV-023, OPTIONS-083 and AGENTS.md rule 61: an agent reads each setting of the page with its page and what it allows, sees what
/// the user puts in force in the options window, and sees the titles of the menu strip follow. It cannot press the controls of the window itself.
#[test]
fn serve_mcp_when_a_person_changes_environment_general_should_show_an_agent_what_is_in_force() {
    // Arrange
    let shared = workbench().expect("the workbench can be made");
    let at_first = read_settings(&shared, ["page", "value", "allowed", "isForUserOnly"]);
    let titles_at_first = read_titles(&shared);
    let opened = shared.person_runs("tools.options", &[("page", PAGE)]);

    // Act
    let refused = shared.agent_call("command_options_set-value", json!({ "setting": PAGE_SETTINGS[1], "value": "false" }));
    let after_the_agent = read_settings(&shared, ["value"]);
    let chosen: Vec<CommandOutcome> = PAGE_SETTINGS
        .into_iter()
        .zip(["3", "false", "false", "dark"])
        .map(|(name, value)| shared.person_runs("options.set-value", &[("setting", name), ("value", value)]))
        .collect();
    let accepted = shared.person_runs("options.accept", &[]);

    // Assert
    let allowed = [
        json!({ "kind": "number", "minimum": 1, "maximum": 24 }),
        json!({ "kind": "boolean" }),
        json!({ "kind": "boolean" }),
        json!({ "kind": "choice", "values": ["light", "dark"] }),
    ];
    let defaults = [json!(10), json!(true), json!(true), json!("light")];
    let expected_at_first: Vec<[Value; 4]> =
        defaults.iter().zip(&allowed).map(|(default, allowed)| [json!(PAGE), default.clone(), allowed.clone(), json!(false)]).collect();
    assert_eq!(at_first, expected_at_first);
    assert!(refused.1, "an agent presses no control of the options window: {refused:?}");
    assert_eq!(after_the_agent, defaults.map(|default| [default]).to_vec());
    assert_eq!(opened, CommandOutcome::Completed);
    assert!(chosen.iter().all(|outcome| *outcome == CommandOutcome::Completed) && accepted == CommandOutcome::Completed, "{chosen:?}, {accepted:?}");
    assert_eq!(read_settings(&shared, ["value"]), [[json!(3)], [json!(false)], [json!(false)], [json!("dark")]]);
    assert!(titles_at_first.iter().any(|(label, title)| label == "File" && title == "File"), "{titles_at_first:?}");
    let in_capitals: Vec<(String, String)> = titles_at_first.iter().map(|(label, _)| (label.clone(), label.to_uppercase())).collect();
    assert_eq!(read_titles(&shared), in_capitals);
}

/// Covers OPTENV-022 and AGENTS.md rule 61: an agent closes every open window of a tab group with one call, as the close button does when the user has
/// chosen that, and is told what is wrong with a value that is neither.
#[test]
fn serve_mcp_when_an_agent_closes_a_whole_tab_group_should_close_every_open_window_of_it() {
    // Arrange
    let shared = workbench().expect("the workbench can be made");
    let floated = shared.agent_call("command_window_float", json!({ "toolWindow": "solution-explorer" }));
    let group_of_explorer = |state: &Value| {
        let floating = state.pointer("/layout/floating").and_then(Value::as_array).cloned().unwrap_or_default();
        floating.iter().find_map(|entry| entry.get("group").filter(|group| group.pointer("/windows/0") == Some(&json!("solution-explorer"))).cloned())
    };
    let (while_floating, _) = shared.agent_call(DOCKING, json!({}));
    let group_id = group_of_explorer(&while_floating).and_then(|floating| floating.get("id").map(Value::to_string)).expect("the Solution Explorer floats");
    let joined = shared.agent_call("command_window_dock-tool-window", json!({ "toolWindow": "output", "target": format!("group:{group_id}:center") }));
    let (before, _) = shared.agent_call(DOCKING, json!({}));

    // Act
    let refused = shared.agent_call(CLOSE_TOOL_WINDOW, json!({ "toolWindow": "solution-explorer", "wholeGroup": "all" }));
    let (after_refusal, _) = shared.agent_call(DOCKING, json!({}));
    let closed = shared.agent_call(CLOSE_TOOL_WINDOW, json!({ "toolWindow": "solution-explorer", "wholeGroup": "true" }));
    let (after, _) = shared.agent_call(DOCKING, json!({}));

    // Assert
    let open_windows = |state: &Value| group_of_explorer(state).and_then(|floating| floating.get("openWindows").cloned());
    assert_eq!((floated.1, joined.1), (false, false), "{floated:?}, {joined:?}");
    assert_eq!(open_windows(&before), Some(json!(["solution-explorer", "output"])), "{before}");
    assert!(refused.1 && refused.0.to_string().contains("wholeGroup"), "{refused:?}");
    assert_eq!(after_refusal.get("layout"), before.get("layout"), "a refused call closes nothing");
    assert!(!closed.1, "{closed:?}");
    assert_eq!(open_windows(&after), Some(json!([])), "{after}");
    let closed_windows = after.pointer("/layout/closed").and_then(Value::as_array).cloned().unwrap_or_default();
    assert!(["solution-explorer", "output"].iter().all(|id| closed_windows.contains(&json!(id))), "{closed_windows:?}");
}
