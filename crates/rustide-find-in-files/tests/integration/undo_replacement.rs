//! Integration tests for taking back a replacement in files and making it again (FINDFILES-053, FINDFILES-057, and the global actions of UNDOREDO-045 to
//! UNDOREDO-057), as far as no question is asked.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{
    find_shell::{FindShell, refusal},
    replace_shell::{AFTER, BEFORE, REDO, REDO_GLOBAL, REDO_STEPS, ReadOnlyFile, UNDO, UNDO_GLOBAL, UNDO_STEPS, has_run, moments, on_disk, three_files},
};

/// Covers UNDOREDO-046, UNDOREDO-048, UNDOREDO-049 and UNDOREDO-051: plain Undo in one of the files and Undo Last Global Action both take the replacement back
/// in every file, open or closed, and Redo makes it again in all of them. Open files are not saved by it.
#[test]
fn undo_when_nothing_was_changed_since_should_take_back_the_whole_replacement() {
    for (undo, redo) in [(UNDO, REDO), (UNDO_GLOBAL, REDO_GLOBAL), (UNDO, REDO_GLOBAL), (UNDO_GLOBAL, REDO)] {
        // Arrange
        let (files, [active, open, closed]) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&open);
        shell.open(&active);
        shell.replace("Total", "Sum", &[]);
        let texts = || [shell.text_in_editor(&active), shell.text_in_editor(&open), Some(on_disk(&closed))].map(Option::unwrap_or_default);
        let replaced = (texts(), shell.global_enabled());

        // Act
        let undone = shell.run(undo, &[]);
        let after_undo = (texts(), shell.global_enabled());
        let redone = shell.run(redo, &[]);

        // Assert
        assert_eq!(replaced, ([AFTER; 3].map(str::to_owned), (true, false)), "{undo}");
        assert!(has_run(&undone) && !shell.is_asking(), "{undo}: {undone:?}");
        assert_eq!(after_undo, ([BEFORE; 3].map(str::to_owned), (false, true)), "{undo}");
        assert!(has_run(&redone) && !shell.is_asking(), "{redo}: {redone:?}");
        assert_eq!((texts(), shell.global_enabled()), replaced, "{redo}");
        assert_eq!([&active, &open].map(|path| on_disk(path)), [BEFORE; 2], "{undo}, {redo}: an open file was saved");
    }
}

/// Covers UNDOREDO-048: it works from any document, also when none of the files is open or the solution is closed.
#[test]
fn undo_last_global_action_when_the_solution_is_closed_should_still_take_it_back() {
    // Arrange
    let (files, paths) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.replace("Total", "Sum", &[]);
    shell.close_solution();
    shell.settle();

    // Act
    let outcome = shell.run(UNDO_GLOBAL, &[]);

    // Assert
    assert!(has_run(&outcome), "{outcome:?}");
    assert_eq!(paths.each_ref().map(|path| on_disk(path)), [BEFORE; 3]);
}

/// Covers FINDFILES-053, FINDFILES-057, UNDOREDO-047, UNDOREDO-054 and UNDOREDO-055: the action is one step in each file, however many matches that has. The
/// step and the menu rows say what was replaced by what, and without an action they have their plain names.
#[test]
fn replace_all_when_several_files_change_should_be_one_step_named_after_both_texts() {
    // Arrange
    let (files, [first, second, _]) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&first);
    shell.type_at_start(&first, "Total Total ");
    shell.open(&second);
    let steps_before = shell.steps(UNDO_STEPS, &first);
    let labels_before = [UNDO_GLOBAL, REDO_GLOBAL].map(|id| shell.label(id));

    // Act
    shell.replace("Total", "Sum", &[]);

    // Assert
    let name = "Replace 'Total' with 'Sum'".to_owned();
    assert_eq!(labels_before, ["Undo Last Global Action", "Redo Last Global Action"]);
    assert_eq!(shell.label(UNDO_GLOBAL), format!("Global Undo {name}"));
    assert_eq!(shell.steps(UNDO_STEPS, &first), [vec![name.clone()], steps_before].concat());
    assert_eq!(shell.steps(UNDO_STEPS, &second), [name.as_str()]);
    shell.run(UNDO_GLOBAL, &[]);
    assert_eq!((shell.label(UNDO_GLOBAL), shell.label(REDO_GLOBAL)), (labels_before[0].clone(), format!("Global Redo {name}")));
    assert_eq!(shell.steps(REDO_STEPS, &second), [name]);
}

