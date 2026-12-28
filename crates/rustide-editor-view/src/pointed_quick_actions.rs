//! The quick actions at the pointer, beside the box that tells what is wrong there (QUICKACT-005): which place they are for, and whether their glyph is there.

use std::ops::Range;

use gpui::{Pixels, Point};
use rustide_language::QuickActionList;
use rustide_text::{ByteOffset, TextVersion};

use crate::{EditorView, diagnostic_lines::diagnostics_at, quick_action_application::with_submenus, quick_actions::QuickActionGlyph};

/// The place under the pointer that the quick actions are for in place of the caret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PointedPlace {
    /// The place that the box is about.
    position: ByteOffset,
    /// What was selected when the box was there last. A menu that is waited for or open goes when that is something else.
    caret: Range<ByteOffset>,
    /// The version of the text.
    version: TextVersion,
    /// Whether the language service has no fix for what is marked there, so that the actions are for the caret again.
    is_without_fix: bool,
}

impl EditorView {
    /// Takes note of the place that the box at the pointer is about. While a menu or an action is waited for, or a menu is open, the place stays what it was,
    /// and goes when the caret or the text has moved on.
    pub(crate) fn follow_pointed_place(&mut self) {
        let Some((caret, version)) = self.model().map(|model| (model.selection().range(), model.version())) else { return };
        let marked = self.marked_place_of_pointer();
        let actions = &mut self.quick_actions;
        let is_in_use = actions.menu.is_some() || actions.is_waited_for();
        let known = actions.pointed.take().filter(|pointed| pointed.version == version);
        actions.pointed = if is_in_use {
            known.filter(|pointed| pointed.caret == caret)
        } else {
            marked.map(|position| {
                let is_without_fix = known.is_some_and(|pointed| pointed.position == position && pointed.is_without_fix);
                PointedPlace { position, caret, version, is_without_fix }
            })
        };
        if actions.pointed.is_none() {
            actions.bounds_at_pointer.set(None);
        }
    }

    /// Returns the place under the pointer that the actions are for, or `None` when they are for the caret.
    pub(crate) fn pointed_place(&self) -> Option<ByteOffset> {
        self.quick_actions.pointed.as_ref().filter(|pointed| !pointed.is_without_fix).map(|pointed| pointed.position)
    }

    /// Remembers that nothing fixes what is marked at the pointer, for as long as its box is open.
    pub(crate) const fn note_missing_fix(&mut self) {
        if let Some(pointed) = &mut self.quick_actions.pointed {
            pointed.is_without_fix = true;
        }
    }

    /// Returns whether `list` has a fix for something that is marked at `position`.
    pub(crate) fn has_fix_at(&self, list: &QuickActionList, position: ByteOffset) -> bool {
        let Some(model) = self.model() else { return false };
        let marked = diagnostics_at(model, position, false);
        let touches = |fixed: &Range<ByteOffset>| marked.iter().any(|mark| fixed.start <= mark.range.end && mark.range.start <= fixed.end);
        with_submenus(&list.actions).into_iter().filter_map(|action| action.diagnostic.as_ref()).any(|diagnostic| touches(&diagnostic.range))
    }

    /// Returns the glyph at the pointer, or `None` when there is none: it is there as long as its box or its menu is open.
    pub(crate) fn quick_action_glyph_at_pointer(&self) -> Option<QuickActionGlyph> {
        let offered = self.quick_actions.offered_at_pointer.as_ref()?;
        let is_beside_box = || self.marked_place_of_pointer().is_some() && self.pointed_place() == offered.position_at_pointer();
        if self.quick_actions.is_menu_of(offered) || is_beside_box() { offered.glyph() } else { None }
    }

    /// Returns whether `place` in the window is on the glyph at the pointer or on the link in its box, where a press is for the quick actions.
    pub(crate) fn is_on_quick_actions_at_pointer(&self, place: Point<Pixels>) -> bool {
        let drawn = [self.quick_actions.bounds_at_pointer.get(), self.quick_actions.link_bounds.get()];
        self.quick_action_glyph_at_pointer().is_some() && drawn.into_iter().flatten().any(|bounds| bounds.contains(&place))
    }
}
