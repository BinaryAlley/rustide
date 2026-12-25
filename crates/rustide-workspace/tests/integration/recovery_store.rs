//! Integration tests for [`RecoveryStore`].

use std::{
    env, fs, io,
    io::{BufRead as _, BufReader, Read as _},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    time::{Duration, SystemTime},
};

use rustide_platform::fixtures::{SaveStep, start_whole_file};
use rustide_testkit::{Override, link_folder};
use rustide_workspace::{
    CopyCondition, CopyOutcome, RecoveryError, RecoveryLimits, RecoveryStore,
    fixtures::{CopiedDocumentFixture, CopiedDocumentOverrides},
};

/// The environment variable that makes this test program the other Rustide. It names the folder of the settings.
const SETTINGS_OF_THE_OTHER: &str = "RUSTIDE_TEST_RECOVERY_SETTINGS";

/// What the other process writes once its copy is on the disk.
const READY: &str = "ready:";

/// The text that the other process keeps.
const TEXT_OF_THE_OTHER: &str = "typed in the other Rustide";

/// Returns the files in all folders of `store` whose names end like those of copies.
fn copy_files(store: &RecoveryStore) -> Vec<PathBuf> {
    let folders = fs::read_dir(store.folder()).into_iter().flatten().flatten();
    let files = folders.flat_map(|folder| fs::read_dir(folder.path()).into_iter().flatten().flatten()).map(|file| file.path());
    files.filter(|path| path.extension().is_some_and(|extension| extension == "copy")).collect()
}

/// Returns a time that a copy can hold, which counts milliseconds.
fn time_after(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_millis(seconds * 1000 + 7)
}

/// This is no test of its own: in the process that [`start_other`] starts it keeps a copy and waits until it is ended.
#[test]
#[expect(clippy::print_stdout, reason = "the process that started this one reads there that the copy is written")]
fn other_process_when_asked_should_keep_a_copy_until_it_ends() {
    let Some(settings) = env::var_os(SETTINGS_OF_THE_OTHER).map(PathBuf::from) else { return };
    let mut store = RecoveryStore::new(&settings);
    let id = store.open_copy();
    let document = CopiedDocumentFixture::default().create();
    store.write(id, &document, TEXT_OF_THE_OTHER, time_after(1)).expect("the copy can be written");
    println!("{READY}");
    // The input ends with the process that started this one, so this one never stays behind.
    let mut rest = Vec::new();
    io::stdin().read_to_end(&mut rest).expect("the input can be read");
}

/// Starts the other Rustide with the settings in `settings`, and waits until its copy is written.
fn start_other(settings: &Path) -> io::Result<(Child, BufReader<ChildStdout>)> {
    let mut command = Command::new(env::current_exe()?);
    command.args(["--exact", "recovery_store::other_process_when_asked_should_keep_a_copy_until_it_ends", "--nocapture"]);
    let mut process = command.env(SETTINGS_OF_THE_OTHER, settings).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let mut output = BufReader::new(process.stdout.take().ok_or_else(|| io::Error::other("the process has no output"))?);
    let mut line = String::new();
    while !line.contains(READY) {
        line.clear();
        if output.read_line(&mut line)? == 0 {
            return Err(io::Error::other("the other process has ended"));
        }
    }
    Ok((process, output))
}

/// Covers RECOVER-020: a process that runs keeps its copies for itself, and one that was ended at once leaves them.
#[test]
fn find_left_when_another_process_has_a_copy_should_offer_it_only_after_that_has_crashed() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let store = RecoveryStore::new(settings.path());
    let (mut process, _output) = start_other(settings.path()).expect("the other process starts");
    let while_running = store.find_left().expect("the folder can be read");
    process.kill().expect("the process can be ended");
    process.wait().expect("the process ends");

    // Act
    let left = store.find_left().expect("the folder can be read");

    // Assert
    assert!(while_running.copies().is_empty());
    assert!(while_running.is_another_running());
    assert!(!left.is_another_running());
    let texts: Vec<_> = left.copies().iter().map(|copy| left.text(copy.id())).collect();
    assert_eq!(texts, [Ok(TEXT_OF_THE_OTHER.to_owned())]);
}

