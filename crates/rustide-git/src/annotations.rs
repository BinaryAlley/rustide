//! The [`Annotations`] type: who changed each line of a shown text last (GITLINK-040, GITLINK-042).

use std::{
    collections::HashSet,
    ops::Range,
    sync::{Arc, atomic::AtomicBool},
};

use rustide_text::{ByteOffset, LineIndex, TextComparison, TextSnapshot, WhiteSpaceAtEnds};

use crate::{AnnotatedCommit, AnnotatedLines, RepositoryPath, StoredText};

/// Where a line of the shown text comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineOrigin {
    /// The commit has it: the line that Git counts there, from 0.
    Committed(usize),
    /// It was added or changed since.
    Changed,
    /// It is the empty one behind the last line break, which Git does not count.
    End,
}

/// What is known of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LineNote {
    /// Git has not told yet who changed it, or could not.
    Awaited,
    /// It was added or changed since the commit.
    NotCommitted,
    /// A commit changed it last.
    Committed {
        /// What Git said of it and the lines beside it.
        told: Arc<AnnotatedLines>,
        /// The number of the line in the file as that commit has it, from 0.
        original_line: usize,
    },
    /// It is the empty line at the end, which nobody has written.
    End,
}

/// Lines that follow each other and have the same note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AnnotationBlock {
    /// The lines of the shown text, from 0.
    pub(crate) lines: Range<usize>,
    /// The commit, or `None` for lines that are not committed.
    pub(crate) commit: Option<Arc<AnnotatedCommit>>,
}

/// The notes beside the lines of a shown text, as far as Git has told them. Reading one takes no longer in a long text than in a short one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Annotations {
    /// Where each line comes from.
    origins: Arc<[LineOrigin]>,
    /// What Git said of each line that it counts.
    told: Vec<Option<Arc<AnnotatedLines>>>,
    /// The blocks, in the order of the lines. Lines that Git has not told of are in none.
    blocks: Vec<AnnotationBlock>,
}

/// The notes while they come. It is kept away from the user interface thread, which gets [`Annotations`] of it now and then.
#[derive(Debug)]
pub(crate) struct ArrivingAnnotations {
    /// Where each line comes from.
    origins: Arc<[LineOrigin]>,
    /// What Git said of each line that it counts.
    told: Vec<Option<Arc<AnnotatedLines>>>,
}

impl ArrivingAnnotations {
    /// Compares `shown` with `stored`, which the notes are asked for. This takes about as long as the texts are, so it belongs on a background thread.
    pub(crate) fn new(stored: &StoredText, shown: &TextSnapshot) -> Self {
        Self { origins: line_origins(stored, shown), told: vec![None; stored.line_count()] }
    }

    /// Returns the lines that Git is asked about first, so that those of the shown text in `visible` have their notes soon.
    pub(crate) fn first_lines(&self, visible: &Range<usize>) -> Option<Range<usize>> {
        let in_view = self.origins.iter().skip(visible.start).take(visible.len());
        let mut committed = in_view.filter_map(|origin| if let LineOrigin::Committed(line) = origin { Some(*line) } else { None });
        let first = committed.next()?;
        Some(first..committed.next_back().unwrap_or(first).saturating_add(1))
    }

    /// Takes in what Git said of some lines.
    pub(crate) fn take(&mut self, lines: AnnotatedLines) {
        let range = lines.lines.clone();
        let told = Arc::new(lines);
        for place in self.told.iter_mut().skip(range.start).take(range.len()) {
            *place = Some(Arc::clone(&told));
        }
    }

    /// Returns whether Git has told of every line.
    pub(crate) fn is_complete(&self) -> bool {
        self.told.iter().all(Option::is_some)
    }

    /// Returns what is known by now.
    pub(crate) fn to_annotations(&self) -> Annotations {
        let mut annotations = Annotations { origins: Arc::clone(&self.origins), told: self.told.clone(), blocks: Vec::new() };
        annotations.blocks = annotations.found_blocks();
        annotations
    }
}

impl Annotations {
    /// Returns how many lines can have a note: all but the empty one at the end, which nobody has written.
    pub(crate) fn noted_line_count(&self) -> usize {
        self.origins.len().saturating_sub(usize::from(self.origins.last() == Some(&LineOrigin::End)))
    }

