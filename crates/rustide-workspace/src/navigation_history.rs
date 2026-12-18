//! The [`NavigationHistory`] type.

use std::{
    collections::HashMap,
    mem,
    ops::Range,
    path::{Path, PathBuf},
};

use rustide_text::{ByteOffset, LineIndex, TextPosition};

use crate::NavigationPlace;

/// How many lines a caret movement or an edit must go from where it started, or from the current place, to count as
/// a jump (NAVHIST-020).
const JUMP_DISTANCE: usize = 11;

/// The places the user has been working at, oldest first, with one of them current: what Navigate Backward and
/// Navigate Forward move through (specs/shell/navigation-history.md).
///
/// The history has no limit (NAVHIST-035). Recording a place, going backward or forward and choosing a place cost the
/// same however many places it holds; following an edit costs as many steps as the edited document has places, because
/// each document's places are indexed; closing a document is one pass over the places.
#[derive(Debug, Clone, Default)]
pub struct NavigationHistory {
    /// The places, oldest first.
    places: Vec<NavigationPlace>,
    /// The index of the current place; `None` exactly when there are no places.
    current: Option<usize>,
    /// The indexes of each document's places in `places`, in increasing order, by document.
    document_places: HashMap<PathBuf, Vec<usize>>,
}

impl NavigationHistory {
    /// Creates an empty history.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the places, oldest first.
    pub fn places(&self) -> &[NavigationPlace] {
        &self.places
    }

    /// Returns the index of the current place in [`Self::places`], or `None` when the history is empty.
    pub const fn current_index(&self) -> Option<usize> {
        self.current
    }

    /// Returns the current place, or `None` when the history is empty.
    pub fn current(&self) -> Option<&NavigationPlace> {
        self.current.and_then(|index| self.places.get(index))
    }

    /// Returns whether Navigate Backward has a place to go to (NAVHIST-003, NAVHIST-030).
    pub const fn can_navigate_backward(&self) -> bool {
        matches!(self.current, Some(index) if index > 0)
    }

    /// Returns whether Navigate Forward has a place to go to (NAVHIST-003, NAVHIST-031).
    pub fn can_navigate_forward(&self) -> bool {
        self.current.is_some_and(|index| index.saturating_add(1) < self.places.len())
    }

    /// Records a jump from `left`, where the caret was, or from nowhere, to `reached` (NAVHIST-021): every place
    /// Navigate Forward could reach is dropped; `left` replaces the current place when the two are near each other
    /// and is added after it otherwise; then `reached` becomes the current place, replacing the current one instead
    /// when both are on the same line of the same document or in the same tool window.
    pub fn record_jump(&mut self, left: Option<NavigationPlace>, reached: NavigationPlace) {
        self.drop_forward_places();
        if let Some(left) = left {
            match self.current {
                Some(index) if self.places.get(index).is_some_and(|current| current.is_near(&left, JUMP_DISTANCE)) => self.replace(index, left),
                Some(_) | None => self.push(left),
            }
        }
        match self.current {
            Some(index) if self.places.get(index).is_some_and(|current| current.is_same_line_as(&reached)) => self.replace(index, reached),
            Some(_) | None => self.push(reached),
        }
    }

    /// Records a single caret movement from `from` to `to`: a jump when it ends 11 or more lines away, or in another
    /// document (NAVHIST-020). Shorter movements record nothing, however many of them add up.
    pub fn record_caret_movement(&mut self, from: NavigationPlace, to: NavigationPlace) {
        if !from.is_near(&to, JUMP_DISTANCE) {
            self.record_jump(Some(from), to);
        }
    }

    /// Records an edit whose caret ended at `place`: a jump to it when it is 11 or more lines from the current place,
    /// or in another document (NAVHIST-020).
    pub fn record_edit(&mut self, place: NavigationPlace) {
        if !self.current().is_some_and(|current| current.is_near(&place, JUMP_DISTANCE)) {
            self.record_jump(None, place);
        }
    }

    /// Makes the place before the current one current and returns it, or returns `None` and changes nothing when there
    /// is none (NAVHIST-030). When `caret` is in the current place's document or tool window, it first replaces the
    /// current place, so that Navigate Forward comes back to it.
    pub fn navigate_backward(&mut self, caret: Option<NavigationPlace>) -> Option<NavigationPlace> {
        let target = self.current.filter(|index| *index > 0)?.saturating_sub(1);
        self.move_to(target, caret)
    }

