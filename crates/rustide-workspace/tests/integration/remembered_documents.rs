//! Integration tests for [`RememberedDocuments`] (specs/shell/solution-folder-state.md): what is read again is what was written, wherever the solution's folder
//! is by then. What makes no sense is in `hostile_input.rs`.

use std::fs;

use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_workspace::{
    DocumentPlace, PlacedSelection, RememberedDocument, RememberedDocuments, RememberedFloatingPlace, SolutionStateFolder, fixtures::SolutionOnDisk,
};
use serde_json::{Value, json};

/// Where the documents are remembered, for [`SolutionOnDisk`].
const FILE: &str = "Shop/.rt/Shop.slnx/documents.json";

/// Returns the selection from `anchor` to `head`, each a line and the bytes before it on that line.
fn selection(anchor: (usize, usize), head: (usize, usize)) -> PlacedSelection {
    let position = |(line, bytes): (usize, usize)| TextPosition::new(LineIndex::new(line), ByteOffset::new(bytes));
    PlacedSelection { anchor: position(anchor), head: position(head) }
}

/// Returns a place with `caret_count` carets, the second of which is the main one, and with line 12 and column 3 in the upper left corner.
fn place(caret_count: usize) -> DocumentPlace {
    let selections = (0..caret_count).map(|line| selection((line, 0), (line, 4))).collect();
    DocumentPlace { selections, main: 1, first_line: LineIndex::new(12), first_column: 3 }
}

/// Returns the document at `relative` in `files`, not pinned, which was used after `recency` others.
fn document(files: &SolutionOnDisk, relative: &str, recency: usize) -> RememberedDocument {
    RememberedDocument { path: files.path(relative), is_pinned: false, recency, place: None, floating: None }
}

