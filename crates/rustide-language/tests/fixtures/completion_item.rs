//! The [`CompletionItemFixture`] type.

use rustide_testkit::{DeterministicRandom, Override};

use crate::{Accessibility, CompletionInsertion, CompletionItem, CompletionItemId, CompletionItemKind};

/// Every kind an item can have, to draw a random kind from.
const KINDS: [CompletionItemKind; 17] = [
    CompletionItemKind::Namespace,
    CompletionItemKind::Class,
    CompletionItemKind::Structure,
    CompletionItemKind::Interface,
    CompletionItemKind::Enum,
    CompletionItemKind::Delegate,
    CompletionItemKind::Constant,
    CompletionItemKind::Field,
    CompletionItemKind::Event,
    CompletionItemKind::Property,
    CompletionItemKind::Method,
    CompletionItemKind::ExtensionMethod,
    CompletionItemKind::LocalOrParameter,
    CompletionItemKind::Keyword,
    CompletionItemKind::Snippet,
    CompletionItemKind::EnumMember,
    CompletionItemKind::Other,
];

/// Every accessibility an item can have, to draw a random one from.
const ACCESSIBILITIES: [Accessibility; 4] = [Accessibility::Public, Accessibility::Protected, Accessibility::Internal, Accessibility::Private];

/// The texts shown after a name that a random item draws from: most names have none, a generic name has `<>`.
const DISPLAY_SUFFIXES: [&str; 2] = ["", "<>"];

/// The texts shown at the right end of a row that a random item draws from: most items have none, a type can show its
/// namespace, a snippet its title.
const SECONDARY_TEXTS: [&str; 3] = ["", "System.Collections.Generic", "Write a line to the console"];

/// Creates [`CompletionItem`] values for tests.
///
/// A random item's filter text, sort text and insertion are its display text, as for most names a language offers. A
/// random item is never from a namespace the file does not import and never preselected: either changes which items a
/// list shows and which one it selects, so a test that wants it pins it.
#[derive(Debug, Default)]
pub struct CompletionItemFixture {
    /// The random source for generated values.
    random: DeterministicRandom,
    /// The last identifier given to an item whose identifier is random. Each fixture counts on its own.
    next_id: u32,
}

impl CompletionItemFixture {
    /// Creates an item with random values.
    pub fn create(&mut self) -> CompletionItem {
        self.create_with(CompletionItemOverrides::default())
    }

    /// Creates an item from the values pinned in `overrides`, and random values for the rest.
    pub fn create_with(&mut self, overrides: CompletionItemOverrides) -> CompletionItem {
        let id = overrides.id.resolve(|| {
            self.next_id = self.next_id.saturating_add(1);
            CompletionItemId::new(self.next_id)
        });
        let display_text = overrides.display_text.resolve(|| self.random.identifier(3..=12));
        let display_suffix = overrides.display_suffix.resolve(|| pick(&mut self.random, &DISPLAY_SUFFIXES).unwrap_or_default().to_owned());
        let secondary_text = overrides.secondary_text.resolve(|| pick(&mut self.random, &SECONDARY_TEXTS).unwrap_or_default().to_owned());
        let filter_text = overrides.filter_text.resolve(|| display_text.clone());
        let sort_text = overrides.sort_text.resolve(|| display_text.clone());
        let kind = overrides.kind.resolve(|| pick(&mut self.random, &KINDS).unwrap_or(CompletionItemKind::Other));
        let accessibility = overrides.accessibility.resolve(|| pick(&mut self.random, &ACCESSIBILITIES).unwrap_or(Accessibility::Public));
        let is_from_unimported_namespace = overrides.is_from_unimported_namespace.resolve(|| false);
        let is_preselected = overrides.is_preselected.resolve(|| false);
        let insertion = overrides.insertion.resolve(|| CompletionInsertion::Text(display_text.clone()));
        CompletionItem {
            id,
            display_text,
            display_suffix,
            secondary_text,
            filter_text,
            sort_text,
            kind,
            accessibility,
            is_from_unimported_namespace,
            is_preselected,
            insertion,
        }
    }

    /// Creates `count` items with random values.
    pub fn create_many(&mut self, count: usize) -> Vec<CompletionItem> {
        (0..count).map(|_| self.create()).collect()
    }
}

/// The values to pin when [`CompletionItemFixture::create_with`] creates a [`CompletionItem`]. Every field left at
/// [`Override::Random`] gets a random valid value.
#[derive(Debug, Default)]
pub struct CompletionItemOverrides {
    /// The identifier of the item in its list.
    pub id: Override<CompletionItemId>,
    /// The name shown.
    pub display_text: Override<String>,
    /// The text shown right after the name.
    pub display_suffix: Override<String>,
    /// The text shown at the right end of the row.
    pub secondary_text: Override<String>,
    /// The text the typed word is matched against.
    pub filter_text: Override<String>,
    /// The text that orders the item among equally good matches.
    pub sort_text: Override<String>,
    /// What the item is.
    pub kind: Override<CompletionItemKind>,
    /// Who may use the item.
    pub accessibility: Override<Accessibility>,
    /// Whether the item comes from a namespace the file does not import.
    pub is_from_unimported_namespace: Override<bool>,
    /// Whether the position expects this item.
    pub is_preselected: Override<bool>,
    /// What committing the item writes.
    pub insertion: Override<CompletionInsertion>,
}

/// Returns one of `values`, drawn from `random`, or `None` when there are none.
fn pick<T: Copy>(random: &mut DeterministicRandom, values: &[T]) -> Option<T> {
    values.get(random.usize_in(0..=values.len().saturating_sub(1))).copied()
}
