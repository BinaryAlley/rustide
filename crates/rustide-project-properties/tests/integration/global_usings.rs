//! Behavior tests for the table of global usings (PROJPROP-043), driven by commands as automation does it.

use rustide_commands::{CommandOrigin, CommandOutcome};
use serde_json::{Value, json};

use crate::properties_shell::{GATE, PropertiesShell};

/// Adds a using.
const ADD: &str = "project-properties.add-using";

/// Changes one.
const CHANGE: &str = "project-properties.change-using";

/// Takes one out.
const DELETE: &str = "project-properties.delete-using";

/// Returns [`GATE`] with the items `items`, one in each line.
fn gate_with(items: &[&str]) -> String {
    let lines = items.iter().fold(String::new(), |lines, item| lines + "    " + item + "\r\n");
    GATE.replace("\r\n</Project>", &format!("\r\n  <ItemGroup>\r\n{lines}  </ItemGroup>\r\n</Project>"))
}

/// Returns the names in the table.
fn names(shell: &PropertiesShell) -> Vec<Value> {
    let usings = shell.page("/globalUsings/usings").as_array().cloned().unwrap_or_default();
    usings.iter().filter_map(|using| using.get("using").cloned()).collect()
}

/// Covers PROJPROP-043 and PROJPROP-031: one is added, and a step takes it back.
#[test]
fn add_using_when_it_is_new_should_write_one_entry_that_can_be_taken_back() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    let outcome = shell.change(ADD, &[("using", "River.Water"), ("alias", "Water")]);
    let (text, shown) = (shell.gate(), names(&shell));
    shell.run("edit.undo", &[]);
    shell.wait_until_written();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(text, gate_with(&["<Using Include=\"River.Water\" Alias=\"Water\" />"]));
    assert_eq!((shown, shell.gate()), (vec![json!("River.Water")], GATE.to_owned()));
}

/// Covers PROJPROP-043: what is no using, or is there already, writes nothing.
#[test]
fn add_using_when_it_cannot_be_one_should_write_nothing() {
    // Arrange
    let text = gate_with(&["<Using Include=\"River.Water\" />"]);
    let shell = PropertiesShell::with_page(&text).expect("the page opens");
    let cases: [&[(&str, &str)]; 4] = [
        &[("using", "River.Water")],
        &[("using", "A;B")],
        &[("using", "System.Math"), ("alias", "M"), ("static", "true")],
        &[("using", "System.Math"), ("static", "perhaps")],
    ];
    for arguments in cases {
        // Act
        let outcome = shell.change(ADD, arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {arguments:?}: {outcome:?}");
        assert_eq!(shell.gate(), text, "case: {arguments:?}");
    }
}

/// Covers PROJPROP-043: a change and a deletion touch only the entry that is meant.
#[test]
fn change_using_when_one_is_named_should_change_that_one_alone() {
    // Arrange
    let items = ["<Using Include=\"System.Math\" Static=\"true\" />", "<Using Include=\"System.Math\" Alias=\"M\" />", "<Compile Remove=\"Old.cs\" />"];
    let shell = PropertiesShell::with_page(&gate_with(&items)).expect("the page opens");

    // Act
    let same = shell.change(CHANGE, &[("using", "System.Math"), ("alias", "M"), ("new-alias", "M")]);
    shell.change(CHANGE, &[("using", "System.Math"), ("alias", "M"), ("new-using", "River.Depth"), ("new-alias", "")]);
    let changed = shell.gate();
    shell.change(DELETE, &[("using", "System.Math"), ("static", "true")]);

    // Assert
    assert_eq!(same, CommandOutcome::Completed);
    assert_eq!(changed, gate_with(&[items[0], "<Using Include=\"River.Depth\" />", items[2]]));
    assert_eq!(shell.gate(), gate_with(&["<Using Include=\"River.Depth\" />", items[2]]));
}

/// Covers PROJPROP-043: an entry with a condition is shown and changed only in the file.
#[test]
fn delete_using_when_the_entry_has_a_condition_should_refuse() {
    // Arrange
    let text = gate_with(&["<Using Include=\"River.Tests\" Condition=\"'$(Configuration)'=='Debug'\" />"]);
    let shell = PropertiesShell::with_page(&text).expect("the page opens");

    // Act
    let refused = shell.change(DELETE, &[("using", "River.Tests")]);
    let missing = shell.change(DELETE, &[("using", "River.Rain")]);

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains("condition")), "{refused:?}");
    assert!(matches!(missing, CommandOutcome::Failed { .. }), "{missing:?}");
    assert_eq!((shell.gate(), shell.page("/globalUsings/usings/0/canChange")), (text, json!(false)));
}

/// Covers PROJPROP-043 and PROJPROP-050: agents use the table as people do, and read whether the imported ones show.
#[test]
fn show_imported_usings_when_an_agent_hides_them_should_tell_it_in_the_state() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    let before = shell.page("/globalUsings/showsImported");
    let agent = CommandOrigin::Agent(None);

    // Act
    let hidden = shell.run_as(agent, &[], ("project-properties.show-imported-usings", &[("shown", "false")]));
    let added = shell.run_as(agent, &[], (ADD, &[("using", "River.Water")]));
    shell.wait_until_written();

    // Assert
    assert_eq!((before, hidden, shell.page("/globalUsings/showsImported")), (json!(true), CommandOutcome::Completed, json!(false)));
    assert!(matches!(added, CommandOutcome::Started { .. }), "{added:?}");
    assert_eq!(names(&shell), [json!("River.Water")]);
}

/// Covers PROJPROP-043 and PROJPROP-050: an agent needs no permission for a using, so nothing that the evaluation of the project would work out gets in as one.
#[test]
fn add_using_when_an_agent_gives_an_expression_should_write_nothing() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    let expression = "$([System.IO.File]::ReadAllText('secret.txt'))";
    let cases: [&[(&str, &str)]; 4] =
        [&[("using", expression)], &[("using", "@(Compile)")], &[("using", "River\" Condition=\"true")], &[("using", "River.Water"), ("alias", expression)]];
    for arguments in cases {
        // Act
        let outcome = shell.run_as(CommandOrigin::Agent(None), &[], (ADD, arguments));

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {arguments:?}: {outcome:?}");
        assert_eq!(shell.gate(), GATE, "case: {arguments:?}");
    }
}

/// Covers PROJPROP-041 and PROJPROP-043: the row with the table has no value of its own.
#[test]
fn set_when_the_row_is_the_table_should_refuse() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    let outcome = shell.change("project-properties.set", &[("property", "global-usings"), ("value", "River")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(shell.gate(), GATE);
}
