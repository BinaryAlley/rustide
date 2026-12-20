//! How [`DocumentSearch`] knows the part of the document that the box searches: the selection it began with (QUICKFIND-034), or the block around the caret
//! (QUICKFIND-038), which is worked out in the background.

use std::{collections::VecDeque, mem, ops::Range, sync::Arc};

use gpui::{App, AppContext as _, Context, SharedString};
use rustide_editor::{TextBlock, TextMarks};
use rustide_text::{Bias, ByteOffset, TextSnapshot, TextVersion};
use rustide_text_search::SearchedParts;
use rustide_user_interface::{DocumentEntry, UndoDirection};

use crate::{
    box_place::BoxPlace,
    document_search::DocumentSearch,
    search_step::{SearchStep, StepPlace},
    searched_area::{KnownBlocks, NextSteps, SearchedArea},
};

/// The number that stands for the whole document, which no area has.
pub(crate) const WHOLE_DOCUMENT: u64 = 0;

/// What is known about the block around the caret.
enum BlockAtCaret<'search> {
    /// The blocks of the text as it is now are not known yet.
    Unknown,
    /// There is none.
    Nowhere,
    /// This one is the innermost.
    Known(&'search TextBlock),
}

impl DocumentSearch {
    /// Returns whether something is selected.
    pub(crate) fn has_selection(&self, app: &App) -> bool {
        self.selected_parts(app).is_some()
    }

    /// Returns the places that are offered now. The one where the box looks is always among them, unless it is gone.
    pub(crate) fn offered_places(&self, app: &App) -> Vec<BoxPlace> {
        let present = self.place();
        let has_selection = present == Some(BoxPlace::Selection) || self.has_selection(app);
        let has_block = present == Some(BoxPlace::CurrentBlock) || matches!(self.block_at_caret(app), BlockAtCaret::Known(_));
        let active = self.documents.read(app).active().map(DocumentEntry::path);
        BoxPlace::offered(&self.text, self.text.path().or(active), (has_selection, has_block), app)
    }

    /// Returns what the box calls `place`: a block with its declaration (QUICKFIND-038).
    pub(crate) fn place_label(&self, place: BoxPlace, app: &App) -> SharedString {
        let label = match (place, self.area(), self.block_at_caret(app)) {
            (BoxPlace::CurrentBlock, Some(area), _) if self.place() == Some(place) && !area.label.is_empty() => &area.label,
            (BoxPlace::CurrentBlock, _, BlockAtCaret::Known(block)) => &block.label,
            _ => return place.label().into(),
        };
        format!("{} ({label})", place.label()).into()
    }

    /// Returns the range from the first to the last letter of the part that is searched, or `None` when it is not just a part, or nothing is left of it.
    pub(crate) fn searched_range(&self) -> Option<Range<ByteOffset>> {
        self.area()?.parts()?.extent()
    }

    /// Returns where a box looks that is opened now, when the user chose `last_place` last (QUICKFIND-030). `begins_with_selection` says whether what is
    /// selected is to be searched. An open box keeps its place, but looks in the document for a match or a part of a line that is selected.
    pub(crate) fn place_to_open(&self, begins_with_selection: bool, last_place: BoxPlace, app: &App) -> BoxPlace {
        match self.place() {
            _ if begins_with_selection => BoxPlace::Selection,
            Some(BoxPlace::Selection) if self.has_selection(app) => self.text.whole(),
            Some(present) => present,
            // What was chosen for a document is not for a tool window (QUICKFIND-036).
            None if self.text.path().is_none() => self.text.whole(),
            // Whether there is a block is not known before the box is open.
            None if last_place == BoxPlace::CurrentBlock || self.offered_places(app).contains(&last_place) => last_place,
            None => self.text.whole(),
        }
    }

    /// Returns whether so much is selected that opening the box limits the search to it: several lines or a rectangle (QUICKFIND-034).
    pub(crate) fn has_selected_lines(&self, app: &App) -> bool {
        if self.surface.caret_count(app) != Some(1) {
            return self.surface.selected_rectangle(app).is_some_and(|lines| lines.iter().any(|line| !line.is_empty()));
        }
        let Some((text, selected)) = self.surface.text_snapshot(app).zip(self.surface.selected_range(app)) else { return false };
        let in_lines = without_line_break(&text, &selected);
        text.position_of(in_lines.start).line != text.position_of(in_lines.end).line
    }

    /// Returns what is selected, without the places where that is nothing, or `None` when nothing is. With several carets it is what the main one selects.
    fn selected_parts(&self, app: &App) -> Option<SearchedParts> {
        self.surface.selected_parts(app)
    }

