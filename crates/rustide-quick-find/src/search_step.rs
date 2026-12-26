//! The [`SearchStep`] type.

use std::ops::Range;

use gpui::{App, Global};
use rustide_commands::{CommandOrigin, Guarded};
use rustide_text::{ByteOffset, ComparedSide, TextVersion};
use rustide_text_search::{ReplacementText, TextPattern, TextQuery};

use crate::{document_search::SeenText, searched_area::SearchedArea};

/// Something that waits for its turn in a text: to go to one of the matches, or to replace them.
#[derive(Debug, Clone)]
pub(crate) struct SearchStep {
    /// What it does with the matches.
    pub(crate) goal: StepGoal,
    /// What to look for, with what an agent needs to read it.
    pub(crate) query: Guarded<TextQuery>,
    /// The same, checked.
    pub(crate) pattern: TextPattern,
    /// Where it begins.
    pub(crate) start: StepStart,
    /// In which part of the text it stays.
    pub(crate) place: StepPlace,
    /// What was selected when it was asked for, if it replaces that, or `None` while a step before it can still change the selection.
    pub(crate) selected: Option<SeenText>,
}

/// In which part of the text a step stays. For a step of an agent that is always the whole text (QUICKFIND-034).
#[derive(Debug, Clone)]
pub(crate) enum StepPlace {
    /// Where the box looks when the step has its turn.
    OfBox,
    /// The whole text, as it was when a replacement was asked for.
    Document,
    /// This area, where the box looked when a replacement was asked for. It moves with edits, whatever becomes of the box (QUICKFIND-024).
    Area(Box<SearchedArea>),
    /// The block around this place in the text at this version, which was not known yet when a replacement was asked for.
    BlockAt(ByteOffset, TextVersion),
}

/// What a step does with the matches it finds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StepGoal {
    /// It shows the match, as after a letter that was typed in the box, and leaves the caret (QUICKFIND-010).
    Show,
    /// It selects the match (QUICKFIND-011).
    Select {
        /// The number of the operation.
        operation: u64,
        /// Which way it goes.
        direction: StepDirection,
        /// On whose behalf.
        origin: CommandOrigin,
        /// How many matches were replaced before it goes on to the next one, or `None` when it only looks for one. A replacement is done whether there is
        /// another match or not.
        replacement_count: Option<usize>,
    },
    /// It selects the match that lies this way, for the incremental search that runs (QUICKFIND-037). That there is none is not worth a message.
    SelectIncrementally(StepDirection),
    /// It replaces matches.
    Replace(Box<Replacement>),
}

/// The replacement of matches in a document, with everything as it was when the user or an agent asked for it (QUICKFIND-024).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Replacement {
    /// The number of the operation.
    pub(crate) operation: u64,
    /// On whose behalf.
    pub(crate) origin: CommandOrigin,
    /// What takes the place of a match.
    pub(crate) new_text: ReplacementText,
    /// Which matches are replaced.
    pub(crate) scope: ReplacementScope,
}

/// Which matches a replacement replaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReplacementScope {
    /// The selected one, after which the next one is selected (QUICKFIND-020).
    Selected,
    /// All of them (QUICKFIND-021).
    All,
}

/// Which way a step goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepDirection {
    /// To the next match.
    Next,
    /// To the previous match.
    Previous,
}

/// The way that the user went last.
#[derive(Debug)]
struct LastDirection(StepDirection);

impl Global for LastDirection {}

impl StepDirection {
    /// Returns the way that the user went last with Find Next or Find Previous, which the button in the box goes too (QUICKFIND-052).
    pub(crate) fn last(app: &App) -> Self {
        app.try_global::<LastDirection>().map_or(Self::Next, |last| last.0)
    }

    /// Returns the end of `selected` that an incremental search in this direction begins at.
    pub(crate) const fn edge_of(self, selected: &Range<ByteOffset>) -> ByteOffset {
        match self {
            Self::Next => selected.end,
            Self::Previous => selected.start,
        }
    }

    /// Makes this the way that the user went last.
    pub(crate) fn keep(self, app: &mut App) {
        app.set_global(LastDirection(self));
    }
}

/// Where a step begins. It is looked up when the matches are there, so that the step goes by the text as it is then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StepStart {
    /// The place where the search of the box began.
    Box,
    /// The caret.
    Caret,
    /// The place where the incremental search began. The match there is selected, also when it is already.
    Incremental,
    /// Beside this place in the text at this version, which is itself not gone to. It is in a removed line when the side is the left one.
    Beside(ComparedSide, Range<ByteOffset>, TextVersion),
}

impl SearchStep {
    /// Creates the step `goal` to a match of `query`, which `pattern` is made of, from `start` on, in the place where the box looks.
    pub(crate) fn new(goal: StepGoal, (query, pattern): (Guarded<TextQuery>, TextPattern), start: StepStart) -> Self {
        Self { goal, query, pattern, start, place: StepPlace::OfBox, selected: None }
    }

    /// Returns the area that the step has for itself, if it has one.
    pub(crate) fn area(&self) -> Option<&SearchedArea> {
        if let StepPlace::Area(area) = &self.place { Some(area) } else { None }
    }

    /// Returns the area that the step has for itself, to move it.
    pub(crate) fn area_mut(&mut self) -> Option<&mut SearchedArea> {
        if let StepPlace::Area(area) = &mut self.place { Some(area) } else { None }
    }

    /// Returns whether the step passes over matches with something of a removed line, as after a replacement, because they cannot be replaced (COMPARE-053).
    pub(crate) const fn passes_over_removed_lines(&self) -> bool {
        matches!(self.goal, StepGoal::Select { replacement_count: Some(_), .. })
    }

    /// Returns whether the step replaces what is selected.
    pub(crate) fn replaces_selection(&self) -> bool {
        self.replacement().is_some_and(|replacement| replacement.scope == ReplacementScope::Selected)
    }

    /// Returns whether the step belongs to what the user does in the document, and not to an agent.
    pub(crate) fn is_of_the_user(&self) -> bool {
        let origin = match &self.goal {
            StepGoal::Show | StepGoal::SelectIncrementally(_) => return true,
            StepGoal::Select { origin, .. } => origin,
            StepGoal::Replace(replacement) => &replacement.origin,
        };
        !matches!(origin, CommandOrigin::Agent(_))
    }

    /// Returns the replacement, if the step is one.
    pub(crate) const fn replacement(&self) -> Option<&Replacement> {
        match &self.goal {
            StepGoal::Show | StepGoal::Select { .. } | StepGoal::SelectIncrementally(_) => None,
            StepGoal::Replace(replacement) => Some(replacement),
        }
    }

    /// Returns the number of the operation, if it is one.
    pub(crate) const fn operation(&self) -> Option<u64> {
        match &self.goal {
            StepGoal::Show | StepGoal::SelectIncrementally(_) => None,
            StepGoal::Select { operation, .. } => Some(*operation),
            StepGoal::Replace(replacement) => Some(replacement.operation),
        }
    }

    /// Returns which way the step goes.
    pub(crate) const fn direction(&self) -> StepDirection {
        match self.goal {
            StepGoal::Show | StepGoal::Replace(_) => StepDirection::Next,
            StepGoal::Select { direction, .. } | StepGoal::SelectIncrementally(direction) => direction,
        }
    }
}
