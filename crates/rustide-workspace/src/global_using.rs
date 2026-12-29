//! The [`GlobalUsing`] type and the other items of a project file that its page changes: the global usings (PROJPROP-043) and the files that go into its
//! package (PROJPROP-042).

use crate::{
    ProjectProperties, TextInsertions,
    project_properties::{content_value, holds_nothing_but, remove_with_blank_line},
    xml_elements::{ChildPlace, XmlElements, escape_attribute},
};

/// The element that holds items.
const GROUP: &str = "ItemGroup";

/// The item that is a global using.
const USING: &str = "Using";

/// The item for a file that is no part of the program.
const NO_CODE: &str = "None";

/// What a file at the top of a package has as its folder.
const TOP_OF_PACKAGE: &str = "\\";

/// A global using: a namespace, or a type, that every file of a project knows.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GlobalUsing {
    /// The namespace or type.
    pub name: String,
    /// The name that stands for it in the code, if it has one of its own.
    pub alias: Option<String>,
    /// Whether it brings the static members of a type.
    pub is_static: bool,
}

/// An entry of a project file for a global using.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsingEntry {
    /// What it says.
    pub using: GlobalUsing,
    /// Whether it says just that. One with a condition, an expression or several names is changed in the file by hand.
    pub is_plain: bool,
}

impl ProjectProperties {
    /// Returns the entries of the file for global usings, in its order.
    pub fn usings(&self) -> Vec<UsingEntry> {
        found_usings(&XmlElements::of(self.text())).into_iter().map(|(_, entry)| entry).collect()
    }

    /// Returns the file with an entry for `using`, behind the last one that always counts, or in a group of its own at the end.
    #[must_use]
    pub fn with_using(&self, using: &GlobalUsing) -> Self {
        let file = XmlElements::of(self.text());
        let mut written = format!("<{USING} Include=\"{}\"", escape_attribute(&using.name));
        if let Some(alias) = &using.alias {
            written.push_str(&written_attribute("Alias", alias));
        }
        if using.is_static {
            written.push_str(&written_attribute("Static", "true"));
        }
        written.push_str(" />");
        self.with_item(&file, USING, written)
    }

    /// Returns the file in which the first plain entry for `before` says `after`, or `None` when there is none. What else its element says stays.
    #[must_use]
    pub fn with_changed_using(&self, before: &GlobalUsing, after: &GlobalUsing) -> Option<Self> {
        let file = XmlElements::of(self.text());
        let index = plain_using(&file, before)?;
        let mut edits = TextInsertions::new(self.text());
        if before.name != after.name {
            file.set_attribute(&mut edits, index, "Include", &after.name);
        }
        if before.alias != after.alias {
            change_attribute(&file, &mut edits, index, ("Alias", after.alias.as_deref()));
        }
        if before.is_static != after.is_static {
            change_attribute(&file, &mut edits, index, ("Static", after.is_static.then_some("true")));
        }
        Some(self.with_text(edits.finish()))
    }

    /// Returns the file without the first plain entry for `using`, or `None` when there is none. A group that becomes empty goes too.
    #[must_use]
    pub fn without_using(&self, using: &GlobalUsing) -> Option<Self> {
        let file = XmlElements::of(self.text());
        plain_using(&file, using).map(|index| self.without_item(&file, index))
    }

    /// Returns the file that puts the file at `path`, as the project names it, into the package, in the folder that it has in the project. An entry that does
    /// so already stays as it is.
    #[must_use]
    pub fn with_packed_file(&self, path: &str) -> Self {
        let file = XmlElements::of(self.text());
        let is_there = always_counting_items(&file).any(|index| packs(&file, index, path));
        if is_there {
            return self.clone();
        }
        let folder = escape_attribute(package_folder(path));
        self.with_item(&file, NO_CODE, format!("<{NO_CODE} Include=\"{}\" Pack=\"true\" PackagePath=\"{folder}\" />", escape_attribute(path)))
    }