/// Covers RECOVER-005 and RECOVER-010. Dropping the store is the crash.
#[test]
fn find_left_when_a_store_was_dropped_should_return_what_was_written() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let documents = CopiedDocumentFixture::default().create_many(12);
    let texts = ["", "a", "caf\u{e9} \u{1f980}\r\nb\n\0c\r", "\u{feff}marked"];
    let mut crashed = RecoveryStore::new(settings.path());
    for ((index, document), text) in documents.iter().enumerate().zip(texts.iter().cycle()) {
        let id = crashed.open_copy();
        assert_eq!(crashed.write(id, document, text, time_after(100 - index as u64)), Ok(CopyOutcome::Written));
    }
    drop(crashed);
    let store = RecoveryStore::new(settings.path());

    // Act
    let left = store.find_left().expect("the folder can be read");

    // Assert
    assert_eq!(left.copies().len(), documents.len());
    for ((index, document), text) in documents.iter().enumerate().zip(texts.iter().cycle()) {
        let copy = &left.copies()[index];
        assert_eq!(copy.condition(), &CopyCondition::Whole);
        assert_eq!(copy.document(), Some(document));
        assert_eq!(copy.written_at(), Some(time_after(100 - index as u64)));
        assert_eq!(copy.declined_at(), None);
        assert_eq!(left.text(copy.id()).as_deref(), Ok(*text));
    }
}

/// Covers RECOVER-005: a path that is no text cannot be kept, but the text is.
#[cfg(unix)]
#[test]
fn write_when_the_path_is_no_text_should_keep_the_document_under_its_name() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt as _};

    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let path = Path::new("/shop").join(OsStr::from_bytes(b"odd\xff.cs"));
    let pinned = CopiedDocumentOverrides { path: Override::Fixed(Some(path)), ..CopiedDocumentOverrides::default() };
    let document = CopiedDocumentFixture::default().create_with(pinned);
    let mut crashed = RecoveryStore::new(settings.path());
    let id = crashed.open_copy();

    // Act
    crashed.write(id, &document, "text", time_after(1)).expect("the copy can be written");

    // Assert
    drop(crashed);
    let left = RecoveryStore::new(settings.path()).find_left().expect("the folder can be read");
    let kept = left.copies()[0].document().expect("the copy is whole");
    assert_eq!((&kept.path, &kept.name), (&None, &document.name));
}

#[test]
fn find_left_when_nothing_was_ever_written_should_return_nothing_and_make_nothing() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let store = RecoveryStore::new(settings.path());

    // Act
    let left = store.find_left().expect("a missing folder is no error");

    // Assert
    assert!(left.copies().is_empty());
    assert!(!left.is_another_running());
    assert!(!store.folder().exists());
}

/// Covers RECOVER-020: neither the own copies are offered, nor those of a second instance.
#[test]
fn find_left_when_two_instances_run_should_offer_neither_ones_copies() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let document = CopiedDocumentFixture::default().create();
    let mut stores = [(); 2].map(|()| RecoveryStore::new(settings.path()));
    for store in &mut stores {
        let id = store.open_copy();
        store.write(id, &document, "text", time_after(1)).expect("the copy can be written");
    }

    for store in &stores {
        // Act
        let left = store.find_left().expect("the folder can be read");

        // Assert
        assert!(left.copies().is_empty());
        assert!(left.is_another_running());
        assert_eq!(copy_files(store).len(), 2);
    }
}

/// Covers RECOVER-020: the own folder does not count as that of another one.
#[test]
fn find_left_when_only_this_one_runs_should_not_say_that_another_does() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let mut store = RecoveryStore::new(settings.path());
    let id = store.open_copy();
    store.write(id, &CopiedDocumentFixture::default().create(), "text", time_after(1)).expect("the copy can be written");

    // Act
    let left = store.find_left().expect("the folder can be read");

    // Assert
    assert!(!left.is_another_running());
}

/// Covers RECOVER-003.
#[test]
fn write_when_the_copy_holds_the_text_already_should_write_only_if_the_copy_is_gone() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let document = CopiedDocumentFixture::default().create();
    let mut store = RecoveryStore::new(settings.path());
    let id = store.open_copy();
    let first = store.write(id, &document, "text", time_after(1));

    // Act
    let again = store.write(id, &document, "text", time_after(2));

    // Assert
    assert_eq!((first, again), (Ok(CopyOutcome::Written), Ok(CopyOutcome::Unchanged)));
    assert_eq!(store.write(id, &document, "text!", time_after(3)), Ok(CopyOutcome::Written));
    for file in copy_files(&store) {
        fs::remove_file(file).expect("the copy can be deleted");
    }
    assert_eq!(store.write(id, &document, "text!", time_after(4)), Ok(CopyOutcome::Written));
    assert_eq!(copy_files(&store).len(), 1);
}