/// Covers SOLSTATE-020, SOLSTATE-021, SOLSTATE-027 and SOLSTATE-028: order, pins, order of use and places come back, of documents inside and outside the
/// solution's folder. The content begins with its kind and format.
#[test]
fn read_when_documents_were_written_should_return_them_as_they_were() {
    // Arrange
    let files = SolutionOnDisk::new();
    let documents = vec![
        RememberedDocument { is_pinned: true, place: Some(place(3)), ..document(&files, "Shop/App/Cart.cs", 1) },
        document(&files, "Outside/Shared Ünits.cs", 0),
        RememberedDocument { place: Some(DocumentPlace { main: 0, ..place(1) }), ..document(&files, "Shop/a.txt", 2) },
    ];
    let remembered = RememberedDocuments { documents };

    // Act
    let written = remembered.write(&files.state_folder());
    let read = RememberedDocuments::read(&files.state_folder());

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(read, Some(remembered));
    let content = fs::read_to_string(files.path(FILE)).expect("the file was written");
    let own_content = content.split_once('\n').map_or_default(|(_, rest)| rest);
    assert!(own_content.starts_with(r#"{"kind":"open-documents","format":1,"#), "{own_content}");
}

/// Covers SOLSTATE-036: where a document floated comes back, with the monitor or without one, and a place without a size is left out with the document kept.
#[test]
fn read_when_a_document_floated_should_return_its_place_when_that_makes_sense() {
    // Arrange
    let files = SolutionOnDisk::new();
    let place = |width: i16, monitor: Option<&str>| RememberedFloatingPlace { x: -640, y: 25, width, height: 700, monitor: monitor.map(str::to_owned) };
    let floating = [place(900, Some("second")), place(900, None), place(0, None), place(-5, None)];
    let documents = floating.into_iter().map(|found| RememberedDocument { floating: Some(found), ..document(&files, "Shop/a.txt", 0) });
    let documents = documents.enumerate().map(|(index, floated)| RememberedDocument { path: files.path(&format!("Shop/{index}.txt")), ..floated }).collect();
    RememberedDocuments { documents }.write(&files.state_folder()).expect("the folder is writable");

    // Act
    let read = RememberedDocuments::read(&files.state_folder()).unwrap_or_default().documents;

    // Assert
    let places: Vec<Option<RememberedFloatingPlace>> = read.into_iter().map(|found| found.floating).collect();
    assert_eq!(places, [Some(place(900, Some("second"))), Some(place(900, None)), None, None]);
}

/// Covers the edge case "The solution's folder is renamed or moved": the documents inside it are found at the new place, the others where they were.
#[test]
fn read_when_the_solution_folder_was_moved_should_find_the_documents_inside_it_there() {
    // Arrange
    let files = SolutionOnDisk::new();
    let remembered = RememberedDocuments { documents: vec![document(&files, "Shop/App/Cart.cs", 0), document(&files, "Outside/Shared.cs", 1)] };
    remembered.write(&files.state_folder()).expect("the folder is writable");
    fs::rename(files.solution_folder(), files.path("Moved")).expect("the folder can be renamed");

    // Act
    let read = RememberedDocuments::read(&SolutionStateFolder::new(&files.path("Moved/Shop.slnx"), &files.key_folder()));

    // Assert
    let paths = read.map(|found| found.documents.into_iter().map(|document| document.path).collect::<Vec<_>>());
    assert_eq!(paths, Some(vec![files.path("Moved/App/Cart.cs"), files.path("Outside/Shared.cs")]));
}

/// Covers SOLSTATE-027 and SOLSTATE-032: a document that may not come back does not count for the limit, however many there are.
#[test]
fn read_where_when_many_documents_may_not_come_back_should_count_only_the_others() {
    // Arrange
    let files = SolutionOnDisk::new();
    let listed: Vec<Value> =
        (0..2_500).flat_map(|number| [format!("Closed/{number}.cs"), format!("{number}.cs")]).map(|path| json!({ "path": path })).collect();
    let content = json!({ "kind": "open-documents", "format": 1, "documents": listed });
    files.remember("documents.json", content.to_string().as_bytes());
    let closed = files.path("Shop/Closed");

    // Act
    let read = RememberedDocuments::read_where(&files.state_folder(), |path| !path.starts_with(&closed)).unwrap_or_default().documents;

    // Assert
    assert_eq!(read.len(), 2_000);
    assert_eq!(read.last().map(|last| &last.path), Some(&files.path("Shop/1999.cs")));
}

/// Covers SOLSTATE-004: without documents there is nothing to remember, so nothing is created, and what was remembered before is gone.
#[test]
fn write_when_there_are_no_documents_should_forget_the_earlier_ones_and_create_nothing() {
    // Arrange
    let files = SolutionOnDisk::new();
    let nothing = RememberedDocuments::default();

    // Act
    let written_first = nothing.write(&files.state_folder());
    let is_created = files.path("Shop/.rt").exists();
    RememberedDocuments { documents: vec![document(&files, "Shop/a.txt", 0)] }.write(&files.state_folder()).expect("the folder is writable");
    let written_last = nothing.write(&files.state_folder());

    // Assert
    assert_eq!((written_first, is_created, written_last), (Ok(()), false, Ok(())));
    assert!(!files.path(FILE).exists());
    assert_eq!(RememberedDocuments::read(&files.state_folder()), None);
}

/// Covers SOLSTATE-032: only the documents in front are remembered when there are very many, and the main caret when a document has very many.
#[test]
fn write_when_there_is_more_than_the_limits_allow_should_remember_the_front_and_the_main_caret() {
    // Arrange
    let files = SolutionOnDisk::new();
    let mut documents: Vec<RememberedDocument> = (0..2_001).map(|number| document(&files, &format!("Shop/{number}.cs"), number)).collect();
    documents[0].place = Some(place(100));
    documents[1].place = Some(place(101));

    // Act
    RememberedDocuments { documents: documents.clone() }.write(&files.state_folder()).expect("the folder is writable");

    // Assert
    let read = RememberedDocuments::read(&files.state_folder()).map_or_else(Vec::new, |found| found.documents);
    assert_eq!(read.len(), 2_000);
    assert_eq!(read.last().map(|last| &last.path), Some(&files.path("Shop/1999.cs")));
    assert_eq!(read[0].place, Some(place(100)));
    let only_main = DocumentPlace { selections: vec![selection((1, 0), (1, 4))], main: 0, ..place(0) };
    assert_eq!(read[1].place, Some(only_main));
}
