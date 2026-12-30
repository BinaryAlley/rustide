//! Unit tests for [`FileTransfer`]. Every file is in the temporary folder of the test, and so is the recycle bin.

use std::cell::{Cell, RefCell};

use rustide_platform::fixtures::recycle_bin_in;
use tempfile::TempDir;

use super::*;
use crate::DeletionError;

/// The text of the file that is copied or moved.
const NEW: &str = "new text";

/// The text of the file that is there already.
const OLD: &str = "old text, which is longer";

/// What another program writes while a file is copied or moved.
const WRITTEN: &str = "written by another program meanwhile";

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

    /// Returns the texts of all files in the folder and in the recycle bin.
    fn all_texts(&self) -> Vec<String> {
        let folders = [self.path(""), self.path("Trash").join("files")];
        let entries = folders.iter().filter_map(|folder| fs::read_dir(folder).ok()).flatten().filter_map(Result::ok);
        entries.filter_map(|entry| fs::read_to_string(entry.path()).ok()).collect()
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

/// Covers FILEOP-002, FILEOP-003 and FILEOP-125: another program writes the original or the file at the target between two steps of the transfer. What it has
/// written is still somewhere afterwards, and so is each text that it did not write over.
#[test]
fn make_by_when_a_file_changes_between_two_steps_should_lose_no_text() {
    for (changed, change_at) in [("from.txt", 1), ("from.txt", 2), ("from.txt", 3), ("to.txt", 1), ("to.txt", 2), ("to.txt", 3)] {
        for (has_target, is_other_drive) in [(false, false), (false, true), (true, false), (true, true)] {
            // Arrange
            let case = format!("{changed} at {change_at}, with a target: {has_target}, another drive: {is_other_drive}");
            let desk = Desk::new(has_target);
            let transfer = desk.transfer(TransferKind::Move, true);
            let (original, step, over) = (desk.path("from.txt"), Cell::new(0), RefCell::new(None));
            let rename = |from: &Path, to: &Path| {
                step.set(step.get() + 1);
                if step.get() == change_at {
                    *over.borrow_mut() = Some(desk.text(changed));
                    fs::write(desk.path(changed), WRITTEN)?;
                }
                if is_other_drive && (from == original || to == original) { other_drive(from, to) } else { rename_without_replacing(from, to) }
            };

            // Act
            let outcome = transfer.make_by(rename, &desk.bin(), false);

            // Assert
            let written_over = over.take();
            let texts = desk.all_texts();
            let is_kept = |text: &str| texts.iter().any(|kept| kept == text);
            let is_written_over = |text: &str| written_over.as_ref().is_some_and(|old| old.as_deref() == Some(text));
            assert!(written_over.is_none() || is_kept(WRITTEN), "case: {case}: {outcome:?}, {texts:?}");
            assert!(is_kept(NEW) || is_written_over(NEW), "case: {case}: {outcome:?}, {texts:?}");
            assert!(!has_target || is_kept(OLD) || is_written_over(OLD), "case: {case}: {outcome:?}, {texts:?}");
        }
    }
}

/// Covers FILEOP-125: when the copy on the other drive is complete and the original cannot be deleted, both are there, and the outcome says so. What was
/// replaced is in the recycle bin.
#[cfg(windows)]
#[test]
fn make_by_when_the_original_cannot_be_deleted_should_keep_both_and_say_so() {
    use std::os::windows::fs::OpenOptionsExt as _;

    for has_target in [false, true] {
        // Arrange
        let desk = Desk::new(has_target);
        let transfer = desk.transfer(TransferKind::Move, true);
        let original = desk.path("from.txt");
        let held = OpenOptions::new().read(true).share_mode(3).open(&original).expect("the file can be opened");
        let rename = |from: &Path, to: &Path| if from == original { other_drive(from, to) } else { rename_without_replacing(from, to) };

        // Act
        let outcome = transfer.make_by(rename, &desk.bin(), false);

        // Assert
        drop(held);
        assert!(matches!(outcome, Err(TransferError::OriginalLeft { .. })), "with a target: {has_target}: {outcome:?}");
        assert_eq!((desk.text("from.txt"), desk.text("to.txt")), (Some(NEW.to_owned()), Some(NEW.to_owned())), "with a target: {has_target}");
        assert_eq!(desk.names(), ["from.txt", "to.txt"], "with a target: {has_target}");
        assert_eq!(desk.all_texts().iter().any(|text| text == OLD), has_target, "with a target: {has_target}");
    }
}

/// Covers FILEOP-002 and FILEOP-122: another program holds the file that would be replaced, so it cannot go. Everything is as it was, and nothing is left
/// beside it.
#[cfg(windows)]
#[test]
fn make_when_the_old_file_is_in_use_should_take_everything_back() {
    use std::os::windows::fs::OpenOptionsExt as _;

    for (kind, is_for_good) in [(TransferKind::Copy, false), (TransferKind::Copy, true), (TransferKind::Move, false), (TransferKind::Move, true)] {
        // Arrange
        let desk = Desk::new(true);
        let transfer = desk.transfer(kind, true);
        let held = OpenOptions::new().read(true).share_mode(3).open(desk.path("to.txt")).expect("the file can be opened");

        // Act
        let outcome = transfer.make(&desk.bin(), is_for_good);

        // Assert
        drop(held);
        assert!(matches!(outcome, Err(TransferError::NotReplaced(_))), "{kind:?}, for good: {is_for_good}: {outcome:?}");
        assert_eq!((desk.text("from.txt"), desk.text("to.txt")), (Some(NEW.to_owned()), Some(OLD.to_owned())), "{kind:?}, for good: {is_for_good}");
        assert_eq!(desk.names(), ["from.txt", "to.txt"], "{kind:?}, for good: {is_for_good}");
    }
}

/// Covers FILEOP-125 and FILEOP-183: a write-protected file moves, also to another drive.
#[test]
fn make_by_when_the_original_is_write_protected_should_move_it() {
    for is_other_drive in [false, true] {
        // Arrange
        let desk = Desk::new(false);
        let before = fs::metadata(desk.path("from.txt")).expect("the file is there").permissions();
        let mut protected = before.clone();
        protected.set_readonly(true);
        fs::set_permissions(desk.path("from.txt"), protected).expect("the file can be protected");
        let transfer = desk.transfer(TransferKind::Move, true);
        let original = desk.path("from.txt");
        let rename = |from: &Path, to: &Path| if is_other_drive && from == original { other_drive(from, to) } else { rename_without_replacing(from, to) };

        // Act
        let outcome = transfer.make_by(rename, &desk.bin(), false);

        // Assert
        let names = desk.names();
        for name in &names {
            fs::set_permissions(desk.path(name), before.clone()).expect("the protection can be taken away");
        }
        assert_eq!((outcome, names), (Ok(()), vec!["to.txt".to_owned()]), "another drive: {is_other_drive}");
        assert_eq!(desk.text("to.txt").as_deref(), Some(NEW), "another drive: {is_other_drive}");
    }
}

/// How a test copies the first file to the second. Returns how many bytes it says that it has copied.
type FileCopy = dyn Fn(&Path, &Path) -> io::Result<u64>;

/// Covers FILEOP-122 and FILEOP-125: a copy that is cut short or has other bytes is no copy. The original and the file that would be replaced stay, nothing is
/// left beside them, and nothing goes into the recycle bin.
#[test]
fn make_with_when_the_copy_is_not_the_same_should_take_everything_back() {
    let cut_short = |from: &Path, to: &Path| fs::write(to, &fs::read(from)?[..3]).map(|()| 3);
    let other_bytes = |from: &Path, to: &Path| fs::write(to, vec![b'x'; fs::read(from)?.len()]).map(|()| 3);
    let copies: [(&str, &FileCopy); 2] = [("cut short", &cut_short), ("other bytes", &other_bytes)];
    for (name, copy) in copies {
        for (kind, has_target) in [(TransferKind::Move, false), (TransferKind::Move, true), (TransferKind::Copy, false), (TransferKind::Copy, true)] {
            // Arrange
            let desk = Desk::new(has_target);
            let transfer = desk.transfer(kind, true);

            // Act
            let outcome = transfer.make_with(other_drive, copy, &desk.bin(), false);

            // Assert
            let case = format!("{name}, {kind:?}, with a target: {has_target}");
            assert_eq!(outcome, Err(TransferError::Different), "case: {case}");
            assert_eq!((desk.text("from.txt").as_deref(), desk.text("to.txt").as_deref()), (Some(NEW), has_target.then_some(OLD)), "case: {case}");
            assert_eq!(desk.all_texts().len(), desk.names().len(), "case: {case}: nothing is in the bin");
            assert_eq!(desk.names().len(), if has_target { 2 } else { 1 }, "case: {case}");
        }
    }
}
