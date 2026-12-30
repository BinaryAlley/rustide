//! Unit tests for [`SystemWatcher`]: what it makes of the events of each operating system, also of those that the one running the tests never sends.

use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    path::{Path, PathBuf},
    pin::pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    task::{Context, Poll, Waker},
    time::Duration,
};

use notify::{
    ErrorKind, Event, EventHandler, EventKind, RecommendedWatcher,
    event::{AccessKind, AccessMode, CreateKind, DataChange, Flag, MetadataKind, ModifyKind, RemoveKind, RenameMode},
};
use parking_lot::Mutex;
use tempfile::TempDir;

use crate::{
    FolderChangeReporter, FolderDepth, FolderWatchEvent, FolderWatchEvents,
    followed_folder::FollowedFolder,
    system_watcher::{FolderChanges, start_watcher},
};

/// How long a test waits for the operating system before it fails. A working watcher never makes a test wait this long.
const PATIENCE: Duration = Duration::from_secs(20);

/// The name of the file whose change holds up the thread of a [`HeldUpFolder`].
const FIRST_FILE: &str = "first.txt";

/// What handles the events of a watcher for one followed folder, and what comes out of it.
struct HandledFolder {
    /// What handles the events.
    changes: FolderChanges,
    /// What is reported.
    events: FolderWatchEvents,
}

impl HandledFolder {
    /// Follows the folder `path`, whose real path is `real_path`, with its subfolders.
    fn new(path: &Path, real_path: &Path) -> Self {
        let (reporter, events) = FolderChangeReporter::new(10_000);
        let followed = FollowedFolder { path: path.to_owned(), real_path: real_path.to_owned(), depth: FolderDepth::WithSubfolders };
        let is_in_use = Arc::new(AtomicBool::new(true));
        Self { changes: FolderChanges { real_path: real_path.to_owned(), is_in_use, folders: Arc::new(Mutex::new(vec![followed])), reporter }, events }
    }
}

/// Returns what `events` holds now, without waiting.
fn waiting_event(events: &mut FolderWatchEvents) -> Option<FolderWatchEvent> {
    match pin!(events.next()).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(event) => event,
        Poll::Pending => None,
    }
}

/// Passes events on to [`FolderChanges`], but holds up the thread of the watcher at [`FIRST_FILE`] until the test lets it go on, as a busy computer does.
struct HeldUpChanges {
    /// What handles the events.
    changes: FolderChanges,
    /// Tells the test that the thread is held up.
    arrival: Sender<()>,
    /// Tells the test that an event was handled.
    progress: Sender<()>,
    /// Disconnected once the thread may go on.
    hold: Receiver<()>,
}

impl EventHandler for HeldUpChanges {
    fn handle_event(&mut self, result: notify::Result<Event>) {
        if result.as_ref().is_ok_and(|event| event.paths.iter().any(|path| path.ends_with(FIRST_FILE))) {
            let _is_test_waiting = self.arrival.send(());
            let _is_held_up = self.hold.recv();
        }
        self.changes.handle_event(result);
        let _is_test_still_waiting = self.progress.send(());
    }
}

/// A folder that the operating system watches, with a watcher whose thread can be held up.
struct HeldUpFolder {
    /// The folder.
    folder: TempDir,
    /// The watcher.
    _watcher: RecommendedWatcher,
    /// What is reported about the folder.
    events: FolderWatchEvents,
    /// Gets a message when the thread is held up.
    arrival: Receiver<()>,
    /// Gets a message when an event was handled.
    progress: Receiver<()>,
    /// Lets the thread go on when it is dropped.
    hold: Option<Sender<()>>,
}

