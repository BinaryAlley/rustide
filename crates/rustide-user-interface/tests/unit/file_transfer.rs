//! Unit tests for [`FileTransfer`]. Every file is in the temporary folder of the test, and so is the recycle bin.

use rustide_platform::fixtures::recycle_bin_in;
use tempfile::TempDir;

use super::*;
use crate::DeletionError;

/// The text of the file that is copied or moved.
const NEW: &str = "new text";

/// The text of the file that is there already.
const OLD: &str = "old text, which is longer";

/// A folder with the file `from.txt`, and another one with a recycle bin.
struct Desk {
    /// The folder.
    folder: TempDir,
}

impl Desk {
    /// Makes the files. There is `to.txt` too when `has_target`.
    fn new(has_target: bool) -> Self {
        let desk = Self { folder: TempDir::new().expect("a folder can be made") };
        fs::write(desk.path("from.txt"), NEW).expect("the file can be written");
        if has_target {
            fs::write(desk.path("to.txt"), OLD).expect("the file can be written");
        }
        desk
    }

    /// Returns the path of `name`.
    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Returns the transfer of `from.txt` to `to.txt`, which replaces what is there, for which there is a recycle bin when `has_bin`.
    fn transfer(&self, kind: TransferKind, has_bin: bool) -> FileTransfer {
        let entry = |name: &str| FoundEntry::all_at(&self.path(name), &AtomicBool::new(false)).expect("it can be read").into_iter().next();
        let replaced = entry("to.txt").map(|_| {
            let bin = if has_bin { self.bin() } else { RecycleBin::that_takes_nothing() };
            FoundItem::of_replaced(&self.path("to.txt"), &bin).expect("it can be read")
        });
        FileTransfer { from: entry("from.txt").expect("it is there"), to: self.path("to.txt"), replaced, kind }
    }

    /// Returns the recycle bin.
    fn bin(&self) -> RecycleBin {
        recycle_bin_in(&self.path("Trash"), None)
    }

    /// Returns the text of the file `name`, if it is there.
    fn text(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.path(name)).ok()
    }

    /// Returns the names of the files in the folder, sorted.
    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(self.folder.path()).expect("the folder can be read").filter_map(Result::ok);
        let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).filter(|name| name != "Trash").collect();
        names.sort_unstable();
        names
    }
}

/// Fails as a rename to another drive does.
fn other_drive(_: &Path, _: &Path) -> io::Result<()> {
    Err(ErrorKind::CrossesDevices.into())
}

/// Covers FILEOP-122 and FILEOP-125: a copy leaves the original, and a move does not, also to another drive.
#[test]
fn make_when_nothing_is_there_should_bring_the_file() {
    for (kind, is_other_drive, names) in
        [(TransferKind::Copy, false, vec!["from.txt", "to.txt"]), (TransferKind::Move, false, vec!["to.txt"]), (TransferKind::Move, true, vec!["to.txt"])]
    {
        // Arrange
        let desk = Desk::new(false);
        let transfer = desk.transfer(kind, true);

        // Act
        let outcome = if is_other_drive { transfer.make_by(other_drive, &desk.bin(), false) } else { transfer.make(&desk.bin(), false) };

        // Assert
        assert_eq!((outcome, desk.text("to.txt")), (Ok(()), Some(NEW.to_owned())), "{kind:?}");
        assert_eq!(desk.names(), names, "{kind:?} {is_other_drive}");
    }
}

/// Covers FILEOP-122: what is replaced lies in the recycle bin, and nothing else is left beside the new file.
#[test]
fn make_when_a_file_is_replaced_should_put_the_old_one_into_the_bin() {
    for (kind, is_other_drive) in [(TransferKind::Copy, false), (TransferKind::Move, false), (TransferKind::Move, true)] {
        // Arrange
        let desk = Desk::new(true);
        let transfer = desk.transfer(kind, true);

        // Act
        let outcome = if is_other_drive { transfer.make_by(other_drive, &desk.bin(), false) } else { transfer.make(&desk.bin(), false) };

        // Assert
        assert_eq!((outcome, desk.text("to.txt")), (Ok(()), Some(NEW.to_owned())), "{kind:?}");
        assert_eq!(desk.names().contains(&"from.txt".to_owned()), kind == TransferKind::Copy);
        assert_eq!(desk.names().len(), if kind == TransferKind::Copy { 2 } else { 1 });
        assert_eq!(fs::read_to_string(desk.path("Trash").join("files").join("to.txt")).ok(), Some(OLD.to_owned()));
    }
}

