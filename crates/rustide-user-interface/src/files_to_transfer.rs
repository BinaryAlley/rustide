//! The [`FilesToTransfer`], [`WantedTransfer`], [`TransferKind`] and [`InOwnFolder`] types.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use rustide_platform::{PathDestination, PathMap, PathSet, RecycleBin, path_after_rename};
use rustide_text::EncodingDetection;
use rustide_workspace::{ItemPlanError, LinkTransfer, SolutionSession, Transfer, TransferPlan};

use crate::{
    FileAccess, FileChangesError, FoundEntry, FoundItem, TransferError,
    file_transfer::FileTransfer,
    files_in_change::FileKey,
    items_to_delete::{key_of, unreadable},
};

/// The folders with what a build makes, which stay when the project beside them is copied (FILEOP-124).
const BUILD_OUTPUT_FOLDERS: [&str; 2] = ["bin", "obj"];

/// How many names are tried for a copy in the folder of its original.
const MOST_COPY_NAMES: usize = 10_000;

/// Whether a file or folder stays where it was too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferKind {
    /// It is copied.
    Copy,
    /// It is moved.
    Move,
}

/// What happens to a copy that would go into the folder of its original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InOwnFolder {
    /// It gets a name of its own (FILEOP-123).
    GetsNewName,
    /// There is none: the original becomes part of the project if it is not yet (FILEOP-035).
    BecomesPart,
}

/// What somebody wants to bring into a folder of a project.
#[derive(Debug, Clone)]
pub struct WantedTransfer {
    /// The file of the project.
    pub project: PathBuf,
    /// The folder.
    pub folder: PathBuf,
    /// The files and folders, each with whether it stays where it is too.
    pub items: Vec<(PathBuf, TransferKind)>,
    /// The files that the project only links to from then on, or shows elsewhere.
    pub links: Vec<LinkTransfer>,
    /// What happens to what is in the folder already and is copied.
    pub in_own_folder: InOwnFolder,
}

/// What is copied and moved, with what the disk has at each path. The question before shows this, and [`crate::transfer_items`] touches nothing that is not
/// the same any more.
#[derive(Debug, Clone)]
pub struct FilesToTransfer {
    /// What was wanted.
    pub(crate) wanted: WantedTransfer,
    /// The solution in which it was worked out.
    pub(crate) session: SolutionSession,
    /// What is done on the disk, one after the other.
    pub(crate) steps: Vec<TransferStep>,
    /// The folders from which everything moves away one by one, the inner ones first.
    pub(crate) emptied: Vec<PathBuf>,
    /// The chosen files and folders with their new paths.
    items: Vec<(PathBuf, PathBuf)>,
    /// What stays where it is, each with the reason.
    left: Vec<(PathBuf, TransferError)>,
    /// What tells everything that is concerned from other files.
    keys: Vec<FileKey>,
    /// What the project files say afterwards.
    plan: TransferPlan,
}

/// One step on the disk.
#[derive(Debug, Clone)]
pub(crate) enum TransferStep {
    /// A folder is made, unless it is there.
    MakeFolder(PathBuf),
    /// A folder moves as a whole to a path where nothing is.
    MoveFolder {
        /// What is in it, itself first.
        entries: Vec<FoundEntry>,
        /// The path that it gets.
        to: PathBuf,
    },
    /// A file is copied or moved.
    File(FileTransfer),
    /// A file is there already and only becomes part of the project.
    Include(PathBuf),
}

