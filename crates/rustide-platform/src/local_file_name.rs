//! Whether the name of a file is one that an ordinary file on this computer can have.

use std::path::{Component, Path};

use crate::is_on_another_computer;

/// The names that Windows keeps for devices, without those that end in a number.
const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

/// The names that Windows keeps for devices when one of [`DEVICE_NUMBERS`] follows.
const NUMBERED_DEVICES: [&str; 2] = ["COM", "LPT"];

/// The numbers of [`NUMBERED_DEVICES`].
const DEVICE_NUMBERS: [char; 12] = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³'];

/// More bytes than the longest path has on any system: the 32,767 characters of Windows, with the most bytes that each can take.
const MOST_PATH_BYTES: usize = 3 * 32_767;

/// Returns whether `path` is longer than any system takes. Whoever looks at the names in a path of another program asks this first, so that a text without end
/// costs no time.
pub(crate) fn is_too_long(path: &Path) -> bool {
    path.as_os_str().len() > MOST_PATH_BYTES
}

/// Returns whether Windows keeps `name`, the name of a file without its folders, for a device in every folder, whatever its extension and letter case are.
/// The answer is the same on every system.
pub fn is_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let is_number = |rest: &str| DEVICE_NUMBERS.iter().any(|number| rest.chars().eq([*number]));
    DEVICES.contains(&stem.as_str()) || NUMBERED_DEVICES.iter().any(|device| stem.strip_prefix(device).is_some_and(is_number))
}

/// Returns whether `path` can be the path of an ordinary file on this computer, for a path that another program tells and that nothing may be opened by
/// otherwise. It goes by the name alone and asks neither the disk nor the network, so it is safe to call before anything else is done with the path. It does
/// not know what is there: that may be a folder, something else that is no file, or nothing.
///
/// It is not when the path is relative, or relative to the current drive or to a drive's current folder; when it names a device or a pipe, or could; when it
/// leads to another computer in any spelling ([`is_on_another_computer`], which does not know what a drive letter stands for); and when it is longer than any
/// system takes.
pub fn can_be_local_file(path: &Path) -> bool {
    let begins_like_a_server = path.as_os_str().as_encoded_bytes().starts_with(b"//");
    if is_too_long(path) || !path.is_absolute() || begins_like_a_server || is_on_another_computer(path, Path::new("")) {
        return false;
    }
    !cfg!(windows) || path.components().all(|component| !matches!(component, Component::Normal(name) if is_kept_by_windows(&name.to_string_lossy())))
}

/// Returns whether the last name in `path` can be that of an ordinary file, for a path that somebody wants to write a new file to. It goes by the name alone.
/// On Windows a device has no such name, and neither has a part of a file, which is named behind a colon (FILECMD-052). Elsewhere every name is an ordinary
/// one.
pub fn has_ordinary_file_name(path: &Path) -> bool {
    path.file_name().is_some_and(|name| !cfg!(windows) || !is_kept_by_windows(&name.to_string_lossy()))
}

/// Returns whether the last name in `path` is that of a part of a file, a stream of Windows.
pub(crate) fn names_part_of_file(path: &Path) -> bool {
    cfg!(windows) && path.file_name().is_some_and(|name| name.to_string_lossy().contains(':'))
}

/// Returns whether Windows takes `name`, a part of a path, for something else than the name of a file or folder: a device, a stream of a file, which is named
/// behind a colon, or more than one part. After `\\?\` only `\` parts the names, so one can hold slashes, and even the whole path of a server.
pub(crate) fn is_kept_by_windows(name: &str) -> bool {
    is_device_name(name) || name.contains([':', '/'])
}

#[cfg(test)]
#[path = "../tests/unit/local_file_name.rs"]
mod tests;