/// Covers UNDOREDO-046: what was typed before the replacement stays when that is taken back, and is taken back by the next Undo, in this file alone.
#[test]
fn undo_when_there_are_steps_before_the_replacement_should_take_back_only_the_replacement() {
    // Arrange
    let (files, [first, second, _]) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    for path in [&second, &first] {
        shell.open(path);
        shell.type_at_start(path, "typed ");
    }
    shell.replace("Total", "Sum", &[]);
    let texts = || [&first, &second].map(|path| shell.text_of(path));

    // Act
    shell.run(UNDO, &[]);
    let after_one = texts();
    shell.run(UNDO, &[]);

    // Assert
    assert_eq!(after_one, [format!("typed {BEFORE}"), format!("typed {BEFORE}")]);
    assert_eq!(texts(), [BEFORE.to_owned(), format!("typed {BEFORE}")]);
}

/// Covers FINDFILES-057 and UNDOREDO-045: a replacement that changed one open file is an ordinary step of it. One that changed one closed file is a global
/// action, as nothing else could take it back.
#[test]
fn replace_all_when_only_one_file_changes_should_be_global_only_if_it_is_closed() {
    for is_open in [true, false] {
        // Arrange
        let (files, [changed, other, _]) = three_files();
        files.write("Shop/App/One.txt", "a Needle\n");
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(if is_open { &changed } else { &other });

        // Act
        shell.replace("Needle", "pin", &[]);

        // Assert
        assert_eq!(shell.text_of(&changed), "a pin\n", "open: {is_open}");
        assert_eq!(shell.global_enabled(), (!is_open, false), "open: {is_open}");
        let outcome = shell.run(if is_open { UNDO } else { UNDO_GLOBAL }, &[]);
        assert!(has_run(&outcome), "open: {is_open}: {outcome:?}");
        assert_eq!((shell.text_of(&changed), shell.text_of(&other)), ("a Needle\n".to_owned(), BEFORE.to_owned()), "open: {is_open}");
    }
}

/// Covers UNDOREDO-048: used again, Undo Last Global Action takes back the action before, and Redo Last Global Action makes the one undone last again.
#[test]
fn undo_last_global_action_when_used_again_should_take_back_the_one_before() {
    // Arrange
    let (files, paths) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&paths[0]);
    shell.replace("Total", "Sum", &[]);
    shell.replace("one", "two", &[]);
    let texts = || paths.each_ref().map(|path| shell.text_of(path));
    let mut seen = vec![texts()];

    // Act
    for command in [UNDO_GLOBAL, UNDO_GLOBAL, REDO_GLOBAL, REDO_GLOBAL] {
        shell.run(command, &[]);
        seen.push(texts());
    }

    // Assert
    let expected = ["two Sum here\n", AFTER, BEFORE, AFTER, "two Sum here\n"].map(|text| [text; 3].map(str::to_owned));
    assert_eq!(seen, expected);
    assert_eq!(shell.global_enabled(), (true, false));
}

