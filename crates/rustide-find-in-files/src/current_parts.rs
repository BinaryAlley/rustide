//! The [`CurrentParts`] type.

use std::{ops::Range, path::PathBuf, sync::Arc, time::Duration};

use gpui::{App, Context, Entity, EntityId, Priority, Subscription, Task};
use rustide_editor::TextBlock;
use rustide_text::{Bias, ByteOffset, TextVersion};
use rustide_text_search::SearchedParts;
use rustide_user_interface::{DocumentEntry, DocumentWell, SettingsRegistry, TextSurfaceHandle};

use crate::{
    chosen_part::{ChosenPart, LastChosenPart},
    look_in::LookIn,
    search_choices::SearchChoices,
    searched_text_part::SearchedTextPart,
};

/// The shortest time for which nobody looks for the blocks again after they were found.
const SHORTEST_PAUSE: Duration = Duration::from_millis(100);

/// How many times as long as a look at the text nobody looks again after it. A look at a C# file of 100,000 lines takes more than a second, so that typing in
/// it would keep a thread busy all the time otherwise. This way it takes at most a fifth of one, and in a file of ordinary length nobody notices.
const PAUSE_PER_LOOK: u32 = 4;

/// The parts of the active document to which a search can be limited, as they are now (FINDFILES-087): what is selected, and the block around the caret, which
/// is worked out in the background whenever the text has changed, but only while somebody needs it ([`Self::is_needed`]). Its observers hear of it when other
/// parts are there, or another name, and not each time the caret moves.
#[derive(Debug)]
pub(crate) struct CurrentParts {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// Whether the user can see the window that shows the parts.
    is_window_shown: bool,
    /// Whether somebody asked for the blocks of the text as it is, which were not known.
    is_asked: bool,
    /// The blocks that were found last.
    blocks: Option<KnownBlocks>,
    /// Looks for the blocks, or waits for a moment after that.
    finding: Option<Task<()>>,
    /// Whether it waits.
    is_pausing: bool,
    /// Where the last find step looked.
    used: Option<UsedPart>,
    /// What was there when the observers heard of it last.
    offered: OfferedParts,
    /// Notices that another document is active, that one has changed, and that the user looks somewhere else.
    _subscriptions: Vec<Subscription>,
}

/// The blocks of a document.
#[derive(Debug)]
struct KnownBlocks {
    /// The document.
    surface_id: EntityId,
    /// The version of its text.
    version: TextVersion,
    /// The blocks, as [`TextBlock::all_in`] orders them.
    blocks: Arc<[TextBlock]>,
}

/// Where a find step looked. Each step selects a match, so the next one looks in the same place until something else is selected (QUICKFIND-034).
#[derive(Debug)]
struct UsedPart {
    /// What was chosen.
    chosen: ChosenPart,
    /// The part.
    part: SearchedTextPart,
    /// The document.
    surface: TextSurfaceHandle,
    /// What was selected when the step ended, or when it began while it runs.
    selected: Range<ByteOffset>,
    /// The version of the text at that time.
    version: TextVersion,
}

/// What the window shows of the parts.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct OfferedParts {
    /// The path of the document.
    path: Option<PathBuf>,
    /// Whether something is selected, or was when the steps began to look in it.
    has_selection: bool,
    /// The name of the block around the caret, if there is one.
    block: Option<Arc<str>>,
}

/// A part of the active document that is there.
#[derive(Debug)]
pub(crate) struct FoundPart {
    /// The part.
    pub(crate) part: SearchedTextPart,
    /// Where it is in the text as it is now.
    pub(crate) parts: SearchedParts,
    /// Whether the steps begin at its edge, because it was selected and no step has looked in it yet.
    pub(crate) begins_at_edge: bool,
}

/// Why a part of the active document cannot be searched, in a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MissingPart {
    /// There is none.
    Nowhere(&'static str),
    /// Nobody can tell yet, or may know.
    Unknown(String),
}

impl MissingPart {
    /// Returns why the part cannot be searched.
    pub(crate) fn into_reason(self) -> String {
        match self {
            Self::Nowhere(reason) => reason.to_owned(),
            Self::Unknown(reason) => reason,
        }
    }
}

impl CurrentParts {
    /// Creates the parts of the active one of `documents`.
    pub(crate) fn new(documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = vec![
            context.observe(documents, |this, _, observer_context| this.follow(observer_context)),
            context.observe_global::<SettingsRegistry>(Self::find_blocks),
            context.observe_global::<LastChosenPart>(Self::find_blocks),
        ];
        let mut parts = Self {
            documents: documents.clone(),
            is_window_shown: false,
            is_asked: false,
            blocks: None,
            finding: None,
            is_pausing: false,
            used: None,
            offered: OfferedParts::default(),
            _subscriptions: subscriptions,
        };
        parts.follow(context);
        parts
    }