impl FilesToTransfer {
    /// Looks at everything that `wanted` brings into the solution of `session`, for somebody with `access`, at what is there already, whether `bin` takes that,
    /// and what the project files say then. Files that a project ties to one of the files come along (FILEOP-125). Links on the disk stay where they are. This
    /// reads the disk, so it belongs on a background thread. Setting `stop` ends it.
    ///
    /// # Errors
    ///
    /// The outer error says that something may not be used, which is asked before anything is told, what stands in the way, or that it was stopped. The inner
    /// one says why the project files cannot follow.
    pub fn look(
        (session, detection): (&SolutionSession, EncodingDetection),
        wanted: WantedTransfer,
        (access, bin): (&FileAccess, &RecycleBin),
        stop: &AtomicBool,
    ) -> Result<Result<Self, ItemPlanError>, FileChangesError> {
        let refused = |refusal| FileChangesError::Refused { refusal };
        let chosen = wanted.items.iter().map(|(path, _)| path).chain(wanted.links.iter().map(|link| &link.path));
        chosen.chain([&wanted.folder, &wanted.project]).try_for_each(|path| access.check_on_disk(path)).map_err(refused)?;
        let mut look =
            Look { access, bin, stop, folder: wanted.folder.clone(), real_folder: real_path(&wanted.folder), names: HashSet::new(), found: Found::default() };
        if !wanted.folder.is_dir() {
            look.found.steps.push(TransferStep::MakeFolder(wanted.folder.clone()));
        }
        look.take_all(session, &wanted)?;
        let Found { steps, mut emptied, items, left } = look.found;
        emptied.reverse();
        let transfer = transfer_of(&wanted, steps.iter());
        let plan = match TransferPlan::new(session, &transfer, detection) {
            Ok(plan) => plan,
            Err(error) => return Ok(Err(error)),
        };
        plan.project_files().iter().try_for_each(|change| access.check_on_disk(change.path())).map_err(refused)?;
        let kinds = wanted_kinds(&wanted, &items);
        let keys = items.iter().zip(&kinds).flat_map(|((from, to), kind)| [(*kind == TransferKind::Move).then_some(from), Some(to)]);
        let keys: HashSet<FileKey> = keys.flatten().map(|path| key_of(path)).collect();
        Ok(Ok(Self { wanted, session: session.clone(), steps, emptied, items, left, keys: keys.into_iter().collect(), plan }))
    }

    /// Returns the chosen files and folders that come, each with the path that it has and the one that it gets. Files that are tied to one of them come after
    /// it.
    pub fn items(&self) -> &[(PathBuf, PathBuf)] {
        &self.items
    }

    /// Returns what stays where it is, each with the reason.
    pub fn left(&self) -> &[(PathBuf, TransferError)] {
        &self.left
    }

    /// Returns what the project files say afterwards.
    pub const fn plan(&self) -> &TransferPlan {
        &self.plan
    }

    /// Returns the files that are there and would be replaced.
    pub fn replaced(&self) -> impl Iterator<Item = &FoundItem> {
        self.steps.iter().filter_map(TransferStep::replaced)
    }

    /// Returns the files that would be replaced, each after the path of the one that comes.
    pub fn replacements(&self) -> impl Iterator<Item = (&Path, &FoundItem)> {
        self.steps.iter().filter_map(|step| step.replaced().map(|replaced| (step.original(), replaced)))
    }

    /// Returns whether nothing has to be done.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty() && self.wanted.links.is_empty()
    }

    /// Returns every path that is read, written or removed, except those of the project files.
    pub fn paths(&self) -> Vec<PathBuf> {
        let links = self.wanted.links.iter().map(|link| link.path.clone());
        self.brought_paths().chain(links).collect()
    }

    /// Returns every path that something is copied or moved from or to. A link is none of them, since it does not let the build read its file
    /// (MCPOPTIONS-061).
    pub fn brought_paths(&self) -> impl Iterator<Item = PathBuf> {
        self.steps.iter().flat_map(TransferStep::paths)
    }

    /// Returns whether `other` replaces the same files by the same ones, with the same on the disk and the same recycle bins, so that an answer about these
    /// holds for it too.
    pub fn replaces_same(&self, other: &Self) -> bool {
        let mut others = other.steps.iter().filter_map(TransferStep::replacing);
        let has_same = self.steps.iter().filter_map(TransferStep::replacing).all(|(original, replaced)| {
            others.next().is_some_and(|(other_original, other_replaced)| original == other_original && replaced.is_same(other_replaced))
        });
        has_same && others.next().is_none()
    }

    /// Returns the same without the files that would replace others, so that these stay (FILEOP-122). They stay in the folders that they are in.
    ///
    /// # Errors
    ///
    /// Returns why the project files cannot follow.
    pub fn without_replacing(mut self, detection: EncodingDetection) -> Result<Self, ItemPlanError> {
        self.steps.retain(|step| step.replaced().is_none());
        let coming: PathSet = self.steps.iter().map(TransferStep::new_path).map(Path::to_path_buf).collect();
        self.items.retain(|(_, to)| coming.contains(to) || self.steps.iter().map(TransferStep::new_path).any(|path| path.starts_with(to)));
        self.plan = TransferPlan::new(&self.session, &transfer_of(&self.wanted, self.steps.iter()), detection)?;
        Ok(self)
    }

    /// Returns what tells everything that is concerned from other files.
    pub(crate) fn keys(&self) -> &[FileKey] {
        &self.keys
    }
}

