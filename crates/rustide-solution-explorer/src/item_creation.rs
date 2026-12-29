//! The [`ItemCreation`] type.

use std::{
    cell::OnceCell,
    collections::{HashMap, VecDeque},
    fs, iter,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use rustide_platform::PathSet;
use rustide_text::EncodingDetection;
use rustide_user_interface::{FileAccess, WorkInProgress};
use rustide_workspace::{FileOperationError, NewItem};

/// How long items are made before the user interface hears how far it is.
const TURN: Duration = Duration::from_millis(50);

/// The name of a new folder before its number (FILEOP-030).
const FIRST_FOLDER_NAME: &str = "NewFolder";

/// What is to be made.
#[derive(Debug)]
pub(crate) enum WantedItems {
    /// These items, each with the contents that its file gets.
    Named(Vec<(NewItem, String)>),
    /// One folder with the lowest number that is free.
    FirstFreeFolder,
}

impl WantedItems {
    /// Returns the items that were named.
    pub(crate) fn named(&self) -> impl Iterator<Item = &NewItem> {
        let named = match self {
            Self::Named(items) => items.as_slice(),
            Self::FirstFreeFolder => &[],
        };
        named.iter().map(|(item, _)| item)
    }

    /// Returns how many items there are.
    pub(crate) const fn count(&self) -> usize {
        match self {
            Self::Named(items) => items.len(),
            Self::FirstFreeFolder => 1,
        }
    }
}

/// The making of new items on the disk, away from the user interface thread and in turns, so that it can be followed and stopped between two items
/// (FILEOP-004).
#[derive(Debug)]
pub(crate) struct ItemCreation {
    /// The folder the items are made in.
    root: PathBuf,
    /// What is still to be made.
    waiting: VecDeque<(NewItem, String)>,
    /// Whether a folder with a free number is still to be made.
    wants_first_free_folder: bool,
    /// Whether nobody gave the folder that is made a name, so that it gets the first one that is free.
    has_first_free_name: bool,
    /// How many of the waiting items were looked at. All of them are, before the first one is made.
    checked_count: usize,
    /// The folders that items were looked for in, and whether each is there, so that the disk is asked once about a folder that many items go into.
    looked_in: HashMap<PathBuf, bool>,
    /// How the encoding of files is found, as the new ones will be read (ENCODING-023).
    detection: EncodingDetection,
    /// Which files the one may make on whose behalf this happens.
    access: FileAccess,
    /// The same once it was found out where its folders lead, which is done once for all items.
    followed_access: OnceCell<FileAccess>,
    /// Set when the user stops the operation.
    stop: Arc<AtomicBool>,
    /// Knows when a turn is under way, so that the way out of Rustide can wait for the item that is being made.
    under_way: WorkInProgress,
    /// The items that are there now, in their order.
    made: Vec<NewItem>,
    /// Every folder that was made.
    made_folders: PathSet,
}

/// How the making of items ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CreationEnd {
    /// Everything was made.
    Succeeded,
    /// The user stopped it. What was made until then stays.
    Stopped,
    /// An item could not be made, so none after it was either. What was made until then stays.
    Failed(CreationFailure),
}

/// Why an item could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CreationFailure {
    /// The name of the file or folder.
    pub(crate) item: String,
    /// The reason, as a part of the message.
    pub(crate) reason: String,
    /// The sentence for the status bar.
    pub(crate) message: String,
}

impl From<FileOperationError> for CreationFailure {
    fn from(error: FileOperationError) -> Self {
        tracing::info!(?error, "a file or folder could not be made");
        Self { item: error.item_name(), reason: error.reason(), message: error.to_string() }
    }
}

impl ItemCreation {
    /// Creates what makes `wanted` in the folder `root`, as far as `access` lets it, until `stop` is set. Nothing is made yet. Each turn is under way in
    /// `under_way`.
    pub(crate) fn new(root: PathBuf, wanted: WantedItems, access: FileAccess, stop: Arc<AtomicBool>, under_way: WorkInProgress) -> Self {
        let wants_first_free_folder = matches!(wanted, WantedItems::FirstFreeFolder);
        let waiting = match wanted {
            WantedItems::Named(items) => items.into(),
            WantedItems::FirstFreeFolder => VecDeque::new(),
        };
        Self {
            root,
            waiting,
            wants_first_free_folder,
            has_first_free_name: wants_first_free_folder,
            checked_count: 0,
            looked_in: HashMap::new(),
            detection: EncodingDetection::default(),
            access,
            followed_access: OnceCell::new(),
            stop,
            under_way,
            made: Vec::new(),
            made_folders: PathSet::default(),
        }
    }

    /// Returns the creation with `detection` in the place of the default one.
    pub(crate) fn with_detection(self, detection: EncodingDetection) -> Self {
        Self { detection, ..self }
    }

