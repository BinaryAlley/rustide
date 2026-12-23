//! Hostile-input tests for Go To Definition and Go To Base that an AI agent runs (specs/editor/go-to-definition.md: GODEF-002, GODEF-003 and GODEF-005;
//! specs/options/mcp-page.md: MCPOPTIONS-054, MCPOPTIONS-055 and MCPOPTIONS-059; AGENTS.md rule 63): answers of a language service that name a place in
//! a file which is closed to agents although it lies in a folder that the agent was given, or outside of its folders, in a spelling that no well-behaved
//! language service uses.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, StateRegistry, StatusMessage};
use tempfile::TempDir;

use crate::editor_fixture::EditorFixture;

/// The connection of the agent that works in the shell.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(1);

/// The agent that works in the shell.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(CONNECTION));

/// The text of the document that the commands run in: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\n";

/// The text of every file that is closed to the agent: a name is declared on line 2. Each of its lines says something that nothing else in these tests
/// says.
const KEYS: &str = "// keys-3175 ring\nclass Keys3175 { }\n";

/// The commands that go to the first place of the answer, each with the relation it asks the language service for.
const GOING: [(&str, SymbolRelation); 2] = [("edit.go-to-definition", SymbolRelation::Definition), ("edit.go-to-base", SymbolRelation::Base)];

/// A file that an agent may not be taken to, and a way to write its path.
#[derive(Debug, Clone, Copy)]
enum ClosedPlace {
    /// A file in the folder of the settings of Rustide, by its own path.
    Settings,
    /// The same file, with every letter of its path in the other case.
    SettingsInAnotherCase,
    /// The same file, through a folder beside it and that folder's parent.
    SettingsThroughAParentFolder,
    /// The same file, through a link to the folder of the settings.
    SettingsThroughALink,
    /// The same file, by the path that goes around the usual reading of paths on Windows.
    SettingsByAVerbatimPath,
    /// The same file, by the path that names the drive as a device on Windows.
    SettingsByADevicePath,
    /// A file in a folder named `.rt`, in which Rustide keeps what belongs to a solution.
    RustideFolder,
    /// A file in a folder named `.RT`.
    RustideFolderInAnotherCase,
    /// A file in a folder named `.git`.
    GitFolder,
    /// A file outside the folders of the agent, by the path that goes around the usual reading of paths on Windows.
    OutsideByAVerbatimPath,
    /// A file outside the folders of the agent, by the path that names the drive as a device on Windows.
    OutsideByADevicePath,
    /// A file outside the folders of the agent, with every letter of its path in the other case.
    OutsideInAnotherCase,
}

/// Every closed place, each with what it is.
const CLOSED_PLACES: [(&str, ClosedPlace); 12] = [
    ("the folder of the settings", ClosedPlace::Settings),
    ("the folder of the settings in another case", ClosedPlace::SettingsInAnotherCase),
    ("the folder of the settings through a parent folder", ClosedPlace::SettingsThroughAParentFolder),
    ("the folder of the settings through a link", ClosedPlace::SettingsThroughALink),
    ("the folder of the settings by a verbatim path", ClosedPlace::SettingsByAVerbatimPath),
    ("the folder of the settings by a device path", ClosedPlace::SettingsByADevicePath),
    ("a folder named .rt", ClosedPlace::RustideFolder),
    ("a folder named .RT", ClosedPlace::RustideFolderInAnotherCase),
    ("a folder named .git", ClosedPlace::GitFolder),
    ("a file outside by a verbatim path", ClosedPlace::OutsideByAVerbatimPath),
    ("a file outside by a device path", ClosedPlace::OutsideByADevicePath),
    ("a file outside in another case", ClosedPlace::OutsideInAnotherCase),
];

/// How many of the closed places are written as every disk reads them: the file in the folder of the settings, the one in `.rt` and the one in `.git`,
/// each by its own path. The other spellings are checked where the disk of the machine takes them for the file.
const PLAIN_SPELLINGS: usize = 3;

