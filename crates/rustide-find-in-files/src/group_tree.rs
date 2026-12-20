//! The [`GroupTree`] type.

use std::{collections::HashMap, mem, vec};

use crate::path_key::PathKey;

/// What the rows below a row have in common, and what tells such a row from every other one of the same grouping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum GroupId {
    /// The folder at this index. The folders below it have rows of their own.
    Folder(usize),
    /// The file at this index, which is the first one when several searches found something in it.
    File(usize),
    /// The folder with its whole path that the file at this index is the first one in.
    WholeFolder(usize),
    /// The extension that the file at this index is the first one with.
    Extension(usize),
}

/// What a group unites.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum GroupValue {
    /// The folder at this index.
    Folder(usize),
    /// The file at this index. The same file of another search has another index.
    File(usize),
    /// The file with this key, whichever search found it.
    WholeFile(PathKey),
    /// The folder with this key.
    WholeFolder(PathKey),
    /// The extension in small letters.
    Extension(String),
}

/// A result, by its places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResultPlace {
    /// The index of its file.
    pub(crate) file: usize,
    /// Its index in the file.
    pub(crate) index: usize,
    /// Its position among all results.
    pub(crate) position: usize,
}

/// The row of a group.
#[derive(Debug, Clone)]
pub(crate) struct RowGroup {
    /// What it is.
    pub(crate) id: GroupId,
    /// How many groups it is in.
    pub(crate) level: usize,
    /// How many results stand above it.
    pub(crate) start: usize,
    /// How many results are in it.
    pub(crate) count: usize,
    /// The position of the group that it is in itself among the groups.
    pub(crate) parent: Option<usize>,
}

/// The results in their groups, while these are made out: every group that a file belongs to, shown or not, so that its [`GroupId`] stays the same whatever
/// the filters hide.
#[derive(Debug)]
pub(crate) struct GroupTree {
    /// The groups. The first one is what is around all.
    nodes: Vec<TreeNode>,
    /// The positions of the groups in `nodes`, by the one that each is in and what it unites.
    known: HashMap<(usize, GroupValue), usize>,
}

/// A group of a [`GroupTree`].
#[derive(Debug, Default)]
struct TreeNode {
    /// What it is, or `None` for what is around all.
    id: Option<GroupId>,
    /// What stands before another group in the same one: those of extensions come first, by the alphabet, and the others as they came.
    rank: Option<String>,
    /// The position of the group that it is in.
    parent: usize,
    /// Whether any result in it is shown.
    is_shown: bool,
    /// What is directly in it, in the order of the search.
    items: Vec<TreeItem>,
    /// The results that are directly in it.
    results: Vec<ResultPlace>,
}

/// What is directly in a group.
#[derive(Debug, Clone, Copy)]
enum TreeItem {
    /// The group at this position.
    Group(usize),
    /// So many of its own results.
    Results(usize),
}

/// A group whose rows are being written.
#[derive(Debug)]
struct OpenGroup {
    /// What is still to be written of it.
    items: vec::IntoIter<TreeItem>,
    /// Those of its own results.
    results: vec::IntoIter<ResultPlace>,
    /// The position of its row among the groups, if it has one.
    row: Option<usize>,
}

impl Default for GroupTree {
    fn default() -> Self {
        Self { nodes: vec![TreeNode::default()], known: HashMap::new() }
    }
}

impl GroupTree {
    /// What is around all groups.
    pub(crate) const ROOT: usize = 0;

    /// Returns the group for `value` in the group `parent`, which the file at `first_file` is the first one in when it is new.
    pub(crate) fn enter(&mut self, parent: usize, value: GroupValue, first_file: usize) -> usize {
        let (id, rank) = match &value {
            GroupValue::Folder(index) => (GroupId::Folder(*index), None),
            GroupValue::File(index) => (GroupId::File(*index), None),
            GroupValue::WholeFile(_) => (GroupId::File(first_file), None),
            GroupValue::WholeFolder(_) => (GroupId::WholeFolder(first_file), None),
            GroupValue::Extension(text) => (GroupId::Extension(first_file), Some(text.clone())),
        };
        if let Some(known) = self.known.get(&(parent, value.clone())) {
            return *known;
        }
        let position = self.nodes.len();
        self.known.insert((parent, value), position);
        self.nodes.push(TreeNode { id: Some(id), rank, parent, ..TreeNode::default() });
        if let Some(node) = self.nodes.get_mut(parent) {
            node.items.push(TreeItem::Group(position));
        }
        position
    }

    /// Puts `results` directly into the group at `position`, behind all that is in it.
    pub(crate) fn add(&mut self, position: usize, results: impl IntoIterator<Item = ResultPlace>) {
        let Some(node) = self.nodes.get_mut(position) else { return };
        let before = node.results.len();
        node.results.extend(results);
        let added = node.results.len().saturating_sub(before);
        if added == 0 {
            return;
        }
        node.items.push(TreeItem::Results(added));
        let mut around = position;
        while let Some(outer) = self.nodes.get_mut(around).filter(|group| !group.is_shown) {
            outer.is_shown = true;
            around = outer.parent;
        }
    }

    /// Puts the results that are directly in each group into the order that `sort` gives them. The groups keep their places, also between these results.
    pub(crate) fn sort_results(&mut self, sort: impl Fn(&mut [ResultPlace])) {
        for node in &mut self.nodes {
            sort(&mut node.results);
        }
    }

    /// Returns the groups with shown results in the order of their rows, and the results in theirs.
    pub(crate) fn into_rows(mut self) -> (Vec<RowGroup>, Vec<ResultPlace>) {
        let (mut groups, mut order): (Vec<RowGroup>, Vec<ResultPlace>) = (Vec::new(), Vec::new());
        let mut open: Vec<OpenGroup> = self.open(Self::ROOT, None).into_iter().collect();
        while let Some(innermost) = open.last_mut() {
            let row = innermost.row;
            match innermost.items.next() {
                None => {
                    if let Some(group) = row.and_then(|position| groups.get_mut(position)) {
                        group.count = order.len().saturating_sub(group.start);
                    }
                    open.pop();
                }
                Some(TreeItem::Results(count)) => order.extend(innermost.results.by_ref().take(count)),
                Some(TreeItem::Group(position)) => {
                    let Some(id) = self.nodes.get(position).filter(|node| node.is_shown).and_then(|node| node.id) else { continue };
                    let next_row = groups.len();
                    groups.push(RowGroup { id, level: open.len().saturating_sub(1), start: order.len(), count: 0, parent: row });
                    open.extend(self.open(position, Some(next_row)));
                }
            }
        }
        (groups, order)
    }

    /// Takes out what is in the group at `position`, in the order of its rows. `row` is the position of its own row among the groups.
    fn open(&mut self, position: usize, row: Option<usize>) -> Option<OpenGroup> {
        let mut items = self.nodes.get_mut(position).map(|node| mem::take(&mut node.items))?;
        let rank = |item: &TreeItem| match item {
            TreeItem::Group(inner) => self.nodes.get(*inner).and_then(|node| node.rank.as_deref()),
            TreeItem::Results(_) => None,
        };
        if items.iter().any(|item| rank(item).is_some()) {
            items.sort_by(|one, other| rank(one).is_none().cmp(&rank(other).is_none()).then_with(|| rank(one).cmp(&rank(other))));
        }
        let results = self.nodes.get_mut(position).map_or_default(|node| mem::take(&mut node.results));
        Some(OpenGroup { items: items.into_iter(), results: results.into_iter(), row })
    }
}

#[cfg(test)]
#[path = "../tests/unit/group_tree.rs"]
mod tests;