    /// Returns the file without the entry that [`Self::with_packed_file`] made for `path`. One that says more stays. A group that becomes empty goes too.
    #[must_use]
    pub fn without_packed_file(&self, path: &str) -> Self {
        let file = XmlElements::of(self.text());
        let is_made = |index: &usize| {
            let is_item = file.get(*index).is_some_and(|element| element.name == NO_CODE) && file.attribute_place(*index, "Include").is_some();
            is_item && file.children(*index).next().is_none() && attribute_count(&file, *index) == 3 && packs(&file, *index, path)
        };
        let found = always_counting_items(&file).find(is_made);
        found.map_or_else(|| self.clone(), |index| self.without_item(&file, index))
    }

    /// Returns the file with the item `line`: behind the last one called `name` that always counts, or in a group of its own at the end.
    fn with_item(&self, file: &XmlElements<'_>, name: &str, line: String) -> Self {
        let mut edits = TextInsertions::new(self.text());
        let last = always_counting_items(file).filter(|index| file.get(*index).is_some_and(|element| element.name == name)).last();
        if let Some(index) = last {
            file.insert_after(&mut edits, index, &line);
        } else {
            let lines = [format!("<{GROUP}>"), format!("{}{line}", file.step()), format!("</{GROUP}>")];
            file.insert_child(&mut edits, 0, ChildPlace::Last, &lines);
        }
        self.with_text(edits.finish())
    }

    /// Returns the file without the item at `index`, and without its group when that holds nothing else.
    fn without_item(&self, file: &XmlElements<'_>, index: usize) -> Self {
        let mut edits = TextInsertions::new(self.text());
        let group = file.get(index).and_then(|element| element.parent);
        match group.filter(|parent| holds_nothing_but(file, *parent, &[index])) {
            // A new group goes to the end of the file without a blank line of its own, so none goes with it there.
            Some(parent) if file.children(0).last().is_some_and(|(last, _)| last == parent) => file.remove(&mut edits, parent),
            Some(parent) => remove_with_blank_line(file, self.text(), &mut edits, parent),
            None => file.remove(&mut edits, index),
        }
        self.with_text(edits.finish())
    }
}

/// Returns the items of `file` that count whatever the configuration, except for conditions of their own.
fn always_counting_items(file: &XmlElements<'_>) -> impl Iterator<Item = usize> {
    let groups = file.children(0).filter(|(index, element)| element.name == GROUP && file.attribute_place(*index, "Condition").is_none());
    groups.flat_map(|(group, _)| file.children(group).map(|(index, _)| index))
}

/// Returns the entries of `file` for global usings that are no part of a target, with the index of each.
fn found_usings(file: &XmlElements<'_>) -> Vec<(usize, UsingEntry)> {
    let is_entry = |index: usize| {
        let mut around = file.ancestors(index);
        around.next().is_some_and(|parent| parent.name == GROUP) && !around.any(|outer| outer.name == "Target")
    };
    let entries = file.all().filter(|(index, element)| element.name == USING && is_entry(*index));
    let read = entries.filter_map(|(index, _)| {
        let name = file.attribute(index, "Include")?.trim().to_owned();
        let alias = metadata(file, index, "Alias").map(|alias| alias.trim().to_owned()).filter(|alias| !alias.is_empty());
        let is_static = metadata(file, index, "Static").is_some_and(|value| value.trim().eq_ignore_ascii_case("true"));
        let has_condition =
            file.attribute_place(index, "Condition").is_some() || file.ancestors(index).any(|outer| file.source(outer.tag.clone()).contains("Condition"));
        let is_simple = [Some(name.as_str()), alias.as_deref()].into_iter().flatten().all(|text| !text.contains([';', '*', '?', '$', '@', '%']));
        let is_plain = !has_condition && is_simple && !name.is_empty() && file.children(index).next().is_none();
        Some((index, UsingEntry { using: GlobalUsing { name, alias, is_static }, is_plain }))
    });
    read.collect()
}

