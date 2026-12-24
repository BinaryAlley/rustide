//! Unit tests for [`TaskScan`].

use std::{
    array, fs, io,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_editor::{StructureProvider, StructureRegion, fixtures::FakeStructureProvider};
use rustide_editor_view::{LanguageSupport, StructureProviders, register_language};
use rustide_text::{ByteOffset, EncodingDetection, TextSnapshot, TextVersion};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FileAccess, FolderPlace};
use tempfile::TempDir;

use crate::{
    task_file::{FileKey, TaskFile},
    task_list::{MOST_TASKS, TaskList},
    task_scan::{FileRecord, FileRecords, FinishedFiles, OpenDocument, ScannedFiles, TaskIds, TaskScan, TaskSource},
    task_token::TaskTokens,
    token_finder::TokenFinder,
};

/// A language that stops the look while its first text is looked through, as somebody else does meanwhile.
#[derive(Debug, Default)]
struct StoppingProvider {
    /// What the look goes by.
    is_stopped: Arc<AtomicBool>,
    /// How many texts were looked through.
    looked_through: AtomicUsize,
}

impl StructureProvider for StoppingProvider {
    fn regions(&self, _: &TextSnapshot) -> Vec<StructureRegion> {
        Vec::new()
    }

    fn comment_lines(&self, snapshot: &TextSnapshot) -> Option<Vec<Range<ByteOffset>>> {
        self.looked_through.fetch_add(1, Ordering::Relaxed);
        self.is_stopped.store(true, Ordering::Relaxed);
        FakeStructureProvider.comment_lines(snapshot)
    }
}

/// Returns the languages of a program in which a file whose name ends in `.cs` has comments: what follows two slashes in a line.
fn providers() -> StructureProviders {
    providers_with(Arc::new(FakeStructureProvider))
}

/// Returns the languages of a program in which `provider` says where the comments of a file are whose name ends in `.cs`.
fn providers_with(provider: Arc<dyn StructureProvider>) -> StructureProviders {
    let context = TestAppContext::single();
    context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                structure_provider: Some(provider),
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

/// Returns what somebody may use to whom every file is open, as it is while Rustide runs no command of an agent.
fn everybody() -> FileAccess {
    TestAppContext::single().read(FileAccess::now)
}

/// Returns what an agent may use that was given `folder` and nothing else.
fn agent_with(folder: &Path) -> FileAccess {
    let context = TestAppContext::single();
    let connection = AgentConnectionId::new(1);
    context.update(|app| {
        AgentFolders::give(app, connection, vec![FolderPlace::new(folder).follow()]);
        CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(connection)), |agent_app| FileAccess::now(agent_app))
    })
}

/// Looks through `files` while `documents` are open and every file is open to agents. `known` is what the look before found, and `tokens` are what finds
/// the tasks and what gives the new ones their ids.
fn look(files: ScannedFiles, documents: Vec<OpenDocument>, known: &Arc<FileRecords>, tokens: (&Arc<TokenFinder>, &Arc<TaskIds>)) -> Arc<FileRecords> {
    let scan = TaskScan {
        files,
        documents,
        first_edit: 0,
        known: Arc::clone(known),
        finder: Arc::clone(tokens.0),
        detection: EncodingDetection::default(),
        providers: providers(),
        agents: everybody(),
        reads_everything: true,
        ids: Arc::clone(tokens.1),
        is_stopped: Arc::default(),
        finished: Arc::default(),
    };
    Arc::new(scan.run().expect("nothing stops the look"))
}

/// Looks through the open `documents`, of which only the files that `agents` may use are open to agents. The others are read only if `reads_everything`
/// says so, as they are for a person.
fn look_with(agents: &FileAccess, reads_everything: bool, documents: Vec<OpenDocument>, known: (&Arc<FileRecords>, &Arc<TaskIds>)) -> Arc<FileRecords> {
    let scan = TaskScan {
        files: ScannedFiles::Everything(None),
        documents,
        first_edit: 0,
        known: Arc::clone(known.0),
        finder: finder(0),
        detection: EncodingDetection::default(),
        providers: providers(),
        agents: agents.clone(),
        reads_everything,
        ids: Arc::clone(known.1),
        is_stopped: Arc::default(),
        finished: Arc::default(),
    };
    Arc::new(scan.run().expect("nothing stops the look"))
}

