//! Whether a path leads to another computer.

use std::{
    ffi::OsStr,
    path::{Component, Path, Prefix},
};

/// Which computer a path names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ComputerOfPath<'path> {
    /// This one, as far as the name tells.
    This,
    /// The server with this name.
    Server(&'path OsStr),
    /// The path has a form that can lead to any device, also to one that is a server.
    Unknown,
}

/// Returns whether `path` names a file on another computer than `home` does, as `\\server\share\Cart.cs` does when `home` is on a drive of this one or on
/// another server. It compares the names only and asks neither the disk nor the network, which could take long and tell the other computer who asks. So it
/// does not know which drive letters stand for another computer. A path in one of the forms that name a device counts as being on another computer, because
/// such a form can name a server too.
pub fn is_on_another_computer(path: &Path, home: &Path) -> bool {
    match (computer_of(path), computer_of(home)) {
        (ComputerOfPath::This, _) => false,
        (ComputerOfPath::Server(server), ComputerOfPath::Server(home_server)) => !server.eq_ignore_ascii_case(home_server),
        (ComputerOfPath::Server(_) | ComputerOfPath::Unknown, _) => true,
    }
}

/// Returns the computer that `path` names. Only Windows has paths that name one.
fn computer_of(path: &Path) -> ComputerOfPath<'_> {
    let mut components = path.components();
    match components.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            // With other slashes, the prefix of a device looks like a server that is called by a sign: `//?/UNC/server/share`.
            Prefix::UNC(server, _) if server == "?" || server == "." => ComputerOfPath::Unknown,
            Prefix::UNC(server, _) | Prefix::VerbatimUNC(server, _) => ComputerOfPath::Server(server),
            Prefix::Disk(_) | Prefix::VerbatimDisk(_) => ComputerOfPath::This,
            Prefix::Verbatim(_) | Prefix::DeviceNS(_) => ComputerOfPath::Unknown,
        },
        Some(Component::RootDir) if cfg!(windows) && names_a_device(path, components.next()) => ComputerOfPath::Unknown,
        Some(Component::RootDir | Component::CurDir | Component::ParentDir | Component::Normal(_)) | None => ComputerOfPath::This,
    }
}

/// Returns whether `path`, whose root has no drive and is followed by `first`, has a form that Windows does not take for a path on the current drive: a server
/// without a share, or the `\??\` before the name of a device.
fn names_a_device(path: &Path, first: Option<Component<'_>>) -> bool {
    let is_separator = |byte: &u8| matches!(byte, b'\\' | b'/');
    path.as_os_str().as_encoded_bytes().iter().take(2).filter(|byte| is_separator(byte)).count() == 2 || first == Some(Component::Normal(OsStr::new("??")))
}

#[cfg(test)]
#[path = "../tests/unit/computer_of_path.rs"]
mod tests;
