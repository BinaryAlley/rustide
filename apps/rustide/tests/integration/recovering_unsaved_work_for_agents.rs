//! Tests for what an agent learns of unsaved work that a crash left behind (specs/shell/recovering-unsaved-work.md, RECOVER-061; specs/options/mcp-page.md,
//! MCPOPTIONS-054 and MCPOPTIONS-059): what it is told is the same whether there are copies of files that it may not use or not.

use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, StateRegistry};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    crash_shell::CrashShell,
    recovering_unsaved_work::{STATE, changed_file, damage_copies, leave, new_document, settle},
};

/// The agent, which may use the folder `shared`.
const AGENT: AgentConnectionId = AgentConnectionId::new(7);

/// Files that the agent may not use: one outside its folder, and two in closed folders inside it.
const WITHHELD: [&str; 3] = ["private/other.txt", "shared/.git/config", "shared/.rt/other.txt"];

/// A Rustide that was started after a crash which left a copy of `shared/own.txt`, of a document without a file, and perhaps of one file more.
struct Offered {
    /// The files.
    files: SolutionOnDisk,
    /// The app.
    shell: CrashShell,
}

impl Offered {
    /// Leaves the copies behind, with one of the file `withheld` when it is given, and starts Rustide.
    ///
    /// # Errors
    ///
    /// Returns why Rustide could not be started.
    fn start(withheld: Option<&str>) -> Result<Self, String> {
        let files = SolutionOnDisk::new();
        let own = files.write("shared/own.txt", "a line\n");
        let mut documents = vec![(changed_file(&own, "a line\n"), "secret text\n"), (new_document("My plans"), "secret text\n")];
        documents.extend(withheld.map(|name| (changed_file(&files.write(name, "a line\n"), "a line\n"), "secret text\n")));
        leave(&files, &documents);
        let shell = CrashShell::start(&files).map_err(|error| error.to_string())?;
        let folder = own.parent().map(FolderPlace::new);
        shell.context.update(|app| AgentFolders::give(app, AGENT, folder.into_iter().collect()));
        Ok(Self { files, shell })
    }

    /// Returns the state `state` as the agent reads it.
    fn read(&self, state: &str) -> Value {
        let read = |app: &mut gpui::App| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AGENT)), |agent_app| StateRegistry::read(agent_app, state));
        self.shell.context.update(read).unwrap_or_default()
    }

    /// Returns the state `state` as the agent reads it, as text in which the folder of the files, which is another one in every test, has a fixed name.
    fn told(&self, state: &str) -> String {
        let folder = self.files.write("shared/own.txt", "a line\n").parent().and_then(|shared| shared.parent().map(|parent| json!(parent.to_string_lossy())));
        let folder = folder.unwrap_or_default().to_string();
        self.read(state).to_string().replace(folder.trim_matches('"'), "<folder>")
    }
}

/// Covers RECOVER-061, MCPOPTIONS-054 and MCPOPTIONS-059: a copy of a file outside the agent's folders, or of one in a closed folder inside them, changes
/// nothing in the whole state that the agent reads. It has the copy of the agent's own file, the number of documents without a file, and no text.
#[test]
fn read_when_there_are_copies_of_withheld_files_should_tell_the_same_as_without_them() {
    // Arrange
    let without = Offered::start(None).expect("the desktop starts");
    let expected = without.told(STATE);
    let state = without.read(STATE);

    for withheld in WITHHELD {
        // Act
        let with = Offered::start(Some(withheld)).expect("the desktop starts");
        let (told, shown) = (with.told(STATE), with.shell.state(STATE).to_string());

        // Assert
        let name = withheld.rsplit('/').next().unwrap_or(withheld);
        assert!(shown.contains(name), "case: {withheld}: the user is not offered the copy: {shown}");
        assert_eq!(told, expected, "case: {withheld}");
    }
    assert_eq!((state.pointer("/copies/0/name"), state.get("withoutFile")), (Some(&json!("own.txt")), Some(&json!(1))), "{state}");
    assert!(!expected.contains("secret text") && !expected.contains("My plans"), "{state}");
}

/// Covers RECOVER-061, "nothing else tells an agent more": when no copy can be recovered, the status bar names the agent's own file to it, and says neither
/// by a name nor by a number that there is a copy of a file that the agent may not use.
#[test]
fn read_when_copies_could_not_be_recovered_should_say_nothing_of_withheld_files_in_the_status_bar() {
    let told_after_failing = |withheld: Option<&str>| {
        let offered = Offered::start(withheld)?;
        damage_copies(&offered.files);
        offered.shell.run("recovery.recover", &[]);
        settle(&offered.shell);
        Ok::<_, String>((offered.told("shell.status-bar"), offered.shell.state("shell.status-bar").to_string()))
    };

    // Arrange
    let (expected, _) = told_after_failing(None).expect("the desktop starts");

    for withheld in WITHHELD {
        // Act
        let (told, shown) = told_after_failing(Some(withheld)).expect("the desktop starts");

        // Assert
        let name = withheld.rsplit('/').next().unwrap_or(withheld);
        assert!(shown.contains(name), "case: {withheld}: the user is not told: {shown}");
        assert_eq!(told, expected, "case: {withheld}");
    }
    assert!(expected.contains("own.txt"), "{expected}");
}
