//! Integration tests for the commands that do what a drop does (specs/solution-explorer/file-operations.md, FILEOP-120 to FILEOP-129, FILEOP-152 to FILEOP-154,
//! FILEOP-210, FILEOP-213 and FILEOP-217). The files, the recycle bin and the clipboard are those of the test alone.

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_user_interface::{FileClipboard, OPEN_SOLUTIONS, RENAME_AND_MOVE_FILES};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    deleting_items::{answer, question},
    file_shell::FileShell,
    pasting_items::Desk,
    reference_shell::{ReferenceShell, failed_message},
    removing_links::{project_text, shell_with_links},
};

/// The command that moves.
const MOVE_TO: &str = "solution-explorer.move-to";

/// The command that copies.
const COPY_TO: &str = "solution-explorer.copy-to";

/// The command that links.
const LINK_TO: &str = "solution-explorer.link-to";

/// The file that most of these tests bring somewhere.
const CUSTOMER: &str = "Sample.Library/Models/Customer.cs";

/// Another file of the same project.
const SERVICE: &str = "Sample.Library/Services/OrderService.cs";

/// The folder that the first file is in.
const MODELS: &str = "Sample.Library/Models";

/// The project that both are in, which takes in every file of its folder.
const LIBRARY: &str = "Sample.Library";

/// Another project of this kind.
const STANDARD: &str = "Sample.Standard";

/// Returns the desk with the solution of three projects.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn desk() -> Result<Desk, String> {
    Ok(Desk::new(FileShell::new()?))
}

/// Runs the command `id` with the nodes of `places` and the target `target`, to its end or its question.
fn run_with_nodes(desk: &Desk, id: &'static str, places: &[&str], target: &str) -> CommandOutcome {
    let nodes: Vec<String> = places.iter().map(|place| desk.files.key(place)).collect();
    let outcome = desk.files.shell.run(id, &[("nodes", &nodes.join(";")), ("target", &desk.files.key(target))]);
    desk.wait_a_moment();
    outcome
}

/// Runs the command `id` with `paths` and the target `target`, to its end or its question.
fn run_with_paths(desk: &Desk, id: &'static str, paths: &str, target: &str) -> CommandOutcome {
    let outcome = desk.files.shell.run(id, &[("paths", paths), ("target", &desk.files.key(target))]);
    desk.wait_a_moment();
    outcome
}

/// Covers FILEOP-152, FILEOP-210 and FILEOP-213: the file is copied into the other project and selected there, and the clipboard has nothing to do with it.
#[test]
fn copy_to_when_a_file_goes_to_another_project_should_copy_and_select_it() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    let text = desk.files.text(CUSTOMER);

    // Act
    let outcome = run_with_nodes(&desk, COPY_TO, &[CUSTOMER], STANDARD);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!([desk.last("kind"), desk.last("result"), desk.last("failures")], [json!("copy-to"), json!("succeeded"), json!([])]);
    assert_eq!((desk.files.text("Sample.Standard/Customer.cs"), desk.files.text(CUSTOMER)), (text.clone(), text));
    assert_eq!(desk.files.shell.selected().as_deref(), Some("Customer.cs"));
    assert!(desk.clipboard.files().is_ok_and(|files| files.is_none()));
}

/// Covers FILEOP-152 and FILEOP-210: several files move together, and a file as the target stands for its folder.
#[test]
fn move_to_when_several_files_are_named_should_move_them_all() {
    // Arrange
    let desk = desk().expect("the shell can be set up");

    // Act
    run_with_nodes(&desk, MOVE_TO, &[CUSTOMER, SERVICE], "Sample.Standard/Shelf.cs");

    // Assert
    assert_eq!([desk.last("kind"), desk.last("result")], [json!("move-to"), json!("succeeded")]);
    assert_eq!([CUSTOMER, SERVICE].map(|name| desk.files.path_exists(name)), [false; 2]);
    assert_eq!(["Sample.Standard/Customer.cs", "Sample.Standard/OrderService.cs"].map(|name| desk.files.path_exists(name)), [true; 2]);
}

/// Covers FILEOP-123 and FILEOP-154: in its own folder a copy gets a name of its own, and a move changes nothing.
#[test]
fn copy_to_and_move_to_when_the_file_is_there_already_should_make_a_copy_or_change_nothing() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    let before = desk.files.everything_on_disk();

    // Act
    run_with_nodes(&desk, MOVE_TO, &[CUSTOMER], MODELS);
    let after_moving = desk.files.everything_on_disk();
    run_with_nodes(&desk, COPY_TO, &[CUSTOMER], MODELS);

    // Assert
    assert_eq!(after_moving, before);
    assert_eq!([CUSTOMER, "Sample.Library/Models/Customer - Copy.cs"].map(|name| desk.files.path_exists(name)), [true; 2]);
}

