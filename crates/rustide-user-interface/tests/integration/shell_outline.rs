//! Short readings of the shell's states, for the tests of what features add to the menus, the main toolbar and the status bar.

use serde_json::{Value, json};

use crate::file_command_shell::FileCommandShell;

/// How an outline writes a separator.
pub(crate) const SEPARATOR: &str = "-";

/// Returns the menu or submenu at `path`, such as `["File", "Open"]`, as the `shell.menus` state lists it.
pub(crate) fn menu_at(shell: &FileCommandShell, path: &[&str]) -> Value {
    let menus = json!({ "rows": shell.state("shell.menus") });
    path.iter().fold(menus, |parent, label| {
        let rows = parent.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        rows.into_iter().find(|row| row.get("label") == Some(&json!(label))).unwrap_or_default()
    })
}

/// Returns the rows of the menu or submenu at `path`, top to bottom: the command of a command row, the label and ` >` of a submenu row, and
/// [`SEPARATOR`] for a separator.
pub(crate) fn menu_outline(shell: &FileCommandShell, path: &[&str]) -> Vec<String> {
    menu_at(shell, path).get("rows").map_or_else(Vec::new, entry_names)
}

/// Returns the entries of the main toolbar, left to right: the command of a button, and [`SEPARATOR`] for a separator.
pub(crate) fn toolbar_outline(shell: &FileCommandShell) -> Vec<String> {
    entry_names(&shell.state("shell.toolbar"))
}

/// Returns the items of the status bar, left to right: the side and the text of each.
pub(crate) fn status_bar_outline(shell: &FileCommandShell) -> Vec<(String, String)> {
    let items = shell.state("shell.status-bar").get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    items.iter().map(|item| (text_field(item, "side"), text_field(item, "text"))).collect()
}

/// Returns how an outline writes each entry of `entries`, a list of menu rows or toolbar entries.
fn entry_names(entries: &Value) -> Vec<String> {
    let name = |entry: &Value| match text_field(entry, "kind").as_str() {
        "separator" => SEPARATOR.to_owned(),
        "submenu" => format!("{} >", text_field(entry, "label")),
        _ => text_field(entry, "command"),
    };
    entries.as_array().map_or_else(Vec::new, |all| all.iter().map(name).collect())
}

/// Returns the text in the field `name` of `entry`, or an empty text when it has none.
fn text_field(entry: &Value, name: &str) -> String {
    entry.get(name).and_then(Value::as_str).unwrap_or_default().to_owned()
}
