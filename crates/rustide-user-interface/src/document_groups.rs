//! The [`DocumentGroups`] type.

use crate::SplitAxis;

/// The number of a group of documents, unique within its document well.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub(crate) struct DocumentGroupId(u64);

/// The groups of a document well: how they stand, and how they share its room (DOCWELL-077). There is one at least. Which documents are in which is known by
/// the documents.
#[derive(Debug, Clone)]
pub(crate) struct DocumentGroups {
    /// How the groups stand. It says nothing while there is one.
    axis: SplitAxis,
    /// The groups, from left to right or from top to bottom.
    groups: Vec<DocumentGroup>,
    /// The number of the last group.
    last_id: u64,
}

/// A group and its share of the room.
#[derive(Debug, Clone, Copy)]
struct DocumentGroup {
    /// Its number.
    id: DocumentGroupId,
    /// Its share, relative to the sum of all.
    weight: f32,
}

impl Default for DocumentGroups {
    fn default() -> Self {
        Self { axis: SplitAxis::Row, groups: vec![DocumentGroup { id: DocumentGroupId::default(), weight: 1.0 }], last_id: 0 }
    }
}

impl DocumentGroups {
    /// Returns the groups in their order.
    pub(crate) fn ids(&self) -> impl Iterator<Item = DocumentGroupId> + Clone {
        self.groups.iter().map(|group| group.id)
    }

    /// Returns the first group.
    pub(crate) fn first(&self) -> DocumentGroupId {
        self.groups.first().map(|group| group.id).unwrap_or_default()
    }

    /// Returns the group at `index` in their order.
    pub(crate) fn at(&self, index: usize) -> Option<DocumentGroupId> {
        self.groups.get(index).map(|group| group.id)
    }

    /// Returns the place of the group `id` in their order.
    pub(crate) fn index_of(&self, id: DocumentGroupId) -> Option<usize> {
        self.groups.iter().position(|group| group.id == id)
    }

    /// Returns the group after `id`, or the one before it when `is_forward` is false. It does not go round (DOCWELL-082).
    pub(crate) fn neighbor(&self, id: DocumentGroupId, is_forward: bool) -> Option<DocumentGroupId> {
        let index = self.index_of(id)?;
        self.at(if is_forward { index.checked_add(1)? } else { index.checked_sub(1)? })
    }

    /// Returns how the groups stand, or `None` while there is one.
    pub(crate) fn axis(&self) -> Option<SplitAxis> {
        (self.groups.len() > 1).then_some(self.axis)
    }

    /// Returns the share of the group `id`, where all together have 1.
    pub(crate) fn share(&self, id: DocumentGroupId) -> f32 {
        let all: f32 = self.groups.iter().map(|group| group.weight).sum();
        self.groups.iter().find(|group| group.id == id).map_or(0.0, |group| group.weight / all)
    }

    /// Returns whether another group can stand beside one along `axis`: all of them stand in the same direction (DOCWELL-077).
    pub(crate) fn can_part_along(&self, axis: SplitAxis) -> bool {
        self.axis().is_none_or(|current| current == axis)
    }

    /// Adds a group directly after `id` along `axis`, which gets half of the room of `id`, and returns it (DOCWELL-081). Returns `None` when there is no such
    /// group, or when the groups stand the other way.
    pub(crate) fn part(&mut self, id: DocumentGroupId, axis: SplitAxis) -> Option<DocumentGroupId> {
        let index = self.index_of(id).filter(|_| self.can_part_along(axis))?;
        let parted = self.groups.get_mut(index)?;
        parted.weight /= 2.0;
        let weight = parted.weight;
        let added = self.next_id();
        self.axis = axis;
        self.groups.insert(index + 1, DocumentGroup { id: added, weight });
        Some(added)
    }

    /// Lets the groups stand along `axis` with `weights` in place of the only one, which becomes the first of them. Nothing happens while there are several.
    pub(crate) fn arrange(&mut self, axis: SplitAxis, weights: &[f32]) {
        let Some((first, others)) = weights.split_first().filter(|_| self.groups.len() == 1) else { return };
        self.axis = axis;
        for group in &mut self.groups {
            group.weight = *first;
        }
        for weight in others {
            let id = self.next_id();
            self.groups.push(DocumentGroup { id, weight: *weight });
        }
    }

    /// Takes out the groups that `is_kept` does not hold for, whose room the others get. When it holds for none, the first one stays (DOCWELL-083).
    pub(crate) fn retain(&mut self, is_kept: impl Fn(DocumentGroupId) -> bool) {
        if self.ids().any(&is_kept) {
            self.groups.retain(|group| is_kept(group.id));
        } else {
            self.groups.truncate(1);
        }
    }

    /// Returns the number of the next group.
    const fn next_id(&mut self) -> DocumentGroupId {
        self.last_id += 1;
        DocumentGroupId(self.last_id)
    }
}

#[cfg(test)]
#[path = "../tests/unit/document_groups.rs"]
mod tests;