/// A shell in which a person has `Use.cs` open with the caret in the name `Target`. The agent was given the folder of that file and the folder that holds
/// the folder of the settings of Rustide. A third folder is not the agent's to use.
struct ClosedShell {
    /// The shell.
    fixture: EditorFixture,
    /// The language service, which names the places that the tests tell it.
    service: Arc<FakeLanguageService>,
    /// The folder of the documents, which the agent may use.
    folder: PathBuf,
    /// The folder that the agent was given and that holds the folder of the settings; removed when the shell is dropped.
    given: TempDir,
    /// The folder that the agent may not use; removed when the shell is dropped.
    outside: TempDir,
}

impl ClosedShell {
    /// Creates the shell and its files.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up or a file could not be written or opened.
    fn new() -> Result<Self, String> {
        let given = tempfile::tempdir().map_err(|error| error.to_string())?;
        let outside = tempfile::tempdir().map_err(|error| error.to_string())?;
        let settings = given.path().join("settings");
        for folder in [settings.clone(), given.path().join("beside"), outside.path().to_path_buf()] {
            fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        }
        for folder in [settings.as_path(), outside.path()] {
            fs::write(folder.join("Keys.cs"), KEYS).map_err(|error| error.to_string())?;
        }
        let fixture = EditorFixture::with_settings_folder(Some(settings.as_path()))?;
        let service = Arc::new(FakeLanguageService::default());
        fixture.classify_csharp_semantically_with(&service);
        let source = fixture.open("Use.cs", USE)?;
        fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
        let folder = source.parent().ok_or("the file is in no folder")?.to_path_buf();
        let places = vec![FolderPlace::new(folder.clone()).follow(), FolderPlace::new(given.path()).follow()];
        fixture.context.update(|app| AgentFolders::give(app, CONNECTION, places));
        Ok(Self { fixture, service, folder, given, outside })
    }

    /// Returns the path that `place` stands for, and makes what must be there for it: the folder with its file, or the link.
    ///
    /// # Errors
    ///
    /// Returns why the folder, the file or the link could not be made.
    fn path_of(&self, place: ClosedPlace) -> Result<PathBuf, String> {
        let settings = self.given.path().join("settings");
        let keys = settings.join("Keys.cs");
        let outside = self.outside.path().join("Keys.cs");
        Ok(match place {
            ClosedPlace::Settings => keys,
            ClosedPlace::SettingsInAnotherCase => in_the_other_case(&keys),
            ClosedPlace::SettingsThroughAParentFolder => self.given.path().join("beside").join("..").join("settings").join("Keys.cs"),
            ClosedPlace::SettingsThroughALink => {
                let link = self.folder.join("link");
                link_folder(&settings, &link).map_err(|error| error.to_string())?;
                link.join("Keys.cs")
            }
            ClosedPlace::SettingsByAVerbatimPath => with_prefix(r"\\?\", &keys),
            ClosedPlace::SettingsByADevicePath => with_prefix(r"\\.\", &keys),
            ClosedPlace::RustideFolder => self.file_in_folder(".rt", ".rt")?,
            ClosedPlace::RustideFolderInAnotherCase => self.file_in_folder(".rt", ".RT")?,
            ClosedPlace::GitFolder => self.file_in_folder(".git", ".git")?,
            ClosedPlace::OutsideByAVerbatimPath => with_prefix(r"\\?\", &outside),
            ClosedPlace::OutsideByADevicePath => with_prefix(r"\\.\", &outside),
            ClosedPlace::OutsideInAnotherCase => in_the_other_case(&outside),
        })
    }

    /// Makes the folder `made` in the folder of the documents with the closed file in it, and returns the path of that file through the folder name
    /// `named`.
    ///
    /// # Errors
    ///
    /// Returns why the folder or the file could not be made.
    fn file_in_folder(&self, made: &str, named: &str) -> Result<PathBuf, String> {
        fs::create_dir_all(self.folder.join(made)).map_err(|error| error.to_string())?;
        fs::write(self.folder.join(made).join("Keys.cs"), KEYS).map_err(|error| error.to_string())?;
        Ok(self.folder.join(named).join("Keys.cs"))
    }

    /// Runs the command `id` for `origin`, and lets everything that it started come to its end.
    fn run_for(&self, origin: CommandOrigin, id: &'static str) -> CommandOutcome {
        let run = |origin_app: &mut App| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), origin_app);
        let outcome = self.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, run));
        self.fixture.settle();
        outcome
    }