impl HeldUpFolder {
    /// Watches a new folder.
    ///
    /// # Errors
    ///
    /// Returns why the folder could not be created or watched.
    fn new() -> Result<Self, Box<dyn Error>> {
        let folder = TempDir::new()?;
        let real_path = folder.path().canonicalize()?;
        let HandledFolder { changes, events } = HandledFolder::new(folder.path(), &real_path);
        let (arrival_sender, arrival) = mpsc::channel();
        let (progress_sender, progress) = mpsc::channel();
        let (hold_sender, hold) = mpsc::channel();
        let watcher =
            start_watcher(HeldUpChanges { changes, arrival: arrival_sender, progress: progress_sender, hold }, &real_path, FolderDepth::WithSubfolders)?;
        Ok(Self { folder, _watcher: watcher, events, arrival, progress, hold: Some(hold_sender) })
    }

    /// Lets the thread go on and returns what is reported until `path` is, or `None` when changes were lost.
    ///
    /// # Errors
    ///
    /// Returns an error when neither is reported.
    fn reported_until(&mut self, path: &Path) -> Result<Option<BTreeSet<PathBuf>>, Box<dyn Error>> {
        self.hold = None;
        let mut reported = BTreeSet::new();
        while !reported.contains(path) {
            self.progress.recv_timeout(PATIENCE)?;
            match waiting_event(&mut self.events) {
                Some(FolderWatchEvent::Changed { paths }) => reported.extend(paths),
                Some(FolderWatchEvent::ChangesLost) => return Ok(None),
                None => {}
            }
        }
        Ok(Some(reported))
    }
}

#[test]
fn handle_event_when_given_each_kind_of_event_should_report_where_to_look_or_nothing() {
    // Arrange
    let look_at = |path: &str| Some(FolderWatchEvent::Changed { paths: vec![PathBuf::from(path)] });
    let cases = [
        ("created", EventKind::Create(CreateKind::File), "real/new.txt", look_at("given/new.txt"), true),
        ("changed", EventKind::Modify(ModifyKind::Data(DataChange::Any)), "real/inner/file.txt", look_at("given/inner/file.txt"), true),
        ("closed after writing", EventKind::Access(AccessKind::Close(AccessMode::Write)), "real/file.txt", look_at("given/file.txt"), true),
        ("a save that is not finished", EventKind::Create(CreateKind::File), "real/.rustide-save-0123456789abcdef.tmp", None, true),
        ("next to the folder", EventKind::Create(CreateKind::File), "real-too/file.txt", None, true),
        ("the folder itself changed", EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)), "real", None, true),
        ("the folder appeared", EventKind::Modify(ModifyKind::Name(RenameMode::To)), "real", None, true),
        ("the folder was deleted", EventKind::Remove(RemoveKind::Folder), "real", look_at("given"), false),
        ("the folder was renamed", EventKind::Modify(ModifyKind::Name(RenameMode::From)), "real", look_at("given"), false),
        ("a folder inside was deleted", EventKind::Remove(RemoveKind::Folder), "real/inner", look_at("given/inner"), true),
        ("changes were lost", EventKind::Other, "real", Some(FolderWatchEvent::ChangesLost), true),
    ];

    for (case, kind, path, expected, should_be_followed) in cases {
        let mut handled = HandledFolder::new(Path::new("given"), Path::new("real"));
        let event = Event::new(kind).add_path(PathBuf::from(path));
        let flagged_event = if kind == EventKind::Other { event.set_flag(Flag::Rescan) } else { event };

        // Act
        handled.changes.handle_event(Ok(flagged_event));

        // Assert
        assert_eq!(waiting_event(&mut handled.events), expected, "case: {case}");
        assert_eq!(!handled.changes.folders.lock().is_empty(), should_be_followed, "case: {case}");
    }
}