    /// Returns the area that the open box searches, or `None` when it searches the document, or places that are wider.
    pub(crate) fn area(&self) -> Option<&SearchedArea> {
        self.open.as_ref()?.area.as_ref()
    }

    /// Makes the open box look in `place` (QUICKFIND-030). It does nothing when it does already, unless nothing is left of the block that it looks in.
    pub(crate) fn set_place(&mut self, place: BoxPlace, context: &mut Context<'_, Self>) {
        self.follow_text(context);
        if self.place().is_some_and(|present| present != place) || self.area().is_some_and(SearchedArea::is_gone) {
            if place != BoxPlace::CurrentBlock {
                self.give_up_unknown_blocks(context);
            }
            self.begin_place(place, context);
            self.go_on(context);
            context.notify();
        }
    }

    /// Makes the open box look in `place` as it is now, without searching yet. Where there is no such place, it is the document.
    pub(crate) fn begin_place(&mut self, place: BoxPlace, context: &mut Context<'_, Self>) {
        // A document that still loads has no text yet, and so no part either.
        let version = self.surface.text_snapshot(context).map(|text| text.version());
        let number = self.next_area_number();
        match place {
            BoxPlace::Selection => {
                let area = self.selected_parts(context).zip(version).map(|(parts, known)| SearchedArea::of_selection(number, parts, known));
                self.put_area(if area.is_some() { place } else { self.text.whole() }, area, context);
            }
            BoxPlace::CurrentBlock => {
                self.put_area(place, Some(SearchedArea::of_unknown_block(number, version.unwrap_or_default())), context);
                self.follow_caret(context);
            }
            BoxPlace::CurrentDocument | BoxPlace::CurrentWindow | BoxPlace::AllOpenDocuments | BoxPlace::CurrentProject | BoxPlace::EntireSolution => {
                self.put_area(place, None, context);
            }
        }
    }

    /// Begins to look in the block at the caret when nothing is left of the one that the box looks in (QUICKFIND-038).
    pub(crate) fn renew_lost_block(&mut self, context: &mut Context<'_, Self>) {
        self.follow_text(context);
        if self.area().is_some_and(SearchedArea::is_gone) {
            self.begin_place(BoxPlace::CurrentBlock, context);
        }
    }

    /// Takes note that the user has put the caret elsewhere, or has clicked into the text when `has_clicked`. A block follows it, and a click ends the search
    /// in the selection.
    pub(crate) fn follow_user(&mut self, has_clicked: bool, context: &mut Context<'_, Self>) {
        match self.place() {
            Some(BoxPlace::Selection) if has_clicked => self.begin_place(self.text.whole(), context),
            Some(BoxPlace::CurrentBlock) => self.follow_caret(context),
            Some(_) | None => return,
        }
        self.go_on(context);
    }

    /// Makes the block at the caret the one that the box looks in. Where there is none the last one stays (QUICKFIND-038), or it is the document when there was
    /// none before. While the blocks are not known it waits for them.
    fn follow_caret(&mut self, context: &mut Context<'_, Self>) {
        let Some(version) = self.surface.text_snapshot(context).map(|text| text.version()) else { return };
        let number = self.next_area_number();
        let (waits, block) = match self.block_at_caret(context) {
            BlockAtCaret::Unknown => (true, None),
            BlockAtCaret::Nowhere => (false, None),
            BlockAtCaret::Known(block) => (false, Some(block.clone())),
        };
        let had_none = self.waits_for_area();
        if let Some(found) = block {
            if !self.area().is_some_and(|area| area.is(&found)) {
                self.put_area(BoxPlace::CurrentBlock, Some(SearchedArea::of_block(number, &found, version)), context);
            }
        } else if had_none && !waits {
            self.put_area(self.text.whole(), None, context);
        }
        if let Some(open) = &mut self.open {
            open.waits_for_block = waits;
        }
        context.notify();
    }

    /// Makes the open box look in `area` of the document, which is its `place`.
    fn put_area(&mut self, place: BoxPlace, area: Option<SearchedArea>, context: &mut Context<'_, Self>) {
        if let Some(open) = &mut self.open {
            open.place = place;
            open.area = area;
            open.is_nowhere = false;
            open.waits_for_block = false;
            self.draw_area(context);
        }
    }

    /// Draws the area that the box looks in, or none.
    fn draw_area(&self, context: &mut Context<'_, Self>) {
        let drawn = self.area().and_then(|area| TextMarks::new(Arc::clone(area.parts()?.ranges()), area.version()).ok());
        self.surface.set_searched_area(drawn, context);
    }