impl TransferStep {
    /// Returns the file that is there and would be replaced.
    pub(crate) const fn replaced(&self) -> Option<&FoundItem> {
        match self {
            Self::File(file) => file.replaced.as_ref(),
            Self::MakeFolder(_) | Self::MoveFolder { .. } | Self::Include(_) => None,
        }
    }

    /// Returns the file that comes and the one that it would replace.
    fn replacing(&self) -> Option<(&FoundEntry, &FoundItem)> {
        if let Self::File(file) = self { file.replaced.as_ref().map(|replaced| (&file.from, replaced)) } else { None }
    }

    /// Returns the path that is new afterwards.
    pub(crate) fn new_path(&self) -> &Path {
        match self {
            Self::File(file) => &file.to,
            Self::MoveFolder { to: path, .. } | Self::MakeFolder(path) | Self::Include(path) => path,
        }
    }

    /// Returns the path that a message about the step names.
    pub(crate) fn original(&self) -> &Path {
        match self {
            Self::File(file) => file.from.path(),
            Self::MoveFolder { entries, to } => entries.first().map_or(to, FoundEntry::path),
            Self::MakeFolder(path) | Self::Include(path) => path,
        }
    }

    /// Returns every path that is concerned.
    fn paths(&self) -> Vec<PathBuf> {
        match self {
            Self::File(file) => vec![file.from.path().to_path_buf(), file.to.clone()],
            Self::MoveFolder { entries, to } => entries.iter().map(|entry| entry.path().to_path_buf()).chain([to.clone()]).collect(),
            Self::MakeFolder(path) | Self::Include(path) => vec![path.clone()],
        }
    }
}

/// Returns what `steps` mean for the projects, with the links of `wanted`.
pub(crate) fn transfer_of<'steps>(wanted: &WantedTransfer, steps: impl Iterator<Item = &'steps TransferStep>) -> Transfer {
    let mut transfer = Transfer {
        project: wanted.project.clone(),
        folder: wanted.folder.clone(),
        links: wanted.links.clone(),
        chosen: wanted.items.iter().map(|(path, _)| path.clone()).collect(),
        takes_in_left_out: wanted.in_own_folder == InOwnFolder::BecomesPart,
        ..Transfer::default()
    };
    for step in steps {
        match step {
            TransferStep::MakeFolder(_) => {}
            TransferStep::Include(path) => transfer.copied.push((path.clone(), path.clone())),
            TransferStep::File(file) => {
                let pair = (file.from.path().to_path_buf(), file.to.clone());
                match file.kind {
                    TransferKind::Copy => transfer.copied.push(pair),
                    TransferKind::Move => transfer.moved.push(pair),
                }
            }
            TransferStep::MoveFolder { entries, to } => {
                let Some(from) = entries.first().map(FoundEntry::path) else { continue };
                transfer.moved_items.push(from.to_path_buf());
                for entry in entries {
                    let Some(new) = path_after_rename(entry.path(), from, to) else { continue };
                    let list = if entry.is_folder() { &mut transfer.moved_folders } else { &mut transfer.moved };
                    list.push((entry.path().to_path_buf(), new));
                }
            }
        }
    }
    // A chosen folder that moves file by file holds no project that Rustide would have to know elsewhere, or else this refuses it.
    transfer.moved_items.extend(wanted.items.iter().filter(|(_, kind)| *kind == TransferKind::Move).map(|(path, _)| path.clone()));
    transfer
}

/// Returns the steps that bring what is in a folder, `entries` with itself first, to `to` one by one, and the folders that are empty then when it moves.
pub(crate) fn steps_one_by_one(entries: &[FoundEntry], to: &Path) -> (Vec<TransferStep>, Vec<PathBuf>) {
    let Some(from) = entries.first().map(FoundEntry::path) else { return (Vec::new(), Vec::new()) };
    let (mut steps, mut emptied) = (Vec::new(), Vec::new());
    for entry in entries {
        let Some(new) = path_after_rename(entry.path(), from, to) else { continue };
        if entry.is_folder() {
            emptied.push(entry.path().to_path_buf());
            steps.push(TransferStep::MakeFolder(new));
        } else if !entry.is_link() {
            steps.push(TransferStep::File(FileTransfer { from: entry.clone(), to: new, replaced: None, kind: TransferKind::Move }));
        }
    }
    emptied.reverse();
    (steps, emptied)
}

/// What looking at the disk has found so far.
#[derive(Default)]
struct Found {
    /// The steps.
    steps: Vec<TransferStep>,
    /// The folders that are empty afterwards, the outer ones first.
    emptied: Vec<PathBuf>,
    /// The chosen files and folders with their new paths.
    items: Vec<(PathBuf, PathBuf)>,
    /// What stays, with the reason.
    left: Vec<(PathBuf, TransferError)>,
}

