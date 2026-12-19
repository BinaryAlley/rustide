//! The [`OptionsTree`] type.

use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

use gpui::App;

use crate::{CommandDispatcher, OptionsEntry, OptionsItem, options_registry::OptionsRegistry};

/// The entries after which those without a place are sorted in by name: sections after the one, languages after the other (OPTIONS-072).
const SORTED_AFTER: [&str; 2] = ["debugging", "text-editor.all-languages"];

/// The tree of the options window: every entry that can be reached from a section, in the order of the rows, each before what is inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OptionsTree {
    /// The entries.
    nodes: Vec<OptionsNode>,
}

/// An entry in its place in the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OptionsNode {
    /// The identifier.
    pub(crate) id: &'static str,
    /// The name.
    pub(crate) name: &'static str,
    /// How many entries it is in.
    pub(crate) depth: usize,
    /// Whether something is inside it.
    pub(crate) has_entries: bool,
    /// Whether something works on its page or on one inside it.
    pub(crate) is_implemented: bool,
    /// Whether it has contents of its own.
    has_contents: bool,
}

impl OptionsNode {
    /// Returns whether selecting it shows itself, and not a page inside it: it has contents, or nothing is inside.
    const fn is_page(&self) -> bool {
        self.has_contents || !self.has_entries
    }
}

impl OptionsTree {
    /// Returns the tree as it is registered now.
    pub(crate) fn of(app: &App) -> Self {
        let mut children: BTreeMap<Option<&str>, Vec<&OptionsEntry>> = BTreeMap::new();
        for entry in OptionsRegistry::entries(app) {
            children.entry(entry.parent).or_default().push(entry);
        }
        let mut children: BTreeMap<_, _> = children.into_iter().map(|(parent, entries)| (parent, in_order(entries))).collect();
        let mut nodes: Vec<OptionsNode> = Vec::new();
        // The entries still to add, the next one last. Taking each list out of the map keeps an entry that is inside itself from going round.
        let mut waiting: Vec<(usize, &OptionsEntry)> = Vec::new();
        let add_children = |pending: &mut Vec<_>, depth: usize, entries: Vec<_>| pending.extend(entries.into_iter().rev().map(|entry| (depth, entry)));
        add_children(&mut waiting, 0, children.remove(&None).unwrap_or_default());
        while let Some((depth, entry)) = waiting.pop() {
            let inside = children.remove(&Some(entry.id)).unwrap_or_default();
            let contents = OptionsRegistry::contents(app, entry.id);
            nodes.push(OptionsNode {
                id: entry.id,
                name: entry.name,
                depth,
                has_entries: !inside.is_empty(),
                is_implemented: contents.as_ref().is_some_and(|items| works(items, app)),
                has_contents: contents.is_some(),
            });
            add_children(&mut waiting, depth + 1, inside);
        }
        mark_what_holds_working_pages(&mut nodes);
        Self { nodes }
    }

    /// Returns every entry, from top to bottom.
    pub(crate) fn nodes(&self) -> &[OptionsNode] {
        &self.nodes
    }

    /// Returns the entry `id`.
    pub(crate) fn find(&self, id: &str) -> Option<&OptionsNode> {
        self.nodes.iter().find(|node| node.id == id)
    }

    /// Returns the first page (OPTIONS-003).
    pub(crate) fn first_page(&self) -> Option<&OptionsNode> {
        self.nodes.iter().find(|node| node.is_page())
    }

    /// Returns what is shown when the entry `id` is selected: the entry itself when it is a page or red, or else its first page, however deep (OPTIONS-022,
    /// OPTIONS-032).
    pub(crate) fn page_of(&self, id: &str) -> Option<&OptionsNode> {
        let index = self.nodes.iter().position(|node| node.id == id)?;
        let entry = self.nodes.get(index)?;
        if entry.is_implemented { self.nodes.iter().skip(index).find(|node| node.is_page()) } else { Some(entry) }
    }

    /// Returns the identifiers of the entries that the entry `id` is in, the innermost first.
    pub(crate) fn ancestors(&self, id: &str) -> Vec<&'static str> {
        let Some(index) = self.nodes.iter().position(|node| node.id == id) else { return Vec::new() };
        let mut depth = self.nodes.get(index).map_or(0, |node| node.depth);
        let mut ancestors = Vec::new();
        for node in self.nodes.iter().take(index).rev() {
            if node.depth < depth {
                depth = node.depth;
                ancestors.push(node.id);
            }
        }
        ancestors
    }

    /// Returns the entries whose rows can be seen while those in `expanded` are expanded.
    pub(crate) fn rows(&self, expanded: &BTreeSet<&'static str>) -> Vec<&OptionsNode> {
        let mut collapsed_at: Option<usize> = None;
        let mut rows = Vec::new();
        for node in &self.nodes {
            if collapsed_at.is_some_and(|depth| node.depth > depth) {
                continue;
            }
            collapsed_at = (node.has_entries && !expanded.contains(node.id)).then_some(node.depth);
            rows.push(node);
        }
        rows
    }
}

/// Returns whether something works on a page with `contents`, which then is not red (OPTIONS-031).
fn works(contents: &[OptionsItem], app: &App) -> bool {
    OptionsItem::are_texts(contents) || OptionsItem::contains_working(contents, &|command| CommandDispatcher::is_implemented(app, command))
}

/// Marks every entry of `nodes` as implemented that holds one which is.
fn mark_what_holds_working_pages(nodes: &mut [OptionsNode]) {
    // From the bottom up, the depth at which the next entry further up holds a working one.
    let mut working_below: Option<usize> = None;
    for node in nodes.iter_mut().rev() {
        node.is_implemented |= working_below.is_some_and(|depth| node.depth < depth);
        if node.is_implemented {
            working_below = Some(node.depth);
        }
    }
}

/// Returns `entries`, which are all in the same one, in the order of the tree: by place, and those without a place by name after the entry of
/// [`SORTED_AFTER`], each before the first one there whose name comes later in the alphabet, or at the end when there is none.
fn in_order(entries: Vec<&OptionsEntry>) -> Vec<&OptionsEntry> {
    let (mut ordered, mut unplaced): (Vec<_>, Vec<_>) = entries.into_iter().partition(|entry| entry.place.is_some());
    ordered.sort_by_key(|entry| (entry.place, entry.id));
    unplaced.sort_by(|first, second| by_name(first, second));
    let first_place = ordered.iter().position(|entry| SORTED_AFTER.contains(&entry.id)).map(|index| index + 1);
    let first_place = first_place.unwrap_or(ordered.len());
    for entry in unplaced {
        let later = ordered.iter().skip(first_place).position(|other| by_name(other, entry) == Ordering::Greater);
        ordered.insert(later.map_or(ordered.len(), |index| first_place + index), entry);
    }
    ordered
}

/// Compares two entries by their names without regard to capitals, and by their identifiers when those are equal.
fn by_name(first: &OptionsEntry, second: &OptionsEntry) -> Ordering {
    (first.name.to_lowercase(), first.id).cmp(&(second.name.to_lowercase(), second.id))
}

#[cfg(test)]
#[path = "../tests/unit/options_tree.rs"]
mod tests;
