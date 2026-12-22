//! Unit tests for [`TaskScan`].

use std::{
    fs,
    path::Path,
    sync::{Arc, atomic::AtomicU64},
};

use gpui::TestAppContext;
use rustide_editor::fixtures::FakeStructureProvider;
use rustide_editor_view::{LanguageSupport, StructureProviders, register_language};
use rustide_text::{TextSnapshot, TextVersion};
use tempfile::TempDir;

use crate::{
    task_file::{FileKey, TaskFile},
    task_scan::{FileRecord, FileRecords, OpenDocument, ScannedFiles, TaskScan, TaskSource},
    task_token::TaskTokens,
    token_finder::TokenFinder,
};

/// Returns the languages of a program in which a file whose name ends in `.cs` has comments: what follows two slashes in a line.
fn providers() -> StructureProviders {
    let context = TestAppContext::single();
    context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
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
    context.read(StructureProviders::now)
}

/// Returns what finds the default tokens, as those of `generation`.
fn finder(generation: u64) -> Arc<TokenFinder> {
    Arc::new(TokenFinder::new(&TaskTokens::DEFAULT, generation))
}

/// Returns the open document at `path` with `text`, which is the text and its version, or without a text yet.
fn document(path: &Path, text: Option<(&str, u64)>) -> OpenDocument {
    OpenDocument { path: path.to_path_buf(), text: text.map(|(written, version)| TextSnapshot::new(written, TextVersion::new(version))) }
}

/// Looks through `files` while `documents` are open, for a person. `known` is what the look before found, and `tokens` are what finds the tasks and the
/// id of the next new one.
fn look(files: ScannedFiles, documents: Vec<OpenDocument>, known: &Arc<FileRecords>, tokens: (&Arc<TokenFinder>, &Arc<AtomicU64>)) -> Arc<FileRecords> {
    let scan = TaskScan {
        files,
        documents,
        known: Arc::clone(known),
        finder: Arc::clone(tokens.0),
        providers: providers(),
        agents: Vec::new(),
        ids: Arc::clone(tokens.1),
    };
    Arc::new(scan.run())
}

/// Returns the ids and the descriptions of the tasks that `records` list, in the order of the list.
fn tasks(records: &FileRecords) -> Vec<(u64, String)> {
    records.list().tasks().iter().map(|task| (task.id, task.found.description.to_string())).collect()
}

/// Returns what is known of the file at `path` before it was ever read: a file of the solution without tasks.
fn unread_record(path: &Path) -> Arc<FileRecords> {
    let record = FileRecord {
        file: Arc::new(TaskFile::new(path, None)),
        source: TaskSource::Disk(None),
        is_of_solution: true,
        generation: 0,
        tasks: Arc::from([]),
        is_unread: false,
    };
    Arc::new(FileRecords { files: [(FileKey::of(path), record)].into(), ..FileRecords::default() })
}

/// Covers TASKLIST-010 and TASKLIST-021: without a solution the tasks are those of the open documents whose language has comments, from their texts.
#[test]
fn run_when_everything_is_looked_through_without_a_solution_should_list_the_tasks_of_the_open_documents() {
    // Arrange
    let folder = Path::new("nowhere");
    let documents = vec![
        document(&folder.join("A.cs"), Some(("// TODO: one\nint a; // HACK two\n", 1))),
        document(&folder.join("notes.txt"), Some(("// TODO: no code\n", 1))),
        document(&folder.join("Loading.cs"), None),
    ];
    let ids = Arc::new(AtomicU64::new(1));

    // Act
    let records = look(ScannedFiles::Everything(None), documents, &Arc::default(), (&finder(0), &ids));

    // Assert
    assert_eq!(tasks(&records), [(1, "TODO: one".to_owned()), (2, "HACK two".to_owned())]);
    let list = records.list();
    assert_eq!((list.unread_files, list.files_left_out), (1, 0), "the document without a text is looked for on the disk, where it is not");
    assert_eq!(records.files.get(&FileKey::of(&folder.join("A.cs"))).map(|record| record.source), Some(TaskSource::Document(TextVersion::new(1))));
}