    /// Makes the place after the current one current and returns it, or returns `None` and changes nothing when there
    /// is none (NAVHIST-031). `caret` updates the current place first, as for [`Self::navigate_backward`].
    pub fn navigate_forward(&mut self, caret: Option<NavigationPlace>) -> Option<NavigationPlace> {
        let target = self.current?.saturating_add(1);
        if target >= self.places.len() {
            return None;
        }
        self.move_to(target, caret)
    }

    /// Makes the place at `index` in [`Self::places`] current and returns it, keeping every place (NAVHIST-013). The
    /// current place itself is returned as recorded, whatever `caret` says; any other is reached after `caret` updated
    /// the current place, as for [`Self::navigate_backward`]. An index past the last place returns `None` and changes
    /// nothing.
    pub fn go_to(&mut self, index: usize, caret: Option<NavigationPlace>) -> Option<NavigationPlace> {
        if index >= self.places.len() {
            return None;
        }
        if self.current == Some(index) {
            return self.places.get(index).cloned();
        }
        self.move_to(index, caret)
    }

    /// Replaces the current place with `place` when both are in the same document or tool window, as when the item
    /// selected in the tool window the user works in changes; does nothing otherwise. Nothing is dropped or added.
    pub fn update_current(&mut self, place: NavigationPlace) {
        if let Some(current) = self.current
            && self.places.get(current).is_some_and(|existing| existing.is_in_same_container_as(&place))
        {
            self.replace(current, place);
        }
    }

    /// Moves the places of the document at `path` through an edit that replaced the text from `replaced.start` to
    /// `replaced.end` with text ending at `new_end` (NAVHIST-023): places after the edit move with their text, and places
    /// inside the replaced text move to its start. An inverted range changes nothing.
    pub fn map_through_edit(&mut self, path: &Path, replaced: Range<TextPosition>, new_end: TextPosition) {
        if replaced.start > replaced.end {
            return;
        }
        let Some(indexes) = self.document_places.get(path) else { return };
        for index in indexes {
            if let Some(NavigationPlace::Document { position, .. }) = self.places.get_mut(*index) {
                *position = mapped_position(*position, &replaced, new_end);
            }
        }
    }

    /// Removes every place of the document at `path`, as closing it does (NAVHIST-036). When the current place was one
    /// of them, the newest remaining place before it becomes current, or the oldest remaining one when none is before
    /// it. Equal places left next to each other become one.
    pub fn remove_document(&mut self, path: &Path) {
        if !self.document_places.contains_key(path) {
            return;
        }
        let old_current = self.current;
        let mut kept: Vec<NavigationPlace> = Vec::with_capacity(self.places.len());
        let mut kept_current = None;
        let mut kept_before_current = None;
        for (index, place) in self.places.drain(..).enumerate() {
            if matches!(&place, NavigationPlace::Document { path: place_path, .. } if place_path == path) {
                continue;
            }
            if !kept.last().is_some_and(|previous| previous.is_same_line_as(&place)) {
                kept.push(place);
            }
            let kept_index = kept.len().saturating_sub(1);
            if Some(index) == old_current {
                kept_current = Some(kept_index);
            } else if old_current.is_some_and(|current| index < current) {
                kept_before_current = Some(kept_index);
            }
        }
        self.current = kept_current.or(kept_before_current).or_else(|| (!kept.is_empty()).then_some(0));
        self.places = kept;
        self.rebuild_document_places();
    }

    /// Moves every place of the document at `from` to the document at `to`, as renaming or moving it does
    /// (NAVHIST-038).
    pub fn rename_document(&mut self, from: &Path, to: &Path) {
        if from == to {
            return;
        }
        let Some(moved) = self.document_places.remove(from) else { return };
        for index in &moved {
            if let Some(NavigationPlace::Document { path, .. }) = self.places.get_mut(*index) {
                *path = to.to_path_buf();
            }
        }
        let merged = match self.document_places.remove(to) {
            Some(existing) => merge_sorted(&existing, &moved),
            None => moved,
        };
        self.document_places.insert(to.to_path_buf(), merged);
    }

    /// Removes every place, as closing the solution or opening another one does (NAVHIST-037).
    pub fn clear(&mut self) {
        self.places.clear();
        self.current = None;
        self.document_places.clear();
    }

