//! Integration tests for [`HeldFolder`].

use std::{
    env, fs, io,
    io::{BufRead as _, BufReader, Read as _},
    path::{Path, PathBuf},
    process::{self, Child, ChildStdout, Command, Stdio},
};

use rustide_platform::HeldFolder;
use rustide_testkit::link_folder;

/// The environment variable that makes this test program the other Rustide. It names the folder in which that one holds a folder of its own, or is empty when
/// it only waits.
const PARENT_OF_THE_OTHER: &str = "RUSTIDE_TEST_HELD_FOLDER_PARENT";

/// What the other process writes before the path of its folder.
const READY: &str = "ready:";

/// Another process of this test program, which holds a folder as another Rustide would. It is ended with this value.
struct OtherRustide {
    /// The process.
    process: Child,
    /// What it writes.
    output: BufReader<ChildStdout>,
}

impl OtherRustide {
    /// Starts the process, which holds a new folder in `parent`, or only waits when that is empty.
    fn start(parent: &Path) -> io::Result<Self> {
        let mut command = Command::new(env::current_exe()?);
        command.args(["--exact", "held_folder::other_process_when_asked_should_hold_a_folder_until_it_ends", "--nocapture"]);
        let mut process = command.env(PARENT_OF_THE_OTHER, parent).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let output = process.stdout.take().ok_or_else(|| io::Error::other("the process has no output"))?;
        Ok(Self { process, output: BufReader::new(output) })
    }

    /// Waits until the process holds its folder, and returns that.
    fn wait_until_ready(&mut self) -> io::Result<PathBuf> {
        let mut line = String::new();
        loop {
            line.clear();
            if self.output.read_line(&mut line)? == 0 {
                return Err(io::Error::other("the other process has ended"));
            }
            if let Some((_, path)) = line.split_once(READY) {
                return Ok(PathBuf::from(path.trim_end()));
            }
        }
    }

    /// Ends the process at once, as a crash does, and waits until it is gone.
    fn crash(&mut self) -> io::Result<()> {
        self.process.kill()?;
        self.process.wait().map(drop)
    }
}

impl Drop for OtherRustide {
    fn drop(&mut self) {
        // After a crash this does nothing more.
        drop(self.crash());
    }
}

/// This is no test of its own: in the process that [`OtherRustide`] starts it holds a folder until that ends.
#[test]
#[expect(clippy::print_stdout, reason = "the process that started this one reads there which folder is held")]
fn other_process_when_asked_should_hold_a_folder_until_it_ends() {
    let Some(parent) = env::var_os(PARENT_OF_THE_OTHER).map(PathBuf::from) else { return };
    let held = (!parent.as_os_str().is_empty()).then(|| HeldFolder::create_in(&parent).expect("a folder can be held"));
    println!("{READY}{}", held.as_ref().map_or_else(PathBuf::new, |folder| folder.path().to_path_buf()).display());
    // The input ends with the process that started this one, so this one never stays behind.
    let mut rest = Vec::new();
    io::stdin().read_to_end(&mut rest).expect("the input can be read");
    drop(held);
}

/// Covers RECOVER-010 and RECOVER-020.
#[test]
fn create_in_when_called_twice_should_hold_two_folders_that_nobody_else_can_take() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let parent = root.path().join("missing").join("recovery");

    // Act
    let held = [(); 2].map(|()| HeldFolder::create_in(&parent).expect("a folder can be held"));

    // Assert
    assert_ne!(held[0].path(), held[1].path());
    for folder in &held {
        assert_eq!(folder.path().parent(), Some(parent.as_path()));
        assert!(folder.is_in_place());
        assert!(HeldFolder::take(folder.path()).expect("the folder can be looked at").is_none());
    }
}

/// Covers RECOVER-011.
#[cfg(unix)]
#[test]
fn create_in_when_called_should_let_only_the_user_look_into_the_folders() {
    use std::os::unix::fs::PermissionsExt as _;

    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let parent = root.path().join("recovery");

    // Act
    let held = HeldFolder::create_in(&parent).expect("a folder can be held");

    // Assert
    for folder in [parent.as_path(), held.path()] {
        let mode = fs::metadata(folder).expect("the folder is there").permissions().mode();
        assert_eq!(mode & 0o077, 0, "{}", folder.display());
    }
}

/// Covers RECOVER-013.
#[test]
fn create_in_when_the_parent_is_a_link_should_fail_and_leave_its_target_alone() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let (target, link) = (root.path().join("target"), root.path().join("recovery"));
    fs::create_dir_all(&target).expect("the folder can be created");
    link_folder(&target, &link).expect("the link can be made");

    // Act
    let refused = HeldFolder::create_in(&link);

    // Assert
    assert_eq!(refused.expect_err("a link is not followed").kind(), io::ErrorKind::NotADirectory);
    assert_eq!(fs::read_dir(&target).expect("the folder can be read").count(), 0);
}

#[test]
fn create_in_when_the_parent_is_a_file_should_fail_and_leave_it_alone() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let file = root.path().join("recovery");
    fs::write(&file, "mine").expect("the file can be written");

    // Act
    let refused = HeldFolder::create_in(&file);

    // Assert
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(fs::read(&file).expect("the file is there"), b"mine");
}