/// Returns the index of the first plain entry for `using`.
fn plain_using(file: &XmlElements<'_>, using: &GlobalUsing) -> Option<usize> {
    found_usings(file).into_iter().find(|(_, entry)| entry.is_plain && entry.using == *using).map(|(index, _)| index)
}

/// Returns what the item at `index` says about itself as `name`, in an attribute or in an element.
fn metadata(file: &XmlElements<'_>, index: usize, name: &str) -> Option<String> {
    file.attribute(index, name).or_else(|| {
        let (_, element) = file.children(index).find(|(_, child)| child.name == name)?;
        let end_tag = element.end_tag.as_ref()?;
        Some(content_value(file.source(element.tag.end..end_tag.start)))
    })
}

/// Gives the attribute `name` of the element at `index`, which has `Include`, its new value, or takes it out when there is none.
fn change_attribute(file: &XmlElements<'_>, edits: &mut TextInsertions<'_>, index: usize, (name, value): (&str, Option<&str>)) {
    let present = file.attribute_place(index, name);
    match (present, value) {
        (Some(_), Some(new)) => file.set_attribute(edits, index, name, new),
        (Some(place), None) => {
            let Some(tag_start) = file.get(index).map(|element| element.tag.start) else { return };
            let before = file.source(tag_start..place.start);
            let kept = before.rfind(name).and_then(|start| before.get(..start)).map_or(before, str::trim_end);
            edits.replace(tag_start.saturating_add(kept.len())..place.end.saturating_add(1), String::new());
        }
        (None, Some(new)) => {
            if let Some(end) = file.attribute_place(index, "Include").map(|place| place.end.saturating_add(1)) {
                edits.replace(end..end, written_attribute(name, new));
            }
        }
        (None, None) => {}
    }
}

/// Returns the attribute `name` with `value`, with the space before it.
fn written_attribute(name: &str, value: &str) -> String {
    format!(" {name}=\"{}\"", escape_attribute(value))
}

/// Returns whether the item at `index` puts the file at `path` into the package, in the folder that it has in the project.
fn packs(file: &XmlElements<'_>, index: usize, path: &str) -> bool {
    let same_path = |first: &str, second: &str| first.trim().replace('/', "\\").eq_ignore_ascii_case(&second.trim().replace('/', "\\"));
    let is_about = ["Include", "Update"].iter().any(|name| file.attribute(index, name).is_some_and(|own| same_path(&own, path)));
    let is_packed = metadata(file, index, "Pack").is_some_and(|value| value.trim().eq_ignore_ascii_case("true"));
    let folder = metadata(file, index, "PackagePath").unwrap_or_default();
    let has_condition = file.attribute_place(index, "Condition").is_some();
    is_about && is_packed && !has_condition && same_path(folder.trim_end_matches(['/', '\\']), package_folder(path).trim_end_matches(['/', '\\']))
}

/// Returns the folder in the package for the file at `path`: that of the project, with what separates folders at its end.
fn package_folder(path: &str) -> &str {
    path.rfind(['/', '\\']).and_then(|end| path.get(..=end)).unwrap_or(TOP_OF_PACKAGE)
}

/// Returns how many attributes the element at `index` has.
fn attribute_count(file: &XmlElements<'_>, index: usize) -> usize {
    let Some(element) = file.get(index) else { return 0 };
    let mut quote = None;
    let mut count = 0_usize;
    for character in file.source(element.tag.clone()).chars() {
        match (quote, character) {
            (None, '"' | '\'') => quote = Some(character),
            (Some(open), _) if open == character => {
                quote = None;
                count = count.saturating_add(1);
            }
            (None | Some(_), _) => {}
        }
    }
    count
}

#[cfg(test)]
#[path = "../tests/unit/global_using.rs"]
mod tests;