/// Covers FILEOP-122 and FILEOP-053: without a recycle bin nothing is replaced unless that was agreed to, and everything is as it was.
#[test]
fn make_when_no_bin_takes_the_old_file_should_take_everything_back() {
    for kind in [TransferKind::Copy, TransferKind::Move] {
        // Arrange
        let desk = Desk::new(true);
        let transfer = desk.transfer(kind, false);

        // Act
        let refused = transfer.make(&RecycleBin::that_takes_nothing(), false);

        // Assert
        assert!(matches!(refused, Err(TransferError::NotReplaced(DeletionError::NotTaken { .. }))), "{refused:?}");
        assert_eq!((desk.text("from.txt"), desk.text("to.txt")), (Some(NEW.to_owned()), Some(OLD.to_owned())), "{kind:?}");
        assert_eq!(desk.names(), ["from.txt", "to.txt"], "{kind:?}");
    }
}

/// Covers FILEOP-002: what another program has written since the question is neither replaced nor moved.
#[test]
fn make_when_a_file_has_changed_meanwhile_should_leave_both() {
    for changed in ["from.txt", "to.txt"] {
        // Arrange
        let desk = Desk::new(true);
        let transfer = desk.transfer(TransferKind::Move, true);
        fs::write(desk.path(changed), "written by another program").expect("the file can be written");
        let before = (desk.text("from.txt"), desk.text("to.txt"));

        // Act
        let outcome = transfer.make(&desk.bin(), false);

        // Assert
        assert!(outcome.is_err(), "{changed}");
        assert_eq!((desk.text("from.txt"), desk.text("to.txt")), before, "{changed}");
        assert_eq!(desk.names(), ["from.txt", "to.txt"], "{changed}");
    }
}

/// Covers FILEOP-002: a file that appeared at the place since nobody saw one there is never overwritten.
#[test]
fn make_when_a_file_appeared_there_should_not_overwrite_it() {
    for (kind, is_other_drive) in [(TransferKind::Copy, false), (TransferKind::Move, false), (TransferKind::Move, true)] {
        // Arrange
        let desk = Desk::new(false);
        let transfer = desk.transfer(kind, true);
        fs::write(desk.path("to.txt"), OLD).expect("the file can be written");

        // Act
        let outcome = if is_other_drive { transfer.make_by(other_drive, &desk.bin(), true) } else { transfer.make(&desk.bin(), true) };

        // Assert
        assert_eq!(outcome, Err(TransferError::AlreadyExists), "{kind:?}");
        assert_eq!((desk.text("from.txt"), desk.text("to.txt")), (Some(NEW.to_owned()), Some(OLD.to_owned())), "{kind:?}");
    }
}

/// Covers FILEOP-125: files are the same only when every byte is, also behind the first part that is compared.
#[test]
fn is_same_content_when_one_byte_differs_should_tell_them_apart() {
    // Arrange
    let desk = Desk::new(false);
    let mut bytes = vec![7_u8; COMPARED_LENGTH + 10];
    fs::write(desk.path("one"), &bytes).expect("the file can be written");
    fs::write(desk.path("same"), &bytes).expect("the file can be written");
    if let Some(last) = bytes.last_mut() {
        *last = 8;
    }
    fs::write(desk.path("other"), &bytes).expect("the file can be written");

    // Act
    let compared = ["same", "other", "from.txt"].map(|name| is_same_content(&desk.path("one"), &desk.path(name)).ok());

    // Assert
    assert_eq!(compared, [Some(true), Some(false), Some(false)]);
}
