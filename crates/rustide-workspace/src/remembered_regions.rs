//! The [`RememberedRegions`] type.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_editor::{DEEPEST_REGION_PLACE, RegionName, RegionPlace};
use rustide_platform::{PathMap, is_same_path, path_after_rename};
use serde_json::{Map, Value, json};

use crate::{
    SolutionStateError, SolutionStateFolder,
    remembered_document::{full_path, path_inside},
    remembered_list::{read_list_at_most, write_list},
};

/// The name of the file in the solution's state folder.
const FILE_NAME: &str = "regions.json";

/// The kind that the file has to be of, and the field with the list.
const KIND: (&str, &str) = ("regions", "files");

/// How long the content of the file can be, in bytes (SOLSTATE-019).
const LENGTH_LIMIT: usize = 8 * 1_048_576;

/// How much of [`LENGTH_LIMIT`] is left for what stands around the list, in bytes.
const LENGTH_AROUND_LIST: usize = 1_024;

/// The most files whose blocks are remembered (SOLSTATE-019).
pub const MOST_FILES_WITH_REGIONS: usize = 2_000;

/// The most `#region` blocks of a file that are remembered as expanded, and as collapsed (SOLSTATE-019).
pub const MOST_REGIONS_IN_FILE: usize = 10_000;

/// The field with the path: relative to the solution's folder and with `/` for a file inside it, and the full one otherwise.
const PATH: &str = "path";
/// The field with the blocks that the user has expanded, which can be missing.
const EXPANDED: &str = "expanded";
/// The field with the blocks that the user has collapsed, which can be missing.
const COLLAPSED: &str = "collapsed";

/// What the user has made of a `#region` block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionChoice {
    /// The user has expanded it.
    Expanded,
    /// The user has collapsed it.
    Collapsed,
}

/// The `#region` blocks of a file that do not start as the setting has it, because the user has expanded or collapsed them (EDITOR-151).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RegionsOfFile {
    /// Those that the user has expanded while blocks started collapsed.
    expanded: BTreeSet<RegionPlace>,
    /// Those that the user has collapsed while blocks started expanded.
    collapsed: BTreeSet<RegionPlace>,
}

impl RegionsOfFile {
    /// Returns whether the user has made `choice` of the block at `place`.
    pub fn has(&self, place: &RegionPlace, choice: RegionChoice) -> bool {
        match choice {
            RegionChoice::Expanded => self.expanded.contains(place),
            RegionChoice::Collapsed => self.collapsed.contains(place),
        }
    }

    /// Remembers that the user has made `choice` of the block at `place`, unless there are too many. Returns whether that is new.
    pub fn insert(&mut self, place: RegionPlace, choice: RegionChoice) -> bool {
        let chosen = self.chosen_mut(choice);
        chosen.len() < MOST_REGIONS_IN_FILE && chosen.insert(place)
    }

    /// Forgets that the user has made `choice` of the block at `place`. Returns whether that was remembered.
    pub fn remove(&mut self, place: &RegionPlace, choice: RegionChoice) -> bool {
        self.chosen_mut(choice).remove(place)
    }

    /// Returns whether nothing is remembered.
    pub fn is_empty(&self) -> bool {
        self.expanded.is_empty() && self.collapsed.is_empty()
    }

    /// Returns the blocks of which the user has made `choice`.
    const fn chosen_mut(&mut self, choice: RegionChoice) -> &mut BTreeSet<RegionPlace> {
        match choice {
            RegionChoice::Expanded => &mut self.expanded,
            RegionChoice::Collapsed => &mut self.collapsed,
        }
    }
}

/// Which `#region` blocks the user has expanded or collapsed in which files, as `regions.json` in the state folder of a solution keeps them (SOLSTATE-019).
///
/// A copy shares everything with the original until one of them changes. Reading and writing block, so they run on a background thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RememberedRegions {
    /// The files, each with its full path, that changed last first. No path is there twice, and none without blocks.
    files: Vec<(PathBuf, Arc<RegionsOfFile>)>,
}

impl RememberedRegions {
    /// Reads what is remembered in `folder`, or returns `None` when nothing is, or nothing that makes sense. What makes no sense in the list and what is beyond
    /// the limits is left out, and so is a second entry of a file.
    pub fn read(folder: &SolutionStateFolder) -> Option<Self> {
        let limit = u64::try_from(LENGTH_LIMIT).unwrap_or(u64::MAX);
        let mut read = Self::default();
        let mut known = PathMap::default();
        for (path, regions) in read_list_at_most(folder, FILE_NAME, KIND, limit)?.iter().filter_map(|value| file_from_json(value, folder.solution_folder())) {
            if read.files.len() == MOST_FILES_WITH_REGIONS {
                break;
            }
            if !regions.is_empty() && known.insert(&path, ()).is_none() {
                read.files.push((path, Arc::new(regions)));
            }
        }
        Some(read)
    }

