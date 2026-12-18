//! The [`CompletionListFixture`] type.

use std::ops::Range;

use rustide_language::{CompletionItem, CompletionList, fixtures::CompletionItemFixture};
use rustide_testkit::{DeterministicRandom, Override};
use rustide_text::{ByteOffset, TextVersion};

/// Creates [`CompletionList`] values for tests.
#[derive(Debug, Default)]
pub struct CompletionListFixture {
    /// The random source for generated values.
    random: DeterministicRandom,
    /// Creates the items of lists whose items are random.
    item_fixture: CompletionItemFixture,
    /// The version the next list gets when its version is random. Each fixture counts on its own.
    next_version: u64,
}

impl CompletionListFixture {
    /// Creates a list with random values.
    pub fn create(&mut self) -> CompletionList {
        self.create_with(CompletionListOverrides::default())
    }

    /// Creates a list from the values pinned in `overrides`, and random values for the rest.
    pub fn create_with(&mut self, overrides: CompletionListOverrides) -> CompletionList {
        let version = overrides.version.resolve(|| {
            self.next_version = self.next_version.saturating_add(1);
            TextVersion::new(self.next_version)
        });
        let span = overrides.span.resolve(|| {
            let start = self.random.usize_in(0..=4_096);
            let end = self.random.usize_in(start..=start.saturating_add(32));
            ByteOffset::new(start)..ByteOffset::new(end)
        });
        let items = overrides.items.resolve(|| {
            let count = self.random.usize_in(0..=32);
            self.item_fixture.create_many(count)
        });
        let is_suggestion_mode_required = overrides.is_suggestion_mode_required.resolve(|| self.random.usize_in(0..=1) == 1);
        CompletionList { version, span, items, is_suggestion_mode_required }
    }

    /// Creates `count` lists with random values.
    pub fn create_many(&mut self, count: usize) -> Vec<CompletionList> {
        (0..count).map(|_| self.create()).collect()
    }
}

/// The values to pin when [`CompletionListFixture::create_with`] creates a [`CompletionList`]. Every field left at
/// [`Override::Random`] gets a random valid value.
#[derive(Debug, Default)]
pub struct CompletionListOverrides {
    /// The version of the text the list was made for.
    pub version: Override<TextVersion>,
    /// The word the list completes.
    pub span: Override<Range<ByteOffset>>,
    /// The suggestions.
    pub items: Override<Vec<CompletionItem>>,
    /// Whether the position asks for suggestion mode.
    pub is_suggestion_mode_required: Override<bool>,
}
