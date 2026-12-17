//! Reading the XML solution format, `.slnx`.

use std::path::Path;

use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};

use crate::{
    SolutionEntry,
    solution_file::{file_stem_text, resolve_path},
};

/// Returns the entries of the `.slnx` text `text`, resolving paths against `folder`.
///
/// Folders are written as `<Folder Name="/a/b/">` with their projects and files inside; projects outside any folder
/// are `<Project Path="...">` directly under `<Solution>`.
pub(crate) fn read_slnx(folder: &Path, text: &str) -> Result<Vec<SolutionEntry>, String> {
    let mut reader = Reader::from_str(text);
    let mut entries = Vec::new();
    let mut current_folder: Vec<String> = Vec::new();
    let mut has_solution_element = false;
    loop {
        let event = reader.read_event().map_err(|error| format!("at byte {}: {error}", reader.error_position()))?;
        match event {
            Event::Start(element) => {
                has_solution_element |= element.name().as_ref() == b"Solution";
                if element.name().as_ref() == b"Folder" {
                    current_folder = folder_segments(&attribute(&element, b"Name")?.unwrap_or_default());
                    ensure_folder(&mut entries, &current_folder);
                } else {
                    add_element(folder, &element, &current_folder, &mut entries)?;
                }
            }
            Event::Empty(element) => {
                has_solution_element |= element.name().as_ref() == b"Solution";
                if element.name().as_ref() == b"Folder" {
                    ensure_folder(&mut entries, &folder_segments(&attribute(&element, b"Name")?.unwrap_or_default()));
                } else {
                    add_element(folder, &element, &current_folder, &mut entries)?;
                }
            }
            Event::End(element) => {
                if element.name().as_ref() == b"Folder" {
                    current_folder.clear();
                }
            }
            Event::Eof => break,
            Event::Text(_) | Event::CData(_) | Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_) | Event::GeneralRef(_) => {}
        }
    }
    if has_solution_element { Ok(entries) } else { Err("there is no <Solution> element".to_owned()) }
}

/// Adds the project or file that `element` describes, if it is one, inside the solution folder `current_folder`.
fn add_element(folder: &Path, element: &BytesStart<'_>, current_folder: &[String], entries: &mut Vec<SolutionEntry>) -> Result<(), String> {
    let entry = match element.name().as_ref() {
        b"Project" => attribute(element, b"Path")?.map(|relative_path| {
            let path = resolve_path(folder, &relative_path);
            SolutionEntry::Project { name: file_stem_text(&path), path }
        }),
        b"File" => attribute(element, b"Path")?.map(|relative_path| SolutionEntry::File { path: resolve_path(folder, &relative_path) }),
        _ => None,
    };
    if let Some(entry) = entry {
        SolutionEntry::insert(entries, current_folder, entry);
    }
    Ok(())
}

/// Makes sure the solution folder at `folder_path` exists, even when it holds nothing.
fn ensure_folder(entries: &mut Vec<SolutionEntry>, folder_path: &[String]) {
    let Some((last, parents)) = folder_path.split_last() else {
        return;
    };
    let mut level = &mut *entries;
    for segment in parents {
        let index = folder_index(level, segment);
        match level.get_mut(index) {
            Some(SolutionEntry::Folder { entries: inner, .. }) => level = inner,
            Some(SolutionEntry::Project { .. } | SolutionEntry::File { .. }) | None => return,
        }
    }
    folder_index(level, last);
}

/// Returns the index of the solution folder `name` in `entries`, adding it when it is missing.
fn folder_index(entries: &mut Vec<SolutionEntry>, name: &str) -> usize {
    entries.iter().position(|entry| matches!(entry, SolutionEntry::Folder { name: existing, .. } if existing == name)).unwrap_or_else(|| {
        entries.push(SolutionEntry::Folder { name: name.to_owned(), entries: Vec::new() });
        entries.len().saturating_sub(1)
    })
}

/// Returns the folder names in a folder path such as `/src/tools/`.
fn folder_segments(folder_name: &str) -> Vec<String> {
    folder_name.split('/').filter(|segment| !segment.is_empty()).map(str::to_owned).collect()
}

/// Returns the value of the attribute `name` of `element`, or `None` when it has none.
fn attribute(element: &BytesStart<'_>, name: &[u8]) -> Result<Option<String>, String> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        if attribute.key.as_ref() == name {
            let value = attribute.normalized_value(XmlVersion::Implicit1_0).map_err(|error| error.to_string())?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

#[cfg(test)]
#[path = "../tests/unit/slnx_reader.rs"]
mod tests;