    /// Returns the folder the items are made in.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Returns whether nobody gave the folder that is made a name (FILEOP-030).
    pub(crate) const fn has_first_free_name(&self) -> bool {
        self.has_first_free_name
    }

    /// Returns the items that are there now, in their order.
    pub(crate) fn made(&self) -> &[NewItem] {
        &self.made
    }

    /// Goes on for a moment and returns how it ended, if it did. It waits for the disk, so it runs in the background.
    ///
    /// First it looks whether one of the names is taken, or leads where nothing may be made, and then makes nothing at all (FILEOP-023). A name that
    /// is taken after that ends it where it is, because making an item never replaces anything (FILEOP-003).
    pub(crate) fn advance(&mut self) -> Option<CreationEnd> {
        // It begins before the first look at `stop`: whoever sets that and then waits misses nothing.
        let _under_way = self.under_way.begin();
        let started = Instant::now();
        while started.elapsed() < TURN {
            if !self.wants_first_free_folder && self.waiting.is_empty() {
                return Some(CreationEnd::Succeeded);
            }
            if self.stop.load(Ordering::Relaxed) {
                return Some(CreationEnd::Stopped);
            }
            let result = if self.made.is_empty() && self.checked_count < self.waiting.len() {
                self.check_next_name()
            } else {
                match self.waiting.pop_front() {
                    Some((item, contents)) => self.make(item, &contents),
                    None => self.make_first_free_folder(),
                }
            };
            if let Err(failure) = result {
                return Some(CreationEnd::Failed(failure));
            }
        }
        None
    }

    /// Looks at the next of the names, before the first item is made.
    fn check_next_name(&mut self) -> Result<(), CreationFailure> {
        let Some((item, _)) = self.waiting.get(self.checked_count) else { return Ok(()) };
        self.checked_count += 1;
        let folder = item.path_in(&self.root).parent().map_or_default(Path::to_path_buf);
        let is_there = if let Some(&is_there) = self.looked_in.get(&folder) {
            is_there
        } else {
            // Where the folder leads says it for everything in it, and each item is checked once more when it is made.
            self.check_access(item)?;
            let is_there = folder.exists();
            self.looked_in.insert(folder, is_there);
            is_there
        };
        let taken = if is_there { first_taken(&self.root, iter::once(item)) } else { None };
        taken.map_or(Ok(()), |error| Err(error.into()))
    }

    /// Checks whether `item` may be made where its path leads now (FILEOP-212, GITBASE-098).
    fn check_access(&self, item: &NewItem) -> Result<(), CreationFailure> {
        if self.access.is_unrestricted() {
            return Ok(());
        }
        let refused = |message: String| CreationFailure { item: item.name().to_owned(), reason: message.clone(), message };
        let path = item.path_in(&self.root);
        let access = self.followed_access.get_or_init(|| self.access.with_followed_folders());
        access.follow_in_folders(&path).map(drop).map_err(refused)
    }

    /// Makes `item`, whose file gets `contents`. A folder that came with an earlier item is there already.
    fn make(&mut self, item: NewItem, contents: &str) -> Result<(), CreationFailure> {
        // A link can have changed since the names were checked.
        self.check_access(&item)?;
        if item.file_name().is_some() || !self.made_folders.contains(&item.path_in(&self.root)) {
            self.made_folders.extend(item.create_as(&self.root, contents, self.detection)?.folders);
        }
        self.made.push(item);
        Ok(())
    }

    /// Makes the folder with the lowest number that is free.
    fn make_first_free_folder(&mut self) -> Result<(), CreationFailure> {
        self.wants_first_free_folder = false;
        for number in 1..=usize::MAX {
            let Ok(item) = NewItem::folder(&format!("{FIRST_FOLDER_NAME}{number}")) else { break };
            if first_taken(&self.root, iter::once(&item)).is_none() {
                return self.make(item, "");
            }
        }
        Ok(())
    }
}

/// Returns the error for the first of `items` whose name something in `root` has already, if there is one.
pub(crate) fn first_taken<'item>(root: &Path, items: impl IntoIterator<Item = &'item NewItem>) -> Option<FileOperationError> {
    items.into_iter().map(|item| item.path_in(root)).find(|path| fs::symlink_metadata(path).is_ok()).map(|path| FileOperationError::AlreadyExists { path })
}

/// Returns the first of the names that `name_of` gives for 1, 2 and so on which nothing in `root` has.
pub(crate) fn first_free_name(root: &Path, name_of: impl Fn(usize) -> String) -> Option<String> {
    (1..=usize::MAX).map(name_of).find(|name| fs::symlink_metadata(root.join(name)).is_err())
}

#[cfg(test)]
#[path = "../tests/unit/item_creation.rs"]
mod tests;