    /// Remembers this in `folder`, in place of what was remembered. Without any file with blocks `regions.json` goes, and nothing is created (SOLSTATE-004). A
    /// file whose path is no text is left out, and so are those that make it too long, the ones that changed the longest ago first.
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::Unwritable`] when the folder says so.
    pub fn write(&self, folder: &SolutionStateFolder) -> Result<(), SolutionStateError> {
        let mut room = LENGTH_LIMIT.saturating_sub(LENGTH_AROUND_LIST);
        let written = self.files.iter().filter_map(|(path, regions)| {
            let value = file_to_json(path, regions, folder.solution_folder())?;
            room = room.checked_sub(value.to_string().len().saturating_add(1))?;
            Some(value)
        });
        write_list(folder, FILE_NAME, KIND, written.collect())
    }

    /// Returns what is remembered of the file at `path`, or `None` when nothing is.
    pub fn of_file(&self, path: &Path) -> Option<&Arc<RegionsOfFile>> {
        self.files.iter().find(|(known, _)| is_same_path(known, path)).map(|(_, regions)| regions)
    }

    /// Lets `change` change what is remembered of the file at `path`, and returns what it returns: whether it has changed anything. When there are too many
    /// files then, the one goes that changed the longest ago.
    pub fn change(&mut self, path: &Path, change: impl FnOnce(&mut RegionsOfFile) -> bool) -> bool {
        let position = self.files.iter().position(|(known, _)| is_same_path(known, path));
        let mut regions = position.and_then(|index| self.files.get(index)).map(|(_, regions)| Arc::clone(regions)).unwrap_or_default();
        if !change(Arc::make_mut(&mut regions)) {
            return false;
        }
        if let Some(index) = position {
            self.files.remove(index);
        }
        if !regions.is_empty() {
            self.files.insert(0, (path.to_path_buf(), regions));
            self.files.truncate(MOST_FILES_WITH_REGIONS);
        }
        true
    }

    /// Takes over that the file or folder at `old` is called `new` now. Returns whether that concerns a file here.
    pub fn follow_rename(&mut self, old: &Path, new: &Path) -> bool {
        let mut moved: Vec<(PathBuf, Arc<RegionsOfFile>)> = Vec::new();
        self.files.retain(|(path, regions)| {
            let renamed = path_after_rename(path, old, new);
            let is_kept = renamed.is_none();
            moved.extend(renamed.map(|renamed| (renamed, Arc::clone(regions))));
            is_kept
        });
        // What was remembered of a file that was at the new path is about another file.
        self.files.retain(|(path, _)| !moved.iter().any(|(renamed, _)| is_same_path(path, renamed)));
        let has_moved = !moved.is_empty();
        self.files.splice(..0, moved);
        has_moved
    }

    /// Adds the files of `older` behind these, except those that are here already, as far as there is room.
    pub fn add_older(&mut self, older: Self) {
        let new: Vec<_> = older.files.into_iter().filter(|(path, _)| self.of_file(path).is_none()).collect();
        self.files.extend(new);
        self.files.truncate(MOST_FILES_WITH_REGIONS);
    }

    /// Returns whether nothing is remembered.
    pub const fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// Returns `regions` of the file at `path` as they are remembered for the solution in `solution_folder`, or `None` when the path is no text.
fn file_to_json(path: &Path, regions: &RegionsOfFile, solution_folder: &Path) -> Option<Value> {
    let written = path_inside(path, solution_folder).or_else(|| path.to_str().map(str::to_owned))?;
    let mut fields = Map::new();
    fields.insert(PATH.to_owned(), json!(written));
    for (field, chosen) in [(EXPANDED, &regions.expanded), (COLLAPSED, &regions.collapsed)] {
        if !chosen.is_empty() {
            fields.insert(field.to_owned(), chosen.iter().map(place_to_json).collect());
        }
    }
    Some(Value::Object(fields))
}

/// Returns the path and the blocks that `value` holds for the solution in `solution_folder`, or `None` when the path makes no sense.
fn file_from_json(value: &Value, solution_folder: &Path) -> Option<(PathBuf, RegionsOfFile)> {
    let path = full_path(value.get(PATH)?.as_str()?, solution_folder)?;
    let chosen = |field: &str| {
        let listed = value.get(field).and_then(Value::as_array).into_iter().flatten();
        listed.take(MOST_REGIONS_IN_FILE).filter_map(place_from_json).collect()
    };
    Some((path, RegionsOfFile { expanded: chosen(EXPANDED), collapsed: chosen(COLLAPSED) }))
}

/// Returns `place` as it is remembered: a pair of name and number for the block and each one around it, the outermost first.
fn place_to_json(place: &RegionPlace) -> Value {
    place.names().iter().map(|name| json!([name.name(), name.number()])).collect()
}

/// Returns the place that `value` holds, or `None` when it makes no sense.
fn place_from_json(value: &Value) -> Option<RegionPlace> {
    let names = value.as_array()?.iter().take(DEEPEST_REGION_PLACE.saturating_add(1)).map(|pair| {
        let [name, number] = pair.as_array()?.as_slice() else { return None };
        let number = u32::try_from(number.as_u64()?).ok().filter(|number| *number > 0)?;
        Some(RegionName::new(name.as_str()?, number))
    });
    RegionPlace::try_new(names.collect::<Option<Vec<_>>>()?)
}