/// A look at the disk.
struct Look<'look> {
    /// What whoever wants it may use.
    access: &'look FileAccess,
    /// Where replaced files go.
    bin: &'look RecycleBin,
    /// Whether nobody wants it any more.
    stop: &'look AtomicBool,
    /// The folder that everything comes into.
    folder: PathBuf,
    /// Where that leads.
    real_folder: PathBuf,
    /// The names that items have got there so far, in lower case.
    names: HashSet<String>,
    /// What was found.
    found: Found,
}

impl Look<'_> {
    /// Looks at every item of `wanted`.
    ///
    /// # Errors
    ///
    /// Returns what stands in the way.
    fn take_all(&mut self, session: &SolutionSession, wanted: &WantedTransfer) -> Result<(), FileChangesError> {
        let files: Vec<PathBuf> = wanted.items.iter().map(|(path, _)| path.clone()).collect();
        let chosen: PathSet = files.iter().cloned().collect();
        for ((path, kind), group) in wanted.items.iter().zip(session.with_tied_files(&files)) {
            let is_own = path.parent().map(real_path).is_some_and(|folder| folder == self.real_folder);
            if is_own && *kind == TransferKind::Move {
                // Cut and pasted into its own folder, nothing happens (FILEOP-123).
                continue;
            }
            if is_own && wanted.in_own_folder == InOwnFolder::BecomesPart {
                self.found.items.push((path.clone(), path.clone()));
                self.found.steps.push(TransferStep::Include(path.clone()));
                continue;
            }
            let new_stem = if is_own { Some(self.free_stem(path)?) } else { None };
            // What was chosen by itself comes once.
            for file in group.iter().enumerate().filter(|(place, tied)| *place == 0 || !chosen.contains(tied)).map(|(_, file)| file) {
                let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let name = new_stem.as_ref().map_or_else(|| name.clone(), |(old, new)| format!("{new}{}", name.get(old.len()..).unwrap_or_default()));
                self.take(file, *kind, &name)?;
            }
        }
        Ok(())
    }

    /// Looks at the file or folder at `path`, which gets the name `name`.
    ///
    /// # Errors
    ///
    /// Returns what stands in the way.
    fn take(&mut self, path: &Path, kind: TransferKind, name: &str) -> Result<(), FileChangesError> {
        let in_the_way = |reason: &str| FileChangesError::File { path: path.to_path_buf(), reason: reason.to_owned() };
        let entries = self.entries_at(path)?;
        let first = entries.first().ok_or_else(|| in_the_way("cannot be found"))?;
        if first.is_link() {
            self.found.left.push((path.to_path_buf(), TransferError::Link));
            return Ok(());
        }
        if first.is_folder() && path_after_rename(&self.real_folder, &real_path(path), path).is_some() {
            return Err(in_the_way("cannot be put into itself or a folder in it"));
        }
        if !self.names.insert(name.to_lowercase()) {
            return Err(in_the_way("has the same name as another one of the items"));
        }
        let to = self.folder.join(name);
        self.access.check_on_disk(&to).map_err(|refusal| FileChangesError::Refused { refusal })?;
        self.found.items.push((path.to_path_buf(), to.clone()));
        let is_free = fs::symlink_metadata(&to).is_err();
        if first.is_folder() && is_free && kind == TransferKind::Move {
            self.found.steps.push(TransferStep::MoveFolder { entries, to });
            return Ok(());
        }
        self.take_one_by_one(&entries, &to, kind)
    }

    /// Takes in that `entries`, a file or a folder with everything in it, come to `to` one by one. A folder that is there is merged with.
    ///
    /// # Errors
    ///
    /// Returns what stands in the way.
    fn take_one_by_one(&mut self, entries: &[FoundEntry], to: &Path, kind: TransferKind) -> Result<(), FileChangesError> {
        let Some(from) = entries.first().map(FoundEntry::path) else { return Ok(()) };
        let output = if kind == TransferKind::Copy { build_output(entries) } else { PathSet::default() };
        for entry in entries.iter().filter(|entry| !entry.path().ancestors().any(|above| output.contains(above))) {
            self.check_goes_on()?;
            let Some(new) = path_after_rename(entry.path(), from, to) else { continue };
            let there = fs::symlink_metadata(&new).ok();
            let in_the_way = |reason: &str| FileChangesError::File { path: new.clone(), reason: reason.to_owned() };
            if entry.is_link() {
                self.found.left.push((entry.path().to_path_buf(), TransferError::Link));
            } else if entry.is_folder() {
                if there.is_some_and(|metadata| !metadata.is_dir()) {
                    return Err(in_the_way("is there already and is no folder"));
                }
                self.found.steps.push(TransferStep::MakeFolder(new));
                if kind == TransferKind::Move {
                    self.found.emptied.push(entry.path().to_path_buf());
                }
            } else {
                if there.as_ref().is_some_and(fs::Metadata::is_dir) {
                    return Err(in_the_way("is there already and is a folder"));
                }
                self.access.check_on_disk(&new).map_err(|refusal| FileChangesError::Refused { refusal })?;
                let replaced = there.map(|_| FoundItem::of_replaced(&new, self.bin)).transpose()?;
                self.found.steps.push(TransferStep::File(FileTransfer { from: entry.clone(), to: new, replaced, kind }));
            }
        }
        Ok(())
    }

    /// Returns what is at `path`: itself first, then everything below it.
    ///
    /// # Errors
    ///
    /// Returns that something there may not be used or cannot be read, or that it was stopped.
    fn entries_at(&self, path: &Path) -> Result<Vec<FoundEntry>, FileChangesError> {
        let refused = |refusal| FileChangesError::Refused { refusal };
        self.access.check_on_disk(path).map_err(refused)?;
        let entries = FoundEntry::all_at(path, self.stop).map_err(|(place, error)| unreadable(&place, &error))?;
        self.check_goes_on()?;
        entries.iter().skip(1).try_for_each(|entry| self.access.check(entry.path(), None)).map_err(refused)?;
        Ok(entries)
    }

    /// Checks that somebody still wants it.
    ///
    /// # Errors
    ///
    /// Returns that it was stopped.
    fn check_goes_on(&self) -> Result<(), FileChangesError> {
        if self.stop.load(Ordering::Relaxed) { Err(FileChangesError::GivenUp) } else { Ok(()) }
    }

    /// Returns the name of the item at `path` up to its extension, and the one that a copy beside it gets instead (FILEOP-123).
    ///
    /// # Errors
    ///
    /// Returns that every such name is taken.
    fn free_stem(&self, path: &Path) -> Result<(String, String), FileChangesError> {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let stem = if path.is_dir() { name.clone() } else { path.file_stem().unwrap_or_default().to_string_lossy().into_owned() };
        let rest = name.get(stem.len()..).unwrap_or_default();
        let copy = |number: usize| if number == 1 { format!("{stem} - Copy") } else { format!("{stem} - Copy ({number})") };
        let is_free = |new: &String| {
            let new_name = format!("{new}{rest}");
            !self.names.contains(&new_name.to_lowercase()) && fs::symlink_metadata(self.folder.join(new_name)).is_err()
        };
        let taken = || FileChangesError::File { path: path.to_path_buf(), reason: "has too many copies here already".to_owned() };
        (1..=MOST_COPY_NAMES).map(copy).find(is_free).map(|new| (stem.clone(), new)).ok_or_else(taken)
    }
}