    /// Takes note whether the user can see the window that shows the parts.
    pub(crate) fn set_window_shown(&mut self, is_shown: bool, context: &mut Context<'_, Self>) {
        self.is_window_shown = is_shown;
        self.find_blocks(context);
    }

    /// Looks for the blocks of the active document as it is now, if they are not known, so that whoever asks again can have them.
    pub(crate) fn find_once(&mut self, context: &mut Context<'_, Self>) {
        self.is_asked = true;
        self.find_blocks(context);
    }

    /// Returns whether the blocks have to be known. That takes a look at the whole text after every change of it, which nobody does for nothing: the current
    /// document is what the next search looks in, and either the window shows the name of the block or the block is the part that was chosen.
    fn is_needed(&self, app: &App) -> bool {
        let is_seen_or_chosen = self.is_window_shown || ChosenPart::chosen_last(app) == ChosenPart::CurrentBlock;
        self.is_asked || (is_seen_or_chosen && SearchChoices::look_in_chosen_last(app) == LookIn::CurrentDocument)
    }

    /// Returns the part of the active document that `chosen` stands for now, or `None` for all of it.
    ///
    /// # Errors
    ///
    /// Returns why there is none.
    pub(crate) fn find(&self, chosen: ChosenPart, app: &App) -> Result<Option<FoundPart>, MissingPart> {
        if chosen == ChosenPart::EntireDocument {
            return Ok(None);
        }
        let entry = self.documents.read(app).active().ok_or(MissingPart::Nowhere("No document is open."))?;
        let surface = entry.text_surface(app).map_err(MissingPart::Unknown)?.ok_or(MissingPart::Nowhere("The document shows no text."))?;
        if let Some(used) = self.used.as_ref().filter(|used| used.chosen == chosen && used.is_still_there(&surface, app))
            && let Ok(Some(parts)) = used.part.parts_now(app)
            && !parts.is_empty()
        {
            return Ok(Some(FoundPart { part: used.part.clone(), parts, begins_at_edge: false }));
        }
        let (parts, label) = if chosen == ChosenPart::CurrentSelection {
            let selected = surface.selected_parts(app).ok_or(MissingPart::Nowhere("Nothing is selected in the active document."))?;
            (selected, chosen.label().to_owned())
        } else {
            let blocks = self
                .blocks_of(&surface, app)
                .ok_or_else(|| MissingPart::Unknown("The block at the caret is not known yet. Try again in a moment.".to_owned()))?;
            let block = block_at_caret(blocks, entry, app).ok_or(MissingPart::Nowhere("There is no block at the caret."))?;
            (SearchedParts::new([block.range.clone()]), block_label(&block.label))
        };
        let part = SearchedTextPart::of_document(entry, parts.clone(), &label, app).map_err(MissingPart::Unknown)?;
        Ok(Some(FoundPart { part, parts, begins_at_edge: chosen == ChosenPart::CurrentSelection }))
    }

    /// Returns whether the round button of `chosen` can be used. While the blocks are looked for again it is as before.
    pub(crate) fn is_offered(&self, chosen: ChosenPart) -> bool {
        match chosen {
            ChosenPart::EntireDocument => true,
            ChosenPart::CurrentSelection => self.offered.has_selection,
            ChosenPart::CurrentBlock => self.offered.block.is_some(),
        }
    }

    /// Returns what the window calls `chosen`: a block has its name behind it. An agent does not learn that of a document that is closed to it.
    pub(crate) fn label(&self, chosen: ChosenPart, app: &App) -> String {
        let may_know = || self.documents.read(app).active().is_some_and(|entry| entry.text_surface(app).is_ok());
        let block = self.offered.block.as_ref().filter(|_| chosen == ChosenPart::CurrentBlock && may_know());
        block.map_or_else(|| chosen.label().to_owned(), |name| block_label(name))
    }

    /// Takes note that a find step looks in `part`, for which `chosen` stood, or in no part at all.
    pub(crate) fn use_part(&mut self, chosen: ChosenPart, part: Option<&SearchedTextPart>, context: &mut Context<'_, Self>) {
        self.used = part.and_then(|used| {
            let surface = used.surface();
            let (selected, version) = (surface.selected_range(context)?, surface.text_snapshot(context)?.version());
            Some(UsedPart { chosen, part: used.clone(), surface: surface.clone(), selected, version })
        });
        self.follow(context);
    }

    /// Takes note of what is selected after a find step has ended, so that this counts as the step's work and not as a choice of the user.
    pub(crate) fn note_end_of_step(&mut self, context: &mut Context<'_, Self>) {
        if let Some(used) = &mut self.used
            && let Some((selected, text)) = used.surface.selected_range(context).zip(used.surface.text_snapshot(context))
        {
            (used.selected, used.version) = (selected, text.version());
        }
        self.follow(context);
    }