/// Covers MEMPROF-100.
#[test]
fn create_at_when_nothing_is_there_should_hold_the_folder_with_that_name() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let path = root.path().join("snapshot");

    // Act
    let held = HeldFolder::create_at(&path).expect("the folder can be created").expect("nobody else has it");

    // Assert
    assert_eq!(held.path(), path);
    assert!(held.is_in_place());
    assert!(HeldFolder::take(&path).expect("the folder can be looked at").is_none());
}

/// Covers MEMPROF-100: what somebody else has put there is not taken over.
#[test]
fn create_at_when_something_is_there_or_the_parent_is_missing_should_fail_and_change_nothing() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let [folder, file, missing] = ["folder", "file", "missing"].map(|name| root.path().join(name));
    fs::create_dir_all(&folder).expect("the folder can be created");
    fs::write(&file, "mine").expect("the file can be written");

    // Act
    let refused = [folder.clone(), file.clone(), missing.join("snapshot")].map(|path| HeldFolder::create_at(&path).err().map(|error| error.kind()));

    // Assert
    assert_eq!(refused, [io::ErrorKind::AlreadyExists, io::ErrorKind::AlreadyExists, io::ErrorKind::NotFound].map(Some));
    assert_eq!(fs::read_dir(&folder).expect("the folder can be read").count(), 0);
    assert_eq!(fs::read(&file).expect("the file is there"), b"mine");
    assert!(!missing.exists());
}

/// Covers RECOVER-020: the operating system knows whether the other process runs, and it does not matter how that ended.
#[test]
fn take_when_another_process_holds_the_folder_should_give_it_only_after_that_has_crashed() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let mut other = OtherRustide::start(root.path()).expect("the other process starts");
    let path = other.wait_until_ready().expect("the other process holds a folder");
    let while_running = HeldFolder::take(&path).expect("the folder can be looked at").is_none();
    other.crash().expect("the process can be ended");

    // Act
    let taken = HeldFolder::take(&path).expect("the folder can be taken");

    // Assert
    assert!(while_running, "a running process keeps its folder");
    assert_eq!(taken.as_ref().map(HeldFolder::path), Some(path.as_path()));
}

/// Covers RECOVER-020: a program that a crashed Rustide has started, and that runs on, does not make it count as running.
#[test]
fn take_when_a_program_of_the_former_holder_still_runs_should_give_the_folder() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let held = HeldFolder::create_in(root.path()).expect("a folder can be held");
    let path = held.path().to_path_buf();
    let mut program = OtherRustide::start(Path::new("")).expect("the program starts");
    program.wait_until_ready().expect("the program runs");
    drop(held);

    // Act
    let taken = HeldFolder::take(&path).expect("the folder can be taken");

    // Assert
    assert!(taken.is_some());
}

/// Covers RECOVER-020: the number of a process that runs, here of this one, means nothing.
#[test]
fn take_when_the_lock_file_names_a_running_process_should_give_the_folder_all_the_same() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let path = root.path().join("left");
    fs::create_dir_all(&path).expect("the folder can be created");
    fs::write(path.join(HeldFolder::LOCK_FILE_NAME), process::id().to_string()).expect("the file can be written");

    // Act
    let taken = HeldFolder::take(&path).expect("the folder can be taken");

    // Assert
    assert!(taken.is_some());
}

/// Covers RECOVER-013.
#[test]
fn take_when_there_is_no_folder_of_its_own_should_give_nothing_and_make_nothing() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let [target, link, file, missing] = ["target", "link", "file", "missing"].map(|name| root.path().join(name));
    fs::create_dir_all(&target).expect("the folder can be created");
    link_folder(&target, &link).expect("the link can be made");
    fs::write(&file, "mine").expect("the file can be written");

    for path in [link, file, missing.clone()] {
        // Act
        let taken = HeldFolder::take(&path).expect("the place can be looked at");

        // Assert
        assert!(taken.is_none(), "{}", path.display());
    }
    assert_eq!(fs::read_dir(&target).expect("the folder can be read").count(), 0);
    assert!(!missing.exists());
}

#[test]
fn take_when_the_lock_file_is_a_folder_should_fail() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    fs::create_dir_all(root.path().join(HeldFolder::LOCK_FILE_NAME)).expect("the folder can be created");

    // Act
    let refused = HeldFolder::take(root.path());

    // Assert
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn remove_when_nothing_else_is_in_the_folder_should_delete_it() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let held = HeldFolder::create_in(root.path()).expect("a folder can be held");

    // Act
    held.remove().expect("the folder can be deleted");

    // Assert
    assert_eq!(fs::read_dir(root.path()).expect("the folder can be read").count(), 0);
}

/// Covers RECOVER-051.
#[test]
fn remove_when_something_else_is_in_the_folder_should_leave_everything() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let held = HeldFolder::create_in(root.path()).expect("a folder can be held");
    let other = held.path().join("notes.txt");
    fs::write(&other, "mine").expect("the file can be written");

    // Act
    let refused = held.remove();

    // Assert
    assert_eq!(refused.expect_err("the folder is not empty").kind(), io::ErrorKind::DirectoryNotEmpty);
    assert_eq!(fs::read(&other).expect("the file is there"), b"mine");
}

/// On Windows nobody can delete the folder while it is held.
#[cfg(unix)]
#[test]
fn is_in_place_when_the_folder_was_deleted_should_say_no() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let held = HeldFolder::create_in(root.path()).expect("a folder can be held");
    fs::remove_dir_all(held.path()).expect("the folder can be deleted");

    // Act
    let is_in_place = held.is_in_place();

    // Assert
    assert!(!is_in_place);
}
