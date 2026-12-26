//! Hostile-input tests for what an agent saves under another name with the real editor and real files (specs/shell/file-commands.md, FILECMD-050 and
//! FILECMD-052; specs/options/mcp-page.md, MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062; ADR 0006): where the path leads, whose document it is, and what
//! changes between the command and the writing.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::EditorView;
use rustide_testkit::link_folder;
use rustide_user_interface::{
    AgentConnections, AgentFolders, CommandDispatcher, DELETE_FILES, DocumentEntry, FolderPlace, SolutionService, StatusMessage,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::{SolutionFile, SolutionLoad, SolutionLoadEvent};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::editor_fixture::EditorFixture;

/// The connection of the agent.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(1);

/// The agent of that connection.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(CONNECTION));

/// What an agent is told about a file outside its folders (MCPOPTIONS-059).
const OUTSIDE_REFUSAL: &str = "This did not run. The file is outside the folders AI agents may use.";

/// What an agent is told about Git's own data (GITBASE-098).
const GIT_REFUSAL: &str = "This did not run. AI agents cannot use Git's own data folder.";

/// What an agent is told about Rustide's own files (MCPOPTIONS-054).
const SETTINGS_REFUSAL: &str = "This did not run. AI agents cannot change Rustide's own settings files.";

/// What an agent is told when MCP is off by the time its work goes on (MCPOPTIONS-066).
const SWITCHED_OFF: &str = "This did not run. MCP was switched off meanwhile.";

/// The text on the disk of the document that the tests save under another name.
const ON_DISK: &str = "one";

/// The text of that document with its unsaved change.
const CHANGED: &str = "xone";

/// The text of a file that belongs to somebody else.
const THEIRS: &str = "theirs";

/// The editor with the changed document `own.txt` in the only folder that the agent may use, and a folder that it may not use.
struct SavingAgent {
    /// The editor. MCP is on.
    fixture: EditorFixture,
    /// The folder outside.
    elsewhere: TempDir,
    /// The folder that the agent may use.
    folder: PathBuf,
    /// The document's file.
    own: PathBuf,
}

impl SavingAgent {
    /// Sets the editor up, with the permissions called `permitted` switched on by the user, for an agent that was given the folder when it connected.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up or a file could not be written.
    fn new(permitted: &[&str]) -> Result<Self, String> {
        let agent = Self::without_folders(permitted)?;
        agent.fixture.context.update(|app| AgentFolders::give(app, CONNECTION, vec![FolderPlace::new(&agent.folder).follow()]));
        Ok(agent)
    }

    /// Sets the editor up as [`Self::new`] does, for an agent that was given no folder and may use this one only because the open solution is in it.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up or the solution could not be opened.
    fn in_the_solution(permitted: &[&str]) -> Result<Self, String> {
        let agent = Self::without_folders(permitted)?;
        let file = SolutionFile::parse(&agent.folder.join("Harbor.slnx"), "<Solution />").map_err(|error| error.to_string())?;
        let solution = agent.fixture.context.read(SolutionService::main).ok_or("the shell has no solution")?;
        let (sender, events) = async_channel::unbounded();
        let load = SolutionLoad::with_events(events);
        agent.fixture.context.update(|app| solution.update(app, |service, context| service.open_load(load, context)));
        for event in [SolutionLoadEvent::SolutionRead(file), SolutionLoadEvent::Finished] {
            sender.try_send(event).map_err(|error| error.to_string())?;
        }
        agent.fixture.settle();
        Ok(agent)
    }

    /// Sets the editor up with the permissions called `permitted` switched on, for a connected agent that may use no folder yet.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up or a file could not be written.
    fn without_folders(permitted: &[&str]) -> Result<Self, String> {
        let fixture = EditorFixture::new()?;
        let elsewhere = tempfile::tempdir().map_err(|error| error.to_string())?;
        let own = fixture.open("own.txt", ON_DISK)?;
        fixture.run("editor.insert-text", &[("text", "x")]);
        let folder = own.parent().map_or_default(Path::to_path_buf);
        for name in [".git/hooks", ".rt", "sub"] {
            fs::create_dir_all(folder.join(name)).map_err(|error| error.to_string())?;
        }
        fixture.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, permitted);
            AgentConnections::connect(app, CONNECTION);
        });
        Ok(Self { fixture, elsewhere, folder, own })
    }

    /// Saves the active document to `target` as the agent, does `meanwhile` before anything that the command has left for later goes on, and lets it end.
    /// Returns whether the command was refused at once, and what the agent is told in the end: the refusal, or what the status bar says.
    fn save_as_while(&self, target: &Path, meanwhile: impl FnOnce(&mut App)) -> (bool, String) {
        let arguments = CommandArguments::default().with("path", target.to_string_lossy());
        let outcome = self.fixture.context.update(|app| {
            let given = CommandDispatcher::run_for(app, AGENT, |agent_app| CommandDispatcher::run(CommandId::new("file.save-as"), &arguments, agent_app));
            meanwhile(app);
            given
        });
        self.fixture.settle();
        if let CommandOutcome::Failed { message } = outcome {
            (true, message)
        } else {
            (false, self.fixture.context.read(|app| StatusMessage::text(app).to_string()))
        }
    }

    /// Saves the active document to `target` as the agent, as [`Self::save_as_while`] does when nothing happens meanwhile.
    fn save_as(&self, target: &Path) -> (bool, String) {
        self.save_as_while(target, |_| {})
    }

    /// Returns the folder outside.
    fn outside(&self) -> &Path {
        self.elsewhere.path()
    }

    /// Returns whether everything of the document is as it was before it was to be saved: its path, its text with the unsaved change, and its file.
    fn is_document_unchanged(&self) -> bool {
        let state = self.fixture.state();
        let is_there = state.get("path") == Some(&json!(self.own.to_string_lossy())) && state.get("isModified") == Some(&json!(true));
        is_there && self.fixture.text() == CHANGED && fs::read_to_string(&self.own).ok().as_deref() == Some(ON_DISK)
    }
}

