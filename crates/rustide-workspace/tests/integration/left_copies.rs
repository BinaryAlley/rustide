//! Integration tests for [`LeftCopies`].

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use rustide_testkit::Override;
use rustide_text::TextEncoding;
use rustide_workspace::{
    CopyDiskState, FileFingerprint, LeftCopies, LeftCopyId, RecoveryError, RecoveryStore,
    fixtures::{CopiedDocumentFixture, CopiedDocumentOverrides},
};

/// The seconds of a day.
const DAY: u64 = 24 * 60 * 60;

/// Returns a moment `seconds` after the one at which the copies in these tests are written.
fn later(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + seconds)
}

/// Leaves a copy of each of `texts` behind with the settings in `settings`, as a crash does, the first one as the newest.
fn leave(settings: &Path, texts: &[&str]) {
    let mut document_fixture = CopiedDocumentFixture::default();
    let mut store = RecoveryStore::new(settings);
    for (text, age) in texts.iter().zip(0_u64..) {
        let id = store.open_copy();
        store.write(id, &document_fixture.create(), text, later(0) - Duration::from_secs(age)).expect("the copy can be written");
    }
}

/// Looks for the copies with the settings in `settings`.
fn find(settings: &Path) -> LeftCopies {
    RecoveryStore::new(settings).find_left().expect("the folder can be read")
}

/// Returns the texts of `left`, in its order.
fn texts_of(left: &LeftCopies) -> Vec<String> {
    left.copies().iter().map(|copy| left.text(copy.id()).expect("the copy is whole")).collect()
}

/// Returns the ids of `left`, in its order.
fn ids_of(left: &LeftCopies) -> Vec<LeftCopyId> {
    left.copies().iter().map(|copy| copy.id()).collect()
}

/// Returns the folders that are there for copies with the settings in `settings`.
fn folders(settings: &Path) -> Vec<PathBuf> {
    fs::read_dir(RecoveryStore::new(settings).folder()).expect("the folder can be read").flatten().map(|entry| entry.path()).collect()
}

/// Covers RECOVER-021: one Rustide offers them, and once its dialog is closed another one can.
#[test]
fn drop_when_nothing_was_decided_should_let_another_one_offer_all_copies() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    leave(settings.path(), &["one", "two"]);
    let left = find(settings.path());
    let meanwhile = find(settings.path());

    // Act
    drop(left);

    // Assert
    assert!(meanwhile.copies().is_empty());
    assert!(meanwhile.is_another_running());
    let again = find(settings.path());
    assert_eq!(texts_of(&again), ["one", "two"]);
    assert!(again.copies().iter().all(|copy| copy.declined_at().is_none()));
}

/// Covers RECOVER-042: only the copy that was recovered goes.
#[test]
fn remove_when_called_should_remove_that_copy_only_and_the_folder_with_the_last_one() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    leave(settings.path(), &["one", "two"]);
    let mut left = find(settings.path());
    let ids = ids_of(&left);

    // Act
    left.remove(ids[0]).expect("the copy can be removed");

    // Assert
    assert_eq!(texts_of(&left), ["two"]);
    assert_eq!(left.text(ids[0]), Err(RecoveryError::Gone));
    assert_eq!(left.remove(ids[0]), Err(RecoveryError::Gone));
    assert_eq!(folders(settings.path()).len(), 1);
    left.remove(ids[1]).expect("the copy can be removed");
    assert!(left.copies().is_empty());
    assert_eq!(folders(settings.path()), Vec::<PathBuf>::new());
}

/// Covers RECOVER-043 and RECOVER-050.
#[test]
fn remove_expired_when_the_days_are_over_should_remove_only_what_the_user_decided_against() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    leave(settings.path(), &["undecided", "declined"]);
    let mut left = find(settings.path());
    let ids = ids_of(&left);
    left.decline(ids[1], later(30 * DAY)).expect("the copy can be declined");
    drop(left);
    let mut found = find(settings.path());
    let declined: Vec<_> = found.copies().iter().map(|copy| copy.declined_at()).collect();

    // Act
    let too_early = found.remove_expired(later(37 * DAY - 1), 7);

    // Assert
    assert_eq!(declined, [None, Some(later(30 * DAY))]);
    assert_eq!(too_early, 0);
    assert_eq!(found.remove_expired(later(37 * DAY), 7), 1);
    assert_eq!(found.remove_expired(later(4_000 * DAY), 7), 0);
    assert_eq!(texts_of(&found), ["undecided"]);
}