/// Covers TASKLIST-021 and TASKLIST-024: a document that was opened is looked through alone, once its text is there, and the others stay as they are.
#[test]
fn run_when_a_document_was_opened_should_add_its_tasks_and_leave_the_others_alone() {
    // Arrange
    let folder = Path::new("nowhere");
    let (first, second) = (folder.join("A.cs"), folder.join("B.cs"));
    let ids = Arc::new(AtomicU64::new(1));
    let tokens = (&finder(0), &ids);
    let with_first = look(ScannedFiles::Everything(None), vec![document(&first, Some(("// TODO: one\n", 1)))], &Arc::default(), tokens);
    let open = |text: Option<(&str, u64)>| vec![document(&first, Some(("// TODO: changed, and not looked at\n", 2))), document(&second, text)];

    // Act
    let while_loading = look(ScannedFiles::Files(vec![second.clone()]), open(None), &with_first, tokens);
    let loaded = look(ScannedFiles::Files(vec![second.clone()]), open(Some(("// HACK: two\n", 1))), &while_loading, tokens);

    // Assert
    assert_eq!(tasks(&while_loading), [(1, "TODO: one".to_owned())], "its text is on its way");
    assert_eq!(tasks(&loaded), [(1, "TODO: one".to_owned()), (2, "HACK: two".to_owned())]);
}

/// Covers TASKLIST-010: a document of no solution has its tasks listed only while it is open.
#[test]
fn run_when_a_document_of_no_solution_was_closed_should_forget_its_tasks() {
    // Arrange
    let path = Path::new("nowhere").join("A.cs");
    let ids = Arc::new(AtomicU64::new(1));
    let tokens = (&finder(0), &ids);
    let open = look(ScannedFiles::Everything(None), vec![document(&path, Some(("// TODO: one\n", 1)))], &Arc::default(), tokens);

    // Act
    let closed = look(ScannedFiles::Files(vec![path]), Vec::new(), &open, tokens);

    // Assert
    assert_eq!((tasks(&open).len(), tasks(&closed).len(), closed.files.len()), (1, 0, 0));
}

/// Covers TASKLIST-061: a task keeps its id while it says the same in its file, and a new one gets an id that no task had.
#[test]
fn run_when_a_document_was_edited_should_keep_the_ids_of_the_tasks_that_say_the_same() {
    // Arrange
    let path = Path::new("nowhere").join("A.cs");
    let ids = Arc::new(AtomicU64::new(1));
    let tokens = (&finder(0), &ids);
    let edited = |text: &str, version: u64, known: &Arc<FileRecords>| {
        look(ScannedFiles::Files(vec![path.clone()]), vec![document(&path, Some((text, version)))], known, tokens)
    };
    let before = edited("// TODO: one\n// TODO: one\n// HACK two\n", 1, &Arc::default());

    // Act
    let after = edited("// HACK two\n// TODO: new\n// TODO: one\n", 2, &before);
    let emptied = edited("class A { }\n", 3, &after);
    let again = edited("// TODO: one\n", 4, &emptied);

    // Assert
    assert_eq!(tasks(&before), [(1, "TODO: one".to_owned()), (2, "TODO: one".to_owned()), (3, "HACK two".to_owned())]);
    assert_eq!(tasks(&after), [(3, "HACK two".to_owned()), (4, "TODO: new".to_owned()), (1, "TODO: one".to_owned())]);
    assert_eq!((tasks(&emptied), tasks(&again)), (Vec::new(), vec![(5, "TODO: one".to_owned())]), "an id is not used again");
}

