//! Integration tests for agents that replace in files beside a person, and take that back (FINDFILES-059, FINDFILES-063, FINDFILES-064 and ADR 0006).

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    agents::{run_as_agent, start_as},
    find_shell::{FindShell, REFRESH, SEARCH, refusal, shop, value_at},
    replace_shell::{AFTER, BEFORE, REDO, REDO_GLOBAL, REPLACE_ALL, REPLACE_NEXT, UNDO, UNDO_GLOBAL, has_run, moments, on_disk, three_files},
};

/// The places where files can be closed, which need the permission.
const PLACES_WITH_CLOSED_FILES: [&str; 3] = ["entire-solution", "current-project", "current-directory"];

/// The arguments that replace `Total` by `Sum` in the whole solution.
const EVERYWHERE: [(&str, &str); 3] = [("text", "Total"), ("newText", "Sum"), ("lookIn", "entire-solution")];

/// Returns the shell with `files` open and the permission Change Closed Files switched on by the user, and the folder of the settings.
///
/// # Errors
///
/// Returns why the shell could not be set up.
pub(crate) fn with_permission(files: &SolutionOnDisk) -> Result<(FindShell, TempDir), String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let settings = json!({ "mcp.enabled": true, "mcp.allow-change-closed-files": true });
    fs::write(folder.path().join("settings.json"), settings.to_string()).map_err(|error| error.to_string())?;
    let shell = FindShell::with_settings(Some(folder.path()), 0)?;
    shell.open_solution(files);
    Ok((shell, folder))
}

/// Returns whether `outcome` says that the permission Change Closed Files is missing.
fn lacks_permission(outcome: &CommandOutcome) -> bool {
    refusal(outcome).is_some_and(|message| message.contains("Change Closed Files"))
}

/// Covers FINDFILES-059 and FINDFILES-063: without the permission nothing is replaced where files can be closed, in open documents neither, and the agent is
/// told which permission is missing. Nothing is read, so the results stay those of the person.
#[test]
fn replace_all_when_an_agent_lacks_the_permission_should_replace_nothing_at_all() {
    for look_in in PLACES_WITH_CLOSED_FILES {
        // Arrange
        let (files, paths) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&paths[0]);
        let found = shell.find("here", &[]);

        // Act
        let outcome = run_as_agent(&shell, REPLACE_ALL, &[("text", "Total"), ("newText", "Sum"), ("lookIn", look_in)]);

        // Assert
        assert!(lacks_permission(&outcome), "{look_in}: {outcome:?}");
        assert_eq!(paths.each_ref().map(|path| shell.text_of(path)), [BEFORE; 3], "{look_in}");
        assert!(!shell.is_unsaved(&paths[0]), "{look_in}");
        assert_eq!(shell.results(), found, "{look_in}");
    }
}

/// Covers FINDFILES-059: an agent that gives an empty new text deletes every match, like a person, and can take it back. Only one that leaves it out is
/// refused.
#[test]
fn replace_all_when_an_agent_gives_an_empty_new_text_should_delete_every_match() {
    // Arrange
    let (files, paths) = three_files();
    let (shell, _settings) = with_permission(&files).expect("the shell can be set up");
    shell.open(&paths[0]);
    let texts = || paths.each_ref().map(|path| shell.text_of(path));

    // Act
    let left_out = run_as_agent(&shell, REPLACE_ALL, &[("text", "Total "), ("lookIn", "entire-solution")]);
    let after_refusal = texts();
    let empty = run_as_agent(&shell, REPLACE_ALL, &[("text", "Total "), ("newText", ""), ("lookIn", "entire-solution")]);
    let deleted = (texts(), shell.is_asking());
    let undone = run_as_agent(&shell, UNDO_GLOBAL, &[]);

    // Assert
    assert!(refusal(&left_out).is_some_and(|message| !message.is_empty()), "{left_out:?}");
    assert_eq!(after_refusal, [BEFORE; 3]);
    assert!(has_run(&empty) && has_run(&undone), "{empty:?}, {undone:?}");
    assert_eq!(deleted, (["one here\n"; 3].map(str::to_owned), false));
    assert_eq!(texts(), [BEFORE; 3]);
}

/// Covers FINDFILES-059 and FINDFILES-064: a place that the agent leaves out is the one the user chose last, and that decides as well.
#[test]
fn replace_all_when_an_agent_names_no_place_should_go_by_the_one_the_user_chose_last() {
    for (chosen, is_allowed) in [("entire-solution", false), ("all-open-documents", true), ("current-document", true)] {
        // Arrange
        let (files, [open, closed, _]) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&open);
        shell.find("here", &[("lookIn", chosen)]);

        // Act
        let outcome = run_as_agent(&shell, REPLACE_ALL, &[("text", "Total"), ("newText", "Sum")]);

        // Assert
        assert_eq!((has_run(&outcome), lacks_permission(&outcome)), (is_allowed, !is_allowed), "{chosen}: {outcome:?}");
        assert_eq!([shell.text_of(&open), on_disk(&closed)], [if is_allowed { AFTER } else { BEFORE }, BEFORE], "{chosen}");
    }
}

