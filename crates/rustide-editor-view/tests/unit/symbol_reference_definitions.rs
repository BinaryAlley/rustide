//! Unit tests for [`SymbolReferenceDefinitions`].

use std::{path::Path, slice, sync::Arc};

use rustide_language::{CompletionItemKind, DeclarationPlace, DescriptionPart, ReferenceDefinition};
use rustide_text::{ByteOffset, TextChange, TextSnapshot, TextVersion};
use rustide_workspace::{DocumentEdit, EditLog, SourcePosition};

use crate::symbol_reference_definitions::SymbolReferenceDefinitions;

/// Returns the definition `number` with the code `code`.
fn definition(number: u32, code: &str) -> ReferenceDefinition {
    let code = vec![DescriptionPart { text: code.to_owned(), classification: None }];
    ReferenceDefinition { number, code, kind: CompletionItemKind::Class, declaration: None }
}

/// Covers FINDREF-007 and FINDREF-028: definitions are listed by their numbers, and of two with the same number the first one stays.
#[test]
fn add_when_a_number_comes_again_should_keep_the_first_definition() {
    // Arrange
    let mut definitions = SymbolReferenceDefinitions::default();

    // Act
    definitions.add(vec![definition(1, "Basket.Basket()"), definition(0, "class Basket")], 0);
    let earlier = definitions.clone();
    definitions.add(vec![definition(1, "class Other"), definition(2, "class Shelf")], 0);

    // Assert
    let code = |shown: &ReferenceDefinition| shown.code.iter().map(|part| part.text.clone()).collect::<String>();
    assert_eq!(definitions.iter().map(code).collect::<Vec<_>>(), ["class Basket", "Basket.Basket()", "class Shelf"]);
    assert_eq!(definitions.get(1).map(code), Some("Basket.Basket()".to_owned()));
    assert_eq!((earlier.get(2).is_none(), definitions.get(3).is_none()), (true, true));
}

/// Covers FINDREF-014 and FINDREF-016: a declaration follows the edits of its file, also after it was moved for good, and a definition of a library has none.
#[test]
fn declaration_when_a_line_is_inserted_should_follow_it() {
    // Arrange
    let path = Path::new("Basket.cs");
    let declared = ReferenceDefinition { declaration: Some(DeclarationPlace { path: Arc::from(path), line: 3, column: 7 }), ..definition(0, "class Basket") };
    let snapshot = |text: &str| TextSnapshot::new(text, TextVersion::default());
    let change = TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(1) };
    let edit = DocumentEdit::new(&snapshot("one"), &snapshot("\none"), change);
    let mut edits = EditLog::default();
    let mut definitions = SymbolReferenceDefinitions::default();
    definitions.add(vec![declared, definition(1, "class Library")], edits.next_number());
    edits.record(path, slice::from_ref(&edit));

    // Act
    let followed = definitions.declaration(0, &edits);
    definitions.move_to(edits.next_number(), path, &edits);
    let moved = definitions.declaration(0, &edits);

    // Assert
    let expected = Some((Arc::from(path), SourcePosition { line: 4, column: Some(7) }));
    assert_eq!((&followed, &moved), (&expected, &expected));
    assert_eq!(definitions.get(0).and_then(|kept| kept.declaration.as_ref()).map(|place| place.line), Some(4));
    assert_eq!(definitions.declaration(1, &edits), None);
}