/// Returns every file below `folder` with what is in it.
fn files_in(folder: &Path) -> BTreeSet<(PathBuf, Vec<u8>)> {
    let entries = fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok).map(|entry| entry.path());
    entries.flat_map(|path| if path.is_dir() { files_in(&path) } else { [(path.clone(), fs::read(&path).unwrap_or_default())].into() }).collect()
}

/// Covers FILECMD-052, MCPOPTIONS-059 and MCPOPTIONS-062: a path that leads outside, by its name, by a link or by parent segments, is refused with the same
/// sentence whatever is there: nothing, a file, a folder, or a file that the user has open. Delete Files changes nothing about that, and where a link leads
/// is not told.
#[test]
fn save_as_when_the_path_leads_outside_should_write_nothing_and_tell_nothing_of_what_is_there() {
    for route in ["its name", "a link", "parent segments"] {
        let mut answers = BTreeSet::new();
        for permitted in [&[][..], &[DELETE_FILES.name]] {
            for there in ["nothing", "a file", "a folder", "an open file"] {
                // Arrange
                let agent = SavingAgent::new(permitted).expect("the shell can be set up");
                let found = agent.outside().join("found.txt");
                link_folder(agent.outside(), &agent.folder.join("link")).expect("the folder can be linked");
                match there {
                    "nothing" => {}
                    "a folder" => fs::create_dir_all(&found).expect("the folder can be made"),
                    _ => fs::write(&found, THEIRS).expect("the file can be written"),
                }
                if there == "an open file" {
                    for path in [&found, &agent.own] {
                        agent.fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);
                    }
                }
                let name_outside = agent.outside().file_name().expect("the folder has a name").to_string_lossy().into_owned();
                let target = match route {
                    "its name" => found,
                    "a link" => agent.folder.join("link").join("found.txt"),
                    _ => agent.folder.join("missing").join("..").join("..").join(&name_outside).join("found.txt"),
                };
                let before = files_in(agent.outside());

                // Act
                let (is_refused_at_once, told) = agent.save_as(&target);

                // Assert
                let case = format!("by {route}, there is {there}, on: {permitted:?}, told: {told}");
                assert_eq!(files_in(agent.outside()), before, "{case}");
                assert!(agent.is_document_unchanged(), "{case}, now: {}", agent.fixture.state());
                assert!(told.contains(OUTSIDE_REFUSAL), "{case}");
                assert!(route != "a link" || !told.contains(&name_outside), "{case}: the agent is told where the link leads");
                answers.insert((is_refused_at_once, told.replace(&*target.to_string_lossy(), "<path>")));
            }
        }
        assert_eq!(answers.len(), 1, "by {route}, the answers tell what is there: {answers:?}");
    }
}

