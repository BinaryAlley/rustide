//! Reading the text of a file in a commit, for the change marks of the editor (GITLINK-032).

use std::{
    ffi::OsString,
    io::{BufRead as _, BufReader, Read as _},
    path::Path,
    process::{Child, Stdio},
    str,
};

use rustide_platform::path_from_bytes;
use rustide_text::EncodingDetection;
use rustide_user_interface::MAXIMUM_CHANGE_MARK_BYTES;

use crate::{GitProgram, RepositoryPath};

/// Returns the text of `path` in `commit` of the repository at `top_folder`, with the conversions of a checkout and in the encoding that `detection` finds, or
/// `None` when it has no version there, Git cannot read it, or it is not text within [`MAXIMUM_CHANGE_MARK_BYTES`]. Blocks, so it is called on a background
/// thread (AGENTS.md rule 24).
pub(crate) fn read(program: &GitProgram, top_folder: &Path, commit: &str, (path, detection): (&RepositoryPath, EncodingDetection)) -> Option<String> {
    if program.is_missing() {
        return None;
    }
    let path = path_from_bytes(path.as_bytes())?;
    let mut object = OsString::from(format!("{commit}:"));
    object.push(&path);
    let mut command = program.reading_command(&["cat-file", "--filters"]);
    command.arg(&object).current_dir(top_folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().ok()?;
    let Some(mut stdout) = child.stdout.take() else {
        end_child(&mut child);
        return None;
    };
    let mut bytes = Vec::new();
    let limit = u64::try_from(MAXIMUM_CHANGE_MARK_BYTES).unwrap_or(u64::MAX).saturating_add(1);
    let read = (&mut stdout).take(limit).read_to_end(&mut bytes);
    drop(stdout);
    if read.is_err() || bytes.len() > MAXIMUM_CHANGE_MARK_BYTES {
        end_child(&mut child);
        return None;
    }
    let status = child.wait().ok()?;
    if !status.success() {
        return None;
    }
    detection.decode_file(&path, &bytes).ok().map(|decoded| decoded.text)
}

/// Returns the path of `path` in `commit` of the repository at `top_folder` with the spelling of the commit's tree, or `None` when there is no such file
/// there (GITLINK-030). Blocks, so it is called on a background thread (AGENTS.md rule 24).
pub(crate) fn resolve_path(program: &GitProgram, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Option<RepositoryPath> {
    if program.is_missing() {
        return None;
    }
    let mut rest = path.as_bytes();
    if rest.is_empty() {
        return None;
    }
    let mut resolved: Vec<u8> = Vec::with_capacity(rest.len());
    let mut tree = commit.to_owned();
    while !rest.is_empty() {
        let (component, after) = split_component(rest)?;
        let wants_tree = !after.is_empty();
        let entry = find_tree_entry(program, top_folder, &tree, component, wants_tree)?;
        if !resolved.is_empty() {
            resolved.push(b'/');
        }
        resolved.extend_from_slice(&entry.name);
        if !wants_tree {
            return Some(RepositoryPath::from_bytes(resolved));
        }
        tree = entry.object;
        rest = after;
    }
    None
}

/// An entry of a tree in a commit, as [`find_tree_entry`] reads it.
#[derive(Debug)]
struct ListedEntry {
    /// Its name within the tree.
    name: Vec<u8>,
    /// The id of the object it names.
    object: String,
    /// Whether it names a folder rather than a file.
    is_tree: bool,
}

/// Returns the entry of `tree` named `wanted`, preferring the exact spelling and otherwise one that differs only in letter case, or `None` when Git cannot
/// read the tree or it has no such entry of the kind `wants_tree` asks for. Blocks, so it is called on a background thread (AGENTS.md rule 24).
fn find_tree_entry(program: &GitProgram, top_folder: &Path, tree: &str, wanted: &[u8], wants_tree: bool) -> Option<ListedEntry> {
    let mut command = program.reading_command(&["ls-tree", "-z", tree]);
    command.current_dir(top_folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().ok()?;
    let Some(stdout) = child.stdout.take() else {
        end_child(&mut child);
        return None;
    };
    let mut reader = BufReader::new(stdout);
    let mut folded: Option<ListedEntry> = None;
    let mut raw = Vec::new();
    loop {
        raw.clear();
        match reader.read_until(0, &mut raw) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => {
                end_child(&mut child);
                return None;
            }
        }
        let Some(entry) = parse_tree_entry(&raw) else { continue };
        if entry.is_tree != wants_tree || !entry.name.eq_ignore_ascii_case(wanted) {
            continue;
        }
        if entry.name == wanted {
            drop(reader);
            end_child(&mut child);
            return Some(entry);
        }
        if folded.is_none() {
            folded = Some(entry);
        }
    }
    drop(reader);
    let is_success = child.wait().is_ok_and(|status| status.success());
    is_success.then_some(folded).flatten()
}

/// Returns the entry that one record of `ls-tree -z` describes, or `None` when it is not one with a name and a known kind.
fn parse_tree_entry(raw: &[u8]) -> Option<ListedEntry> {
    let raw = raw.strip_suffix(&[0])?;
    let tab = raw.iter().position(|byte| *byte == b'\t')?;
    let metadata = raw.get(..tab)?;
    let name = raw.get(tab.saturating_add(1)..)?;
    let mut fields = metadata.split(|byte| *byte == b' ');
    fields.next()?;
    let kind = fields.next()?;
    let object = fields.next()?;
    let is_tree = if kind == b"tree" {
        true
    } else if kind == b"blob" {
        false
    } else {
        return None;
    };
    let object = str::from_utf8(object).ok()?.to_owned();
    Some(ListedEntry { name: name.to_vec(), object, is_tree })
}

/// Splits the first name off `bytes`, which holds a path with slashes between its names.
fn split_component(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (component, rest) = match bytes.iter().position(|byte| *byte == b'/') {
        Some(index) => (bytes.get(..index)?, bytes.get(index.saturating_add(1)..)?),
        None => (bytes, &[][..]),
    };
    (!component.is_empty()).then_some((component, rest))
}

/// Ends `child`, which is no longer wanted, and reaps it.
fn end_child(child: &mut Child) {
    let _is_ended = child.kill();
    let _status = child.wait();
}

#[cfg(test)]
#[path = "../tests/unit/committed_file.rs"]
mod tests;