/// Covers FINDFILES-059 and FINDFILES-063: in open documents an agent needs no permission, since nothing is written to the disk and Undo takes it back.
#[test]
fn replace_all_when_an_agent_replaces_in_open_documents_should_need_no_permission() {
    // Arrange
    let (files, [open, active, closed]) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&open);
    shell.open(&active);

    // Act
    let outcome = run_as_agent(&shell, REPLACE_ALL, &[("text", "Total"), ("newText", "Sum"), ("lookIn", "all-open-documents")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!([&open, &active, &closed].map(|path| shell.text_of(path)), [AFTER, AFTER, BEFORE]);
    assert_eq!([&open, &active].map(|path| on_disk(path)), [BEFORE; 2]);
    let undone = run_as_agent(&shell, UNDO_GLOBAL, &[]);
    assert!(has_run(&undone), "{undone:?}");
    assert_eq!([&open, &active].map(|path| shell.text_of(path)), [BEFORE; 2]);
}

/// Covers FINDFILES-059: a document that the user closes while an agent without the permission replaces in the open ones is not written on disk.
#[test]
fn replace_all_when_a_document_is_closed_meanwhile_should_not_write_it_for_an_agent_without_the_permission() {
    for moment in moments() {
        // Arrange
        let (files, [closed_meanwhile, open, _]) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&closed_meanwhile);
        shell.open(&open);
        let started = start_as(&shell, None, REPLACE_ALL, &[("text", "Total"), ("newText", "Sum"), ("lookIn", "all-open-documents")]);
        assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
        let is_running = shell.go_on(moment);

        // Act
        shell.close(&closed_meanwhile);
        shell.settle();

        // Assert
        assert_eq!([&closed_meanwhile, &open].map(|path| on_disk(path)), [BEFORE; 2], "moment {moment}");
        assert_eq!(shell.text_of(&open), AFTER, "moment {moment}");
        if !is_running {
            break;
        }
    }
}

/// Covers FINDFILES-059, FINDFILES-064 and GITBASE-098: with the permission an agent replaces in closed files, but only in those it may read. Files outside its
/// folders and in Git's own folder stay as they are, also while a person has them open, and count as unread.
#[test]
fn replace_all_when_an_agent_has_the_permission_should_stay_in_its_folders() {
    for is_open in [false, true] {
        // Arrange
        let mut files = SolutionOnDisk::new();
        let names = ["Shop/App/Cart.cs", "Outside/Shared.cs", "Shop/App/.git/description", "Elsewhere/Linked.cs"];
        let [inside, outside, git, linked] = names.map(|name| files.write(name, BEFORE));
        files.link_folder("Shop/App/Data", "Shop/App/.git");
        files.link_folder("Shop/App/Link", "Elsewhere");
        files.add_project("App", &["Shop/App/Cart.cs", "Outside/Shared.cs", "Shop/App/Data/description", "Shop/App/Link/Linked.cs"]);
        let (shell, _settings) = with_permission(&files).expect("the shell can be set up");
        let closed_to_it = [&outside, &git, &linked];
        if is_open {
            for path in closed_to_it {
                shell.open(path);
            }
        }

        // Act
        let outcome = run_as_agent(&shell, REPLACE_ALL, &EVERYWHERE);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "open: {is_open}: {outcome:?}");
        assert_eq!(on_disk(&inside), AFTER, "open: {is_open}");
        assert_eq!(closed_to_it.map(|path| (shell.text_of(path), on_disk(path))), [(); 3].map(|()| (BEFORE.to_owned(), BEFORE.to_owned())), "open: {is_open}");
        // The open document "Elsewhere/Linked.cs" belongs to no project by that path and counts by itself (FINDFILES-071). That it is the same file as the one
        // behind the link is not found out for an agent, which may not look there.
        let unread = if is_open { 4 } else { 3 };
        assert_eq!(shell.results()["counts"]["unreadFiles"], unread, "open: {is_open}: {}", shell.results()["counts"]);
    }
}

/// Covers FINDFILES-059: taking back or repeating an action that writes closed files needs the permission, with plain Undo and the lists too.
#[test]
fn undo_when_an_agent_lacks_the_permission_should_not_write_closed_files() {
    for (prepare, command, arguments) in [
        (None, UNDO, &[][..]),
        (None, UNDO_GLOBAL, &[]),
        (None, "edit.undo-steps", &[("count", "1")]),
        (Some(UNDO_GLOBAL), REDO, &[]),
        (Some(UNDO_GLOBAL), REDO_GLOBAL, &[]),
        (Some(UNDO_GLOBAL), "edit.redo-steps", &[("count", "1")]),
    ] {
        // Arrange
        let (files, paths) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&paths[0]);
        shell.replace("Total", "Sum", &[]);
        if let Some(first) = prepare {
            shell.run(first, &[]);
        }
        let before = paths.each_ref().map(|path| shell.text_of(path));

        // Act
        let refused = run_as_agent(&shell, command, arguments);
        let after_refusal = paths.each_ref().map(|path| shell.text_of(path));
        let for_a_person = shell.run(command, arguments);

        // Assert
        assert!(lacks_permission(&refused), "{command}: {refused:?}");
        assert_eq!(after_refusal, before, "{command}");
        assert!(has_run(&for_a_person), "{command}: what limits the agent limits the person too: {for_a_person:?}");
        assert_ne!(paths.each_ref().map(|path| shell.text_of(path)), before, "{command}");
    }
}