    /// Takes note of what is there now, and tells the observers when that is something else than before.
    fn follow(&mut self, context: &mut Context<'_, Self>) {
        let offered = self.offered_now(context);
        if self.offered != offered {
            self.offered = offered;
            context.notify();
        }
        self.find_blocks(context);
    }

    /// Returns what the window shows of the parts as they are now.
    fn offered_now(&self, app: &App) -> OfferedParts {
        let Some((entry, surface)) = active_text(&self.documents, app) else { return OfferedParts::default() };
        let path = Some(entry.path().to_path_buf());
        let block = match self.blocks_of(&surface, app) {
            Some(blocks) => block_at_caret(blocks, entry, app).map(|block| Arc::clone(&block.label)),
            None => self.offered.block.clone().filter(|_| self.offered.path == path),
        };
        let is_searched = self.used.as_ref().is_some_and(|used| used.chosen == ChosenPart::CurrentSelection && used.is_still_there(&surface, app));
        OfferedParts { path, has_selection: is_searched || surface.selected_parts(app).is_some(), block }
    }

    /// Returns the blocks of the document of `surface` as it is now, if they are known.
    fn blocks_of(&self, surface: &TextSurfaceHandle, app: &App) -> Option<&[TextBlock]> {
        let version = surface.text_snapshot(app)?.version();
        self.blocks.as_ref().filter(|known| known.surface_id == surface.id() && known.version == version).map(|known| &*known.blocks)
    }

    /// Looks for the blocks of the active document on another thread if somebody needs them and they are not known, unless that goes on already. Between two
    /// looks is a pause, which only a question ends early.
    fn find_blocks(&mut self, context: &mut Context<'_, Self>) {
        let Some((_, surface)) = active_text(&self.documents, context).filter(|(_, surface)| self.blocks_of(surface, context).is_none()) else {
            self.is_asked = false;
            return;
        };
        let is_busy = self.finding.is_some() && !(self.is_pausing && self.is_asked);
        if is_busy || !self.is_needed(context) {
            return;
        }
        let Some(text) = surface.text_snapshot(context) else { return };
        let (surface_id, version, provider) = (surface.id(), text.version(), surface.structure_provider(context));
        let searching = context.background_executor().spawn_with_priority(Priority::Low, async move { TextBlock::all_in(&text, provider.as_deref()).into() });
        (self.is_asked, self.is_pausing) = (false, false);
        self.finding = Some(context.spawn(async move |parts, task_context| {
            let begun = task_context.background_executor().now();
            let blocks = searching.await;
            let pause = pause_after(task_context.background_executor().now().saturating_duration_since(begun));
            let taken = parts.update(task_context, |this, update_context| {
                this.is_pausing = true;
                this.blocks = Some(KnownBlocks { surface_id, version, blocks });
                this.follow(update_context);
            });
            if taken.is_err() {
                return;
            }
            task_context.background_executor().timer(pause).await;
            let gone_on = parts.update(task_context, |this, update_context| {
                this.finding = None;
                this.follow(update_context);
            });
            if gone_on.is_err() {
                tracing::debug!("the blocks of a document were found after Find in Files was closed");
            }
        }));
    }
}

impl UsedPart {
    /// Returns whether `surface` is the same document and what is selected in it is still what the step has left selected.
    fn is_still_there(&self, surface: &TextSurfaceHandle, app: &App) -> bool {
        let place = |offset, bias| surface.map_offset(offset, self.version, bias, app);
        surface.id() == self.surface.id()
            && place(self.selected.start, Bias::Left)
                .zip(place(self.selected.end, Bias::Right))
                .is_some_and(|(start, end)| surface.selected_range(app) == Some(start..end))
    }
}

/// Returns the active one of `documents` with its text, if it has one and whoever asks may know it.
fn active_text<'app>(documents: &'app Entity<DocumentWell>, app: &'app App) -> Option<(&'app DocumentEntry, TextSurfaceHandle)> {
    let entry = documents.read(app).active()?;
    Some((entry, entry.text_surface(app).ok()??))
}

/// Returns the innermost of `blocks`, which are those of the document of `entry`, around the caret there.
fn block_at_caret<'blocks>(blocks: &'blocks [TextBlock], entry: &DocumentEntry, app: &App) -> Option<&'blocks TextBlock> {
    let caret = entry.text_snapshot(app)?.offset_of(entry.caret_position(app)?);
    TextBlock::at(blocks, caret)
}

/// Returns for how long nobody looks for the blocks again after a look that took `look`.
fn pause_after(look: Duration) -> Duration {
    look.saturating_mul(PAUSE_PER_LOOK).max(SHORTEST_PAUSE)
}

/// Returns what the window and the results call the block with the name `name`.
fn block_label(name: &str) -> String {
    format!("{} ({name})", ChosenPart::CurrentBlock.label())
}

#[cfg(test)]
#[path = "../tests/unit/current_parts.rs"]
mod tests;
