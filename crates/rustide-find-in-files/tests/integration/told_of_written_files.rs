//! Integration tests for what the language host hears of the files that a replacement writes (DIAG-016 in specs/editor/diagnostics.md): the files that were
//! really written, once they are, for the replacement itself and for undoing and redoing it as a whole.

use std::path::{Path, PathBuf};

use rustide_user_interface::{LanguageHost, fixtures::expect_other_threads};
use rustide_workspace::{
    LanguageHostClient,
    fixtures::{FakeHostProcess, FakeLanguageHost},
};

use crate::{
    find_shell::{FindShell, value_at},
    replace_shell::{AFTER, BEFORE, REDO, REDO_GLOBAL, REPLACE_ALL, ReadOnlyFile, UNDO, UNDO_GLOBAL, on_disk, three_files},
};

/// Gives the application of `shell` a language host that the test plays, and returns the client and the host, which runs.
#[expect(clippy::expect_used, reason = "the stand-in for the host must start, or the test that asks for it fails")]
fn play_language_host(shell: &FindShell) -> (LanguageHostClient, FakeHostProcess) {
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    expect_other_threads(&shell.context);
    let host = fake_host.start_with_workspace(&client).expect("the host starts");
    shell.context.update(|app| LanguageHost::set(app, client.clone()));
    shell.settle();
    (client, host)
}

/// Returns every path that `host` was told of since the last time, sorted, however many messages named them.
#[expect(clippy::expect_used, reason = "what the client sends must arrive, or the test that asks for it fails")]
fn told(client: &LanguageHostClient, host: &mut FakeHostProcess) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = host.told_changes(client).expect("the client's messages arrive").concat().into_iter().map(PathBuf::from).collect();
    paths.sort();
    paths
}

/// Returns `paths` sorted.
fn sorted<const COUNT: usize>(paths: [&Path; COUNT]) -> Vec<PathBuf> {
    let mut sorted = paths.map(Path::to_path_buf).to_vec();
    sorted.sort();
    sorted
}

/// Covers DIAG-016: replacing, undoing that and redoing it each tell of every closed file, once, and not of the open one, which only changed in the editor.
#[test]
fn replace_all_when_a_language_host_runs_should_tell_it_of_the_written_files_and_so_should_undo_and_redo() {
    for (undo, redo) in [(UNDO_GLOBAL, REDO_GLOBAL), (UNDO, REDO)] {
        // Arrange
        let (files, [open, first, second]) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&open);
        let (client, mut host) = play_language_host(&shell);
        let written = sorted([&first, &second]);

        // Act
        shell.replace("Total", "Sum", &[]);
        let after_replacing = told(&client, &mut host);
        shell.run(undo, &[]);
        let after_undo = told(&client, &mut host);
        shell.run(redo, &[]);
        let after_redo = told(&client, &mut host);

        // Assert
        assert_eq!([&first, &second].map(|path| on_disk(path)), [AFTER; 2], "{undo}, {redo}: the replacement was not made again");
        assert_eq!(after_replacing, written, "{REPLACE_ALL}");
        assert_eq!(after_undo, written, "{undo}");
        assert_eq!(after_redo, written, "{redo}");
    }
}

/// Covers DIAG-016: whenever a file is named, its new text is on the disk already, at each moment of the replacement.
#[test]
fn replace_all_when_the_host_is_told_of_a_file_should_have_written_it_before() {
    // Arrange
    let (files, paths) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let (client, mut host) = play_language_host(&shell);
    shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &[]);
    let mut named = Vec::new();

    // Act
    while shell.go_on(1) {
        for path in told(&client, &mut host) {
            assert_eq!(on_disk(&path), AFTER, "{} was named before it was written", path.display());
            named.push(path);
        }
    }

    // Assert
    named.sort();
    assert_eq!(named, sorted(paths.each_ref().map(PathBuf::as_path)));
}

/// Covers DIAG-016: a file that could not be written is as it was, and is not named.
#[test]
fn replace_all_when_a_file_cannot_be_written_should_not_tell_of_it() {
    // Arrange
    let (files, [first, protected, second]) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let (client, mut host) = play_language_host(&shell);
    let _protection = ReadOnlyFile::new(&protected).expect("the file can be protected");

    // Act
    let results = shell.replace("Total", "Sum", &[]);

    // Assert
    assert_eq!(on_disk(&protected), BEFORE, "the protected file was written: {}", value_at(&results, "/unwrittenFiles"));
    assert_eq!(told(&client, &mut host), sorted([&first, &second]));
}

/// Covers DIAG-016: a replacement that finds nothing, or changes only open documents, writes nothing and tells nothing.
#[test]
fn replace_all_when_nothing_is_written_should_tell_nothing() {
    // Arrange
    let (files, paths) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let (client, mut host) = play_language_host(&shell);

    // Act
    shell.replace("Missing", "Sum", &[]);
    let when_nothing_was_found = told(&client, &mut host);
    for path in &paths {
        shell.open(path);
    }
    shell.replace("Total", "Sum", &[]);

    // Assert
    assert_eq!(when_nothing_was_found, Vec::<PathBuf>::new());
    assert_eq!(paths.each_ref().map(|path| on_disk(path)), [BEFORE; 3], "the open files were saved");
    assert_eq!(told(&client, &mut host), Vec::<PathBuf>::new());
}

/// Covers DIAG-016: a host that stopped before the replacement is not started for it, and the next one, which reads all files, hears nothing of it.
#[test]
fn replace_all_when_the_language_host_has_stopped_should_replace_and_start_none() {
    // Arrange
    let (files, paths) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    expect_other_threads(&shell.context);
    fake_host.start_with_workspace(&client).expect("the host starts").exit();
    fake_host.next_stop(&events).expect("the client notices the stop");
    shell.context.update(|app| LanguageHost::set(app, client.clone()));

    // Act
    shell.replace("Total", "Sum", &[]);
    let is_started = fake_host.try_next_start().is_some();
    let mut next_host = fake_host.start_with_workspace(&client).expect("opening the workspace starts a host");

    // Assert
    assert_eq!(paths.each_ref().map(|path| on_disk(path)), [AFTER; 3]);
    assert!(!is_started, "a host was started for the message");
    assert_eq!(told(&client, &mut next_host), Vec::<PathBuf>::new());
}
