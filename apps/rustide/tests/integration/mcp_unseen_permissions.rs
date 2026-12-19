//! What switching MCP on does to permissions that the user has not seen yet (MCPOPTIONS-033, MCPOPTIONS-034).

use serde_json::{Value, json};

use crate::mcp_shell::{DANGEROUS_ACTIONS, ENABLED, McpShell, settings_with};

/// Switching MCP on does not count as having seen a permission that the file does not name, and takes back one that the file has on.
#[test]
fn options_window_when_mcp_is_switched_on_should_keep_an_unseen_permission_new() {
    // Arrange
    let mut settings = settings_with(&["Exit Rustide"]);
    if let Some(values) = settings.as_object_mut() {
        values.insert(ENABLED.to_owned(), json!(false));
        values.remove("mcp.allow-run-programs");
    }
    let shell = McpShell::new(&settings).expect("the app starts");

    // Act
    shell.switch(ENABLED, true);
    shell.settle();
    let on_disk = shell.home.on_disk();
    shell.open_at(DANGEROUS_ACTIONS);

    // Assert
    assert_eq!((on_disk.get("mcp.allow-run-programs"), on_disk.get("mcp.allow-exit-rustide")), (None, Some(&Value::Bool(false))));
    assert_eq!(shell.item("label", "Run Programs").get("isNew"), Some(&json!(true)));
    assert_eq!(shell.permissions_on(), Vec::<String>::new());
}