/// Returns the ids and the descriptions of the tasks that `records` list for a person's window, in the order of the list.
fn tasks(records: &FileRecords) -> Vec<(u64, String)> {
    records.lists().everything.tasks().iter().map(|task| (task.id, task.found.description.to_string())).collect()
}

/// Returns the descriptions of the tasks of `list`, in its order.
fn descriptions(list: &TaskList) -> Vec<&str> {
    list.tasks().iter().map(|task| &*task.found.description).collect()
}

/// Makes the folders `Given` and `Other` in `folder`, each with the files that `files` name for it and what they hold, and returns the two folders.
fn two_folders(folder: &Path, files: &[(&str, &str, &[u8])]) -> Result<[PathBuf; 2], io::Error> {
    let folders = ["Given", "Other"].map(|name| folder.join(name));
    for made in &folders {
        fs::create_dir_all(made)?;
    }
    for (of, name, text) in files {
        fs::write(folder.join(of).join(name), text)?;
    }
    Ok(folders)
}

/// Returns what is known of the file at `path` before it was ever read: a file of the solution without tasks.
fn unread_record(path: &Path) -> Arc<FileRecords> {
    let record = FileRecord {
        file: Arc::new(TaskFile::new(path, None)),
        source: TaskSource::Disk(None),
        first_edit: 0,
        is_of_solution: true,
        is_open_to_agents: true,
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
    let ids = Arc::default();

    // Act
    let records = look(ScannedFiles::Everything(None), documents, &Arc::default(), (&finder(0), &ids));

    // Assert
    assert_eq!(tasks(&records), [(1, "TODO: one".to_owned()), (2, "HACK two".to_owned())]);
    let list = records.lists().everything;
    assert_eq!((list.unread_files, list.files_left_out), (1, 0), "the document without a text is looked for on the disk, where it is not");
    assert_eq!(records.files.get(&FileKey::of(&folder.join("A.cs"))).map(|record| record.source), Some(TaskSource::Document(TextVersion::new(1))));
}

/// Covers TASKLIST-021 and TASKLIST-024: a document that was opened is looked through alone, once its text is there, and the others stay as they are.
#[test]
fn run_when_a_document_was_opened_should_add_its_tasks_and_leave_the_others_alone() {
    // Arrange
    let folder = Path::new("nowhere");
    let (first, second) = (folder.join("A.cs"), folder.join("B.cs"));
    let ids = Arc::default();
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
    let ids = Arc::default();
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
    let ids = Arc::default();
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
    let ids = Arc::default();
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
    let ids = Arc::default();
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
    assert_eq!((tasks(&gone).len(), gone.lists().everything.unread_files, changed.lists().everything.unread_files), (0, 1, 0));
    assert_eq!(gone.files.get(&key).map(|record| record.source), Some(TaskSource::Disk(None)));
}

/// Covers TASKLIST-030 and TASKLIST-060: the list has the tasks of the files in their order, and counts the files that were not read or left out.
#[test]
fn list_when_files_were_looked_through_should_order_their_tasks_and_count_the_files() {
    // Arrange
    let folder = Path::new("nowhere");
    let ids = Arc::default();
    let documents = vec![
        document(&folder.join("b.cs"), Some(("// TODO: in b\n", 1))),
        document(&folder.join("A.cs"), Some(("// TODO: first in A\n// TODO: second in A\n", 1))),
        document(&folder.join("Empty.cs"), Some(("class Empty { }\n", 1))),
    ];
    let looked = look(ScannedFiles::Everything(None), documents, &Arc::default(), (&finder(0), &ids));
    let mut records = FileRecords::clone(&looked);
    records.left_out.extend([(FileKey::of(&folder.join("Secret.cs")), true), (FileKey::of(&folder.join("Other.cs")), false)]);

    // Act
    let lists = records.lists();

    // Assert
    let list = &lists.everything;
    assert_eq!(descriptions(list), ["TODO: first in A", "TODO: second in A", "TODO: in b"], "by the path, without regard to capitals");
    assert_eq!((list.unread_files, list.files_left_out, list.is_cut_off), (0, 2, false));
    assert!(Arc::ptr_eq(&lists.everything, &lists.given), "automation gives the same list while every file that was read is open to agents");
}

/// Covers TASKLIST-025: a look that is stopped goes on to no further file, and gives nothing of what it found.
#[test]
fn run_when_it_is_stopped_while_it_looks_through_a_file_should_leave_the_other_files_and_return_nothing() {
    // Arrange
    let folder = Path::new("nowhere");
    let provider = Arc::new(StoppingProvider::default());
    let language: Arc<dyn StructureProvider> = Arc::<StoppingProvider>::clone(&provider);
    let scan = TaskScan {
        files: ScannedFiles::Everything(None),
        documents: ["A.cs", "B.cs", "C.cs"].map(|name| document(&folder.join(name), Some(("// TODO: one\n", 1)))).to_vec(),
        first_edit: 0,
        known: Arc::default(),
        finder: finder(0),
        detection: EncodingDetection::default(),
        providers: providers_with(language),
        agents: everybody(),
        reads_everything: true,
        ids: Arc::default(),
        is_stopped: Arc::clone(&provider.is_stopped),
        finished: Arc::default(),
    };

    // Act
    let records = scan.run();

    // Assert
    assert!(records.is_none(), "{records:?}");
    assert_eq!(provider.looked_through.load(Ordering::Relaxed), 1, "the file that is looked through is the last one");
}

/// Covers TASKLIST-025: looks that are stopped again and again come to an end, since each goes on where the ones before it stopped. No file is looked
/// through twice, and each task has an id of its own.
#[test]
fn run_when_the_looks_before_it_were_stopped_should_look_through_only_what_they_had_not_finished() {
    // Arrange
    let folder = Path::new("nowhere");
    let provider = Arc::new(StoppingProvider::default());
    let language: Arc<dyn StructureProvider> = Arc::<StoppingProvider>::clone(&provider);
    let documents = ["A.cs", "B.cs", "C.cs"].map(|name| document(&folder.join(name), Some(("// TODO: one\n", 1)))).to_vec();
    let (providers, finished, ids) = (providers_with(language), Arc::default(), Arc::default());
    let next_look = || {
        provider.is_stopped.store(false, Ordering::Relaxed);
        let scan = TaskScan {
            files: ScannedFiles::Everything(None),
            documents: documents.clone(),
            first_edit: 0,
            known: Arc::default(),
            finder: finder(0),
            detection: EncodingDetection::default(),
            providers: providers.clone(),
            agents: everybody(),
            reads_everything: true,
            ids: Arc::clone(&ids),
            is_stopped: Arc::clone(&provider.is_stopped),
            finished: Arc::clone(&finished),
        };
        scan.run()
    };

    // Act
    let looks: [Option<FileRecords>; 4] = array::from_fn(|_| next_look());

    // Assert
    let [first, _, _, last] = looks;
    assert!(first.is_none(), "the first look is stopped after a file");
    assert_eq!(provider.looked_through.load(Ordering::Relaxed), 3, "each file is looked through once");
    let mut found: Vec<u64> = last.iter().flat_map(tasks).map(|(id, _)| id).collect();
    found.sort_unstable();
    assert_eq!(found, [1, 2, 3]);
}

/// Covers TASKLIST-025, TASKLIST-013 and TASKLIST-064: what a stopped look had finished counts only while the text and the tokens are the same, and the file
/// is still on the same side: open to agents or not.
#[test]
fn run_when_a_finished_file_has_changed_since_should_look_through_it_again() {
    // Arrange
    let path = Path::new("nowhere").join("A.cs");
    let agents = [everybody(), agent_with(Path::new("elsewhere"))];
    let [open, closed] = &agents;
    let look = |(text, version): (&str, u64), generation: u64, allowed: &FileAccess, finished: &Arc<FinishedFiles>, ids: &Arc<TaskIds>| {
        let provider = Arc::new(StoppingProvider::default());
        let language: Arc<dyn StructureProvider> = Arc::<StoppingProvider>::clone(&provider);
        let scan = TaskScan {
            files: ScannedFiles::Everything(None),
            documents: vec![document(&path, Some((text, version)))],
            first_edit: 0,
            known: Arc::default(),
            finder: finder(generation),
            detection: EncodingDetection::default(),
            providers: providers_with(language),
            agents: allowed.clone(),
            reads_everything: true,
            ids: Arc::clone(ids),
            is_stopped: Arc::default(),
            finished: Arc::clone(finished),
        };
        let records = scan.run().unwrap_or_default();
        (tasks(&records).into_iter().map(|(_, description)| description).collect::<Vec<_>>(), provider.looked_through.load(Ordering::Relaxed))
    };
    let first = ("// TODO: one\n", 1);
    let cases = [
        (first, 0, open, "TODO: one", 0),
        (("// TODO: two\n", 2), 0, open, "TODO: two", 1),
        (first, 1, open, "TODO: one", 1),
        (first, 0, closed, "TODO: one", 1),
    ];

    for (text, generation, allowed, expected, expected_count) in cases {
        let (finished, ids) = (Arc::default(), Arc::default());
        look(first, 0, open, &finished, &ids);

        // Act
        let again = look(text, generation, allowed, &finished, &ids);

        // Assert
        assert_eq!(again, (vec![expected.to_owned()], expected_count), "{text:?}, tokens {generation}");
    }
}

/// Covers TASKLIST-014: a file has no more tasks kept than it takes to know that the list does not keep them all.
#[test]
fn run_when_a_file_has_more_tasks_than_the_list_keeps_should_stop_finding_there() {
    // Arrange
    let path = Path::new("nowhere").join("Hostile.cs");
    let text = "// TODO\n".repeat(MOST_TASKS.saturating_add(50));

    // Act
    let records = look(ScannedFiles::Everything(None), vec![document(&path, Some((&text, 1)))], &Arc::default(), (&finder(0), &Arc::default()));

    // Assert
    let kept = records.files.get(&FileKey::of(&path)).map(|record| record.tasks.len());
    assert!(kept.is_some_and(|count| count <= MOST_TASKS.saturating_add(1)), "{kept:?} tasks of the file are kept");
    let list = records.lists().everything;
    assert_eq!((list.tasks().len(), list.is_cut_off), (MOST_TASKS, true));
}

/// Covers TASKLIST-064: a file that is not open to agents is not read while only agents have asked. For a person it is read, and then a person's window
/// has its tasks and automation has not.
#[test]
fn run_when_a_file_is_not_open_to_agents_should_read_it_for_a_person_only() {
    // Arrange
    let folder = TempDir::new().expect("a folder for the files of the test can be made");
    let no_text: &[u8] = &[b'/', b'/', 0, 0xFF, 0xFE, 0, 0, 1, 2, 3];
    let files = [("Given", "Code.cs", &b"// TODO: for everybody\n"[..]), ("Other", "Code.cs", b"// HACK: for the person\n"), ("Other", "Broken.cs", no_text)];
    let [given, other] = two_folders(folder.path(), &files).expect("the files can be written into the folder of the test");
    let documents = || vec![document(&given.join("Code.cs"), None), document(&other.join("Code.cs"), None), document(&other.join("Broken.cs"), None)];
    let (agents, ids) = (agent_with(&given), Arc::default());

    // Act
    let for_agents = look_with(&agents, false, documents(), (&Arc::default(), &ids));
    let for_a_person = look_with(&agents, true, documents(), (&for_agents, &ids));

    // Assert
    let (asked_by_agents, asked_by_a_person) = (for_agents.lists(), for_a_person.lists());
    assert_eq!(for_agents.files.len(), 1, "nothing of the other files is read");
    assert_eq!((descriptions(&asked_by_agents.everything), descriptions(&asked_by_agents.given)), (vec!["TODO: for everybody"], vec!["TODO: for everybody"]));
    assert_eq!(descriptions(&asked_by_a_person.everything), ["TODO: for everybody", "HACK: for the person"]);
    assert_eq!(descriptions(&asked_by_a_person.given), ["TODO: for everybody"]);
    let numbers = |list: &TaskList| (list.unread_files, list.files_left_out);
    assert_eq!((numbers(&asked_by_agents.given), numbers(&asked_by_a_person.given)), ((0, 2), (0, 2)), "the numbers go by what is given");
    assert_eq!(numbers(&asked_by_a_person.everything), (1, 2));
}

/// Covers TASKLIST-061 and TASKLIST-064: the tasks of the files open to agents are numbered without the others, so that their ids do not count those.
#[test]
fn run_when_a_file_is_not_open_to_agents_should_number_its_tasks_apart() {
    // Arrange
    let folder = TempDir::new().expect("a folder for the files of the test can be made");
    let files = [("Given", "A.cs", &b"// TODO: one\n"[..]), ("Other", "B.cs", b"// TODO: two\n// TODO: three\n"), ("Given", "C.cs", b"// TODO: four\n")];
    let [given, other] = two_folders(folder.path(), &files).expect("the files can be written into the folder of the test");
    let documents = vec![document(&given.join("A.cs"), None), document(&other.join("B.cs"), None), document(&given.join("C.cs"), None)];

    // Act
    let records = look_with(&agent_with(&given), true, documents, (&Arc::default(), &Arc::default()));

    // Assert
    let lists = records.lists();
    let mut given_ids: Vec<u64> = lists.given.tasks().iter().map(|task| task.id).collect();
    given_ids.sort_unstable();
    let other_ids: Vec<u64> = lists.everything.tasks().iter().map(|task| task.id).filter(|id| !given_ids.contains(id)).collect();
    assert_eq!(given_ids, [1, 2], "no id is missing between them");
    assert_eq!(other_ids.len(), 2);
    assert!(other_ids.iter().all(|id| *id > 2), "{other_ids:?}");
}

/// Covers TASKLIST-061: a task gets a new id when its file is not open to agents any more, or is again, and no id is used twice.
#[test]
fn run_when_a_file_changes_sides_should_give_its_tasks_new_ids() {
    // Arrange
    let folder = TempDir::new().expect("a folder for the files of the test can be made");
    let [given, other] = two_folders(folder.path(), &[("Given", "A.cs", b"// TODO: one\n")]).expect("the file can be written into the folder of the test");
    let documents = || vec![document(&given.join("A.cs"), None)];
    let ids = Arc::default();
    let id_in = |records: &FileRecords| records.lists().everything.tasks().first().map(|task| task.id);

    // Act
    let open = look_with(&agent_with(&given), true, documents(), (&Arc::default(), &ids));
    let closed = look_with(&agent_with(&other), true, documents(), (&open, &ids));
    let open_again = look_with(&agent_with(&given), true, documents(), (&closed, &ids));

    // Assert
    let (first, second, third) = (id_in(&open), id_in(&closed), id_in(&open_again));
    assert_eq!(first, Some(1));
    assert!(second.is_some() && third.is_some() && first != second && second != third && first != third, "{first:?} {second:?} {third:?}");
    assert_eq!((open.lists().given.tasks().len(), closed.lists().given.tasks().len()), (1, 0));
}

/// Covers TASKLIST-064: a file of the solution that was not read, because it is not open to agents, is still counted after its document was closed. A
/// document of no solution that was not read is forgotten when it is closed.
#[test]
fn run_when_the_document_of_a_file_that_was_not_read_is_closed_should_still_count_a_file_of_the_solution() {
    // Arrange
    let folder = TempDir::new().expect("a folder for the files of the test can be made");
    let files = [("Other", "Held.cs", &b"// TODO: not for agents\n"[..]), ("Other", "Loose.cs", b"// TODO: not for agents either\n")];
    let [given, other] = two_folders(folder.path(), &files).expect("the files can be written into the folder of the test");
    let (held, loose) = (other.join("Held.cs"), other.join("Loose.cs"));
    let mut known = FileRecords::default();
    known.left_out.extend([(FileKey::of(&held), true), (FileKey::of(&loose), false)]);
    let scan = TaskScan {
        files: ScannedFiles::Files(vec![held, loose]),
        documents: Vec::new(),
        first_edit: 0,
        known: Arc::new(known),
        finder: finder(0),
        detection: EncodingDetection::default(),
        providers: providers(),
        agents: agent_with(&given),
        reads_everything: false,
        ids: Arc::default(),
        is_stopped: Arc::default(),
        finished: Arc::default(),
    };

    // Act
    let records = scan.run().expect("nothing stops the look");

    // Assert
    assert_eq!((records.lists().given.files_left_out, records.files.len()), (1, 0));
}