/// Covers FILEOP-154: the same question comes as for Paste, and nothing happens before it is answered.
#[test]
fn move_to_when_a_file_has_the_name_already_should_ask() {
    for (given, is_moved) in [("replace", true), ("cancel", false)] {
        // Arrange
        let desk = desk().expect("the shell can be set up");
        desk.write("Sample.Standard/Customer.cs", "old");

        // Act
        run_with_nodes(&desk, MOVE_TO, &[CUSTOMER], STANDARD);
        let (asked, while_asking) = (question(&desk.files), desk.files.path_exists(CUSTOMER));
        answer(&desk.files, given);
        desk.wait_a_moment();

        // Assert
        assert_eq!((asked.get("title"), while_asking), (Some(&json!("Replace Files")), true), "{given}");
        assert_eq!(desk.files.path_exists(CUSTOMER), !is_moved, "{given}");
        assert_eq!(desk.files.text("Sample.Standard/Customer.cs").as_deref() == Some("old"), !is_moved, "{given}");
    }
}

/// Covers FILEOP-036 and FILEOP-152: a link adds an entry to the target project and copies nothing, and a folder cannot be linked.
#[test]
fn link_to_when_a_file_or_a_folder_is_named_should_link_to_files_only() {
    // Arrange
    let desk = desk().expect("the shell can be set up");

    // Act
    run_with_nodes(&desk, LINK_TO, &[CUSTOMER], STANDARD);
    let linked = [desk.last("kind"), desk.last("result")];
    run_with_nodes(&desk, LINK_TO, &[MODELS], STANDARD);

    // Assert
    assert_eq!(linked, [json!("link-to"), json!("succeeded")]);
    assert!(desk.files.text("Sample.Standard/Sample.Standard.csproj").is_some_and(|text| text.contains("Customer.cs")));
    assert!(!desk.files.path_exists("Sample.Standard/Customer.cs"));
    assert_eq!(desk.last("result"), json!("failed"));
}

/// Covers FILEOP-120 and FILEOP-152: moving a link moves its entry, and copying it brings the file.
#[test]
fn move_to_and_copy_to_when_a_link_is_named_should_bring_the_entry_or_the_file() {
    for (id, is_file_there) in [(MOVE_TO, false), (COPY_TO, true)] {
        // Arrange
        let desk = Desk::new(shell_with_links(&project_text(&["One.cs", "Two.cs"])));
        let link = desk.files.shell.key("One.cs");

        // Act
        desk.files.shell.run(id, &[("node", &link), ("target", &desk.files.key(LIBRARY))]);
        desk.wait_a_moment();

        // Assert
        assert_eq!(desk.last("result"), json!("succeeded"), "{id}");
        assert!(desk.files.path_exists("shared/One.cs"), "{id}");
        assert_eq!(desk.files.path_exists("Sample.Library/One.cs"), is_file_there, "{id}");
        let is_linked_there = desk.files.text("Sample.Library/Sample.Library.csproj").is_some_and(|text| text.contains("One.cs"));
        assert_eq!(is_linked_there, !is_file_there, "{id}");
    }
}

/// Covers FILEOP-153: files and folders from elsewhere are copied with everything in them, or moved.
#[test]
fn copy_to_and_move_to_when_paths_are_named_should_bring_files_and_folders_from_elsewhere() {
    for (id, is_left) in [(COPY_TO, true), (MOVE_TO, false)] {
        // Arrange
        let desk = desk().expect("the shell can be set up");
        let file = desk.write("elsewhere/Other.cs", "other");
        let inside = desk.write("elsewhere/Parts/Wheel.cs", "wheel");
        let folder = inside.parent().expect("it is in a folder").to_path_buf();

        // Act
        run_with_paths(&desk, id, &format!("{};{}", file.display(), folder.display()), MODELS);

        // Assert
        assert_eq!(desk.last("result"), json!("succeeded"), "{id}");
        assert_eq!(desk.files.text("Sample.Library/Models/Other.cs").as_deref(), Some("other"), "{id}");
        assert_eq!(desk.files.text("Sample.Library/Models/Parts/Wheel.cs").as_deref(), Some("wheel"), "{id}");
        assert_eq!((file.exists(), inside.exists()), (is_left, is_left), "{id}");
    }
}

/// Covers FILEOP-035 and FILEOP-153: what lies in the folder already gets no second copy when it comes from the file manager.
#[test]
fn copy_to_when_a_path_is_in_the_folder_already_should_make_no_copy() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    let before = desk.files.everything_on_disk();

    for (there, target) in [(CUSTOMER, MODELS), (MODELS, LIBRARY)] {
        // Act
        run_with_paths(&desk, COPY_TO, &desk.files.files.path(there).to_string_lossy(), target);

        // Assert
        assert_eq!(desk.files.everything_on_disk(), before, "{there}");
    }
}