/// Covers RECOVER-050: a clock that was put back never makes the days shorter.
#[test]
fn remove_expired_when_the_clock_was_put_back_should_remove_nothing() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    leave(settings.path(), &["text"]);
    let mut left = find(settings.path());
    let id = ids_of(&left)[0];
    left.decline(id, later(DAY)).expect("the copy can be declined");

    // Act
    let removed = [left.remove_expired(later(0), 0), left.remove_expired(SystemTime::UNIX_EPOCH, 7)];

    // Assert
    assert_eq!(removed, [0, 0]);
}

/// The days begin anew when the user decides against a copy again.
#[test]
fn decline_when_the_copy_was_declined_before_should_count_from_now_and_keep_the_text() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    leave(settings.path(), &["text"]);
    let mut left = find(settings.path());
    let id = ids_of(&left)[0];
    left.decline(id, later(0)).expect("the copy can be declined");

    // Act
    left.decline(id, later(DAY)).expect("the copy can be declined");

    // Assert
    assert_eq!(left.copies()[0].declined_at(), Some(later(DAY)));
    drop(left);
    let found = find(settings.path());
    assert_eq!(found.copies()[0].declined_at(), Some(later(DAY)));
    assert_eq!(texts_of(&found), ["text"]);
}

/// Two files for one number are no work of Rustide, but no text of either may go.
#[test]
fn decline_when_the_new_name_is_taken_should_keep_both_copies() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    leave(settings.path(), &["one", "two"]);
    let folder = folders(settings.path()).remove(0);
    let [first, second] = ["0000000000000000.copy", "0000000000000001.copy"].map(|name| folder.join(name));
    let taken = folder.join(format!("0000000000000000.declined-{}", 1_700_000_000_u64));
    fs::rename(second, &taken).expect("the copy can be renamed");
    assert!(first.exists());
    let mut left = find(settings.path());
    let undecided = left.copies().iter().find(|copy| copy.declined_at().is_none()).expect("one copy is undecided").id();

    // Act
    left.decline(undecided, later(0)).expect("the copy can be declined");

    // Assert
    drop(left);
    let found = find(settings.path());
    assert_eq!(texts_of(&found), ["one", "two"]);
    assert!(found.copies().iter().all(|copy| copy.declined_at().is_some_and(|time| time >= later(0))));
}

/// Covers RECOVER-030: the text is checked again when it is taken, and a damaged one is never given out.
#[test]
fn text_when_the_copy_was_damaged_or_exchanged_since_should_refuse() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    leave(settings.path(), &["one", "two"]);
    let folder = folders(settings.path()).remove(0);
    let [first, second] = ["0000000000000000.copy", "0000000000000001.copy"].map(|name| folder.join(name));
    let left = find(settings.path());
    let ids = ids_of(&left);
    let whole = fs::read(&first).expect("the copy can be read");
    let zeros = vec![0; whole.len()];
    let other = fs::read(&second).expect("the copy can be read");

    for (case, bytes) in [("zeros", zeros), ("another copy", other)] {
        fs::write(&first, bytes).expect("the copy can be written");

        // Act
        let refused = left.text(ids[0]);

        // Assert
        assert!(matches!(refused, Err(RecoveryError::Damaged { .. })), "{case}: {refused:?}");
    }
    fs::write(&first, whole).expect("the copy can be written");
    assert_eq!(left.text(ids[0]), Ok("one".to_owned()));
}

