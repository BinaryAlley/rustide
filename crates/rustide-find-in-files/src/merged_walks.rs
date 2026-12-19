//! The [`MergedWalks`] type.

use std::{
    cmp::{Ordering, Reverse},
    collections::BinaryHeap,
    mem,
};

use crate::{file_to_search::FileToSearch, folder_walk::FolderWalk};

/// Goes through the files of several folders in the order of their paths, each once, also when one folder lies in another (FINDFILES-076). Like a single
/// [`FolderWalk`], it reads a folder only when it gets there.
#[derive(Debug)]
pub(crate) struct MergedWalks {
    /// The walks that have not given a file yet. Finding the first one can take long, so this waits until somebody asks for it.
    unread: Vec<FolderWalk>,
    /// The walks that go on, each with its next file. The first file of all is on top.
    waiting: BinaryHeap<Reverse<WaitingWalk>>,
}

/// A walk and the file that it gave last, which was not taken yet.
#[derive(Debug)]
struct WaitingWalk {
    /// The file.
    next: FileToSearch,
    /// The place of the walk's folder among the folders.
    index: usize,
    /// The walk.
    walk: FolderWalk,
}

impl MergedWalks {
    /// Creates the way through the files of `walks`.
    pub(crate) const fn new(walks: Vec<FolderWalk>) -> Self {
        Self { unread: walks, waiting: BinaryHeap::new() }
    }

    /// Puts `walk`, which is that of the folder `index`, where its next file belongs. One without a further file is at its end.
    fn go_on(&mut self, index: usize, mut walk: FolderWalk) {
        if let Some(next) = walk.next() {
            self.waiting.push(Reverse(WaitingWalk { next, index, walk }));
        }
    }

    /// Takes the first file of all.
    fn take_first(&mut self) -> Option<FileToSearch> {
        let Reverse(WaitingWalk { next, index, walk }) = self.waiting.pop()?;
        self.go_on(index, walk);
        Some(next)
    }
}

impl Iterator for MergedWalks {
    type Item = FileToSearch;

    fn next(&mut self) -> Option<FileToSearch> {
        for (index, walk) in mem::take(&mut self.unread).into_iter().enumerate() {
            self.go_on(index, walk);
        }
        let file = self.take_first()?;
        while self.waiting.peek().is_some_and(|Reverse(waiting)| waiting.next.key == file.key) {
            self.take_first();
        }
        Some(file)
    }
}

impl Ord for WaitingWalk {
    fn cmp(&self, other: &Self) -> Ordering {
        self.next.key.cmp(&other.next.key).then_with(|| self.index.cmp(&other.index))
    }
}

impl PartialOrd for WaitingWalk {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for WaitingWalk {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for WaitingWalk {}

#[cfg(test)]
#[path = "../tests/unit/merged_walks.rs"]
mod tests;