/// Covers FINDFILES-059 and AGENTS.md rule 63: with the permission an agent takes back what a person replaced in its folders, and nothing at all when one of
/// the files is outside them.
#[test]
fn undo_last_global_action_when_an_agent_has_the_permission_should_stay_in_its_folders() {
    for (files, is_allowed) in [(three_files().0, true), (shop(), false)] {
        // Arrange
        let (shell, _settings) = with_permission(&files).expect("the shell can be set up");
        let names = if is_allowed { ["Shop/App/One.txt", "Shop/App/Two.txt"] } else { ["Outside/Shared.cs", "Shop/App/Cart.cs"] };
        let paths = names.map(|name| files.path(name));
        shell.replace("Total", "Sum", &[]);
        let replaced = paths.each_ref().map(|path| on_disk(path));

        // Act
        let outcome = run_as_agent(&shell, UNDO_GLOBAL, &[]);

        // Assert
        assert_eq!(replaced, [AFTER; 2], "{names:?}");
        assert_eq!(has_run(&outcome), is_allowed, "{names:?}: {outcome:?}");
        assert_eq!(paths.each_ref().map(|path| on_disk(path)), [if is_allowed { BEFORE } else { AFTER }; 2], "{names:?}");
    }
}

/// Covers FINDFILES-050, FINDFILES-059 and FINDFILES-064: Replace Next changes open documents only, so an agent needs no permission for it. A match that is
/// selected in a document outside its folders stays as it is.
#[test]
fn replace_next_when_an_agent_runs_it_should_change_only_documents_in_its_folders() {
    for (name, expected) in [("Shop/App/Cart.cs", AFTER), ("Outside/Shared.cs", BEFORE)] {
        // Arrange
        let files = shop();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        let path = files.path(name);
        shell.open(&path);
        shell.run("editor.set-selection", &[("path", &path.to_string_lossy()), ("anchor", "4"), ("head", "9")]);

        // Act
        let outcome = run_as_agent(&shell, REPLACE_NEXT, &EVERYWHERE);

        // Assert
        assert!(has_run(&outcome), "{name}: {outcome:?}");
        assert_eq!((shell.text_of(&path).as_str(), on_disk(&path).as_str()), (expected, BEFORE), "{name}");
    }
}

/// Covers FINDFILES-057 and FINDFILES-063: Refresh is harmless for agents, so it never replaces, whoever replaced before.
#[test]
fn refresh_when_an_agent_runs_it_after_a_replacement_should_change_nothing() {
    // Arrange
    let (files, paths) = three_files();
    let (shell, _settings) = with_permission(&files).expect("the shell can be set up");
    shell.replace("Total", "Total Total", &[]);

    // Act
    let outcome = run_as_agent(&shell, REFRESH, &[]);

    // Assert
    assert!(has_run(&outcome), "{outcome:?}");
    assert_eq!(paths.each_ref().map(|path| on_disk(path)), ["one Total Total here\n"; 3]);
}

/// Covers FINDFILES-061 and FINDFILES-064: what an agent replaces, and by what, is not kept among the choices of the user.
#[test]
fn replace_all_when_an_agent_replaces_should_leave_the_choices_of_the_user_alone() {
    // Arrange
    let (files, _) = three_files();
    let (shell, _settings) = with_permission(&files).expect("the shell can be set up");
    shell.replace("here", "there", &[]);
    let chosen = shell.state(SEARCH);

    for command in [REPLACE_ALL, REPLACE_NEXT] {
        // Act
        let outcome = run_as_agent(&shell, command, &[&EVERYWHERE[..], &[("preserveCase", "true"), ("matchCase", "true")]].concat());

        // Assert
        assert!(has_run(&outcome), "{command}: {outcome:?}");
        let now = shell.state(SEARCH);
        for name in ["text", "earlierTexts", "newText", "earlierNewTexts", "preserveCase", "matchCase", "lookIn"] {
            assert_eq!(value_at(&now, &format!("/{name}")), value_at(&chosen, &format!("/{name}")), "{command}: {name}");
        }
    }
    assert_eq!((&chosen["newText"], &chosen["earlierNewTexts"], &chosen["preserveCase"]), (&json!("there"), &json!(["there"]), &Value::Bool(false)));
}