/// Covers UNDOREDO-051: a file that was saved since is changed in the editor and counts as changed again, one that was saved and closed is changed on disk, and
/// one that was closed without saving never got the new text, so it does not belong to the action any more.
#[test]
fn undo_last_global_action_when_files_were_saved_or_closed_since_should_change_them_where_they_are() {
    // Arrange
    let (files, [saved, saved_and_closed, discarded]) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    for path in [&saved, &saved_and_closed, &discarded] {
        shell.open(path);
    }
    shell.replace("Total", "Sum", &[]);
    shell.save(&saved);
    shell.save(&saved_and_closed);
    shell.close(&saved_and_closed);
    shell.close(&discarded);
    let before_undo = [&saved, &saved_and_closed, &discarded].map(|path| on_disk(path));

    // Act
    let outcome = shell.run(UNDO_GLOBAL, &[]);

    // Assert
    assert_eq!(before_undo, [AFTER, AFTER, BEFORE]);
    assert!(has_run(&outcome) && !shell.is_asking(), "{outcome:?}");
    assert_eq!((shell.text_in_editor(&saved).as_deref(), on_disk(&saved).as_str(), shell.is_unsaved(&saved)), (Some(BEFORE), AFTER, true));
    assert_eq!([&saved_and_closed, &discarded].map(|path| on_disk(path)), [BEFORE; 2]);
}

/// Covers FINDFILES-057: a file that was closed at the replacement and is open when that is taken back is changed in the editor and stays unsaved.
#[test]
fn undo_last_global_action_when_a_file_was_opened_since_should_change_it_in_the_editor() {
    // Arrange
    let (files, [opened, closed, _]) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.replace("Total", "Sum", &[]);
    shell.open(&opened);

    // Act
    let outcome = shell.run(UNDO_GLOBAL, &[]);

    // Assert
    assert!(has_run(&outcome) && !shell.is_asking(), "{outcome:?}");
    assert_eq!((shell.text_in_editor(&opened).as_deref(), on_disk(&opened).as_str(), shell.is_unsaved(&opened)), (Some(BEFORE), AFTER, true));
    assert_eq!(on_disk(&closed), BEFORE);
}

/// Covers FINDFILES-057, UNDOREDO-051 and UNDOREDO-052: when a closed file was changed since, is gone or cannot be written, nothing is taken back anywhere,
/// neither in the other closed files nor in an open one, and the status bar names the file.
#[test]
fn undo_when_a_closed_file_cannot_be_taken_back_should_change_nothing_and_name_it() {
    for case in ["changed by another program", "changed by the user", "deleted", "read-only"] {
        for undo in [UNDO, UNDO_GLOBAL] {
            // Arrange
            let (files, [open, closed, obstacle]) = three_files();
            let shell = FindShell::new(&files).expect("the shell can be set up");
            shell.open(&open);
            shell.replace("Total", "Sum", &[]);
            let mut _protection = None;
            match case {
                "changed by another program" => fs::write(&obstacle, "one Sum here, and more\n").expect("the file can be written"),
                "changed by the user" => {
                    shell.open(&obstacle);
                    shell.type_at_start(&obstacle, "more, ");
                    shell.save(&obstacle);
                    shell.close(&obstacle);
                }
                "deleted" => fs::remove_file(&obstacle).expect("the file can be removed"),
                _ => _protection = Some(ReadOnlyFile::new(&obstacle).expect("the file can be protected")),
            }
            shell.activate(&open);
            let left = fs::read(&obstacle).ok();

            // Act
            shell.run(undo, &[]);

            // Assert
            assert!(!shell.is_asking(), "{case}, {undo}: {}", shell.state("shell.question"));
            assert_eq!((shell.text_in_editor(&open).as_deref(), on_disk(&closed).as_str()), (Some(AFTER), AFTER), "{case}, {undo}");
            assert_eq!(fs::read(&obstacle).ok(), left, "{case}, {undo}");
            assert!(shell.status().contains("Three.txt"), "{case}, {undo}: the status bar says {:?}", shell.status());
        }
    }
}

