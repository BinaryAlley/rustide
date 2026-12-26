//! The folders that commands name: [`plain_folder`].

use std::path::{Component, Path, PathBuf, Prefix};

use rustide_platform::{PathDestination, ordinary_path};

/// Returns the folder that `text` names as a full path without `.`, `..` or a beginning such as `\\?\`, which is the only spelling that the messages of the
/// language host have (NEWPROJ-094). A text that is no full path counts from `base`. It is `None` when it is none then either, or names a device. The disk is
/// not asked.
pub(crate) fn plain_folder(text: &str, base: Option<&Path>) -> Option<PathBuf> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let named = ordinary_path(Path::new(text));
    let full = base.map_or_else(|| named.clone(), |folder| folder.join(&named));
    if !full.is_absolute() {
        return None;
    }
    let plain = PathDestination::by_name(&full).path().map(Path::to_path_buf)?;
    let is_device = matches!(plain.components().next(), Some(Component::Prefix(prefix)) if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::UNC(..)));
    (!is_device).then_some(plain)
}

#[cfg(test)]
#[path = "../tests/unit/plain_folder.rs"]
mod tests;
