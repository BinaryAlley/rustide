//! The [`AssetFolderSource`] type.

use std::{
    borrow::Cow,
    fs,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

use anyhow::Context as _;
use gpui::{AssetSource, SharedString};

/// Serves the application's assets, such as icons, from a folder on disk. gpui reads assets on a background thread.
#[derive(Debug, Clone)]
pub struct AssetFolderSource {
    /// The folder the asset paths are relative to.
    root: PathBuf,
}

impl AssetFolderSource {
    /// Creates a source that serves the files under `root`.
    pub const fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// Returns the file `path` names under the root, or `None` when `path` would leave the root.
    fn resolve(&self, path: &str) -> Option<PathBuf> {
        let relative = Path::new(path);
        relative.components().all(|component| matches!(component, Component::Normal(_))).then(|| self.root.join(relative))
    }
}

impl AssetSource for AssetFolderSource {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let Some(file_path) = self.resolve(path) else {
            return Ok(None);
        };
        match fs::read(&file_path) {
            Ok(bytes) => Ok(Some(Cow::Owned(bytes))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).with_context(|| format!("cannot read the asset {}", file_path.display())),
        }
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        let Some(folder_path) = self.resolve(path) else {
            return Ok(Vec::new());
        };
        let entries = fs::read_dir(&folder_path).with_context(|| format!("cannot list the assets in {}", folder_path.display()))?;
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.with_context(|| format!("cannot list the assets in {}", folder_path.display()))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            names.push(if path.is_empty() { name.into() } else { format!("{path}/{name}").into() });
        }
        names.sort();
        Ok(names)
    }
}

#[cfg(test)]
#[path = "../tests/unit/asset_folder_source.rs"]
mod tests;