    /// Brings the area to the text as it is now (QUICKFIND-034, QUICKFIND-038). When nothing is left of a selection, the box looks in the document.
    pub(crate) fn move_area(&mut self, context: &mut Context<'_, Self>) {
        let Some(version) = self.surface.text_snapshot(context).map(|text| text.version()) else { return };
        let is_outdated = |area: &SearchedArea| area.version() != version;
        let is_box_outdated = self.area().is_some_and(is_outdated);
        if !is_box_outdated && !self.steps.iter().filter_map(SearchStep::area).any(is_outdated) {
            return;
        }
        let next = self.next_steps(context);
        let of_box = self.open.as_mut().and_then(|open| open.area.as_mut());
        for area in self.steps.iter_mut().filter_map(SearchStep::area_mut).chain(of_box).filter(|area| is_outdated(area)) {
            let before = area.version();
            area.move_to(version, next, |place, bias| self.surface.map_offset(place, before, bias, context));
        }
        if is_box_outdated {
            self.leave_or_draw_area(context);
        }
    }

    /// Draws the area where it is now. When nothing is left of a selection, the box looks in the document instead.
    fn leave_or_draw_area(&mut self, context: &mut Context<'_, Self>) {
        if self.place() == Some(BoxPlace::Selection) && self.area().is_some_and(SearchedArea::is_gone) {
            self.put_area(self.text.whole(), None, context);
        } else {
            self.draw_area(context);
        }
    }

    /// Returns where a replacement stays that the user asks for now: where the box looks (QUICKFIND-024).
    pub(crate) fn place_when_asked(&self, app: &App) -> StepPlace {
        let at_caret = || Some(StepPlace::BlockAt(self.caret(app)?, self.surface.text_snapshot(app)?.version()));
        let known = || self.area().map_or(StepPlace::Document, |area| StepPlace::Area(Box::new(area.clone())));
        if self.waits_for_block() { at_caret().unwrap_or(StepPlace::OfBox) } else { known() }
    }

    /// Tells the steps that wait for a block which one it is, once the blocks are known. Where there is none it is the place where the box looks.
    pub(crate) fn find_blocks_of_steps(&mut self, context: &Context<'_, Self>) {
        let version = self.surface.text_snapshot(context).map(|text| text.version());
        let Some(known) = self.open.as_ref().and_then(|open| open.blocks.clone()).filter(|known| Some(known.version) == version) else { return };
        for index in 0..self.steps.len() {
            let Some(StepPlace::BlockAt(caret, caret_version)) = self.steps.get(index).map(|step| step.place.clone()) else { continue };
            let caret_now = self.surface.map_offset(caret, caret_version, Bias::Right, context);
            let of_box = self.area().filter(|area| area.parts().is_some()).cloned();
            let area = match caret_now.and_then(|place| TextBlock::at(&known.blocks, place)) {
                Some(block) if !of_box.as_ref().is_some_and(|area| area.is(block)) => {
                    Some(SearchedArea::of_block(self.next_area_number(), block, known.version))
                }
                Some(_) | None => of_box,
            };
            if let Some(step) = self.steps.get_mut(index) {
                step.place = area.map_or(StepPlace::Document, |found| StepPlace::Area(Box::new(found)));
            }
        }
    }

    /// Ends the replacements that wait for a block, because nobody looks for the blocks any more. They must not replace anywhere else.
    pub(crate) fn give_up_unknown_blocks(&mut self, context: &mut Context<'_, Self>) {
        let is_waiting = |step: &SearchStep| matches!(step.place, StepPlace::BlockAt(..));
        let (ended, left): (VecDeque<_>, VecDeque<_>) = mem::take(&mut self.steps).into_iter().partition(is_waiting);
        self.steps = left;
        for step in &ended {
            self.give_up(step, "Nothing was replaced, because the block around the caret was not known yet.", context);
        }
    }

    /// Returns what Undo and Redo do next in the document.
    fn next_steps(&self, app: &App) -> NextSteps {
        self.document(app).map_or_default(|entry| {
            let next = |direction| entry.step_ids(direction, 0..1, app).first().copied();
            NextSteps { undo: next(UndoDirection::Undo), redo: next(UndoDirection::Redo) }
        })
    }

    /// Takes note that the step which Undo takes back next has replaced matches in the area `number`, which is at `after` since.
    pub(crate) fn note_replacement_in_area(&mut self, number: u64, after: &SearchedParts, context: &mut Context<'_, Self>) {
        let version = self.surface.text_snapshot(context).map(|text| text.version());
        let Some((step, version)) = self.next_steps(context).undo.zip(version) else { return };
        let of_box = self.open.as_mut().and_then(|open| open.area.as_mut());
        for area in self.steps.iter_mut().filter_map(SearchStep::area_mut).chain(of_box).filter(|area| area.number == number) {
            area.note_replacement(step, after.clone(), version);
        }
        if self.area_number() == number {
            self.leave_or_draw_area(context);
        }
    }

