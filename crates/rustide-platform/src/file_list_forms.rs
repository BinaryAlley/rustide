//! The forms that lists of files have on the clipboards of the systems. Nothing here touches a clipboard.

#[cfg(any(test, target_os = "linux"))]
use std::fmt::Write as _;
#[cfg(any(test, target_os = "linux"))]
use std::path::PathBuf;

#[cfg(any(test, target_os = "linux"))]
use crate::path_from_bytes;

/// How long the head of the list that Windows documents as `DROPFILES` is.
#[cfg(any(test, windows))]
const HEAD_LENGTH: u32 = 20;

/// The effect that Windows documents for files that pasting moves (`DROPEFFECT_MOVE`).
#[cfg(any(test, windows))]
const MOVES: u32 = 2;

/// The effects for files that pasting copies, or links to (`DROPEFFECT_COPY` and `DROPEFFECT_LINK`).
#[cfg(any(test, windows))]
const COPIES_OR_LINKS: u32 = 5;

/// Returns the list of files that Windows documents for its clipboard: a head that says where the names begin and that they are in UTF-16, the names `paths`,
/// each with a zero after it, and another zero.
#[cfg(any(test, windows))]
pub(crate) fn drop_files(paths: &[Vec<u16>]) -> Vec<u8> {
    // Where the names begin, a place on the screen that nobody needs, and that the names are in UTF-16.
    let head: [u32; 5] = [HEAD_LENGTH, 0, 0, 0, 1];
    let mut bytes: Vec<u8> = head.into_iter().flat_map(u32::to_le_bytes).collect();
    for path in paths {
        bytes.extend(path.iter().copied().chain([0]).flat_map(u16::to_le_bytes));
    }
    bytes.extend([0, 0]);
    bytes
}

/// Returns the names in `bytes`, a list as [`drop_files`] writes it, or `None` when it is no such list or its names are not in UTF-16.
#[cfg(any(test, windows))]
pub(crate) fn names_of_drop_files(bytes: &[u8]) -> Option<Vec<Vec<u16>>> {
    let start = usize::try_from(number_at(bytes, 0)?).ok()?;
    if number_at(bytes, 16)? == 0 {
        return None;
    }
    let (units, _) = bytes.get(start..)?.as_chunks::<2>();
    let units: Vec<u16> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    // The first empty name is the end. What follows it is not part of the list.
    Some(units.split(|unit| *unit == 0).take_while(|name| !name.is_empty()).map(<[u16]>::to_vec).collect())
}

/// Returns the number of four bytes that begins at the byte `start` of `bytes`.
#[cfg(any(test, windows))]
fn number_at(bytes: &[u8], start: usize) -> Option<u32> {
    bytes.get(start..)?.first_chunk::<4>().map(|number| u32::from_le_bytes(*number))
}

/// Returns what Windows documents for the effect that pasting should have: moving files that were cut, copying the others.
#[cfg(any(test, windows))]
pub(crate) const fn drop_effect(is_cut: bool) -> [u8; 4] {
    if is_cut { MOVES.to_le_bytes() } else { COPIES_OR_LINKS.to_le_bytes() }
}

/// Returns whether `bytes`, the effect that pasting should have, moves the files and does not offer to copy them.
#[cfg(any(test, windows))]
pub(crate) fn is_moving_effect(bytes: &[u8]) -> bool {
    number_at(bytes, 0).is_some_and(|effect| effect & MOVES != 0 && effect & 1 == 0)
}

/// Returns `paths` as a list of addresses, one per line, as the form `text/uri-list` has them.
#[cfg(any(test, target_os = "linux"))]
pub(crate) fn address_list(paths: &[PathBuf]) -> String {
    paths.iter().map(|path| address_of(path.as_os_str().as_encoded_bytes()) + "\r\n").collect()
}

/// Returns `paths` as the file managers of GNOME and others list them: what is done with them, and their addresses, one per line.
#[cfg(any(test, target_os = "linux"))]
pub(crate) fn file_manager_list(paths: &[PathBuf], is_cut: bool) -> String {
    let action = if is_cut { "cut" } else { "copy" };
    paths.iter().fold(action.to_owned(), |list, path| list + "\n" + &address_of(path.as_os_str().as_encoded_bytes()))
}

/// Returns the paths in `list`, a list of addresses with one per line. Lines that name no file of this computer are left out.
#[cfg(any(test, target_os = "linux"))]
pub(crate) fn paths_of_addresses(list: &str) -> Vec<PathBuf> {
    list.lines().filter_map(|line| path_of_address(line.trim())).collect()
}

/// Returns the paths in `list`, a list as [`file_manager_list`] writes it, and whether they were cut, or `None` when it is no such list.
#[cfg(any(test, target_os = "linux"))]
pub(crate) fn files_of_file_manager(list: &str) -> Option<(Vec<PathBuf>, bool)> {
    let (action, addresses) = list.split_once('\n')?;
    let is_cut = match action.trim() {
        "cut" => true,
        "copy" => false,
        _ => return None,
    };
    Some((paths_of_addresses(addresses), is_cut))
}

/// Returns the address of the file whose path is `path`, with `%` and two digits for every byte that an address cannot have.
#[cfg(any(test, target_os = "linux"))]
fn address_of(path: &[u8]) -> String {
    let mut address = "file://".to_owned();
    for byte in path {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(byte) {
            address.push(char::from(*byte));
        } else {
            // Writing to a text never fails.
            write!(address, "%{byte:02X}").unwrap_or_default();
        }
    }
    address
}

/// Returns the path of the file with the address `address`, if it is a file of this computer.
#[cfg(any(test, target_os = "linux"))]
fn path_of_address(address: &str) -> Option<PathBuf> {
    let rest = address.strip_prefix("file://")?;
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    if !path.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(path.len());
    let mut left = path.bytes();
    while let Some(byte) = left.next() {
        bytes.push(if byte == b'%' { digit_of(left.next()?)?.checked_mul(16)?.checked_add(digit_of(left.next()?)?)? } else { byte });
    }
    // No file has a name with a zero in it.
    if bytes.contains(&0) { None } else { path_from_bytes(&bytes) }
}

/// Returns the value of `digit`, a hexadecimal digit.
#[cfg(any(test, target_os = "linux"))]
fn digit_of(digit: u8) -> Option<u8> {
    char::from(digit).to_digit(16).and_then(|value| u8::try_from(value).ok())
}

#[cfg(test)]
#[path = "../tests/unit/file_list_forms.rs"]
mod tests;
