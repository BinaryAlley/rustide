//! The [`InheritanceMarginItemFixture`], [`InheritanceTargetFixture`] and [`InheritancePlaceFixture`] types.

use std::path::PathBuf;

use rustide_testkit::{DeterministicRandom, Override};
use rustide_text::LineIndex;

use crate::{CompletionItemKind, InheritanceMarginItem, InheritancePlace, InheritanceRelationship, InheritanceTarget, Utf16Column};

/// Every relationship a random target can have.
const RELATIONSHIPS: [InheritanceRelationship; 10] = [
    InheritanceRelationship::ImplementedInterface,
    InheritanceRelationship::BaseType,
    InheritanceRelationship::DerivedType,
    InheritanceRelationship::InheritedInterface,
    InheritanceRelationship::ImplementingType,
    InheritanceRelationship::ImplementedMember,
    InheritanceRelationship::OverriddenMember,
    InheritanceRelationship::OverridingMember,
    InheritanceRelationship::ImplementingMember,
    InheritanceRelationship::InheritedImport,
];

/// Every kind a random target can have.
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

/// Creates [`InheritancePlace`] values for tests.
#[derive(Debug, Default)]
pub struct InheritancePlaceFixture {
    /// The random source for generated values.
    random: DeterministicRandom,
}

impl InheritancePlaceFixture {
    /// Creates a place with random values.
    pub fn create(&mut self) -> InheritancePlace {
        self.create_with(InheritancePlaceOverrides::default())
    }

    /// Creates a place from the values pinned in `overrides`, and random values for the rest.
    pub fn create_with(&mut self, overrides: InheritancePlaceOverrides) -> InheritancePlace {
        let path = overrides.path.resolve(|| PathBuf::from(format!("C:/Sample/{}.cs", self.random.identifier(1..=8))));
        let line = overrides.line.resolve(|| LineIndex::new(self.random.usize_in(0..=999)));
        let column = overrides.column.resolve(|| Utf16Column::new(u32::try_from(self.random.usize_in(0..=200)).unwrap_or(0)));
        InheritancePlace { path, line, column }
    }

    /// Creates `count` places with random values.
    pub fn create_many(&mut self, count: usize) -> Vec<InheritancePlace> {
        (0..count).map(|_| self.create()).collect()
    }
}

/// The values to pin when [`InheritancePlaceFixture::create_with`] creates an [`InheritancePlace`]. Every field left at
/// [`Override::Random`] gets a random valid value.
#[derive(Debug, Default)]
pub struct InheritancePlaceOverrides {
    /// The path of the file.
    pub path: Override<PathBuf>,
    /// The line of the declaration.
    pub line: Override<LineIndex>,
    /// The column of the declaration.
    pub column: Override<Utf16Column>,
}

/// Creates [`InheritanceTarget`] values for tests.
#[derive(Debug, Default)]
pub struct InheritanceTargetFixture {
    /// The random source for generated values.
    random: DeterministicRandom,
    /// Creates the places of targets that are in the source files.
    place_fixture: InheritancePlaceFixture,
}

impl InheritanceTargetFixture {
    /// Creates a target with random values.
    pub fn create(&mut self) -> InheritanceTarget {
        self.create_with(InheritanceTargetOverrides::default())
    }

    /// Creates a target from the values pinned in `overrides`, and random values for the rest.
    pub fn create_with(&mut self, overrides: InheritanceTargetOverrides) -> InheritanceTarget {
        let relationship = overrides
            .relationship
            .resolve(|| RELATIONSHIPS.get(self.random.usize_in(0..=RELATIONSHIPS.len() - 1)).copied().unwrap_or(InheritanceRelationship::BaseType));
        let name = overrides.name.resolve(|| self.random.identifier(1..=12));
        let kind = overrides.kind.resolve(|| KINDS.get(self.random.usize_in(0..=KINDS.len() - 1)).copied().unwrap_or(CompletionItemKind::Other));
        let place = overrides.place.resolve(|| if self.random.usize_in(0..=1) == 0 { None } else { Some(self.place_fixture.create()) });
        InheritanceTarget { relationship, name, kind, place }
    }

    /// Creates `count` targets with random values.
    pub fn create_many(&mut self, count: usize) -> Vec<InheritanceTarget> {
        (0..count).map(|_| self.create()).collect()
    }
}

/// The values to pin when [`InheritanceTargetFixture::create_with`] creates an [`InheritanceTarget`]. Every field left at
/// [`Override::Random`] gets a random valid value.
#[derive(Debug, Default)]
pub struct InheritanceTargetOverrides {
    /// How the target relates to its declaration.
    pub relationship: Override<InheritanceRelationship>,
    /// The target's name.
    pub name: Override<String>,
    /// What the target is.
    pub kind: Override<CompletionItemKind>,
    /// Where the target is declared.
    pub place: Override<Option<InheritancePlace>>,
}

/// Creates [`InheritanceMarginItem`] values for tests.
#[derive(Debug, Default)]
pub struct InheritanceMarginItemFixture {
    /// The random source for generated values.
    random: DeterministicRandom,
    /// Creates the targets of an item.
    target_fixture: InheritanceTargetFixture,
}

impl InheritanceMarginItemFixture {
    /// Creates an item with random values.
    pub fn create(&mut self) -> InheritanceMarginItem {
        self.create_with(InheritanceMarginItemOverrides::default())
    }

    /// Creates an item from the values pinned in `overrides`, and random values for the rest.
    pub fn create_with(&mut self, overrides: InheritanceMarginItemOverrides) -> InheritanceMarginItem {
        let line = overrides.line.resolve(|| LineIndex::new(self.random.usize_in(0..=999)));
        let name = overrides.name.resolve(|| self.random.identifier(1..=12));
        let kind = overrides.kind.resolve(|| KINDS.get(self.random.usize_in(0..=KINDS.len() - 1)).copied().unwrap_or(CompletionItemKind::Other));
        let title = overrides.title.resolve(|| if self.random.usize_in(0..=1) == 0 { None } else { Some(self.random.identifier(1..=8)) });
        let targets = overrides.targets.resolve(|| {
            let count = self.random.usize_in(1..=4);
            self.target_fixture.create_many(count)
        });
        InheritanceMarginItem { line, name, kind, title, targets }
    }

    /// Creates `count` items with random values.
    pub fn create_many(&mut self, count: usize) -> Vec<InheritanceMarginItem> {
        (0..count).map(|_| self.create()).collect()
    }
}

/// The values to pin when [`InheritanceMarginItemFixture::create_with`] creates an [`InheritanceMarginItem`]. Every
/// field left at [`Override::Random`] gets a random valid value.
#[derive(Debug, Default)]
pub struct InheritanceMarginItemOverrides {
    /// The line the declaration begins on.
    pub line: Override<LineIndex>,
    /// The declaration's name.
    pub name: Override<String>,
    /// What the declaration is.
    pub kind: Override<CompletionItemKind>,
    /// The heading of a global imports group.
    pub title: Override<Option<String>>,
    /// The targets.
    pub targets: Override<Vec<InheritanceTarget>>,
}