/// Covers FILEOP-129 and FILEOP-210: what cannot be brought, or is named in two ways or not at all, is refused with a reason.
#[test]
fn transfers_when_the_arguments_do_not_fit_should_be_refused() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    let before = desk.files.everything_on_disk();
    let (customer, library) = (desk.files.key(CUSTOMER), desk.files.key(LIBRARY));
    let path = desk.files.files.path(CUSTOMER).to_string_lossy().into_owned();
    let cases: [&[(&str, &str)]; 6] = [
        &[("node", &customer)],
        &[("node", &customer), ("target", "no such node")],
        &[("node", &customer), ("paths", &path), ("target", &library)],
        &[("paths", "Customer.cs"), ("target", &library)],
        &[("paths", ""), ("target", &library)],
        &[("node", &library), ("target", &library)],
    ];

    for id in [MOVE_TO, COPY_TO, LINK_TO] {
        for arguments in cases {
            // Act
            let outcome = desk.files.shell.run(id, arguments);
            desk.wait_a_moment();

            // Assert
            assert!(!failed_message(&outcome).is_empty(), "{id} {arguments:?}: {outcome:?}");
        }
    }
    assert_eq!(desk.files.everything_on_disk(), before);
}

/// Covers FILEOP-210 and FILEOP-212: an agent copies and links without a permission, and moves with Rename and Move Files only.
#[test]
fn transfers_when_an_agent_runs_them_should_need_a_permission_for_moving_only() {
    for (id, names, is_done) in [(MOVE_TO, &[][..], false), (MOVE_TO, &[RENAME_AND_MOVE_FILES.name], true), (COPY_TO, &[], true), (LINK_TO, &[], true)] {
        // Arrange
        let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
        let (node, target) = (shell.files.key(CUSTOMER), shell.files.key(STANDARD));
        let arguments = [("node", node.as_str()), ("target", target.as_str())];

        // Act
        let outcome = shell.run_as_an_agent_with(names, id, &arguments);

        // Assert
        assert_eq!(matches!(outcome, CommandOutcome::Started { .. }), is_done, "{id} {names:?}: {outcome:?}");
        assert_eq!(!shell.files.path_exists(CUSTOMER), is_done && id == MOVE_TO, "{id} {names:?}");
        assert_eq!(shell.files.path_exists("Sample.Standard/Customer.cs"), is_done && id != LINK_TO, "{id} {names:?}");
    }
}

/// Covers MCPOPTIONS-061 and FILEOP-211: an agent brings a file that the build reads with Open Solutions only, wherever it is among the others.
#[test]
fn copy_to_when_an_agent_brings_a_file_the_build_reads_should_need_open_solutions() {
    for (names, is_done) in [(&[][..], false), (&[OPEN_SOLUTIONS.name], true)] {
        // Arrange
        let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
        let folder = shell.files.files.path("elsewhere/Parts");
        fs::create_dir_all(&folder).expect("the folder can be made");
        for name in ["First.cs", "Second.props", "Third.cs"] {
            fs::write(folder.join(name), "<Project />").expect("the file can be written");
        }
        let (paths, target) = (folder.to_string_lossy().into_owned(), shell.files.key(LIBRARY));

        // Act
        shell.run_as_an_agent_with(names, COPY_TO, &[("paths", &paths), ("target", &target)]);

        // Assert
        let there = ["First.cs", "Second.props", "Third.cs"].map(|name| shell.files.path_exists(&format!("Sample.Library/Parts/{name}")));
        assert_eq!(there, [is_done; 3], "{names:?}: {:?}", shell.files.operations());
    }
}

/// Covers MCPOPTIONS-041: a permission that is turned off after the command and before the work stops the work.
#[test]
fn move_to_when_the_permission_goes_before_the_work_should_change_nothing() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let (node, target) = (shell.files.key(CUSTOMER), shell.files.key(STANDARD));
    let before = shell.files.everything_on_disk();
    shell.switch_on(&[RENAME_AND_MOVE_FILES.name]);

    // Act
    let outcome = shell.start_as_an_agent(MOVE_TO, &[("node", &node), ("target", &target)]);
    shell.switch_off(&[RENAME_AND_MOVE_FILES.name]);
    shell.files.shell.context.run_until_parked();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(shell.files.everything_on_disk(), before);
    let result = shell.files.operations().last().and_then(|operation| operation.get("result")).cloned();
    assert_eq!(result, Some(json!("failed")));
}

/// Covers FILEOP-217: an agent brings nothing from outside of its folders, and hears no name from there but the one that it has given itself.
#[test]
fn copy_to_when_an_agent_names_a_file_outside_should_refuse_it() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let elsewhere = TempDir::new().expect("a folder can be made");
    let secret = elsewhere.path().join("Zanzibar.cs");
    fs::write(&secret, "").expect("the file can be written");
    let target = shell.files.key(LIBRARY);
    let before = shell.files.everything_on_disk();

    // Act
    let outcome = shell.run_as_an_agent_with(&[OPEN_SOLUTIONS.name], COPY_TO, &[("paths", &secret.to_string_lossy()), ("target", &target)]);

    // Assert
    assert!(!failed_message(&outcome).is_empty(), "{outcome:?}");
    assert_eq!(shell.files.everything_on_disk(), before);
    let told: Value = shell.state_for_an_agent("solution-explorer.file-operations");
    assert!(!told.to_string().contains("Zanzibar"), "{told}");
}