    /// Updates the current place with `caret` when it is in the same document or tool window, then makes the place at
    /// `index` current and returns it.
    fn move_to(&mut self, index: usize, caret: Option<NavigationPlace>) -> Option<NavigationPlace> {
        if let (Some(current), Some(caret)) = (self.current, caret)
            && self.places.get(current).is_some_and(|place| place.is_in_same_container_as(&caret))
        {
            self.replace(current, caret);
        }
        self.current = Some(index);
        self.places.get(index).cloned()
    }

    /// Drops every place after the current one.
    fn drop_forward_places(&mut self) {
        let keep = self.current.map_or(0, |index| index.saturating_add(1));
        while self.places.len() > keep {
            if let Some(NavigationPlace::Document { path, .. }) = self.places.pop()
                && let Some(indexes) = self.document_places.get_mut(&path)
            {
                indexes.pop();
                if indexes.is_empty() {
                    self.document_places.remove(&path);
                }
            }
        }
    }

    /// Adds `place` after every other place and makes it current.
    fn push(&mut self, place: NavigationPlace) {
        let index = self.places.len();
        if let NavigationPlace::Document { path, .. } = &place {
            self.index_document_place(path, index);
        }
        self.places.push(place);
        self.current = Some(index);
    }

    /// Replaces the place at `index` with `place`.
    fn replace(&mut self, index: usize, place: NavigationPlace) {
        let Some(slot) = self.places.get_mut(index) else { return };
        let old = mem::replace(slot, place);
        let (old_path, new_path) = (document_path(&old), self.places.get(index).and_then(document_path));
        if old_path == new_path {
            return;
        }
        if let Some(old_path) = old_path
            && let Some(indexes) = self.document_places.get_mut(old_path)
        {
            if let Ok(position) = indexes.binary_search(&index) {
                indexes.remove(position);
            }
            if indexes.is_empty() {
                self.document_places.remove(old_path);
            }
        }
        if let Some(new_path) = new_path.map(Path::to_path_buf) {
            self.index_document_place(&new_path, index);
        }
    }

    /// Adds `index` to the indexes of the places of the document at `path`, keeping them in order.
    fn index_document_place(&mut self, path: &Path, index: usize) {
        match self.document_places.get_mut(path) {
            Some(indexes) => {
                let position = indexes.partition_point(|existing| *existing < index);
                indexes.insert(position, index);
            }
            None => {
                self.document_places.insert(path.to_path_buf(), vec![index]);
            }
        }
    }

    /// Indexes every document place again, after places were removed.
    fn rebuild_document_places(&mut self) {
        self.document_places.clear();
        for (index, place) in self.places.iter().enumerate() {
            if let NavigationPlace::Document { path, .. } = place {
                match self.document_places.get_mut(path) {
                    Some(indexes) => indexes.push(index),
                    None => {
                        self.document_places.insert(path.clone(), vec![index]);
                    }
                }
            }
        }
    }
}

/// Returns the document path of `place`, or `None` for a tool window.
fn document_path(place: &NavigationPlace) -> Option<&Path> {
    match place {
        NavigationPlace::Document { path, .. } => Some(path),
        NavigationPlace::ToolWindow { .. } => None,
    }
}

/// Returns `position` moved through an edit that replaced `replaced` with text ending at `new_end`.
pub(crate) fn mapped_position(position: TextPosition, replaced: &Range<TextPosition>, new_end: TextPosition) -> TextPosition {
    if position < replaced.start {
        return position;
    }
    if position < replaced.end {
        return replaced.start;
    }
    let old_end = replaced.end;
    if position.line == old_end.line {
        let column = position.offset_in_line.get().saturating_sub(old_end.offset_in_line.get());
        return TextPosition::new(new_end.line, ByteOffset::new(new_end.offset_in_line.get().saturating_add(column)));
    }
    let line = position.line.get().saturating_sub(old_end.line.get()).saturating_add(new_end.line.get());
    TextPosition::new(LineIndex::new(line), position.offset_in_line)
}

/// Returns the increasing indexes of `first` and `second`, both increasing, merged.
fn merge_sorted(first: &[usize], second: &[usize]) -> Vec<usize> {
    let mut merged: Vec<usize> = first.iter().chain(second).copied().collect();
    merged.sort_unstable();
    merged.dedup();
    merged
}

#[cfg(test)]
#[path = "../tests/unit/navigation_history.rs"]
mod tests;