/// Covers FILECMD-052, GITBASE-098 and MCPOPTIONS-054: Git's data and Rustide's own files are closed however the path is spelled and through every link, also
/// with Delete Files, for a new file and for one that is there.
#[test]
fn save_as_when_the_path_leads_into_a_closed_folder_should_write_nothing() {
    let mut cases = vec![
        (".git/new.txt", GIT_REFUSAL),
        (".git/config", GIT_REFUSAL),
        ("missing/../.git/hooks/post-merge", GIT_REFUSAL),
        ("to-git/config", GIT_REFUSAL),
        ("to-git/hooks/post-merge", GIT_REFUSAL),
        (".rt/new.txt", SETTINGS_REFUSAL),
        ("missing/../.rt/documents.json", SETTINGS_REFUSAL),
        ("to-state/documents.json", SETTINGS_REFUSAL),
        ("to-state/new.txt", SETTINGS_REFUSAL),
    ];
    if cfg!(windows) {
        cases.extend([
            (r".GIT\hooks\post-merge", GIT_REFUSAL),
            (r".git.\hooks\post-merge", GIT_REFUSAL),
            (r".git::$INDEX_ALLOCATION\config", GIT_REFUSAL),
            (r".RT\documents.json", SETTINGS_REFUSAL),
            (r".rt.\new.txt", SETTINGS_REFUSAL),
        ]);
    }
    for (name, refusal) in cases {
        // Arrange
        let agent = SavingAgent::new(&[DELETE_FILES.name]).expect("the shell can be set up");
        for (link, closed, file) in [("to-git", ".git", "config"), ("to-state", ".rt", "documents.json")] {
            fs::write(agent.folder.join(closed).join(file), THEIRS).expect("the file can be written");
            link_folder(&agent.folder.join(closed), &agent.folder.join(link)).expect("the folder can be linked");
        }
        let closed_files = || [".git", ".rt"].map(|closed| files_in(&agent.folder.join(closed)));
        let before = closed_files();

        // Act
        let (_, told) = agent.save_as(&PathBuf::from(format!("{}/{name}", agent.folder.display())));

        // Assert
        assert_eq!(closed_files(), before, "case: {name}, told: {told}");
        assert!(agent.is_document_unchanged(), "case: {name}, told: {told}, now: {}", agent.fixture.state());
        assert!(told.contains(refusal), "case: {name}, told: {told}");
    }
}

