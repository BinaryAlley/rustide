//! Integration tests for what the tree has selected after a file was renamed in another part of Rustide (specs/editor/rename.md, RENAME-037).

use std::fs;

use rustide_user_interface::{RenamedFiles, SolutionService};
use rustide_workspace::fixtures::one_project_load;
use tempfile::TempDir;

use crate::search_shell::SearchShell;

/// Covers RENAME-037: a selected file stays selected under its new name, and again when that is taken back. Another selected node stays as it is.
#[test]
fn show_tree_when_a_file_was_renamed_should_keep_it_selected() {
    for (selected, expected) in [("Hold.cs", "Room.cs"), ("Attic.cs", "Attic.cs"), ("Shop", "Shop")] {
        // Arrange
        let folder = TempDir::new().expect("a folder can be made");
        let names = ["Attic.cs", "Hold.cs", "Yard.cs"];
        names.iter().try_for_each(|name| fs::write(folder.path().join(name), "")).expect("the files can be written");
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        let load = one_project_load(folder.path(), &names);
        shell.context.update(|app| shell.solution.update(app, |service, context| service.open_load(load, context)));
        shell.context.run_until_parked();
        shell.run_on("solution-explorer.expand-node", "Shop");
        shell.run_on("solution-explorer.select-node", selected);
        let (old, new) = (folder.path().join("Hold.cs"), folder.path().join("Room.cs"));
        let mut after = Vec::new();

        // Act
        for (from, to) in [(&old, &new), (&new, &old)] {
            fs::rename(from, to).expect("the file can be renamed");
            shell.context.update(|app| {
                RenamedFiles::report(app, from, to);
                let paths = [from.clone(), to.clone()].into();
                shell.solution.update(app, |service: &mut SolutionService, context| service.follow_files(paths, context));
            });
            shell.context.run_until_parked();
            after.push((shell.selected(), shell.rows().iter().any(|row| row.contains(expected))));
        }

        // Assert
        assert_eq!(after, [(Some(expected.to_owned()), true), (Some(selected.to_owned()), expected == selected)], "{selected}");
    }
}
