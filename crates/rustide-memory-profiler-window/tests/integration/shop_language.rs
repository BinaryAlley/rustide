//! [`shop_language`]: a small language for the files that end in `.cs`, for the tests that look for declarations.

use std::{ops::Range, sync::Arc};

use rustide_editor::{BraceStructureProvider, NavigationMember, NavigationOutline, NavigationType, StructureProvider, StructureRegion};
use rustide_editor_view::LanguageSupport;
use rustide_language::{Accessibility, CompletionItemKind};
use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

/// What a line with a method begins with.
const METHOD: &str = "    void ";

/// Finds the types: a line that begins with `namespace` names the namespace of what follows, and one that begins with `class` declares a type, whose methods
/// are the indented lines after it that begin with `void`.
struct ShopStructure;

impl StructureProvider for ShopStructure {
    fn regions(&self, snapshot: &TextSnapshot) -> Vec<StructureRegion> {
        BraceStructureProvider.regions(snapshot)
    }

    fn navigation_outline(&self, snapshot: &TextSnapshot) -> Option<NavigationOutline> {
        let mut namespace = String::new();
        let mut types: Vec<NavigationType> = Vec::new();
        let range_of = |line, before: &str, name: &str| -> Range<ByteOffset> {
            let start = snapshot.line_start(line).unwrap_or_default().get().saturating_add(before.len());
            ByteOffset::new(start)..ByteOffset::new(start.saturating_add(name.len()))
        };
        for line in (0..snapshot.line_count()).map(LineIndex::new) {
            let text = snapshot.line_text(line).unwrap_or_default();
            if let Some(name) = text.strip_prefix("namespace ") {
                name.trim_end().trim_end_matches(';').clone_into(&mut namespace);
            }
            if let Some((declaring, (name, _))) = types.last_mut().zip(text.strip_prefix(METHOD).and_then(|rest| rest.split_once('('))) {
                let range = range_of(line, METHOD, name);
                declaring.members.push(NavigationMember {
                    signature: name.to_owned(),
                    name: name.to_owned(),
                    kind: CompletionItemKind::Method,
                    accessibility: Accessibility::Public,
                    declaration: range.clone(),
                    name_range: range,
                });
            }
            let Some(name) = text.strip_prefix("class ").map(|rest| rest.trim_end().trim_end_matches('{').trim_end()) else { continue };
            let range = range_of(line, "class ", name);
            types.push(NavigationType {
                full_name: format!("{namespace}.{name}"),
                kind: CompletionItemKind::Class,
                accessibility: Accessibility::Public,
                declaration: range.clone(),
                name: range,
                members: Vec::new(),
            });
        }
        Some(NavigationOutline::new(types, snapshot))
    }
}

/// Returns the language.
pub(crate) fn shop_language() -> LanguageSupport {
    LanguageSupport {
        can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
        structure_provider: Some(Arc::new(ShopStructure)),
        line_comment: Some("//"),
        classifier: None,
        language_service: None,
        indentation_provider: None,
        bracket_pairs: None,
        opening_brace_style: None,
        new_file_contents: None,
    }
}
