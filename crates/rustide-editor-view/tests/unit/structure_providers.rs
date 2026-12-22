//! Unit tests for [`StructureProviders`].

use std::{path::Path, sync::Arc};

use gpui::TestAppContext;
use rustide_editor::{BraceStructureProvider, StructureProvider, StructureRegion};
use rustide_text::TextSnapshot;

use super::StructureProviders;
use crate::{LanguageSupport, language_support::is_brace_language, register_language};

/// A provider that finds no regions, to tell apart from the brace provider.
#[derive(Debug)]
struct FakeStructureProvider;

impl StructureProvider for FakeStructureProvider {
    fn regions(&self, _: &TextSnapshot) -> Vec<StructureRegion> {
        Vec::new()
    }
}

/// Covers TASKLIST-010: whoever looks at many files in the background takes the providers along once, and finds for each path the one that the editor would
/// take.
#[test]
fn structure_providers_when_languages_overlap_should_find_the_last_registered_for_each_path() {
    // Arrange
    let context = TestAppContext::single();
    let before = context.read(StructureProviders::now);
    let none = LanguageSupport {
        can_handle: |_| true,
        structure_provider: None,
        line_comment: None,
        classifier: None,
        language_service: None,
        indentation_provider: None,
        bracket_pairs: None,
        opening_brace_style: None,
        new_file_contents: None,
    };
    context.update(|app| {
        register_language(app, LanguageSupport { can_handle: is_brace_language, structure_provider: Some(Arc::new(BraceStructureProvider)), ..none.clone() });
        let is_csharp: fn(&Path) -> bool = |path| path.extension().is_some_and(|extension| extension == "cs");
        register_language(app, LanguageSupport { can_handle: is_csharp, structure_provider: Some(Arc::new(FakeStructureProvider)), ..none.clone() });
        register_language(app, none);
    });
    let snapshot = TextSnapshot::new("a {\n}\n", rustide_text::TextVersion::default());

    // Act
    let providers = context.read(StructureProviders::now);
    let region_counts = ["a.cs", "a.rs", "a.txt"].map(|name| providers.of(Path::new(name)).map(|provider| provider.regions(&snapshot).len()));

    // Assert
    assert!(before.of(Path::new("a.cs")).is_none(), "nothing is registered yet");
    assert_eq!(region_counts, [Some(0), Some(1), None], "the later provider wins, and a registration without one leaves the earlier");
    assert!(format!("{providers:?}").contains('2'), "{providers:?} says how many there are");
}
