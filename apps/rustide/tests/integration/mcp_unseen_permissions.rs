//! What switching MCP on does to permissions that the user has not seen yet (MCPOPTIONS-033, MCPOPTIONS-034), and what the
//! old name of a setting does whose permission covers more by now (MCPOPTIONS-022, MCPOPTIONS-037).

use serde_json::{Value, json};

use crate::mcp_shell::{DANGEROUS_ACTIONS, ENABLED, McpShell, settings_with};

/// Switching MCP on does not count as having seen a permission that the file does not name, and takes back one that the file has on.
#[test]
fn options_window_when_mcp_is_switched_on_should_keep_an_unseen_permission_new() {
    // Arrange
    let mut settings = settings_with(&["Exit Rustide"]);
    if let Some(values) = settings.as_object_mut() {
        values.insert(ENABLED.to_owned(), json!(false));
        values.remove("mcp.allow-run-and-profile-programs");
    }
    let shell = McpShell::new(&settings).expect("the app starts");

    // Act
    shell.switch(ENABLED, true);
    shell.settle();
    let on_disk = shell.home.on_disk();
    shell.open_at(DANGEROUS_ACTIONS);

    // Assert
    assert_eq!((on_disk.get("mcp.allow-run-and-profile-programs"), on_disk.get("mcp.allow-exit-rustide")), (None, Some(&Value::Bool(false))));
    assert_eq!(shell.item("label", "Run Programs").get("isNew"), Some(&json!(true)));
    assert_eq!(shell.permissions_on(), Vec::<String>::new());
}

/// Covers MCPOPTIONS-022 and MCPOPTIONS-037: the user had switched three permissions on before they covered snapshots of memory. They are off and new under
/// their new setting names, and the old names stay in the file.
#[test]
fn permissions_when_the_file_has_the_names_from_before_snapshots_should_be_off_and_new() {
    // Arrange
    let old_names = ["mcp.allow-delete-files", "mcp.allow-run-programs", "mcp.allow-read-program-output"];
    let mut settings = settings_with(&["Exit Rustide"]);
    if let Some(values) = settings.as_object_mut() {
        for (old, new) in
            old_names.iter().zip(["mcp.allow-delete-files-and-snapshots", "mcp.allow-run-and-profile-programs", "mcp.allow-read-program-contents"])
        {
            values.insert((*old).to_owned(), json!(true));
            values.remove(new);
        }
    }

    // Act
    let shell = McpShell::new(&settings).expect("the app starts");
    let on = shell.permissions_on();
    shell.open_at(DANGEROUS_ACTIONS);

    // Assert
    assert_eq!(on, ["Exit Rustide"]);
    for name in ["Delete Files", "Run Programs", "Read Program Output"] {
        let item = shell.item("label", name);
        assert_eq!((item.get("isNew"), item.get("value")), (Some(&json!(true)), Some(&json!(false))), "{name}: {item}");
    }
    assert!(old_names.iter().all(|name| shell.home.on_disk().get(*name) == Some(&json!(true))), "{}", shell.home.on_disk());
}