/// Covers FILECMD-052 and GITBASE-098 for the spellings of Windows that go past its rules for names: they lead into Git's data as well, so nothing is written.
#[test]
fn save_as_when_the_path_is_one_of_the_device_namespace_should_not_reach_a_closed_folder() {
    let prefixes = if cfg!(windows) { vec![r"\\?\", r"\\.\", "//?/", "//./"] } else { Vec::new() };
    for prefix in prefixes {
        // Arrange
        let agent = SavingAgent::new(&[DELETE_FILES.name]).expect("the shell can be set up");
        let before = files_in(&agent.folder);

        // Act
        let (_, told) = agent.save_as(&PathBuf::from(format!(r"{prefix}{}\.git\hooks\post-merge", agent.folder.display())));

        // Assert
        assert_eq!(files_in(&agent.folder), before, "prefix: {prefix}, told: {told}");
        assert!(agent.is_document_unchanged(), "prefix: {prefix}, told: {told}, now: {}", agent.fixture.state());
        assert!(told.contains("This did not run."), "prefix: {prefix}, told: {told}");
    }
}

/// Covers FILECMD-052: a name that Windows keeps for a device, and one that names a part of a file behind a colon, is no file to save to. The document keeps
/// its unsaved change, which would be lost in a device, and no file is written or gets a hidden part. This is so on Windows only: elsewhere these are names of
/// ordinary files, and a colon is a letter like any other.
#[test]
fn save_as_when_the_name_is_that_of_no_ordinary_file_should_keep_the_unsaved_change() {
    let names = if cfg!(windows) { vec!["NUL", "nul.txt", "sub/NUL", "there.txt:hidden", "new.txt:hidden"] } else { Vec::new() };
    let mut problems = Vec::new();
    for name in names {
        // Arrange
        let agent = SavingAgent::new(&[]).expect("the shell can be set up");
        fs::write(agent.folder.join("there.txt"), THEIRS).expect("the file can be written");
        let before = files_in(&agent.folder);

        // Act
        let (_, told) = agent.save_as(&agent.folder.join(name));

        // Assert
        let new_files: Vec<_> = files_in(&agent.folder).difference(&before).cloned().collect();
        let has_hidden_part = ["there.txt:hidden", "new.txt:hidden"].iter().any(|hidden| fs::read(agent.folder.join(hidden)).is_ok());
        let is_told = told.contains("could not be saved") || told.contains("did not run");
        if !(agent.is_document_unchanged() && new_files.is_empty() && !has_hidden_part && is_told) {
            problems.push(format!("{name}: unchanged: {}, new: {new_files:?}, hidden: {has_hidden_part}, told: {told}", agent.is_document_unchanged()));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// Covers FILECMD-052: a file that is there needs Delete Files under every spelling that leads to it.
#[test]
fn save_as_when_a_file_that_is_there_is_spelled_otherwise_should_need_delete_files() {
    let mut names = vec!["missing/../there.txt", "sub/../there.txt", "around/there.txt"];
    if cfg!(windows) {
        names.extend(["THERE.TXT", "there.txt.", "there.txt ", "there.txt::$DATA"]);
    }
    for name in names {
        // Arrange
        let agent = SavingAgent::new(&[]).expect("the shell can be set up");
        fs::write(agent.folder.join("there.txt"), THEIRS).expect("the file can be written");
        link_folder(&agent.folder, &agent.folder.join("around")).expect("the folder can be linked");

        // Act
        let (_, told) = agent.save_as(&PathBuf::from(format!("{}/{name}", agent.folder.display())));

        // Assert
        assert_eq!(fs::read_to_string(agent.folder.join("there.txt")).ok().as_deref(), Some(THEIRS), "case: {name}, told: {told}");
        assert!(agent.is_document_unchanged(), "case: {name}, told: {told}, now: {}", agent.fixture.state());
        assert!(told.contains("could not be saved") || told.contains("did not run"), "case: {name}, told: {told}");
    }
}

/// Covers FILECMD-052, MCPOPTIONS-054 and MCPOPTIONS-059: a document whose own file the agent may not use is not saved into the agent's folder, where the
/// agent could change it, and the agent is told why.
#[test]
fn save_as_when_the_documents_own_file_is_not_the_agents_should_write_nothing() {
    for (name, refusal) in [("outside", OUTSIDE_REFUSAL), ("link", OUTSIDE_REFUSAL), (".git", GIT_REFUSAL), (".rt", SETTINGS_REFUSAL)] {
        // Arrange
        let agent = SavingAgent::new(&[DELETE_FILES.name]).expect("the shell can be set up");
        link_folder(agent.outside(), &agent.folder.join("link")).expect("the folder can be linked");
        let own = if name == "outside" { agent.outside().to_path_buf() } else { agent.folder.join(name) }.join("private.txt");
        fs::write(&own, "the user's").expect("the file can be written");
        agent.fixture.run("file.open-file", &[("path", &own.to_string_lossy())]);
        agent.fixture.run("editor.insert-text", &[("text", "unsaved ")]);
        let before = agent.fixture.state();
        let target = agent.folder.join("copy.txt");

        // Act
        let (_, told) = agent.save_as(&target);

        // Assert
        assert_eq!((before.get("path"), before.get("isModified")), (Some(&json!(own.to_string_lossy())), Some(&json!(true))), "case: {name}");
        assert!(!target.exists(), "case: {name}: the document was written, told: {told}");
        assert_eq!(agent.fixture.state(), before, "case: {name}, told: {told}");
        assert_eq!(fs::read_to_string(&own).ok().as_deref(), Some("the user's"), "case: {name}, told: {told}");
        assert!(told.contains(refusal), "case: {name}, told: {told}");
    }
}

/// Covers FILECMD-052: a new document of the user, which has no file, is not the agent's to save, also when the agent names a file in its own folder.
#[test]
fn save_as_when_the_document_is_a_new_one_of_the_user_should_write_nothing() {
    // Arrange
    let agent = SavingAgent::new(&[DELETE_FILES.name]).expect("the shell can be set up");
    agent.fixture.context.update(|app| {
        let view = EditorView::open_new("new-documents/New 1.txt".into(), "New 1.txt".into(), app);
        let entry = DocumentEntry::new(&view, app);
        agent.fixture.documents.update(app, |well, context| well.open(entry, context));
    });
    agent.fixture.run("editor.insert-text", &[("text", "the user's plans")]);
    let before = agent.fixture.state();
    let target = agent.folder.join("copy.txt");

    // Act
    let (is_refused_at_once, told) = agent.save_as(&target);

    // Assert
    assert!(is_refused_at_once, "told: {told}");
    assert!(!target.exists(), "the agent can read the user's text now, told: {told}");
    assert_eq!((agent.fixture.state(), agent.fixture.text().as_str()), (before, "the user's plans"));
    assert!(!agent.fixture.context.did_prompt_for_new_path(), "an agent never gets the dialog");
}

/// Covers FILECMD-052 with MCPOPTIONS-059 and MCPOPTIONS-066: what the agent may do is asked right before the writing. When the user switches MCP or Delete
/// Files off after the command, when the folder leads outside by then, and when a file appears, nothing is written, the document
/// stays that of its old file with its change, and the status bar says why.
#[test]
fn save_as_when_something_changes_before_the_writing_should_write_nothing() {
    let cases: [(&str, &[&str], bool, &str); 4] = [
        ("MCP is switched off", &[], false, SWITCHED_OFF),
        ("Delete Files is switched off", &[DELETE_FILES.name], true, DELETE_FILES.name),
        ("the folder becomes a link", &[], false, OUTSIDE_REFUSAL),
        ("a file appears", &[], false, DELETE_FILES.name),
    ];
    let mut problems = Vec::new();
    for (change, permitted, is_there, reason) in cases {
        // Arrange
        let agent = SavingAgent::new(permitted).expect("the shell can be set up");
        let sub = agent.folder.join("sub");
        let target = sub.join("new.txt");
        if is_there {
            fs::write(&target, THEIRS).expect("the file can be written");
        }

        // Act
        let (is_refused_at_once, told) = agent.save_as_while(&target, |app| match change {
            "MCP is switched off" => switch_mcp(app, false),
            "Delete Files is switched off" => switch_agent_permissions_off(app, &[DELETE_FILES.name]),
            "the folder becomes a link" => {
                fs::remove_dir(&sub).expect("the folder is empty");
                link_folder(agent.outside(), &sub).expect("the folder can be linked");
            }
            _ => fs::write(&target, THEIRS).expect("another program can write the file"),
        });

        // Assert
        let expected = (is_there || change == "a file appears").then_some(THEIRS);
        assert!(!is_refused_at_once, "{change}: the command was refused before anything changed: {told}");
        let is_nothing_written = fs::read_to_string(&target).ok().as_deref() == expected && files_in(agent.outside()).is_empty();
        let is_reason_told = told.contains("new.txt") && told.contains(reason);
        if !(is_nothing_written && agent.is_document_unchanged() && is_reason_told) {
            problems.push(format!("{change}: nothing written: {is_nothing_written}, document unchanged: {}, told: {told}", agent.is_document_unchanged()));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// Covers FILECMD-052 with MCPOPTIONS-059: an agent may use a folder only because the open solution is in it, and the solution closes after the command and
/// before the writing. Nothing is written, the document stays that of its old file with its change, and the status bar says why. While the solution stays
/// open, the same save is done.
#[test]
fn save_as_when_the_solution_closes_before_the_writing_should_write_nothing_into_its_folder() {
    for is_closed in [false, true] {
        // Arrange
        let agent = SavingAgent::in_the_solution(&[]).expect("the solution can be opened");
        let solution = agent.fixture.context.read(SolutionService::main).expect("the shell has a solution");
        let target = agent.folder.join("sub").join("new.txt");
        let before = files_in(&agent.folder);

        // Act
        let (is_refused_at_once, told) = agent.save_as_while(&target, |app| {
            if is_closed {
                solution.update(app, SolutionService::close);
            }
        });

        // Assert
        assert!(!is_refused_at_once, "closed: {is_closed}: the command was refused before anything changed: {told}");
        if is_closed {
            assert_eq!(files_in(&agent.folder), before, "told: {told}");
            assert!(agent.is_document_unchanged(), "told: {told}, now: {}", agent.fixture.state());
            assert!(told.contains("new.txt") && told.contains(OUTSIDE_REFUSAL), "told: {told}");
        } else {
            assert_eq!(fs::read_to_string(&target).ok().as_deref(), Some(CHANGED), "told: {told}");
        }
    }
}

/// Covers FILECMD-052 with MCPOPTIONS-041 and MCPOPTIONS-043: when MCP itself was switched off before a file that is there would be replaced, the refusal says
/// that and names no permission, whether Delete Files is on or off, and whether the file was there before or appears meanwhile.
#[test]
fn save_as_when_mcp_is_switched_off_and_a_file_is_there_should_name_mcp_and_no_permission() {
    let mut problems = Vec::new();
    for permitted in [&[][..], &[DELETE_FILES.name]] {
        for appears in [false, true] {
            // Arrange
            let agent = SavingAgent::new(permitted).expect("the shell can be set up");
            let target = agent.folder.join("there.txt");
            if !appears {
                fs::write(&target, THEIRS).expect("the file can be written");
            }

            // Act
            let (_, told) = agent.save_as_while(&target, |app| {
                switch_mcp(app, false);
                if appears {
                    fs::write(&target, THEIRS).expect("another program can write the file");
                }
            });

            // Assert
            let is_kept = fs::read_to_string(&target).ok().as_deref() == Some(THEIRS) && agent.is_document_unchanged();
            if !(is_kept && told.contains("there.txt") && told.contains(SWITCHED_OFF) && !told.contains(DELETE_FILES.name)) {
                problems.push(format!("on: {permitted:?}, the file appears meanwhile: {appears}: everything is as it was: {is_kept}, told: {told}"));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// Covers FILECMD-052 and MCPOPTIONS-059: when the agent's connection ends before the writing, the save is still the agent's and not Rustide's own: it
/// replaces no file without Delete Files and does not follow a link outside. A new file in the agent's folder is written as a whole or not at all, and the
/// document is that of the file that has its text.
#[test]
fn save_as_when_the_connection_ends_before_the_writing_should_keep_the_agents_limits() {
    for case in ["a new file", "a file that is there", "a folder that becomes a link"] {
        // Arrange
        let agent = SavingAgent::new(&[]).expect("the shell can be set up");
        let sub = agent.folder.join("sub");
        let target = sub.join("new.txt");

        // Act
        let (_, told) = agent.save_as_while(&target, |app| {
            AgentConnections::end(app, CONNECTION);
            match case {
                "a new file" => {}
                "a file that is there" => fs::write(&target, THEIRS).expect("another program can write the file"),
                _ => {
                    fs::remove_dir(&sub).expect("the folder is empty");
                    link_folder(agent.outside(), &sub).expect("the folder can be linked");
                }
            }
        });

        // Assert
        let written = fs::read_to_string(&target).ok();
        assert_eq!(files_in(agent.outside()), BTreeSet::new(), "{case}, told: {told}");
        if case == "a new file" && written.is_some() {
            let state = agent.fixture.state();
            assert_eq!(written.as_deref(), Some(CHANGED), "told: {told}");
            assert_eq!((state.get("path"), state.get("isModified")), (Some(&json!(target.to_string_lossy())), Some(&Value::Bool(false))), "told: {told}");
        } else {
            assert_eq!(written.as_deref(), (case == "a file that is there").then_some(THEIRS), "{case}, told: {told}");
            assert!(agent.is_document_unchanged(), "{case}, told: {told}, now: {}", agent.fixture.state());
        }
    }
}