/// Covers TASKLIST-024 and TASKLIST-013: a text that was looked through is not looked through again, unless the tokens are others now.
#[test]
fn run_when_the_text_is_the_one_that_was_looked_through_should_keep_what_was_found() {
    // Arrange
    let path = Path::new("nowhere").join("A.cs");
    let ids = Arc::new(AtomicU64::new(1));
    let key = FileKey::of(&path);
    let looked = |known: &Arc<FileRecords>, generation: u64| {
        look(ScannedFiles::Files(vec![path.clone()]), vec![document(&path, Some(("// TODO: one\n", 7)))], known, (&finder(generation), &ids))
    };
    let first = looked(&Arc::default(), 0);

    // Act
    let same = looked(&first, 0);
    let other_tokens = looked(&same, 1);

    // Assert
    let found = |records: &FileRecords| records.files.get(&key).map(|record| Arc::clone(&record.tasks));
    let (at_first, kept, found_again) = (found(&first), found(&same), found(&other_tokens));
    assert!(at_first.as_ref().zip(kept.as_ref()).is_some_and(|(one, other)| Arc::ptr_eq(one, other)), "nothing was looked through again");
    assert!(kept.as_ref().zip(found_again.as_ref()).is_some_and(|(one, other)| !Arc::ptr_eq(one, other)), "other tokens find other tasks");
    assert_eq!(tasks(&other_tokens), [(1, "TODO: one".to_owned())]);
}

/// Covers TASKLIST-022 and TASKLIST-014: a file that is not open is read from the disk when it is another one than when it was read, and one that cannot
/// be read has no tasks and is counted.
#[test]
fn run_when_a_file_on_the_disk_changed_should_read_it_again() {
    // Arrange
    let folder = TempDir::new().expect("a folder for the files of the test can be made");
    let path = folder.path().join("Disk.cs");
    fs::write(&path, "// TODO: on the disk\n").expect("the file can be written into the folder of the test");
    let ids = Arc::new(AtomicU64::new(1));
    let key = FileKey::of(&path);
    let read = |known: &Arc<FileRecords>| look(ScannedFiles::Files(vec![path.clone()]), Vec::new(), known, (&finder(0), &ids));

    // Act
    let first = read(&unread_record(&path));
    let unchanged = read(&first);
    fs::write(&path, "// TODO: on the disk\n// HACK: and more\n").expect("the file can be written again");
    let changed = read(&unchanged);
    fs::remove_file(&path).expect("the test wrote the file");
    let gone = read(&changed);

    // Assert
    let found = |records: &FileRecords| records.files.get(&key).map(|record| Arc::clone(&record.tasks));
    assert_eq!(tasks(&first), [(1, "TODO: on the disk".to_owned())]);
    assert!(found(&first).zip(found(&unchanged)).is_some_and(|(one, other)| Arc::ptr_eq(&one, &other)), "a file that is as it was is not read again");
    assert_eq!(tasks(&changed), [(1, "TODO: on the disk".to_owned()), (2, "HACK: and more".to_owned())]);
    assert_eq!((tasks(&gone).len(), gone.list().unread_files, changed.list().unread_files), (0, 1, 0));
    assert_eq!(gone.files.get(&key).map(|record| record.source), Some(TaskSource::Disk(None)));
}

/// Covers TASKLIST-030 and TASKLIST-060: the list has the tasks of the files in their order, and counts the files that were not read or left out.
#[test]
fn list_when_files_were_looked_through_should_order_their_tasks_and_count_the_files() {
    // Arrange
    let folder = Path::new("nowhere");
    let ids = Arc::new(AtomicU64::new(1));
    let documents = vec![
        document(&folder.join("b.cs"), Some(("// TODO: in b\n", 1))),
        document(&folder.join("A.cs"), Some(("// TODO: first in A\n// TODO: second in A\n", 1))),
        document(&folder.join("Empty.cs"), Some(("class Empty { }\n", 1))),
    ];
    let looked = look(ScannedFiles::Everything(None), documents, &Arc::default(), (&finder(0), &ids));
    let mut records = FileRecords::clone(&looked);
    records.left_out.extend([FileKey::of(&folder.join("Secret.cs")), FileKey::of(&folder.join("Other.cs"))]);

    // Act
    let list = records.list();

    // Assert
    let descriptions: Vec<&str> = list.tasks().iter().map(|task| &*task.found.description).collect();
    assert_eq!(descriptions, ["TODO: first in A", "TODO: second in A", "TODO: in b"], "by the path, without regard to capitals");
    assert_eq!((list.unread_files, list.files_left_out, list.is_cut_off), (0, 2, false));
}
