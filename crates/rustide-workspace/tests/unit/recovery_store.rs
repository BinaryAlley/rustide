//! Unit tests for [`RecoveryStore`].

use std::{
    fs, io,
    path::Path,
    time::{Duration, SystemTime},
};

use rustide_platform::write_whole_file;

use crate::{CopyOutcome, LeftCopies, RecoveryError, RecoveryStore, fixtures::CopiedDocumentFixture};

/// What writes the file of a copy.
type Write = fn(&Path, &[u8]) -> io::Result<()>;

/// Fails as a full drive does.
fn write_to_full_drive(_path: &Path, _content: &[u8]) -> io::Result<()> {
    Err(io::ErrorKind::StorageFull.into())
}

/// Fails as a folder does that this user may not write.
fn write_without_rights(_path: &Path, _content: &[u8]) -> io::Result<()> {
    Err(io::ErrorKind::PermissionDenied.into())
}

/// Covers RECOVER-012 and RECOVER-015: the reason is told, the earlier copy stays, and it works again once the reason is gone.
#[test]
fn write_when_the_drive_is_full_or_rights_are_missing_should_say_why_and_keep_the_earlier_copy() {
    // Arrange
    let refusals: [(Write, io::ErrorKind); 2] = [(write_to_full_drive, io::ErrorKind::StorageFull), (write_without_rights, io::ErrorKind::PermissionDenied)];
    for (write, kind) in refusals {
        let settings = tempfile::tempdir().expect("a temporary folder can be created");
        let document = CopiedDocumentFixture::default().create();
        let mut store = RecoveryStore::new(settings.path());
        let id = store.open_copy();
        store.write(id, &document, "earlier", SystemTime::UNIX_EPOCH).expect("the copy can be written");
        store.write = write;

        // Act
        let refused = [(); 2].map(|()| store.write(id, &document, "new text", SystemTime::UNIX_EPOCH));

        // Assert
        let expected = Err(RecoveryError::Unwritable { reason: io::Error::from(kind).to_string() });
        assert_eq!(refused, [expected.clone(), expected]);
        assert_eq!(store.write(id, &document, "earlier", SystemTime::UNIX_EPOCH), Ok(CopyOutcome::Unchanged));
        store.write = write_whole_file;
        assert_eq!(store.write(id, &document, "new text", SystemTime::UNIX_EPOCH), Ok(CopyOutcome::Written));
        drop(store);
        let left = RecoveryStore::new(settings.path()).find_left().expect("the folder can be read");
        assert_eq!(left.copies().iter().map(|copy| left.text(copy.id())).collect::<Vec<_>>(), [Ok("new text".to_owned())]);
    }
}

/// A first copy that fails leaves nothing that the next start would offer.
#[test]
fn write_when_the_first_copy_fails_should_leave_nothing_to_offer() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let mut store = RecoveryStore::new(settings.path());
    store.write = write_to_full_drive;
    let id = store.open_copy();

    // Act
    let refused = store.write(id, &CopiedDocumentFixture::default().create(), "text", SystemTime::UNIX_EPOCH + Duration::from_secs(1));

    // Assert
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(store.remove(id), Ok(()));
    assert_eq!(store.remove_all(), Ok(()));
    assert_eq!(fs::read_dir(store.folder()).expect("the folder is there").count(), 0);
}

/// Covers RECOVER-006 and RECOVER-020: when others can take the folder with the copies, these go on in a new one, and each old one goes once it is written
/// again or not needed any more, so that nobody is offered an old text.
#[test]
fn write_and_remove_when_the_folder_was_lost_should_leave_no_old_copy() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let mut store = RecoveryStore::new(settings.path());
    let document = CopiedDocumentFixture::default().create();
    let [rewritten, dropped, last] = [(); 3].map(|()| store.open_copy());
    for id in [rewritten, dropped, last] {
        store.write(id, &document, "old", SystemTime::UNIX_EPOCH).expect("the copy can be written");
    }
    let former = store.held.take().expect("the folder is held");
    store.lose_folder(former.path());
    drop(former);

    // Act
    store.write(rewritten, &document, "new", SystemTime::UNIX_EPOCH).expect("the copy can be written in a new folder");
    store.remove(dropped).expect("the old copy can be removed");

    // Assert
    let texts_of = |left: &LeftCopies| left.copies().iter().map(|copy| left.text(copy.id())).collect::<Vec<_>>();
    assert_eq!(texts_of(&store.find_left().expect("the folder can be read")), [Ok("old".to_owned())], "only what is not written again yet");
    store.remove_all().expect("everything can be removed");
    assert_eq!(texts_of(&store.find_left().expect("the folder can be read")), Vec::new());
}