/// Covers UNDOREDO-052: the same for making the action again.
#[test]
fn redo_when_a_closed_file_was_changed_since_should_change_nothing_and_name_it() {
    for redo in [REDO, REDO_GLOBAL] {
        // Arrange
        let (files, [open, closed, obstacle]) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&open);
        shell.replace("Total", "Sum", &[]);
        shell.run(UNDO_GLOBAL, &[]);
        let undone = [shell.text_of(&open), on_disk(&closed), on_disk(&obstacle)];
        fs::write(&obstacle, "one Total here, and more\n").expect("the file can be written");

        // Act
        shell.run(redo, &[]);

        // Assert
        assert_eq!(undone, [BEFORE; 3], "{redo}");
        assert_eq!([shell.text_of(&open), on_disk(&closed), on_disk(&obstacle)], [BEFORE, BEFORE, "one Total here, and more\n"], "{redo}");
        assert!(shell.status().contains("Three.txt"), "{redo}: the status bar says {:?}", shell.status());
    }
}

/// Covers UNDOREDO-048 and UNDOREDO-050: a new edit in one of the files after the undo throws the global redo away. The parts left in the other open files are
/// ordinary redo steps, which change their own file only.
#[test]
fn redo_last_global_action_when_a_file_was_edited_after_the_undo_should_be_disabled() {
    // Arrange
    let (files, [edited, open, closed]) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&open);
    shell.open(&edited);
    shell.replace("Total", "Sum", &[]);
    shell.run(UNDO_GLOBAL, &[]);
    let before_the_edit = shell.global_enabled();

    // Act
    shell.type_at_start(&edited, "new ");
    shell.settle();

    // Assert
    assert_eq!((before_the_edit, shell.global_enabled()), ((false, true), (false, false)));
    assert!(refusal(&shell.run(REDO_GLOBAL, &[])).is_some());
    assert_eq!(shell.steps(REDO_STEPS, &open).len(), 1);
    assert!(has_run(&shell.run(REDO, &[])));
    assert_eq!([shell.text_of(&edited), shell.text_of(&open), on_disk(&closed)], [format!("new {BEFORE}"), AFTER.to_owned(), BEFORE.to_owned()]);
}

/// Covers UNDOREDO-053: choosing steps in the list down to the replacement takes that back in every file, and the other chosen steps in this document only.
#[test]
fn undo_steps_when_they_include_the_replacement_should_take_it_back_in_every_file() {
    // Arrange
    let (files, [listed, other, closed]) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    for path in [&other, &listed] {
        shell.open(path);
        shell.type_at_start(path, "before ");
    }
    shell.replace("Total", "Sum", &[]);
    shell.type_at_start(&listed, "after ");

    // Act
    let outcome = shell.run("edit.undo-steps", &[("count", "3")]);

    // Assert
    assert!(has_run(&outcome) && !shell.is_asking(), "{outcome:?}");
    assert_eq!([shell.text_of(&listed), shell.text_of(&other), on_disk(&closed)], [BEFORE.to_owned(), format!("before {BEFORE}"), BEFORE.to_owned()]);
}

/// Covers UNDOREDO-054 and AGENTS.md rule 30: with nothing to take back, the commands are there, disabled, and change nothing.
#[test]
fn undo_last_global_action_when_there_is_none_should_be_disabled() {
    // Arrange
    let (files, [typed, _, _]) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&typed);
    shell.type_at_start(&typed, "new ");

    for command in [UNDO_GLOBAL, REDO_GLOBAL] {
        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert!(refusal(&outcome).is_some(), "{command}: {outcome:?}");
        assert_eq!(shell.text_of(&typed), format!("new {BEFORE}"), "{command}");
    }
    assert_eq!(shell.global_enabled(), (false, false));
}

