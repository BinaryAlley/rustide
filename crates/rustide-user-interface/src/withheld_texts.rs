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
    /// What it was made of, which can be itself. There are several when it is known from outputs that need different permissions: each needs one that the ones
    /// before it do not need.
    sources: Vec<Arc<WithheldSource>>,
    /// Whether the person came back to it from something else, and it is no piece of its sources. The next change is then compared less strictly.
    came_back: bool,
}

impl Global for WithheldTexts {}

impl fmt::Debug for WithheldTexts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("WithheldTexts").field("form_count", &self.forms.len()).finish_non_exhaustive()
    }
}

impl WithheldTexts {
    /// Takes note of `text`, which came from a sensitive output, and returns what an agent needs to read it. That is more than `text` says when another output
    /// had the same text. A text that everybody may read is none, and stays so.
    pub(crate) fn note(&mut self, text: &Guarded<String>) -> ReadingNeeds {
        if text.needs().is_empty() || text.unguarded().is_empty() {
            return text.needs().clone();
        }
        let source = WithheldSource::of(text);
        let hash = self.hash_of(&source.text);
        let known = self.forms.iter().flat_map(|form| &form.sources).find(|known| known.text == source.text && known.needs == source.needs).map(Arc::clone);
        let mut sources = vec![known.unwrap_or_else(|| Arc::new(source))];
        if let Some(earlier) = self.form_of(&folded(text.unguarded())) {
            add_sources(&mut sources, &earlier.sources);
        }
        let needs = needs_of(&sources);
        self.keep(WithheldForm { hash, sources, came_back: false });
        needs
    }

    /// Returns what an agent needs to read `text`, which a person has made of `before` in a box, and takes note of it when that is anything.
    pub(crate) fn take_change(&mut self, before: &Guarded<String>, text: &str) -> ReadingNeeds {
        let is_known = self.form_of(&folded(before.unguarded())).is_some_and(|form| is_covered(before.needs(), &needs_of(&form.sources)));
        if !is_known {
            self.note(before);
        }
        let Some(form) = self.find(before, text) else { return ReadingNeeds::default() };
        let needs = needs_of(&form.sources);
        self.keep(form);
        needs
    }

    /// Returns what an agent needs to read `text`, which a person has made of `before` in a box.
    pub(crate) fn needs_after_change(&self, before: &Guarded<String>, text: &str) -> ReadingNeeds {
        self.find(before, text).map_or_default(|form| needs_of(&form.sources))
    }

    /// Returns `text`, which a person has made of `before`, as a withheld one, or `None` when it is another text. It is compared with what `before` was made
    /// of, and looked for among the known ones, and both count.
    fn find(&self, before: &Guarded<String>, text: &str) -> Option<WithheldForm> {
        if text.is_empty() {
            return None;
        }
        let text = folded(text);
        let mut sources = Vec::new();
        if !before.needs().is_empty() {
            let earlier = self.form_of(&folded(before.unguarded()));
            let is_loose = earlier.is_some_and(|form| form.came_back);
            let mut compared = earlier.map_or_default(|form| form.sources.clone());
            add_sources(&mut compared, &[Arc::new(WithheldSource::of(before))]);
            compared.retain(|source| source.has_piece_in(&text) || (!is_loose && source.is_like(&text)));
            sources = compared;
        }
        let is_change = !sources.is_empty();
        if let Some(known) = self.form_of(&text) {
            add_sources(&mut sources, &known.sources);
        }
        if sources.is_empty() {
            return None;
        }
        let came_back = !is_change && !sources.iter().any(|source| source.has_piece_in(&text));
        Some(WithheldForm { hash: self.hash_of(&text), sources, came_back })
    }

    /// Returns the known text that is `text`, which has no capitals.
    fn form_of(&self, text: &str) -> Option<&WithheldForm> {
        let hash = self.hash_of(text);
        self.forms.iter().find(|form| form.hash == hash)
    }

    /// Makes `form` the text that was used last, but for its sources, which are known longer than what was made of them. The ones that were not used for
    /// longest are forgotten when there are too many.
    fn keep(&mut self, form: WithheldForm) {
        let source_hashes: Vec<u64> = form.sources.iter().map(|source| self.hash_of(&source.text)).collect();
        self.forms.retain(|known| known.hash != form.hash);
        let mut used_last = vec![form];
        for hash in source_hashes {
            used_last.extend(self.forms.iter().position(|known| known.hash == hash).and_then(|index| self.forms.remove(index)));
        }
        let fewest = used_last.len();
        self.forms.extend(used_last);
        while self.forms.len() > MAXIMUM_FORM_COUNT || (self.forms.len() > fewest && self.source_bytes() > MAXIMUM_SOURCE_BYTES) {
            self.forms.pop_front();
        }
    }

    /// Returns how many bytes the texts that came from outputs have together.
    fn source_bytes(&self) -> usize {
        let mut counted = HashSet::new();
        self.forms.iter().flat_map(|form| &form.sources).filter(|source| counted.insert(Arc::as_ptr(source))).map(|source| source.text.len()).sum()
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

/// Returns what an agent needs to read what was made of all of `sources`.
fn needs_of(sources: &[Arc<WithheldSource>]) -> ReadingNeeds {
    sources.iter().fold(ReadingNeeds::default(), |needs, source| needs.and(&source.needs))
}

/// Returns whether who has the permissions of `known` has those of `needs`, too.
fn is_covered(needs: &ReadingNeeds, known: &ReadingNeeds) -> bool {
    known.clone().and(needs) == *known
}

/// Adds those of `others` to `sources` that need a permission which none of `sources` needs, so that there are never more than there are permissions.
fn add_sources(sources: &mut Vec<Arc<WithheldSource>>, others: &[Arc<WithheldSource>]) {
    for source in others {
        if !is_covered(&source.needs, &needs_of(sources)) {
            sources.push(Arc::clone(source));
        }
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