/// Covers RECOVER-033.
#[test]
fn disk_state_when_the_file_is_as_it_was_or_not_should_say_which() {
    // Arrange
    let text = "caf\u{e9}\r\n";
    let encoding = TextEncoding::Utf16LittleEndian;
    let saved = encoding.encode(text);
    let mut same_length = saved.clone();
    same_length.reverse();
    let cases = [
        ("unchanged", Some(b"before".to_vec()), CopyDiskState::Unchanged),
        ("changed", Some(b"something else".to_vec()), CopyDiskState::Changed),
        ("changed, as long as before", Some(b"behind".to_vec()), CopyDiskState::Changed),
        ("as long as the copy", Some(same_length), CopyDiskState::Changed),
        ("saved just before the crash", Some(saved), CopyDiskState::SameAsCopy),
        ("gone", None, CopyDiskState::Missing),
    ];

    for (case, content, expected) in cases {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Customer.cs");
        if let Some(bytes) = content {
            fs::write(&path, bytes).expect("the file can be written");
        }
        let pinned = CopiedDocumentOverrides {
            path: Override::Fixed(Some(path)),
            encoding: Override::Fixed(encoding),
            base: Override::Fixed(Some(FileFingerprint::of(b"before"))),
            ..CopiedDocumentOverrides::default()
        };
        let mut store = RecoveryStore::new(folder.path());
        let id = store.open_copy();
        store.write(id, &CopiedDocumentFixture::default().create_with(pinned), text, later(0)).expect("the copy can be written");
        drop(store);
        let left = find(folder.path());

        // Act
        let state = left.disk_state(ids_of(&left)[0]);

        // Assert
        assert_eq!(state, Ok(Some(expected)), "{case}");
    }
}

/// Covers RECOVER-033: a file without a known earlier state counts as changed, and a folder in its place cannot be read.
#[test]
fn disk_state_when_nothing_can_be_compared_should_not_claim_that_the_file_is_unchanged() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let [file, inner] = ["Customer.cs", "Folder.cs"].map(|name| folder.path().join(name));
    fs::write(&file, "text on the disk").expect("the file can be written");
    fs::create_dir(&inner).expect("the folder can be created");
    let mut store = RecoveryStore::new(folder.path());
    for (path, age) in [(None, 0), (Some(file), 1), (Some(inner), 2)] {
        let pinned = CopiedDocumentOverrides { path: Override::Fixed(path), base: Override::Fixed(None), ..CopiedDocumentOverrides::default() };
        let id = store.open_copy();
        let time = later(0) - Duration::from_secs(age);
        store.write(id, &CopiedDocumentFixture::default().create_with(pinned), "text", time).expect("the copy can be written");
    }
    drop(store);
    let left = find(folder.path());

    // Act
    let states: Vec<_> = ids_of(&left).into_iter().map(|id| left.disk_state(id)).collect();

    // Assert
    assert_eq!(states[..2], [Ok(None), Ok(Some(CopyDiskState::Changed))]);
    assert!(matches!(states[2], Ok(Some(CopyDiskState::Unreadable { .. }))), "{states:?}");
}

/// Covers RECOVER-051.
#[test]
fn remove_when_something_else_is_in_the_folder_should_leave_that() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    leave(settings.path(), &["text"]);
    let folder = folders(settings.path()).remove(0);
    let names = ["notes.txt", "0000000000000000.COPY.bak", "1.copy", "000000000000000g.copy"];
    for name in names {
        fs::write(folder.join(name), "mine").expect("the file can be written");
    }
    let beside = RecoveryStore::new(settings.path()).folder().join("mine");
    fs::create_dir(&beside).expect("the folder can be created");
    let mut left = find(settings.path());
    assert_eq!(left.copies().len(), 1);

    // Act
    left.remove(ids_of(&left)[0]).expect("the copy can be removed");

    // Assert
    for name in names {
        assert_eq!(fs::read(folder.join(name)).expect("the file is there"), b"mine", "{name}");
    }
    assert!(beside.exists());
}

/// Covers RECOVER-030 and RECOVER-032: a copy that cannot be read is neither good nor damaged, and nothing happens to it.
#[cfg(unix)]
#[test]
fn copies_when_a_copy_cannot_be_read_should_say_so_and_keep_it() {
    use std::os::unix::fs::PermissionsExt as _;

    use rustide_workspace::CopyCondition;

    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    leave(settings.path(), &["text"]);
    let file = folders(settings.path()).remove(0).join("0000000000000000.copy");
    fs::set_permissions(&file, fs::Permissions::from_mode(0)).expect("the rights can be changed");
    let is_all_powerful = fs::read(&file).is_ok();

    // Act
    let left = find(settings.path());

    // Assert
    let is_unreadable = matches!(left.copies()[0].condition(), CopyCondition::Unreadable { .. });
    assert!(is_unreadable || is_all_powerful);
    assert!(file.exists());
}