#[test]
fn handle_event_when_the_system_reports_an_error_should_say_that_changes_were_lost() {
    // Arrange
    let cases = [("a subfolder cannot be watched", "real/inner", true), ("the folder cannot be watched any more", "real", false)];

    for (case, path, should_be_followed) in cases {
        let mut handled = HandledFolder::new(Path::new("given"), Path::new("real"));

        // Act
        handled.changes.handle_event(Err(notify::Error::new(ErrorKind::MaxFilesWatch).add_path(PathBuf::from(path))));

        // Assert
        assert_eq!(waiting_event(&mut handled.events), Some(FolderWatchEvent::ChangesLost), "case: {case}");
        assert_eq!(!handled.changes.folders.lock().is_empty(), should_be_followed, "case: {case}");
    }
}

#[test]
fn handle_event_when_the_watcher_is_no_longer_in_use_should_report_nothing() {
    // Arrange
    let mut handled = HandledFolder::new(Path::new("given"), Path::new("real"));
    handled.changes.is_in_use.store(false, Ordering::Relaxed);

    // Act
    handled.changes.handle_event(Ok(Event::new(EventKind::Remove(RemoveKind::Folder)).add_path(PathBuf::from("real"))));

    // Assert
    assert_eq!(waiting_event(&mut handled.events), None);
    assert_eq!(handled.changes.folders.lock().len(), 1, "a folder that was followed again since then is still followed");
}

/// Covers OUTSIDE-003 and GITBASE-017 for changes that the operating system itself loses: each change is reported, or it is said that some were lost. Every
/// folder is looked at alone, so that the loss in one does not hide a silent one in another.
#[test]
fn start_watcher_when_its_thread_is_held_up_during_many_changes_should_report_each_or_say_that_some_were_lost() {
    // Arrange
    let mut folders = [(); 3].map(|()| HeldUpFolder::new().expect("the folder can be watched"));
    for held_up in &folders {
        fs::write(held_up.folder.path().join(FIRST_FILE), "first").expect("the folder is there");
        held_up.arrival.recv_timeout(PATIENCE).expect("the first change arrives");
    }
    let names: Vec<String> = (0..500).map(|number| format!("{}{number}.txt", "a long name ".repeat(9))).collect();

    // Act
    for (held_up, name) in folders.iter().flat_map(|held_up| names.iter().map(move |name| (held_up, name))) {
        fs::write(held_up.folder.path().join(name), "text").expect("the folder is there");
    }

    // Assert
    for (index, held_up) in folders.iter_mut().enumerate() {
        let last = held_up.folder.path().join("last.txt");
        held_up.hold = None;
        fs::write(&last, "last").expect("the folder is there");
        let reported = held_up.reported_until(&last).expect("the last change or a loss is reported");
        let missing = reported.map_or(0, |paths| names.iter().filter(|name| !paths.contains(&held_up.folder.path().join(name))).count());
        assert_eq!(missing, 0, "folder {index}: changes were lost without a word");
    }
}

/// Covers SETOOL-028: a folder that only something in it has changed is not reported as if it had just come, while a changed file, a new folder and a folder
/// with another name are.
#[test]
fn handle_event_when_a_folder_was_only_touched_should_report_nothing_of_it() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let (inner, file) = (folder.path().join("Inner"), folder.path().join("notes.txt"));
    fs::create_dir_all(&inner).and_then(|()| fs::write(&file, "")).expect("the folder and the file can be made");
    let cases = [
        (EventKind::Modify(ModifyKind::Any), &inner, false),
        (EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)), &inner, false),
        (EventKind::Modify(ModifyKind::Any), &file, true),
        (EventKind::Create(CreateKind::Any), &inner, true),
        (EventKind::Modify(ModifyKind::Name(RenameMode::To)), &inner, true),
    ];

    for (kind, path, is_expected) in cases {
        let mut handled = HandledFolder::new(folder.path(), folder.path());

        // Act
        handled.changes.handle_event(Ok(Event::new(kind).add_path(path.clone())));

        // Assert
        let expected = is_expected.then(|| FolderWatchEvent::Changed { paths: vec![path.clone()] });
        assert_eq!(waiting_event(&mut handled.events), expected, "case: {kind:?} at {}", path.display());
    }
}
