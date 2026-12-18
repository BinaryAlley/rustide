//! A temporary folder that a [`FolderWatch`] follows, and what the watch reports about it, for the tests of [`FolderWatch`].

use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    path::{Path, PathBuf},
    pin::pin,
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    task::{Context, Poll, Wake, Waker},
    thread::{self, Thread},
    time::Duration,
};

use rustide_platform::{FolderDepth, FolderWatch, FolderWatchEvent, FolderWatchEvents};
use tempfile::TempDir;

/// How long a test waits for a report before it fails. A working watch never makes a test wait this long.
const PATIENCE: Duration = Duration::from_secs(20);

/// Wakes the thread that waits for a future.
struct ThreadWaker(Thread);

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Runs `future` on this thread until it is done.
pub(crate) fn block_on<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
    loop {
        match future.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Ready(value) => return value,
            Poll::Pending => thread::park(),
        }
    }
}

/// Returns the events of `events` as they come, read on another thread. The receiver is disconnected when there will be no more.
pub(crate) fn read_events(mut events: FolderWatchEvents) -> Receiver<FolderWatchEvent> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        while let Some(event) = block_on(events.next()) {
            if sender.send(event).is_err() {
                break;
            }
        }
    });
    receiver
}

/// A watch, its events, and a temporary folder for the files of one test.
pub(crate) struct WatchedFolders {
    /// The watch. It follows nothing at first.
    pub(crate) watch: FolderWatch,
    /// What the watch reports.
    events: Receiver<FolderWatchEvent>,
    /// The folder that holds everything the test creates.
    folder: TempDir,
}

impl WatchedFolders {
    /// Returns a watch that follows nothing yet, with a temporary folder that holds the folders `names` and nothing else.
    ///
    /// # Errors
    ///
    /// Returns why the folders could not be created or the watch could not start.
    pub(crate) fn new(names: &[&str]) -> Result<Self, Box<dyn Error>> {
        let folder = TempDir::new()?;
        for name in names {
            fs::create_dir_all(folder.path().join(name))?;
        }
        let (watch, events) = FolderWatch::start()?;
        Ok(Self { watch, events: read_events(events), folder })
    }

    /// Returns the path of `name`, whose parts are separated by slashes, in the temporary folder.
    pub(crate) fn path(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.folder.path().to_owned(), |path, part| path.join(part))
    }

    /// Follows the folder `name` as deep as `depth` says.
    ///
    /// # Errors
    ///
    /// Returns why the folder cannot be followed.
    pub(crate) fn watch(&mut self, name: &str, depth: FolderDepth) -> Result<(), Box<dyn Error>> {
        let folder = self.path(name);
        Ok(self.watch.watch(&folder, depth)?)
    }

    /// Writes `text` into the file `name`.
    ///
    /// # Errors
    ///
    /// Returns why it could not be written.
    pub(crate) fn write(&self, name: &str, text: &str) -> Result<(), Box<dyn Error>> {
        Ok(fs::write(self.path(name), text)?)
    }

    /// Waits until `path` was reported, and returns every path that was reported up to then.
    ///
    /// # Errors
    ///
    /// Returns what was reported instead when the path does not come or changes were lost.
    pub(crate) fn wait_for(&self, path: &Path) -> Result<BTreeSet<PathBuf>, String> {
        let mut reported = BTreeSet::new();
        while !reported.contains(path) {
            match self.events.recv_timeout(PATIENCE) {
                Ok(FolderWatchEvent::Changed { paths }) => reported.extend(paths),
                Ok(FolderWatchEvent::ChangesLost) => return Err("changes were lost".to_owned()),
                Err(error) => return Err(format!("{}: {error}; reported: {reported:?}", path.display())),
            }
        }
        Ok(reported)
    }

    /// Creates the file `marker`, which must be in a followed folder, and returns every path that was reported until it was.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be created, or what was reported instead.
    pub(crate) fn reported_until(&self, marker: &str) -> Result<BTreeSet<PathBuf>, Box<dyn Error>> {
        self.write(marker, "marker")?;
        Ok(self.wait_for(&self.path(marker))?)
    }
}