/// Covers RECOVER-005: another path or encoding is a change too, such as after Save As was cancelled halfway.
#[test]
fn write_when_only_the_document_has_changed_should_write_again() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let mut document_fixture = CopiedDocumentFixture::default();
    let mut store = RecoveryStore::new(settings.path());
    let id = store.open_copy();
    let [before, after] = ["Before.cs", "After.cs"]
        .map(|name| document_fixture.create_with(CopiedDocumentOverrides { name: Override::Fixed(name.to_owned()), ..CopiedDocumentOverrides::default() }));
    store.write(id, &before, "text", time_after(1)).expect("the copy can be written");

    // Act
    let outcome = store.write(id, &after, "text", time_after(2));

    // Assert
    assert_eq!(outcome, Ok(CopyOutcome::Written));
    drop(store);
    let left = RecoveryStore::new(settings.path()).find_left().expect("the folder can be read");
    assert_eq!(left.copies().iter().map(|copy| copy.document()).collect::<Vec<_>>(), [Some(&after)]);
}

/// Two new documents can have one name, and one file can be left behind twice.
#[test]
fn write_when_two_documents_have_one_name_should_keep_both() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let document = CopiedDocumentFixture::default().create();
    let mut store = RecoveryStore::new(settings.path());
    let ids = [store.open_copy(), store.open_copy()];

    // Act
    for (id, text) in ids.into_iter().zip(["one", "two"]) {
        store.write(id, &document, text, time_after(1)).expect("the copy can be written");
    }

    // Assert
    drop(store);
    let left = RecoveryStore::new(settings.path()).find_left().expect("the folder can be read");
    let mut texts: Vec<_> = left.copies().iter().map(|copy| left.text(copy.id()).expect("the copy is whole")).collect();
    texts.sort();
    assert_eq!(texts, ["one", "two"]);
}

/// Covers RECOVER-014.
#[test]
fn write_when_a_limit_is_reached_should_refuse_and_keep_the_earlier_copy() {
    // Arrange
    let document = CopiedDocumentFixture::default().create();
    let wide = RecoveryLimits::default();
    let cases = [
        ("one text", RecoveryLimits { document_bytes: 8, ..wide }, "123456789", RecoveryError::TooLarge { limit: 8 }),
        ("all texts", RecoveryLimits { total_bytes: 12, ..wide }, "123456789", RecoveryError::AllTooLarge { limit: 12 }),
    ];

    for (case, limits, text, expected) in cases {
        let settings = tempfile::tempdir().expect("a temporary folder can be created");
        let mut store = RecoveryStore::new(settings.path()).with_limits(limits);
        let ids = [store.open_copy(), store.open_copy()];
        for id in ids {
            assert_eq!(store.write(id, &document, "1234", time_after(1)), Ok(CopyOutcome::Written), "{case}");
        }

        // Act
        let refused = store.write(ids[0], &document, text, time_after(2));

        // Assert
        assert_eq!(refused, Err(expected), "{case}");
        // A text that fits replaces its own earlier one, which does not count twice.
        assert_eq!(store.write(ids[1], &document, "12345678", time_after(3)), Ok(CopyOutcome::Written), "{case}");
        drop(store);
        let left = RecoveryStore::new(settings.path()).find_left().expect("the folder can be read");
        let texts: Vec<_> = left.copies().iter().map(|copy| left.text(copy.id())).collect();
        assert_eq!(texts, [Ok("12345678".to_owned()), Ok("1234".to_owned())], "{case}");
    }
}

/// Covers RECOVER-014.
#[test]
fn write_when_there_are_too_many_copies_should_refuse_only_a_new_one() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let document = CopiedDocumentFixture::default().create();
    let mut store = RecoveryStore::new(settings.path()).with_limits(RecoveryLimits { copies: 1, ..RecoveryLimits::default() });
    let ids = [store.open_copy(), store.open_copy()];
    store.write(ids[0], &document, "one", time_after(1)).expect("the copy can be written");

    // Act
    let refused = store.write(ids[1], &document, "two", time_after(1));

    // Assert
    assert_eq!(refused, Err(RecoveryError::TooMany { limit: 1 }));
    assert_eq!(store.write(ids[0], &document, "one more", time_after(2)), Ok(CopyOutcome::Written));
    store.remove(ids[0]).expect("the copy can be removed");
    assert_eq!(store.write(ids[1], &document, "two", time_after(3)), Ok(CopyOutcome::Written));
}