/// Covers UNDOREDO-052 and UNDOREDO-057: files are written away from the UI thread and before any open document is changed. When one of the open ones is edited
/// in that time, the undo either had happened already or does not happen at all, and what was typed stays.
#[test]
fn undo_last_global_action_when_a_document_is_edited_meanwhile_should_put_everything_back() {
    let mut stopped_count = 0;
    for moment in moments() {
        // Arrange
        let (files, [open, closed, other]) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&open);
        shell.replace("Total", "Sum", &[]);
        let started = shell.start(UNDO_GLOBAL, &[]);
        assert!(has_run(&started), "{started:?}");
        let is_running = shell.go_on(moment);

        // Act
        shell.type_at_start(&open, "new ");
        shell.settle();

        // Assert
        let texts = [shell.text_of(&open), on_disk(&closed), on_disk(&other)];
        let [undone, kept] = [BEFORE, AFTER].map(|text| [format!("new {text}"), text.to_owned(), text.to_owned()]);
        assert!(texts == undone || texts == kept, "moment {moment}: {texts:?}");
        stopped_count += usize::from(texts == kept);
        if !is_running {
            break;
        }
    }
    assert!(stopped_count > 0, "the closed files were written before the command returned, or the document was changed first");
}

/// Covers UNDOREDO-057: as long as closed files are written, the status bar says which action is taken back, and afterwards it does not any more.
#[test]
fn undo_last_global_action_when_it_writes_files_should_say_so_in_the_status_bar() {
    // Arrange
    let (files, _) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.replace("Total", "Sum", &[]);

    // Act
    shell.start(UNDO_GLOBAL, &[]);
    let while_running = shell.status();
    shell.settle();

    // Assert
    assert!(while_running.contains("Replace 'Total' with 'Sum'"), "{while_running:?}");
    assert_ne!(shell.status(), while_running);
}

/// Covers UNDOREDO-052: what another program writes while the undo runs is not lost.
#[test]
fn undo_last_global_action_when_another_program_writes_a_file_should_never_lose_its_text() {
    for moment in moments() {
        // Arrange
        let (files, [one, two, written]) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.replace("Total", "Sum", &[]);
        let started = shell.start(UNDO_GLOBAL, &[]);
        assert!(has_run(&started), "{started:?}");
        let is_running = shell.go_on(moment);

        // Act
        fs::write(&written, "written by another program\n").expect("the file can be written");
        shell.settle();

        // Assert
        let others = [&one, &two].map(|path| on_disk(path));
        assert_eq!(on_disk(&written), "written by another program\n", "moment {moment}");
        assert!(others == [BEFORE; 2] || others == [AFTER; 2], "moment {moment}: {others:?}");
        if !is_running {
            break;
        }
    }
}

/// Covers FILECMD-044: replacing in files that are not open, taking that back and making it again save through `.rt/saves` beside the solution, and leave
/// nothing there and nothing beside the files.
#[test]
fn replace_all_when_files_are_saved_should_leave_no_temporary_file_anywhere() {
    // Arrange
    let (files, paths) = three_files();
    let folder = files.solution_folder();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let saves = folder.join(".rt").join("saves");
    let is_there_before = saves.exists();
    let before = files_below(&folder);

    for (case, text) in [("replace", AFTER), (UNDO_GLOBAL, BEFORE), (REDO_GLOBAL, AFTER)] {
        // Act
        if case == "replace" {
            shell.replace("Total", "Sum", &[]);
        } else {
            shell.run(case, &[]);
        }

        // Assert
        assert_eq!(paths.each_ref().map(|path| on_disk(path)), [text; 3], "{case}");
        assert!(saves.is_dir() && files_below(&saves).is_empty(), "{case}: {:?}", files_below(&saves));
        let beside: Vec<_> = files_below(&folder).into_iter().filter(|path| !path.starts_with(folder.join(".rt"))).collect();
        assert_eq!(beside, before, "{case}");
    }
    assert!(!is_there_before, "opening the solution made the folder");
}

/// Returns the paths of everything below `folder`, sorted.
fn files_below(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(next) = waiting.pop() {
        for path in fs::read_dir(next).into_iter().flatten().flatten().map(|entry| entry.path()) {
            if path.is_dir() {
                waiting.push(path.clone());
            }
            found.push(path);
        }
    }
    found.sort();
    found
}
