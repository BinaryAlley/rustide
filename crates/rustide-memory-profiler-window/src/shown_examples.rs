//! The [`ShownExamples`] and [`ExampleRequest`] types.

use std::sync::Arc;

use rustide_heap_snapshot::{AnalysisProgress, ObjectNumber};
use rustide_user_interface::StatePart;
use rustide_workspace::{KeptHeap, MemoryQueryError, SimilarRetention};
use serde_json::{Value, json};

use crate::{background_work::BackgroundWork, numbers::to_place, profiled_session::sentence, shown_object::ShownObject};

/// What the names of the boxes in the two drawings begin with, the left one first.
pub(crate) const EXAMPLE_PREFIXES: [&str; 2] = ["first-", "second-"];

/// How many objects of each path the state has.
const PATH_ROWS: usize = 100;

/// The two shortest paths of a group of similar objects that differ most (MEMPROF-075). They are found in the background.
#[derive(Debug)]
pub(crate) struct ShownExamples {
    /// The number of the group.
    group: u32,
    /// What is known of them.
    finding: Finding,
}

/// What is known of the paths.
#[derive(Debug)]
enum Finding {
    /// They are being looked for.
    Working(#[expect(dead_code, reason = "it is only held, and cancels the search when it is dropped")] BackgroundWork),
    /// They were found.
    Found(Vec<ShownObject>),
    /// They could not be found, for this reason.
    Failed(String),
}

/// A search for the background.
#[derive(Debug)]
pub(crate) struct ExampleRequest {
    /// The heap.
    pub(crate) heap: KeptHeap,
    /// The groups.
    pub(crate) retention: SimilarRetention,
    /// The number of the group.
    pub(crate) group: u32,
    /// The way to cancel it.
    pub(crate) progress: Arc<AnalysisProgress>,
}

impl ExampleRequest {
    /// Looks for the paths. This takes long.
    ///
    /// # Errors
    ///
    /// Returns a [`MemoryQueryError`] when that was canceled or there is too little memory.
    pub(crate) fn search(&self) -> Result<Vec<ShownObject>, MemoryQueryError> {
        let paths = self.retention.example_paths(to_place(self.group), &self.progress)?;
        let shown = |path: Vec<ObjectNumber>| Some(ShownObject::with_path(self.heap.clone(), *path.first()?, path));
        Ok(paths.into_iter().filter_map(shown).collect())
    }
}

impl ShownExamples {
    /// Creates the paths of the group with the number `group`, for which `work` looks.
    pub(crate) const fn new(group: u32, work: BackgroundWork) -> Self {
        Self { group, finding: Finding::Working(work) }
    }

    /// Returns the number of the group.
    pub(crate) const fn group(&self) -> u32 {
        self.group
    }

    /// Takes what the search has `found`.
    pub(crate) fn finish(&mut self, found: Result<Vec<ShownObject>, MemoryQueryError>) {
        self.finding = match found {
            Ok(paths) => Finding::Found(paths),
            Err(error) => Finding::Failed(sentence(&error)),
        };
    }

    /// Returns the object of each path, once they are found.
    pub(crate) fn paths(&self) -> &[ShownObject] {
        match &self.finding {
            Finding::Found(paths) => paths,
            Finding::Working(_) | Finding::Failed(_) => &[],
        }
    }

    /// Returns the path that the name `name` of a box or a stretch is of, with the name that it has there.
    pub(crate) fn find<'name>(&self, name: &'name str) -> Option<(&ShownObject, &'name str)> {
        let (place, rest) = split_name(name)?;
        Some((self.paths().get(place)?, rest))
    }

    /// Returns what [`Self::find`] does, to change it.
    pub(crate) fn find_mut<'name>(&mut self, name: &'name str) -> Option<(&mut ShownObject, &'name str)> {
        let (place, rest) = split_name(name)?;
        let Finding::Found(paths) = &mut self.finding else { return None };
        Some((paths.get_mut(place)?, rest))
    }

    /// Returns the text in place of the drawings.
    pub(crate) fn message(&self) -> Option<&str> {
        match &self.finding {
            Finding::Working(_) => Some("Rustide is looking for the paths of this group..."),
            Finding::Failed(reason) => Some(reason),
            Finding::Found(_) => None,
        }
    }

    /// Returns what a person sees of the paths (MEMPROF-141).
    pub(crate) fn state(&self) -> Value {
        let paths = self.paths().iter().zip(EXAMPLE_PREFIXES).map(|(path, prefix)| {
            let objects = path.rows_state(StatePart::new(Some(0), Some(PATH_ROWS)));
            json!({ "prefix": prefix, "object": path.state(), "objects": objects })
        });
        json!({
            "isWorking": matches!(self.finding, Finding::Working(_)),
            "message": self.message(),
            "paths": paths.collect::<Vec<_>>(),
        })
    }
}

/// Returns the place of the drawing that the name `name` of a box or a stretch is in, and the name that it has there.
fn split_name(name: &str) -> Option<(usize, &str)> {
    EXAMPLE_PREFIXES.iter().enumerate().find_map(|(place, prefix)| Some((place, name.strip_prefix(prefix)?)))
}