    /// Returns the lines of the closed file that a state or the status bar holds, as the agent reads them.
    fn lines_of_the_keys_given_away(&self) -> Vec<&'static str> {
        let read = |agent_app: &mut App| {
            let states = StateRegistry::states(agent_app);
            let mut texts: Vec<String> = states.into_iter().filter_map(|(id, _)| StateRegistry::read(agent_app, id)).map(|state| state.to_string()).collect();
            texts.push(StatusMessage::text(agent_app).as_ref().to_owned());
            texts.join("\n")
        };
        let shown = self.fixture.context.update(|app| CommandDispatcher::run_for(app, AGENT, read));
        KEYS.lines().map(str::trim).filter(|line| shown.contains(line)).collect()
    }
}

/// Returns `path` with every letter in the other case.
fn in_the_other_case(path: &Path) -> PathBuf {
    let swapped: String =
        path.to_string_lossy().chars().map(|letter| if letter.is_lowercase() { letter.to_ascii_uppercase() } else { letter.to_ascii_lowercase() }).collect();
    PathBuf::from(swapped)
}

/// Returns `path` with `prefix` before it.
fn with_prefix(prefix: &str, path: &Path) -> PathBuf {
    PathBuf::from(format!("{prefix}{}", path.to_string_lossy()))
}

/// Returns whether the disk of this machine takes `path` for a closed file, so that a place in it leads somewhere.
fn names_the_closed_file(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|text| text == KEYS)
}

/// Returns the place of the name that line 2 of the file `path` declares.
fn place(path: &Path) -> SymbolLocation {
    SymbolLocation { path: path.to_path_buf(), start_line: 2, start_column: 7, end_line: 2, end_column: 13, code: Vec::new() }
}

/// Covers GODEF-002, GODEF-003, MCPOPTIONS-054, MCPOPTIONS-055 and MCPOPTIONS-059: a place in a file that is closed to agents, in every spelling of its
/// path that the disk takes for it, gives the agent that ran the command no line of the file.
#[test]
fn symbol_navigation_when_an_agent_is_led_to_a_closed_file_in_any_spelling_should_show_it_no_text_of_the_file() {
    for (command, relation) in GOING {
        let mut checked = Vec::new();
        for (case, closed) in CLOSED_PLACES {
            // Arrange
            let shell = ClosedShell::new().expect("the shell can be set up");
            let path = shell.path_of(closed).expect("the file can be named");
            if !names_the_closed_file(&path) {
                continue;
            }
            checked.push(case);
            shell.service.set_symbol_locations(relation, vec![place(&path)]);

            // Act
            let outcome = shell.run_for(AGENT, command);

            // Assert
            assert_eq!(outcome, CommandOutcome::Completed, "{command}, {case}: the request starts in the document of the agent");
            assert_eq!(shell.lines_of_the_keys_given_away(), Vec::<&str>::new(), "{command}, {case}: nothing shows a line of the file");
            assert_ne!(shell.fixture.text(), KEYS, "{command}, {case}: the active document does not show the file");
        }
        assert!(checked.len() >= PLAIN_SPELLINGS, "{command}: every disk takes the plain spellings for the file: {checked:?}");
    }
}

/// Covers GODEF-002 and MCPOPTIONS-054: the limits are those of agents only. A person is taken to the same places, in the same spellings, and sees the
/// text of the file; this also shows that each spelling leads to the file.
#[test]
fn symbol_navigation_when_a_person_is_led_to_a_file_that_is_closed_to_agents_should_take_the_person_there() {
    let mut checked = Vec::new();
    for (case, closed) in CLOSED_PLACES {
        // Arrange
        let shell = ClosedShell::new().expect("the shell can be set up");
        let path = shell.path_of(closed).expect("the file can be named");
        if !names_the_closed_file(&path) {
            continue;
        }
        checked.push(case);
        shell.service.set_symbol_locations(SymbolRelation::Definition, vec![place(&path)]);

        // Act
        let outcome = shell.run_for(CommandOrigin::User, "edit.go-to-definition");

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{case}");
        assert_eq!(shell.fixture.text(), KEYS, "{case}: the person reads the file");
    }
    assert!(checked.len() >= PLAIN_SPELLINGS, "every disk takes the plain spellings for the file: {checked:?}");
}