/// Covers RECOVER-013: nothing is written behind a link, nothing behind it is offered, and nothing there is touched.
#[test]
fn write_and_find_left_when_the_folder_is_a_link_should_leave_everything_behind_it_alone() {
    // Arrange
    let [settings, elsewhere] = [(); 2].map(|()| tempfile::tempdir().expect("a temporary folder can be created"));
    let document = CopiedDocumentFixture::default().create();
    let mut crashed = RecoveryStore::new(elsewhere.path());
    let id = crashed.open_copy();
    crashed.write(id, &document, "text", time_after(1)).expect("the copy can be written");
    let there = copy_files(&crashed);
    let mut store = RecoveryStore::new(settings.path());
    link_folder(crashed.folder(), store.folder()).expect("the link can be made");
    drop(crashed);
    let own = store.open_copy();

    // Act
    let refused = store.write(own, &document, "text", time_after(2));

    // Assert
    assert!(matches!(refused, Err(RecoveryError::Unwritable { .. })), "{refused:?}");
    let left = store.find_left().expect("a link is passed over");
    assert!(left.copies().is_empty());
    assert_eq!(there.len(), 1);
    assert!(there[0].exists());
}

/// Covers RECOVER-013: a link in the folder is passed over, whatever its name is.
#[test]
fn find_left_when_there_are_links_in_the_folder_should_pass_over_them() {
    // Arrange
    let [settings, elsewhere] = [(); 2].map(|()| tempfile::tempdir().expect("a temporary folder can be created"));
    let mut crashed = RecoveryStore::new(elsewhere.path());
    let id = crashed.open_copy();
    crashed.write(id, &CopiedDocumentFixture::default().create(), "text", time_after(1)).expect("the copy can be written");
    let file = copy_files(&crashed).remove(0);
    drop(crashed);
    let store = RecoveryStore::new(settings.path());
    fs::create_dir(store.folder()).expect("the folder can be created");
    let folder = file.parent().expect("the copy is in a folder");
    link_folder(folder, &store.folder().join("0123456789abcdef")).expect("the link can be made");

    // Act
    let left = store.find_left().expect("the folder can be read");

    // Assert
    assert!(left.copies().is_empty());
    assert!(file.exists());
}

/// Something in the way of the folder is an error that says why, and nothing is changed.
#[test]
fn write_when_the_folder_cannot_be_made_should_say_why_and_work_later() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let document = CopiedDocumentFixture::default().create();
    let mut store = RecoveryStore::new(settings.path());
    let in_the_way = store.folder().to_path_buf();
    fs::write(&in_the_way, "mine").expect("the file can be written");
    let id = store.open_copy();

    // Act
    let refused = store.write(id, &document, "text", time_after(1));

    // Assert
    assert!(matches!(refused, Err(RecoveryError::Unwritable { .. })), "{refused:?}");
    assert_eq!(fs::read(&in_the_way).expect("the file is there"), b"mine");
    fs::remove_file(in_the_way).expect("the file can be deleted");
    assert_eq!(store.write(id, &document, "text", time_after(2)), Ok(CopyOutcome::Written));
}

/// Covers RECOVER-006: what a save, "Don't Save" and a normal end do.
#[test]
fn remove_and_remove_all_when_called_should_leave_nothing_of_the_copies() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let mut document_fixture = CopiedDocumentFixture::default();
    let mut store = RecoveryStore::new(settings.path());
    let ids = [store.open_copy(), store.open_copy(), store.open_copy()];
    for id in ids {
        store.write(id, &document_fixture.create(), "text", time_after(1)).expect("the copy can be written");
    }

    // Act
    let removed = [store.remove(ids[0]), store.remove(ids[0])];

    // Assert
    assert_eq!(removed, [Ok(()), Ok(())]);
    assert_eq!(copy_files(&store).len(), 2);
    assert_eq!(store.remove_all(), Ok(()));
    assert_eq!(fs::read_dir(store.folder()).expect("the folder is there").count(), 0);
    // The settings can switch it on again.
    assert_eq!(store.write(ids[1], &document_fixture.create(), "text", time_after(2)), Ok(CopyOutcome::Written));
}

