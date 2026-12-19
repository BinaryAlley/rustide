//! Unit tests for the language extension point.

use std::{path::Path, sync::Arc};

use gpui::TestAppContext;
use rustide_editor::{BraceStructureProvider, StructureProvider, StructureRegion};
use rustide_language::{LanguageService, fixtures::FakeLanguageService};
use rustide_syntax::{Classifier, fixtures::FakeClassifier};
use rustide_text::TextSnapshot;

use crate::{
    LanguageSupport,
    language_support::{classifier_for, has_slash_line_comments, is_brace_language, language_service_for, line_comment_for, structure_provider_for},
    register_language,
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
        register_language(
            app,
            LanguageSupport {
                can_handle: is_brace_language,
                structure_provider: Some(Arc::new(BraceStructureProvider)),
                line_comment: Some("//"),
                classifier: None,
                language_service: None,
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                structure_provider: Some(Arc::new(FakeStructureProvider)),
                line_comment: None,
                classifier: None,
                language_service: None,
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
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

#[test]
fn line_comment_for_when_a_later_registration_has_none_should_keep_the_earlier_marker() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: has_slash_line_comments,
                structure_provider: None,
                line_comment: Some("//"),
                classifier: None,
                language_service: None,
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
        register_language(
            app,
            LanguageSupport {
                can_handle: is_brace_language,
                structure_provider: Some(Arc::new(FakeStructureProvider)),
                line_comment: None,
                classifier: None,
                language_service: None,
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
    });

    // Act
    let markers = context.read(|app| ["a.cs", "a.json", "a.txt"].map(|name| line_comment_for(app, Path::new(name))));

    // Assert
    assert_eq!(markers, [Some("//"), None, None], "EDITOR-110: JSON has no line comments");
}

#[test]
fn classifier_for_when_classifiers_overlap_should_pick_the_last_registered() {
    // Arrange
    let context = TestAppContext::single();
    let before = context.read(|app| classifier_for(app, Path::new("a.cs")).is_some());
    let brace_classifier: Arc<dyn Classifier> = Arc::new(FakeClassifier::default());
    let csharp_classifier: Arc<dyn Classifier> = Arc::new(FakeClassifier::default());
    context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: is_brace_language,
                structure_provider: None,
                line_comment: None,
                classifier: Some(Arc::clone(&brace_classifier)),
                language_service: None,
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                structure_provider: None,
                line_comment: None,
                classifier: Some(Arc::clone(&csharp_classifier)),
                language_service: None,
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
    });

    // Act
    let csharp = context.read(|app| classifier_for(app, Path::new("a.cs")));
    let rust = context.read(|app| classifier_for(app, Path::new("a.rs")));
    let text = context.read(|app| classifier_for(app, Path::new("a.txt")));

    // Assert
    assert!(!before, "nothing is registered yet");
    assert!(csharp.is_some_and(|found| Arc::ptr_eq(&found, &csharp_classifier)), "the later classifier wins");
    assert!(rust.is_some_and(|found| Arc::ptr_eq(&found, &brace_classifier)));
    assert!(text.is_none());
}

#[test]
fn classifier_for_when_a_later_registration_has_none_should_keep_the_earlier_classifier() {
    // Arrange
    let context = TestAppContext::single();
    let csharp_classifier: Arc<dyn Classifier> = Arc::new(FakeClassifier::default());
    context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                structure_provider: None,
                line_comment: None,
                classifier: Some(Arc::clone(&csharp_classifier)),
                language_service: None,
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
        register_language(
            app,
            LanguageSupport {
                can_handle: is_brace_language,
                structure_provider: Some(Arc::new(FakeStructureProvider)),
                line_comment: Some("//"),
                classifier: None,
                language_service: None,
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
    });

    // Act
    let csharp = context.read(|app| classifier_for(app, Path::new("a.cs")));
    let rust = context.read(|app| classifier_for(app, Path::new("a.rs")));

    // Assert
    assert!(csharp.is_some_and(|found| Arc::ptr_eq(&found, &csharp_classifier)), "a registration without a classifier leaves it to the earlier one");
    assert!(rust.is_none(), "no registration classifies Rust");
}

#[test]
fn language_service_for_when_language_services_overlap_should_pick_the_last_registered() {
    // Arrange
    let context = TestAppContext::single();
    let before = context.read(|app| language_service_for(app, Path::new("a.cs")).is_some());
    let brace_classifier: Arc<dyn LanguageService> = Arc::new(FakeLanguageService::default());
    let csharp_classifier: Arc<dyn LanguageService> = Arc::new(FakeLanguageService::default());
    context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: is_brace_language,
                structure_provider: None,
                line_comment: None,
                classifier: None,
                language_service: Some(Arc::clone(&brace_classifier)),
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                structure_provider: None,
                line_comment: None,
                classifier: None,
                language_service: Some(Arc::clone(&csharp_classifier)),
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
    });

    // Act
    let csharp = context.read(|app| language_service_for(app, Path::new("a.cs")));
    let rust = context.read(|app| language_service_for(app, Path::new("a.rs")));
    let text = context.read(|app| language_service_for(app, Path::new("a.txt")));

    // Assert
    assert!(!before, "nothing is registered yet");
    assert!(csharp.is_some_and(|found| Arc::ptr_eq(&found, &csharp_classifier)), "the later language service wins");
    assert!(rust.is_some_and(|found| Arc::ptr_eq(&found, &brace_classifier)));
    assert!(text.is_none());
}

#[test]
fn language_service_for_when_a_later_registration_has_none_should_keep_the_earlier_language_service() {
    // Arrange
    let context = TestAppContext::single();
    let csharp_classifier: Arc<dyn LanguageService> = Arc::new(FakeLanguageService::default());
    context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                structure_provider: None,
                line_comment: None,
                classifier: None,
                language_service: Some(Arc::clone(&csharp_classifier)),
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
        register_language(
            app,
            LanguageSupport {
                can_handle: is_brace_language,
                structure_provider: None,
                line_comment: Some("//"),
                classifier: Some(Arc::new(FakeClassifier::default())),
                language_service: None,
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
    });

    // Act
    let csharp = context.read(|app| language_service_for(app, Path::new("a.cs")));
    let rust = context.read(|app| language_service_for(app, Path::new("a.rs")));

    // Assert
    assert!(csharp.is_some_and(|found| Arc::ptr_eq(&found, &csharp_classifier)), "a registration without a language service leaves it to the earlier one");
    assert!(rust.is_none(), "no registration classifies Rust by meaning");
}