    /// Returns the number of the area that the box and the steps of the user search, or [`WHOLE_DOCUMENT`].
    pub(crate) fn area_number(&self) -> u64 {
        self.area().map_or(WHOLE_DOCUMENT, |area| area.number)
    }

    /// Returns where the area `number` is in the text at `version`, or `None` for the whole document. An area that is not known there has no parts.
    pub(crate) fn parts_of(&self, number: u64, version: TextVersion) -> Option<SearchedParts> {
        if number == WHOLE_DOCUMENT {
            return None;
        }
        let known = self.area().into_iter().chain(self.steps.iter().filter_map(SearchStep::area));
        let area = known.into_iter().find(|area| area.number == number && area.version() == version);
        Some(area.and_then(SearchedArea::parts).cloned().unwrap_or_else(|| SearchedParts::new([])))
    }

    /// Returns whether the box is to look in a block that is not known yet, for which everything of the user waits.
    pub(crate) fn waits_for_area(&self) -> bool {
        self.area().is_some_and(|area| area.parts().is_none())
    }

    /// Returns whether the box is to look in the block at the caret and that is not known yet, although it may still look in another one.
    pub(crate) fn waits_for_block(&self) -> bool {
        self.waits_for_area() || self.open.as_ref().is_some_and(|open| open.waits_for_block)
    }

    /// Returns a number for another area.
    const fn next_area_number(&mut self) -> u64 {
        self.last_area = self.last_area.saturating_add(1);
        self.last_area
    }

    /// Returns the innermost block around the caret.
    fn block_at_caret(&self, app: &App) -> BlockAtCaret<'_> {
        let version = self.surface.text_snapshot(app).map(|text| text.version());
        let known = self.open.as_ref().and_then(|open| open.blocks.as_ref()).filter(|known| Some(known.version) == version);
        let Some((known, caret)) = known.zip(self.caret(app)) else { return BlockAtCaret::Unknown };
        TextBlock::at(&known.blocks, caret).map_or(BlockAtCaret::Nowhere, BlockAtCaret::Known)
    }

    /// Looks for the blocks of the text in the background, if the box is open and they are not known, and none are looked for.
    pub(crate) fn find_blocks(&mut self, context: &mut Context<'_, Self>) {
        let Some((open, text)) = self.open.as_mut().zip(self.surface.text_snapshot(context)) else { return };
        let version = text.version();
        if open.finding_blocks.is_some() || open.blocks.as_ref().is_some_and(|known| known.version == version) {
            return;
        }
        let provider = self.surface.structure_provider(context);
        open.finding_blocks = Some(context.spawn(async move |search, task_context| {
            let blocks = task_context.background_spawn(async move { TextBlock::all_in(&text, provider.as_deref()).into() }).await;
            if search.update(task_context, |this, update_context| this.take_blocks(KnownBlocks { version, blocks }, update_context)).is_err() {
                tracing::debug!("the blocks of a document were found after it was closed");
            }
        }));
    }

    /// Takes over `known`, the blocks of the document, and goes on with what waited for them.
    fn take_blocks(&mut self, known: KnownBlocks, context: &mut Context<'_, Self>) {
        let Some(open) = &mut self.open else { return };
        open.finding_blocks = None;
        // A declaration that was given another name has another label.
        if open.place == BoxPlace::CurrentBlock
            && let Some(area) = open.area.as_mut().filter(|area| area.version() == known.version)
            && let Some(block) = known.blocks.iter().find(|block| area.is(block))
        {
            area.label.clone_from(&block.label);
        }
        open.blocks = Some(known);
        if open.waits_for_block {
            self.follow_caret(context);
        }
        self.go_on(context);
        context.notify();
    }
}

/// Returns `selected` without the line break at its end when it is one whole line of `text`, which counts as one line (QUICKFIND-034), and otherwise as it is.
pub(crate) fn without_line_break(text: &TextSnapshot, selected: &Range<ByteOffset>) -> Range<ByteOffset> {
    let (line, behind) = (text.position_of(selected.start).line, text.position_of(selected.end).line);
    let is_whole_line = text.line_start(line) == Some(selected.start) && text.line_start(behind) == Some(selected.end);
    match text.line_end(line) {
        Some(end) if is_whole_line && behind.get() == line.get().saturating_add(1) => selected.start..end,
        Some(_) | None => selected.clone(),
    }
}
