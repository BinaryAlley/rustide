//! The [`PackagePictures`] type.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use gpui::Task;
use rustide_host_protocol::{PackageIconFormat, PackageIdentity};

/// How many pictures that are not in view are kept for when the list scrolls back.
const MOST_KEPT: usize = 300;

/// The picture of a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picture {
    /// What it is by its contents.
    pub(crate) format: PackageIconFormat,
    /// The file.
    pub(crate) bytes: Arc<[u8]>,
}

/// A picture that a row in view needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WantedPicture {
    /// The package.
    pub(crate) package: PackageIdentity,
    /// The source that has it, or `None` when the package is on this computer.
    pub(crate) source: Option<String>,
}

impl WantedPicture {
    /// Returns what identifies the picture: the name in lowercase, and the version.
    pub(crate) fn key(&self) -> (String, String) {
        picture_key(&self.package.name, &self.package.version)
    }
}

/// How far a picture is.
#[derive(Debug)]
enum PictureState {
    /// It is loaded; dropping the task cancels that.
    Loading(#[expect(dead_code, reason = "the task is held only so that dropping it cancels the request")] Task<()>),
    /// It was asked for. A package without a picture has none (NUGET-010).
    Known(Option<Picture>),
}

/// The pictures of the rows in view and some others (NUGET-052).
#[derive(Debug, Default)]
pub(crate) struct PackagePictures {
    /// The pictures by name in lowercase and version.
    states: HashMap<(String, String), PictureState>,
}

impl PackagePictures {
    /// Cancels the loading of what is not among `wanted`, forgets what is too much, and returns those of `wanted` that have to be loaded.
    pub(crate) fn keep(&mut self, wanted: &[WantedPicture]) -> Vec<WantedPicture> {
        let needed: HashSet<_> = wanted.iter().map(WantedPicture::key).collect();
        let is_full = self.states.len() > MOST_KEPT;
        self.states.retain(|key, state| needed.contains(key) || (!is_full && matches!(state, PictureState::Known(_))));
        wanted.iter().filter(|picture| !self.states.contains_key(&picture.key())).cloned().collect()
    }

    /// Notes that `task` loads the picture `key`.
    pub(crate) fn load(&mut self, key: (String, String), task: Task<()>) {
        self.states.insert(key, PictureState::Loading(task));
    }

    /// Takes what was loaded for `key`: the picture, or that there is none.
    pub(crate) fn take(&mut self, key: (String, String), picture: Option<Picture>) {
        self.states.insert(key, PictureState::Known(picture));
    }

    /// Returns the picture of the package `name` in `version`, if it is there.
    pub(crate) fn get(&self, name: &str, version: &str) -> Option<&Picture> {
        match self.states.get(&picture_key(name, version))? {
            PictureState::Known(picture) => picture.as_ref(),
            PictureState::Loading(_) => None,
        }
    }

    /// Forgets everything, so that it is loaded again.
    pub(crate) fn clear(&mut self) {
        self.states.clear();
    }
}

/// Returns what identifies the picture of the package `name` in `version`.
fn picture_key(name: &str, version: &str) -> (String, String) {
    (name.to_lowercase(), version.to_owned())
}