    /// Returns the blocks, in the order of the lines.
    pub(crate) fn blocks(&self) -> &[AnnotationBlock] {
        &self.blocks
    }

    /// Returns the paths that the file had when its lines were written, and right before that, each once. In a long text this takes a while.
    pub(crate) fn paths(&self) -> HashSet<&RepositoryPath> {
        self.told.iter().flatten().flat_map(|told| [Some(&told.path), told.previous.as_ref().map(|previous| &previous.path)]).flatten().collect()
    }

    /// Returns the block that `line` of the shown text is in, if it is in one.
    pub(crate) fn block_at(&self, line: usize) -> Option<&AnnotationBlock> {
        self.blocks.get(self.blocks.partition_point(|block| block.lines.end <= line)).filter(|block| block.lines.contains(&line))
    }

    /// Returns what is known of `line` of the shown text, or `None` past its last one.
    pub(crate) fn note(&self, line: usize) -> Option<LineNote> {
        Some(match *self.origins.get(line)? {
            LineOrigin::Changed => LineNote::NotCommitted,
            LineOrigin::End => LineNote::End,
            LineOrigin::Committed(committed) => match self.told.get(committed).and_then(Option::as_ref) {
                Some(told) => {
                    let original_line = told.original_first_line.saturating_add(committed.saturating_sub(told.lines.start));
                    LineNote::Committed { told: Arc::clone(told), original_line }
                }
                None => LineNote::Awaited,
            },
        })
    }

    /// Puts lines with the same commit that follow each other together.
    fn found_blocks(&self) -> Vec<AnnotationBlock> {
        let mut blocks: Vec<AnnotationBlock> = Vec::new();
        for (line, origin) in self.origins.iter().enumerate() {
            let commit = match *origin {
                LineOrigin::Changed => None,
                LineOrigin::End => continue,
                LineOrigin::Committed(committed) => match self.told.get(committed).and_then(Option::as_ref) {
                    Some(told) => Some(&told.commit),
                    None => continue,
                },
            };
            let next = line.saturating_add(1);
            match blocks.last_mut() {
                Some(last) if last.lines.end == line && last.commit.as_ref().map(|known| &known.id) == commit.map(|known| &known.id) => last.lines.end = next,
                Some(_) | None => blocks.push(AnnotationBlock { lines: line..next, commit: commit.cloned() }),
            }
        }
        blocks
    }
}

/// Returns where each line of `shown` comes from. Lines that differ only in how they end, or in white space at their ends, are the same (GITLINK-042).
fn line_origins(stored: &StoredText, shown: &TextSnapshot) -> Arc<[LineOrigin]> {
    let committed = TextSnapshot::new(&stored.text, shown.version());
    let counted = counted_lines(stored, &committed);
    // Nobody stops the comparison, so there always is one.
    let compared = TextComparison::try_new(&committed, shown, WhiteSpaceAtEnds::Ignored, &AtomicBool::new(false));
    let mut origins = vec![LineOrigin::Changed; shown.line_count()];
    let rows = compared.iter().flat_map(|comparison| (0..comparison.row_count()).filter_map(|row| comparison.row(row)));
    for row in rows.filter(|row| row.is_equal) {
        let (Some(left), Some(right)) = (row.left, row.right) else { continue };
        if let (Some(place), Some(line)) = (origins.get_mut(right.get()), counted.get(left.get())) {
            *place = LineOrigin::Committed(*line);
        }
    }
    if shown.line_length(shown.last_line()).is_some_and(|length| length.get() == 0)
        && let Some(place) = origins.last_mut()
    {
        *place = LineOrigin::End;
    }
    origins.into()
}

/// Returns for each line of `committed`, the snapshot of `stored`, which of the lines that Git counts it is in. Git knows no line that ends with a carriage
/// return alone, so several can be in one.
fn counted_lines(stored: &StoredText, committed: &TextSnapshot) -> Vec<usize> {
    let mut feeds = stored.text.bytes().enumerate().filter(|(_, byte)| *byte == b'\n').map(|(offset, _)| offset).peekable();
    let mut counted = 0_usize;
    (0..committed.line_count())
        .map(|line| {
            let start = committed.line_start(LineIndex::new(line)).map_or(0, ByteOffset::get);
            while feeds.next_if(|feed| *feed < start).is_some() {
                counted = counted.saturating_add(1);
            }
            counted
        })
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/annotations.rs"]
mod tests;
