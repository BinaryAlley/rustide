//! Integration tests for what happens while Replace All runs (FINDFILES-021, FINDFILES-022, FINDFILES-051 and FINDFILES-057): stopping it, files that other
//! programs write, and documents that the user opens, edits and closes.
//!
//! Each test goes through the moments of a replacement ([`moments`]) and lets something happen at each, because a file is lost only when it happens between
//! two certain pieces of work.

use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};

use rustide_commands::CommandOutcome;

use crate::{
    find_shell::{FindShell, STOP, file_name, items, many_files, value_at},
    replace_shell::{AFTER, BEFORE, REDO_GLOBAL, REPLACE_ALL, UNDO_GLOBAL, at_every_moment, has_run, moments, names_in, on_disk, three_files},
};

/// What another program writes while a replacement runs.
const FROM_ELSEWHERE: &str = "written by another program, with a Total\n";

/// The same with its match replaced.
const FROM_ELSEWHERE_REPLACED: &str = "written by another program, with a Sum\n";

/// What ends a replacement: what it is called, and how it is done.
type Ending = (&'static str, fn(&FindShell));

/// Covers FINDFILES-051 and AGENTS.md rule 24: the command returns before any file is read or written.
#[test]
fn replace_all_when_called_should_start_and_write_nothing_before_it_returns() {
    // Arrange
    let (files, paths) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let outcome = shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(paths.each_ref().map(|path| on_disk(path)), [BEFORE; 3]);
    assert_eq!(shell.results()["search"]["status"], "running");
    assert!(shell.is_enabled(STOP));
    shell.settle();
    assert!(!shell.is_enabled(STOP));
}

/// Covers FINDFILES-021, FINDFILES-022 and FINDFILES-057: whoever ends a replacement half way, every file has been replaced wholly or not at all, the results
/// and the numbers are those of the replaced ones, and one Undo takes all of it back.
#[test]
fn stop_when_a_replacement_runs_should_leave_whole_files_and_one_action_to_undo() {
    /// What each file of [`many_files`] holds at first.
    const OLD: &str = "Total\nPrice\nTotal Total\n";
    /// What it holds after the replacement.
    const NEW: &str = "Sum\nPrice\nSum Sum\n";
    let endings: [Ending; 3] = [
        ("stop", |shell| drop(shell.start(STOP, &[]))),
        ("a new search", |shell| drop(shell.start_finding("Price", &[]))),
        ("closing the solution", FindShell::close_solution),
    ];

    for (ending, end) in endings {
        let partial_count = AtomicUsize::new(0);
        at_every_moment(|moment| {
            // Arrange
            let files = many_files(12);
            let shell = FindShell::new(&files).expect("the shell can be set up");
            let started = shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &[]);
            assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
            let is_running = shell.go_on(moment);
            let was_running = shell.results()["search"]["status"] == "running";

            // Act
            end(&shell);
            shell.settle();

            // Assert
            let folder = files.path("Shop/App");
            let names: Vec<String> = names_in(&folder).into_iter().filter(|name| name.starts_with("File")).collect();
            let texts: Vec<String> = names.iter().map(|name| on_disk(&folder.join(name))).collect();
            assert!(texts.iter().all(|text| text == OLD || text == NEW), "{ending}, moment {moment}: {texts:?}");
            assert_eq!(names.len(), 12, "{ending}, moment {moment}: a file is left over: {names:?}");
            let replaced: Vec<&String> = names.iter().zip(&texts).filter(|(_, text)| *text == NEW).map(|(name, _)| name).collect();
            let results = shell.results();
            if ending == "stop" {
                let mut listed: Vec<String> = items(&results).iter().map(file_name).collect();
                listed.dedup();
                assert_eq!(listed.iter().collect::<Vec<_>>(), replaced, "moment {moment}: {results}");
                assert_eq!(value_at(&results, "/counts/replacements"), replaced.len() * 3, "moment {moment}");
                assert_eq!(value_at(&results, "/search/status"), if was_running { "stopped" } else { "finished" }, "moment {moment}");
            }
            assert_eq!(shell.global_enabled(), (!replaced.is_empty(), false), "{ending}, moment {moment}");
            partial_count.fetch_add(usize::from(!replaced.is_empty() && replaced.len() < 12), Ordering::Relaxed);
            if !replaced.is_empty() {
                assert!(has_run(&shell.run(UNDO_GLOBAL, &[])), "{ending}, moment {moment}");
                assert!(names.iter().all(|name| on_disk(&folder.join(name)) == OLD), "{ending}, moment {moment}: Undo left something");
            }
            is_running
        });
        assert!(partial_count.into_inner() > 0, "{ending}: there was no moment at which some files were replaced and others not");
    }
}