/// Covers RECOVER-012: at whatever step the computer crashes, the earlier text or the new one is there as a whole.
#[test]
fn find_left_when_a_copy_was_being_written_should_return_the_new_text_once_it_is_complete_and_else_the_earlier_one() {
    for step in SaveStep::ALL {
        for has_earlier in [true, false] {
            // Arrange
            let settings = tempfile::tempdir().expect("a temporary folder can be created");
            let document = CopiedDocumentFixture::default().create();
            let mut crashed = RecoveryStore::new(settings.path());
            let id = crashed.open_copy();
            crashed.write(id, &document, "the new text", time_after(2)).expect("the copy can be written");
            let path = copy_files(&crashed).remove(0);
            let new = fs::read(&path).expect("the copy can be read");
            if has_earlier {
                crashed.write(id, &document, "earlier", time_after(1)).expect("the copy can be written");
            } else {
                fs::remove_file(&path).expect("the copy can be deleted");
            }
            drop(start_whole_file(&path, &new, step).expect("the copy can be begun"));
            drop(crashed);
            let store = RecoveryStore::new(settings.path());

            // Act
            let left = store.find_left().expect("the folder can be read");

            // Assert
            let is_complete = !matches!(step, SaveStep::Created | SaveStep::PartlyWritten);
            let expected = if is_complete { Some("the new text") } else { has_earlier.then_some("earlier") };
            let texts: Vec<_> = left.copies().iter().map(|copy| left.text(copy.id()).expect("the copy is whole")).collect();
            assert_eq!(texts, expected.into_iter().collect::<Vec<_>>(), "{step:?}, {has_earlier}");
        }
    }
}

/// What has nothing in it, or only the beginning of a first copy, is cleared away.
#[test]
fn find_left_when_a_folder_holds_no_copy_should_remove_it() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let mut crashed = RecoveryStore::new(settings.path());
    let id = crashed.open_copy();
    crashed.write(id, &CopiedDocumentFixture::default().create(), "text", time_after(1)).expect("the copy can be written");
    let path = copy_files(&crashed).remove(0);
    fs::remove_file(&path).expect("the copy can be deleted");
    drop(start_whole_file(&path, b"some bytes", SaveStep::PartlyWritten).expect("the copy can be begun"));
    drop(crashed);
    let store = RecoveryStore::new(settings.path());

    // Act
    let left = store.find_left().expect("the folder can be read");

    // Assert
    assert!(left.copies().is_empty());
    assert_eq!(fs::read_dir(store.folder()).expect("the folder is there").count(), 0);
}

#[test]
fn find_left_when_there_are_thousands_of_copies_should_return_all_of_them() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let mut crashed = RecoveryStore::new(settings.path());
    let id = crashed.open_copy();
    crashed.write(id, &CopiedDocumentFixture::default().create(), "text", time_after(1)).expect("the copy can be written");
    let path = copy_files(&crashed).remove(0);
    for number in 0x1000..0x1000 + 3_000 {
        fs::copy(&path, path.with_file_name(format!("{number:016x}.copy"))).expect("the copy can be copied");
    }
    drop(crashed);

    // Act
    let left = RecoveryStore::new(settings.path()).find_left().expect("the folder can be read");

    // Assert
    assert_eq!(left.copies().iter().filter(|copy| copy.condition() == &CopyCondition::Whole).count(), 3_001);
}

/// On Windows nobody can delete the folder of a Rustide that runs.
#[cfg(unix)]
#[test]
fn write_when_the_folder_was_deleted_should_copy_everything_anew() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let document = CopiedDocumentFixture::default().create();
    let mut store = RecoveryStore::new(settings.path());
    let id = store.open_copy();
    store.write(id, &document, "text", time_after(1)).expect("the copy can be written");
    fs::remove_dir_all(store.folder()).expect("the folder can be deleted");

    // Act
    let outcome = store.write(id, &document, "text", time_after(2));

    // Assert
    assert_eq!(outcome, Ok(CopyOutcome::Written));
    assert_eq!(copy_files(&store).len(), 1);
}
