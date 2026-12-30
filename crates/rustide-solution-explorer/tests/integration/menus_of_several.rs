//! Integration tests for the context menus of several selected rows and for what their commands do with all of them (specs/solution-explorer/context-menus.md,
//! SECTX-023, SECTX-024, SECTX-042, SECTX-043 and SECTX-046).

use std::path::{MAIN_SEPARATOR_STR, Path};

use rustide_commands::CommandOutcome;

use crate::{
    comparing_files::register_comparing,
    context_menus::lines_of,
    forwarded_commands::register_stand_ins,
    search_shell::{SOLUTION_ROW, SearchShell},
    selecting_several::{SELECT_NODE, select_rows, shell_with_files},
};

/// The command that opens files.
const OPEN: &str = "solution-explorer.open";

/// The menu of two files of a project without tests, while nothing is installed that compares files (SECTX-023).
const FILES: &str = "\
Open [works]
Open With...
---
Code Cleanup >
---
Collapse All Descendants (Ctrl+Left Arrow) [works] [dimmed]
New Solution Explorer View [dimmed]
---
Compare Selected [works] [dimmed]
---
Git >
---
Exclude From Project [works]
---
Cut (Ctrl+X) [works]
Copy (Ctrl+C) [works]
Delete (Del) [works]
Rename (F2) [works] [dimmed]
---
Copy Full Path [works]
Open Containing Folder
---
Properties (Alt+Enter)";

/// The menu of a file and a folder of a project without tests (SECTX-024).
const FILE_AND_FOLDER: &str = "\
Compare With... [works] [dimmed]
---
Git >
---
Exclude From Project [works]
---
Cut (Ctrl+X) [works]
Copy (Ctrl+C) [works]
Delete (Del) [works]
---
Copy Full Path [works]
Open Containing Folder
---
Properties (Alt+Enter)";

/// The menu of two folders of a project (SECTX-043).
const FOLDERS: &str = "\
Add >
  New Item... (Ctrl+Shift+A) [works] [dimmed]
  Existing Item... (Shift+Alt+A) [works] [dimmed]
  Existing Item as Link... [works] [dimmed]
  New Folder [works] [dimmed]
  ---
  Class... (Shift+Alt+C) [dimmed]
  ---
  New EditorConfig [dimmed]
---
Collapse All Descendants (Ctrl+Left Arrow) [works] [dimmed]
New Solution Explorer View [dimmed]
---
Git >
---
Exclude From Project [works]
---
Cut (Ctrl+X) [works]
Copy (Ctrl+C) [works]
Delete (Del) [works]
Rename (F2) [works] [dimmed]
---
Copy Full Path [works]
Open Folder in File Explorer [works]
---
Properties (Alt+Enter)";

/// The menu of two loaded projects while nothing is installed that builds (SECTX-042).
const PROJECTS: &str = "\
Build Selection [works] [dimmed]
Rebuild Selection [works] [dimmed]
Clean Selection [works] [dimmed]
---
Project Dependencies...
Project Build Order...
---
Git >
---
Cut (Ctrl+X) [works] [dimmed]
Copy (Ctrl+C) [works] [dimmed]
Remove (Del) [works] [dimmed]
---
Configure Startup Projects...
---
Unload Project [works]
Load Direct Dependencies [works]
Load Entire Dependency Tree
---
Properties (Alt+Enter)";

/// Returns the shell with the library holding two files and two folders with a file each.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_folders() -> Result<SearchShell, String> {
    shell_with_files(&["Lamps/One.cs", "Shades/Two.cs", "A.cs", "B.cs"])
}

/// Returns the context menu of what is selected, as [`lines_of`] writes it, one text.
fn menu(shell: &SearchShell) -> String {
    shell.state().get("contextMenu").map_or_default(lines_of).join("\n")
}

/// Covers SECTX-023, SECTX-024, SECTX-042, SECTX-043 and SECTX-046: the menu has what all selected rows have in common.
#[test]
fn state_when_several_rows_are_selected_should_have_the_menu_that_they_have_in_common() {
    // Arrange
    let shell = shell_with_folders().expect("the shell can be set up");
    let cases: [(&[&str], &str); 6] = [
        (&["A.cs", "B.cs"], FILES),
        (&["A.cs", "Lamps"], FILE_AND_FOLDER),
        (&["Lamps", "Shades"], FOLDERS),
        (&["Sample.App", "Sample.Library"], PROJECTS),
        (&["Sample.App", "A.cs"], "Git >\n---\nProperties (Alt+Enter)"),
        (&["Dependencies", "A.cs"], ""),
    ];

    for (texts, expected) in cases {
        // Act
        let outcome = select_rows(&shell, texts);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {texts:?}");
        assert_eq!(menu(&shell), expected, "case: {texts:?}");
    }
}

/// Covers SECTX-046 and FILEOP-141: rows that are deleted and rows that are removed have no way in common to take them away.
#[test]
fn state_when_some_rows_would_be_deleted_and_others_removed_should_disable_delete() {
    // Arrange
    let shell = shell_with_folders().expect("the shell can be set up");
    shell.run_on("solution-explorer.expand-node", "docs");

    // Act
    select_rows(&shell, &["readme.md", "A.cs"]);

    // Assert
    let lines = menu(&shell);
    assert!(lines.contains("Delete (Del) [works] [dimmed]"), "{lines}");
    assert!(!lines.contains("Remove") && !lines.contains("Exclude"), "{lines}");
}