/// Returns the folders among `entries` with the build output of a project that lies beside them (FILEOP-124).
fn build_output(entries: &[FoundEntry]) -> PathSet {
    let is_project = |path: &Path| path.extension().is_some_and(|extension| extension.to_string_lossy().to_lowercase().ends_with("proj"));
    let projects = entries.iter().map(FoundEntry::path).filter(|path| is_project(path));
    projects.filter_map(Path::parent).flat_map(|folder| BUILD_OUTPUT_FOLDERS.map(|name| folder.join(name))).collect()
}

/// Returns for each of `items` whether it is copied or moved. A file that is tied to a chosen one goes with it.
fn wanted_kinds(wanted: &WantedTransfer, items: &[(PathBuf, PathBuf)]) -> Vec<TransferKind> {
    let mut kinds: PathMap<TransferKind> = PathMap::default();
    for (path, kind) in &wanted.items {
        kinds.insert(path, *kind);
    }
    let mut latest = TransferKind::Copy;
    let kind_of = |(from, _): &(PathBuf, PathBuf)| {
        latest = kinds.get(from).copied().unwrap_or(latest);
        latest
    };
    items.iter().map(kind_of).collect()
}

/// Returns where `path` leads, or itself when nobody can tell. This reads the disk.
fn real_path(path: &Path) -> PathBuf {
    PathDestination::of(path).path().unwrap_or(path).to_path_buf()
}
