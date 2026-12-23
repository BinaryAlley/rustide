//! Making the rows of the two lists from what the client listed (CONTAINERS-020 to CONTAINERS-033, CONTAINERS-091).

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

use crate::{
    container_entry::{ContainerEntry, short_id},
    image_entry::{DEFAULT_REGISTRY, ImageEntry},
    list_row::{ListRow, RowKind},
};

/// The group of the containers that belong to no Compose project (CONTAINERS-021).
pub(crate) const OTHER_CONTAINERS: &str = "Other Containers";

/// The group of the images without a name (CONTAINERS-033).
pub(crate) const UNTAGGED: &str = "Untagged";

/// What stands behind the name of a project whose name begins like the group of the containers without one (CONTAINERS-021).
const PROJECT_MARK: &str = " (Compose project)";

/// The names that a display format can hold (CONTAINERS-091).
const FORMAT_NAMES: [&str; 4] = ["{ContainerName}", "{ImageName}", "{ContainerID}", "{ProjectName}"];

/// Returns what stands in the place of `name`, one of [`FORMAT_NAMES`], in the row of the container `entry`.
fn format_value<'entry>(entry: &'entry ContainerEntry, name: &str) -> &'entry str {
    match name {
        "{ContainerName}" => entry.shown_name(),
        "{ImageName}" => &entry.image,
        "{ContainerID}" => short_id(&entry.id),
        _ => entry.compose_project.as_deref().unwrap_or_default(),
    }
}

/// Returns what the row of the container `entry` says: `format` with its names replaced, or the image and the name in round brackets while `format` is
/// empty or holds only spaces (CONTAINERS-022, CONTAINERS-091). What a replaced name stands for is never read as a name again.
pub(crate) fn container_text(entry: &ContainerEntry, format: &str) -> String {
    if format.trim().is_empty() {
        return format!("{} ({})", entry.image, entry.shown_name());
    }
    let mut text = String::with_capacity(format.len());
    let mut rest = format;
    while let Some(brace) = rest.find('{') {
        let (before, from_brace) = rest.split_at(brace);
        text.push_str(before);
        if let Some(name) = FORMAT_NAMES.into_iter().find(|name| from_brace.starts_with(name)) {
            text.push_str(format_value(entry, name));
            rest = from_brace.get(name.len()..).unwrap_or_default();
        } else {
            text.push('{');
            rest = from_brace.get(1..).unwrap_or_default();
        }
    }
    text.push_str(rest);
    text
}

/// Returns the name of the group for the Compose project `project`. A project that begins with [`OTHER_CONTAINERS`] gets a mark behind its name, so that no two
/// groups have the same name, whatever projects are called (CONTAINERS-021).
fn project_group(project: &str) -> Cow<'_, str> {
    if project.trim_start().starts_with(OTHER_CONTAINERS) { Cow::Owned(format!("{project}{PROJECT_MARK}")) } else { Cow::Borrowed(project) }
}

/// Returns the rows of the containers `entries`: a group for each Compose project while `is_grouped`, sorted by name, then the group of all others, and
/// below each group whose name is not in `closed` its containers, named with `format` and sorted by that text without regard to letter case.
pub(crate) fn container_rows(entries: &[ContainerEntry], closed: &BTreeSet<String>, is_grouped: bool, format: &str) -> Vec<ListRow> {
    let mut projects: BTreeMap<Cow<'_, str>, Vec<ListRow>> = BTreeMap::new();
    let mut others = Vec::new();
    for (position, entry) in entries.iter().enumerate() {
        let row = ListRow { kind: RowKind::Container(position), text: container_text(entry, format), icon: entry.icon(), is_expanded: false };
        match entry.compose_project.as_deref().filter(|_| is_grouped) {
            Some(project) => projects.entry(project_group(project)).or_default().push(row),
            None => others.push(row),
        }
    }
    let mut rows = Vec::with_capacity(entries.len().saturating_add(projects.len()).saturating_add(1));
    for (name, group) in projects.into_iter().chain([(Cow::Borrowed(OTHER_CONTAINERS), others)]) {
        push_group(&mut rows, &name, "container-group", group, closed);
    }
    rows
}

/// Returns the rows of the images `entries`: a group for each registry, the default one first and the others sorted by name, then the group of the images
/// without a name, and below each group whose name is not in `closed` its images, sorted by their text.
pub(crate) fn image_rows(entries: &[ImageEntry], closed: &BTreeSet<String>) -> Vec<ListRow> {
    let mut registries: BTreeMap<&str, Vec<ListRow>> = BTreeMap::new();
    let mut untagged = Vec::new();
    for (position, entry) in entries.iter().enumerate() {
        let row = ListRow { kind: RowKind::Image(position), text: entry.shown_name(), icon: "tag", is_expanded: false };
        match entry.registry() {
            Some(registry) => registries.entry(registry).or_default().push(row),
            None => untagged.push(row),
        }
    }
    let mut rows = Vec::with_capacity(entries.len().saturating_add(registries.len()).saturating_add(1));
    let default_registry = registries.remove(DEFAULT_REGISTRY).unwrap_or_default();
    for (name, group) in [(DEFAULT_REGISTRY, default_registry)].into_iter().chain(registries).chain([(UNTAGGED, untagged)]) {
        push_group(&mut rows, name, "registry", group, closed);
    }
    rows
}

/// Adds the group called `name` with the rows `group` to `rows`, unless it is empty: its own row, and its rows in their order unless it is closed.
fn push_group(rows: &mut Vec<ListRow>, name: &str, icon: &'static str, mut group: Vec<ListRow>, closed: &BTreeSet<String>) {
    if group.is_empty() {
        return;
    }
    let is_expanded = !closed.contains(name);
    rows.push(ListRow { kind: RowKind::Group, text: name.to_owned(), icon, is_expanded });
    if is_expanded {
        group.sort_by_cached_key(|row| (row.text.to_lowercase(), row.text.clone()));
        rows.append(&mut group);
    }
}

#[cfg(test)]
#[path = "../tests/unit/list_rows.rs"]
mod tests;