/// Covers SECTX-046: the paths of the selected rows are copied from the top down, each on a line of its own.
#[test]
fn copy_full_path_when_several_rows_are_selected_should_copy_each_on_its_own_line() {
    // Arrange
    let shell = shell_with_folders().expect("the shell can be set up");
    select_rows(&shell, &["B.cs", "A.cs"]);

    // Act
    let outcome = shell.run("solution-explorer.copy-full-path", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let path_of = |file: &str| shell.load.project_file("Sample.Library", file).display().to_string().replace('/', MAIN_SEPARATOR_STR);
    let expected = ["A.cs", "B.cs"].map(path_of).join("\n");
    assert_eq!(shell.context.read_from_clipboard().and_then(|item| item.text()), Some(expected));
    assert_eq!(shell.status(), "Copied 2 paths");
}

/// Covers SECTX-046: Open opens every selected file from the top down, and nothing when one of the rows is no file.
#[test]
fn open_when_several_rows_are_selected_should_open_all_of_them_or_none() {
    // Arrange
    let shell = shell_with_folders().expect("the shell can be set up");

    // Act
    select_rows(&shell, &["A.cs", "Lamps"]);
    let with_a_folder = shell.run(OPEN, &[]);
    let opened_with_a_folder = shell.opened();
    select_rows(&shell, &["B.cs", "A.cs"]);
    let of_files = shell.run(OPEN, &[]);

    // Assert
    assert!(matches!(&with_a_folder, CommandOutcome::Failed { message } if message.contains("Lamps")), "{with_a_folder:?}");
    assert_eq!(opened_with_a_folder, Vec::<String>::new());
    assert_eq!(of_files, CommandOutcome::Completed);
    assert_eq!(shell.opened(), ["A.cs", "B.cs"]);
}

/// Covers SECTX-046: more than 100 files are not opened at once.
#[test]
fn open_when_very_many_files_are_selected_should_open_none() {
    // Arrange
    let names: Vec<String> = (0..101).map(|index| format!("Invoice{index:03}.cs")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let shell = shell_with_files(&names).expect("the shell can be set up");
    select_rows(&shell, &names);

    // Act
    let outcome = shell.run(OPEN, &[]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("100")), "{outcome:?}");
    assert_eq!(shell.opened(), Vec::<String>::new());
}

/// Covers SECTX-042 and SECTX-046: the selected projects are built, rebuilt and cleaned as one operation, and a file among them stops it.
#[test]
fn build_when_several_projects_are_selected_should_build_all_of_them_at_once() {
    // Arrange
    let shell = shell_with_folders().expect("the shell can be set up");
    let runs = register_stand_ins(&shell, &["build.build-solution", "build.build-project", "build.rebuild-project", "build.clean-project"], &Ok(()));
    let cases = [
        ("solution-explorer.build", "build.build-project"),
        ("solution-explorer.rebuild", "build.rebuild-project"),
        ("solution-explorer.clean", "build.clean-project"),
    ];

    for (row, built) in cases {
        // Act
        select_rows(&shell, &["Sample.App", "Sample.Library"]);
        let of_projects = shell.run(row, &[]);
        select_rows(&shell, &["Sample.App", "A.cs"]);
        let with_a_file = shell.run(row, &[]);

        // Assert
        assert_eq!(of_projects, CommandOutcome::Completed, "case: {row}");
        assert!(matches!(&with_a_file, CommandOutcome::Failed { message } if message.contains("A.cs")), "case: {row}: {with_a_file:?}");
        assert_eq!(*runs.borrow(), [(built, Some("Sample.App.csproj;Sample.Library.csproj".to_owned()))], "case: {row}");
        runs.borrow_mut().clear();
    }
}

/// Covers SECTX-023 and SECTX-046: two files are compared with the upper one on the left, and any other number is refused.
#[test]
fn compare_selected_when_two_files_are_selected_should_have_the_upper_one_on_the_left() {
    // Arrange
    let shell = shell_with_files(&["A.cs", "B.cs", "C.cs"]).expect("the shell can be set up");
    let compared = register_comparing(&shell, Ok(()));

    // Act
    select_rows(&shell, &["A.cs", "B.cs", "C.cs"]);
    let row_for_three = menu(&shell).contains("Compare Selected [works] [dimmed]");
    let of_three = shell.run("solution-explorer.compare-selected", &[]);
    select_rows(&shell, &["B.cs", "A.cs"]);
    let row_for_two = menu(&shell).contains("Compare Selected [works]\n");
    let of_two = shell.run("solution-explorer.compare-selected", &[]);

    // Assert
    assert!(row_for_three && row_for_two, "for three: {row_for_three}, for two: {row_for_two}");
    assert!(matches!(of_three, CommandOutcome::Failed { .. }), "{of_three:?}");
    assert_eq!(of_two, CommandOutcome::Completed);
    let names: Vec<_> = compared.borrow().iter().map(|(left, right)| [left, right].map(|path| Path::new(path).ends_with("A.cs"))).collect();
    assert_eq!(names, [[true, false]]);
}

/// Covers SECTX-046: `nodes` and `node` name what a command acts on, whatever is selected, but not both.
#[test]
fn copy_full_path_when_nodes_are_named_should_copy_theirs() {
    // Arrange
    let shell = shell_with_folders().expect("the shell can be set up");
    shell.run_on(SELECT_NODE, SOLUTION_ROW);
    let (first, second) = (shell.key("A.cs"), shell.key("B.cs"));

    // Act
    let of_both = shell.run("solution-explorer.copy-full-path", &[("nodes", &format!("{first};{second}"))]);
    let status = shell.status();
    let of_a_mix = shell.run("solution-explorer.copy-full-path", &[("node", &first), ("nodes", &second)]);

    // Assert
    assert_eq!((of_both, status.as_str()), (CommandOutcome::Completed, "Copied 2 paths"));
    assert!(matches!(of_a_mix, CommandOutcome::Failed { .. }), "{of_a_mix:?}");
}
