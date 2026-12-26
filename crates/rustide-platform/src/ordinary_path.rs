//! Paths without the beginning that only Windows itself writes: [`ordinary_path`].

use std::path::{Component, Path, PathBuf, Prefix};

/// Returns `path` as people and other programs write it: without the beginning `\\?\` that Windows gives a path which was followed to its end.
pub fn ordinary_path(path: &Path) -> PathBuf {
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else { return path.to_path_buf() };
    let start = match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => format!("{}:", char::from(letter)),
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(r"\\{}\{}", server.to_string_lossy(), share.to_string_lossy()),
        Prefix::Verbatim(_) | Prefix::DeviceNS(_) => return path.to_path_buf(),
    };
    let mut ordinary = PathBuf::from(start);
    ordinary.extend(components);
    ordinary
}

#[cfg(test)]
#[path = "../tests/unit/ordinary_path.rs"]
mod tests;