/// Covers FINDFILES-055 and FINDFILES-057: what another program writes is never lost, whenever it does it, neither to the replacement nor to its Undo.
#[test]
fn replace_all_when_another_program_writes_a_file_should_never_lose_its_text() {
    for moment in moments() {
        // Arrange
        let (files, [one, two, written]) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        let started = shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &[]);
        assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
        let is_running = shell.go_on(moment);
        let was_replaced = on_disk(&written) == AFTER;

        // Act
        fs::write(&written, FROM_ELSEWHERE).expect("the file can be written");
        shell.settle();

        // Assert
        let results = shell.results();
        let text = on_disk(&written);
        let is_named = value_at(&results, "/unwrittenFiles").as_array().into_iter().flatten().any(|file| file_name(file) == "Three.txt");
        assert_eq!([&one, &two].map(|path| on_disk(path)), [AFTER; 2], "moment {moment}");
        if was_replaced {
            assert_eq!((text.as_str(), is_named), (FROM_ELSEWHERE, false), "moment {moment}: it was written after it had been replaced");
        } else {
            let expected = if is_named { FROM_ELSEWHERE } else { FROM_ELSEWHERE_REPLACED };
            assert_eq!(text, expected, "moment {moment}: {results}");
        }
        shell.run(UNDO_GLOBAL, &[]);
        assert!(on_disk(&written).starts_with("written by another program"), "moment {moment}: Undo lost it");
        let others = [&one, &two].map(|path| on_disk(path));
        assert!(others == [AFTER; 2] || others == [BEFORE; 2], "moment {moment}: Undo took back a part: {others:?}");
        if !is_running {
            break;
        }
    }
}

/// Covers FINDFILES-052, FINDFILES-057 and AGENTS.md rule 25: what the user types into an open document meanwhile stays, and no match is replaced at the place
/// where it was before.
#[test]
fn replace_all_when_a_document_is_edited_meanwhile_should_keep_what_was_typed() {
    at_every_moment(|moment| {
        // Arrange
        let (files, [typed, closed, _]) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&typed);
        let started = shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &[]);
        assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
        let is_running = shell.go_on(moment);

        // Act
        shell.type_at_start(&typed, "new words, ");
        shell.settle();

        // Assert
        let text = shell.text_in_editor(&typed).unwrap_or_default();
        assert!([AFTER, BEFORE].iter().any(|end| text == format!("new words, {end}")), "moment {moment}: {text:?}");
        assert_eq!((on_disk(&typed), on_disk(&closed)), (BEFORE.to_owned(), AFTER.to_owned()), "moment {moment}");
        is_running
    });
}

/// Covers FINDFILES-052 and FINDFILES-057: a file that the user opens meanwhile shows the new text. Where that is not possible any more, it is left
/// as it was and named. The editor and the disk never hold two versions without the document counting as changed.
#[test]
fn replace_all_when_a_file_is_opened_meanwhile_should_never_hold_two_versions() {
    for moment in moments() {
        // Arrange
        let (files, [opened, _, _]) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        let started = shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &[]);
        assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
        let is_running = shell.go_on(moment);

        // Act
        shell.start("file.open-file", &[("path", &opened.to_string_lossy())]);
        shell.settle();

        // Assert
        let results = shell.results();
        let is_named = value_at(&results, "/unwrittenFiles").as_array().into_iter().flatten().any(|file| file_name(file) == "One.txt");
        let expected = if is_named { BEFORE } else { AFTER };
        assert_eq!(shell.text_in_editor(&opened).as_deref(), Some(expected), "moment {moment}: on disk: {:?}", on_disk(&opened));
        assert_eq!(shell.is_unsaved(&opened), on_disk(&opened) != expected, "moment {moment}: on disk: {:?}", on_disk(&opened));
        if !is_running {
            break;
        }
    }
}

/// Covers FINDFILES-057 and UNDOREDO-052: two replacements, one right after the other, end with what both give, and Undo takes them back one by one.
#[test]
fn replace_all_when_run_twice_at_once_should_never_mix_the_two() {
    at_every_moment(|moment| {
        // Arrange
        let (files, paths) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&paths[0]);
        shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &[]);
        let is_running = shell.go_on(moment);
        let texts = || paths.each_ref().map(|path| shell.text_of(path));

        // Act
        let second = shell.start_replacing(REPLACE_ALL, ("one", "two"), &[]);
        shell.settle();

        // Assert
        let both = texts();
        assert!(matches!(second, CommandOutcome::Started { .. }), "moment {moment}: {second:?}");
        assert!(both.iter().all(|text| text == "two Sum here\n" || text == "two Total here\n"), "moment {moment}: {both:?}");
        assert!(has_run(&shell.run(UNDO_GLOBAL, &[])), "moment {moment}");
        let first = texts();
        let expected = both.each_ref().map(|text| text.replace("two", "one"));
        assert_eq!(first, expected, "moment {moment}: only the second is taken back");
        assert!(has_run(&shell.run(REDO_GLOBAL, &[])), "moment {moment}");
        assert_eq!(texts(), both, "moment {moment}: after Redo");
        is_running
    });
}
