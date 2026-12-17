//! Unit tests for the structure provider extension point.

use std::{path::Path, sync::Arc};

use gpui::TestAppContext;
use rustide_editor::{BraceStructureProvider, StructureProvider, StructureRegion};
use rustide_text::TextSnapshot;

use crate::{
    register_structure_provider,
    structure_providers::{is_brace_language, structure_provider_for},
};

/// A provider that finds no regions, to tell apart from the brace provider.
#[derive(Debug)]
struct FakeStructureProvider;

impl StructureProvider for FakeStructureProvider {
    fn regions(&self, _: &TextSnapshot) -> Vec<StructureRegion> {
        Vec::new()
    }
}

#[test]
fn is_brace_language_when_given_extensions_should_accept_brace_languages_only() {
    // Act
    let accepted = ["a.cs", "b.RS", "c.cpp", "d.json"].map(|name| is_brace_language(Path::new(name)));
    let refused = ["a.txt", "b.py", "Makefile", "c."].map(|name| is_brace_language(Path::new(name)));

    // Assert
    assert_eq!(accepted, [true; 4]);
    assert_eq!(refused, [false; 4]);
}

#[test]
fn structure_provider_for_when_providers_overlap_should_pick_the_last_registered() {
    // Arrange
    let context = TestAppContext::single();
    let before = context.read(|app| structure_provider_for(app, Path::new("a.cs")).is_some());
    context.update(|app| {
        register_structure_provider(app, is_brace_language, Arc::new(BraceStructureProvider));
        register_structure_provider(app, |path| path.extension().is_some_and(|extension| extension == "cs"), Arc::new(FakeStructureProvider));
    });
    let snapshot = TextSnapshot::new("a {\n}\n", rustide_text::TextVersion::default());

    // Act
    let csharp = context.read(|app| structure_provider_for(app, Path::new("a.cs")));
    let rust = context.read(|app| structure_provider_for(app, Path::new("a.rs")));
    let text = context.read(|app| structure_provider_for(app, Path::new("a.txt")));

    // Assert
    assert!(!before);
    assert_eq!(csharp.map(|provider| provider.regions(&snapshot).len()), Some(0), "the later provider wins");
    assert_eq!(rust.map(|provider| provider.regions(&snapshot).len()), Some(1));
    assert!(text.is_none());
}
