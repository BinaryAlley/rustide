//! The [`WithheldTexts`] type.

use std::{
    collections::{HashSet, VecDeque},
    fmt,
    hash::{BuildHasher as _, RandomState},
    sync::Arc,
};

use gpui::Global;
use rustide_commands::{Guarded, ReadingNeeds};

/// How many texts are known at most (DEBUGRUN-082).
const MAXIMUM_FORM_COUNT: usize = 1_000;

/// How many bytes the texts that came from outputs can have together. The one that was used last is known in any case; a search takes no longer text out of an
/// output than [`rustide_text_search::MAXIMUM_TEXT_LENGTH`] characters.
const MAXIMUM_SOURCE_BYTES: usize = 1024 * 1024;

/// The texts that were withheld from AI agents in a search box: those that came from a sensitive output, and what a person has made of them. It says of the
/// next text in a box whether that still gives something of one of them away (DEBUGRUN-082).
///
/// All of it is in memory only, and there are never more than a fixed number. Of what a person has made of a text only a hash is kept. The form for debugging
/// has no text, so that none gets into a log.
#[derive(Default)]
pub(crate) struct WithheldTexts {
    /// Makes the hashes, with a key that no other run of the program has.
    hasher: RandomState,
    /// The texts, the one used last at the end.
    forms: VecDeque<WithheldForm>,
}

/// A text that came from a sensitive output.
struct WithheldSource {
    /// The text without capitals, as [`folded`] makes it.
    text: String,
    /// What an agent needs to read it.
    needs: ReadingNeeds,
}

/// A text that was withheld in a box.
struct WithheldForm {
    /// The hash of the text without capitals.
    hash: u64,
    /// What it was made of, which can be itself.
    source: Arc<WithheldSource>,
    /// Whether the person came back to it from something else, and it is no piece of its source. The next change is then compared less strictly.
    came_back: bool,
}

impl Global for WithheldTexts {}

impl fmt::Debug for WithheldTexts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("WithheldTexts").field("form_count", &self.forms.len()).finish_non_exhaustive()
    }
}

impl WithheldTexts {
    /// Takes note of `text`, which came from a sensitive output. A text that everybody may read is none.
    pub(crate) fn note(&mut self, text: &Guarded<String>) {
        if text.needs().is_empty() || text.unguarded().is_empty() {
            return;
        }
        let source = WithheldSource::of(text);
        let hash = self.hash_of(&source.text);
        let known = self.forms.iter().map(|form| &form.source).find(|known| known.text == source.text && known.needs == source.needs).map(Arc::clone);
        self.keep(WithheldForm { hash, source: known.unwrap_or_else(|| Arc::new(source)), came_back: false });
    }

    /// Returns what an agent needs to read `text`, which a person has made of `before` in a box, and takes note of it when that is anything.
    pub(crate) fn take_change(&mut self, before: &Guarded<String>, text: &str) -> ReadingNeeds {
        if !before.needs().is_empty() && self.form_of(&folded(before.unguarded())).is_none() {
            self.note(before);
        }
        let Some((needs, form)) = self.find(before, text) else { return ReadingNeeds::default() };
        self.keep(form);
        needs
    }

    /// Returns what an agent needs to read `text`, which a person has made of `before` in a box.
    pub(crate) fn needs_after_change(&self, before: &Guarded<String>, text: &str) -> ReadingNeeds {
        self.find(before, text).map_or_default(|(needs, _)| needs)
    }

    /// Returns `text`, which a person has made of `before`, as a withheld one with what an agent needs to read it, or `None` when it is another text.
    fn find(&self, before: &Guarded<String>, text: &str) -> Option<(ReadingNeeds, WithheldForm)> {
        if text.is_empty() {
            return None;
        }
        let text = folded(text);
        let hash = self.hash_of(&text);
        if !before.needs().is_empty() {
            let earlier = self.form_of(&folded(before.unguarded()));
            let source = earlier.map_or_else(|| Arc::new(WithheldSource::of(before)), |form| Arc::clone(&form.source));
            let is_loose = earlier.is_some_and(|form| form.came_back);
            if source.has_piece_in(&text) || (!is_loose && source.is_like(&text)) {
                return Some((before.needs().clone(), WithheldForm { hash, source, came_back: false }));
            }
        }
        let known = self.form_of(&text)?;
        let came_back = !known.source.has_piece_in(&text);
        Some((known.source.needs.clone(), WithheldForm { hash, source: Arc::clone(&known.source), came_back }))
    }

    /// Returns the known text that is `text`, which has no capitals.
    fn form_of(&self, text: &str) -> Option<&WithheldForm> {
        let hash = self.hash_of(text);
        self.forms.iter().find(|form| form.hash == hash)
    }

    /// Makes `form` the text that was used last, but for its source, which is known longer than what was made of it. The ones that were not used for longest
    /// are forgotten when there are too many.
    fn keep(&mut self, form: WithheldForm) {
        let source_hash = self.hash_of(&form.source.text);
        self.forms.retain(|known| known.hash != form.hash);
        let source_form = self.forms.iter().position(|known| known.hash == source_hash).and_then(|index| self.forms.remove(index));
        self.forms.push_back(form);
        self.forms.extend(source_form);
        while self.forms.len() > MAXIMUM_FORM_COUNT || (self.forms.len() > 2 && self.source_bytes() > MAXIMUM_SOURCE_BYTES) {
            self.forms.pop_front();
        }
    }

    /// Returns how many bytes the texts that came from outputs have together.
    fn source_bytes(&self) -> usize {
        let mut counted = HashSet::new();
        self.forms.iter().filter(|form| counted.insert(Arc::as_ptr(&form.source))).map(|form| form.source.text.len()).sum()
    }

    /// Returns the hash of `text`.
    fn hash_of(&self, text: &str) -> u64 {
        self.hasher.hash_one(text)
    }
}

impl WithheldSource {
    /// Returns `text` as a source.
    fn of(text: &Guarded<String>) -> Self {
        Self { text: folded(text.unguarded()), needs: text.needs().clone() }
    }

    /// Returns whether `text`, which has no capitals, has three characters in a row in common with this one.
    fn has_piece_in(&self, text: &str) -> bool {
        let pieces: HashSet<[char; 3]> = pieces_of(&self.text).collect();
        pieces_of(text).any(|piece| pieces.contains(&piece))
    }

    /// Returns whether `text`, which has no capitals, is this one, or has two or more characters and begins or ends as it does.
    fn is_like(&self, text: &str) -> bool {
        let begins_alike = text.chars().next() == self.text.chars().next();
        let ends_alike = text.chars().next_back() == self.text.chars().next_back();
        text == self.text || (text.chars().nth(1).is_some() && (begins_alike || ends_alike))
    }
}

/// Returns `text` without capitals.
fn folded(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// Returns every three characters in a row of `text`.
fn pieces_of(text: &str) -> impl Iterator<Item = [char; 3]> {
    text.chars().zip(text.chars().skip(1)).zip(text.chars().skip(2)).map(|((first, second), third)| [first, second, third])
}

#[cfg(test)]
#[path = "../tests/unit/withheld_texts.rs"]
mod tests;
