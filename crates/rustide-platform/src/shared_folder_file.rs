//! Whether the name of a file is that of an ordinary file below a folder on another computer.

use std::path::{Component, Path, Prefix};

use crate::{is_device_name, normalize_lexically, part_key};

/// What Windows takes for something else than a shared folder when it stands in the place of its name: pipes and mailslots of the other computer.
const NO_SHARES: [&str; 2] = ["pipe", "mailslot"];

/// Returns whether `path` can be the path of an ordinary file below `folder`, a shared folder of another computer or one inside it, such as that of the
/// solution that somebody opened there. It goes by the names alone, after `.` and `..` are resolved in the text, and asks neither the disk nor the network.
///
/// It is for a path that another program tells and that [`can_be_local_file`](crate::can_be_local_file) refuses only because the person works on that other
/// computer already. So it does not hold for a folder on this computer, for any other folder of the other one, for the folder itself, or for a path that
/// names a device or a pipe, or could.
pub fn can_be_file_in_shared_folder(path: &Path, folder: &Path) -> bool {
    let is_kept = |component: Component<'_>| matches!(component, Component::Normal(name) if is_kept_by_windows(&name.to_string_lossy()));
    if !is_in_a_share(folder) || !is_in_a_share(path) || path.components().any(is_kept) {
        return false;
    }
    let (file, around) = (normalize_lexically(path), normalize_lexically(folder));
    let mut rest = file.components().map(part_key);
    around.components().map(part_key).all(|part| rest.next() == Some(part)) && rest.next().is_some()
}

/// Returns whether `path` begins with the name of a server and of a shared folder there, in a form that cannot name a device.
fn is_in_a_share(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else { return false };
    match prefix.kind() {
        // With other slashes, the prefix of a device looks like a server that is called by a sign: `//?/UNC/server/share`.
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            server != "?" && server != "." && !NO_SHARES.iter().any(|name| share.eq_ignore_ascii_case(name))
        }
        Prefix::Disk(_) | Prefix::VerbatimDisk(_) | Prefix::Verbatim(_) | Prefix::DeviceNS(_) => false,
    }
}

/// Returns whether Windows takes `name`, a part of a path, for something else than the name of a file or folder: a device, a stream of a file, which is named
/// behind a colon, more than one part, or a step to another folder, as which it may take dots with blanks.
fn is_kept_by_windows(name: &str) -> bool {
    is_device_name(name) || name.contains([':', '/']) || name.chars().all(|character| matches!(character, '.' | ' '))
}

#[cfg(test)]
#[path = "../tests/unit/shared_folder_file.rs"]
mod tests;
