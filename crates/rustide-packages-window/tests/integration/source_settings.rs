//! Integration tests for the pages of the options window about the NuGet configuration files and for the commands that change the sources
//! (specs/options/pages/nuget-package-manager.md). All files are in folders of the tests.

use std::{cell::RefCell, fs, path::PathBuf, time::Instant};

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_host_protocol::{MessageToHost, PackageFile};
use rustide_user_interface::{OptionsEntry, StatusMessage, is_options_page_implemented, register_options_entry};
use rustide_workspace::fixtures::FakeHostProcess;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    changing_shell::ChangingShell,
    packages_shell::{ASK_PACKAGE_SOURCES, WAIT_LIMIT, failure_of},
    shop_host::ShopHost,
};

/// The page Package Sources.
const SOURCES_PAGE: &str = "nuget-package-manager.package-sources";
/// The page Package Source Mapping.
const MAPPING_PAGE: &str = "nuget-package-manager.package-source-mapping";
/// The page Configuration Files.
const FILES_PAGE: &str = "nuget-package-manager.configuration-files";

/// An agent.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// The file of the solution: two sources, of which Lake has an account in its address.
const SOLUTION_TEXT: &str = concat!(
    "<configuration>\r\n  <!-- of the solution -->\r\n  <packageSources>\r\n",
    "    <add key=\"River\" value=\"https://river.invalid/v3/key-of-river\" />\r\n",
    "    <add key=\"Lake\" value=\"https://ann:word-of-lake@lake.invalid/v3\" />\r\n",
    "  </packageSources>\r\n</configuration>\r\n",
);

/// The file of the user, with a source whose account stands in a section of its own.
const USER_TEXT: &str = concat!(
    "<configuration>\r\n  <packageSources>\r\n    <add key=\"Sea\" value=\"https://sea.invalid/v3\" />\r\n  </packageSources>\r\n",
    "  <packageSourceCredentials><Sea><add key=\"Username\" value=\"bea\" /><add key=\"ClearTextPassword\" value=\"word-of-sea\" /></Sea>",
    "</packageSourceCredentials>\r\n</configuration>\r\n",
);

/// What nobody may read in any state.
const SECRETS: [&str; 5] = ["ann:", "word-of-lake", "key-of-river", "bea", "word-of-sea"];

/// The shell with an open NuGet window, a solution on the disk and the NuGet configuration files that count for it.
struct SourcesShell {
    /// The shell with the window.
    changing: ChangingShell,
    /// The folder with the file of the user.
    home: TempDir,
    /// The hosts that were started to name the files.
    others: RefCell<Vec<FakeHostProcess>>,
}

impl SourcesShell {
    /// Sets the shell up with `solution_text` in the file of the solution.
    #[expect(clippy::expect_used, reason = "files and a window that cannot be set up must fail the test that needs them")]
    fn new(solution_text: &str) -> Self {
        let mut changing = ChangingShell::new(ShopHost::default()).expect("the window opens");
        let section = OptionsEntry { id: "nuget-package-manager", name: "NuGet Package Manager", parent: None, place: None, search_words: &[] };
        changing.shell.context.update(|app| register_options_entry(app, section)).expect("the section is new");
        let home = tempfile::tempdir().expect("there is a place for the folder");
        let project = changing.project_path();
        let folder = project.parent().and_then(|folder| folder.parent()).expect("the project is in a folder of the solution").to_path_buf();
        let files = [(folder.join("nuget.config"), solution_text), (home.path().join("NuGet.Config"), USER_TEXT)];
        changing.shell.answers.files = files
            .iter()
            .map(|(path, text)| {
                fs::write(path, text).expect("the file can be written");
                PackageFile { path: path.to_string_lossy().into_owned(), is_machine_wide: false }
            })
            .collect();
        Self { changing, home, others: RefCell::default() }
    }

    /// Returns the path of the file of the solution.
    fn solution_file(&self) -> PathBuf {
        self.changing.shell.answers.files.first().map_or_default(|file| PathBuf::from(&file.path))
    }

    /// Returns what the file of the solution and that of the user hold now.
    #[expect(clippy::expect_used, reason = "a file that cannot be read must fail the test that looks at it")]
    fn texts(&self) -> (String, String) {
        let read = |path: PathBuf| fs::read_to_string(path).expect("the file can be read");
        (read(self.solution_file()), read(self.home.path().join("NuGet.Config")))
    }

    /// Runs the command `id` for a person.
    fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.changing.shell.run(id, pairs)
    }

    /// Returns what stands at `pointer` in the state `id` as an agent reads it.
    fn state(&self, id: &str, pointer: &str) -> Value {
        self.changing.shell.state_for(AGENT, id).pointer(pointer).cloned().unwrap_or_default()
    }

    /// Lets the application and all hosts work until `is_met` holds.
    fn wait_until(&self, is_met: impl Fn(&Self) -> bool) {
        let shell = &self.changing.shell;
        let deadline = Instant::now() + WAIT_LIMIT;
        while !is_met(self) {
            assert!(Instant::now() < deadline, "it did not happen: {}", self.state("packages.sources", ""));
            let mut others = self.others.borrow_mut();
            while let Some(mut started) = shell.starter.try_next_start() {
                if started.send_ready().is_ok() {
                    others.push(started);
                }
            }
            for host in others.iter_mut() {
                while let Some(message) = host.try_receive() {
                    if let Some(answer) = shell.answers.answer(&message)
                        && host.send(&answer).is_err()
                    {
                        // The client has ended it meanwhile.
                        break;
                    }
                }
            }
            drop(others);
            shell.work();
        }
    }

    /// Opens the options window at `page` and waits until the files were read.
    fn open(&self, page: &str) {
        assert_eq!(self.run("tools.options", &[("page", page)]), CommandOutcome::Completed);
        self.wait_until(|shell| !shell.state("options.window", "/contents").to_string().contains("Reading the NuGet"));
    }

    /// Runs the command `id` for `origin` and waits until its change has ended. Returns why nothing was changed, if so.
    fn change(&self, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> Option<String> {
        let outcome = self.changing.shell.run_for(origin, id, pairs);
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "{id}: {outcome:?}");
        self.wait_until(|shell| shell.state("packages.sources", "/change/isRunning") == false);
        self.state("packages.sources", "/change/message").as_str().map(str::to_owned)
    }

    /// Returns the names of the sources as they were read or written last.
    fn names(&self) -> Vec<Value> {
        let sources = self.state("packages.sources", "/sources");
        sources.as_array().into_iter().flatten().filter_map(|source| source.get("name").cloned()).collect()
    }

    /// Returns how often the host of the window was asked for the sources.
    fn listed_count(&self) -> usize {
        self.changing.shell.asked(|message| matches!(message, MessageToHost::ListPackageSourcesRequest(_)).then_some(())).len()
    }

    /// Checks that no state tells a secret, neither to an agent nor in the texts of the pages for one.
    fn check_no_secret(&self) {
        for id in ["packages.sources", "options.window", "packages.window"] {
            let state = self.state(id, "").to_string();
            assert!(SECRETS.iter().all(|secret| !state.contains(secret)), "{id}: {state}");
        }
    }
}

/// Covers OPTNUGET-003 and OPTNUGET-020: agents read the sources without accounts and without what stands behind a server.
#[test]
fn page_when_opened_should_list_the_sources_without_secrets() {
    // Arrange
    let shell = SourcesShell::new(SOLUTION_TEXT);

    // Act
    shell.open(SOURCES_PAGE);

    // Assert
    let rows = shell.state("options.window", "/contents/0/rows");
    let ids: Vec<&Value> = rows.as_array().into_iter().flatten().filter_map(|row| row.get("id")).collect();
    assert_eq!(ids, ["Sea", "River", "Lake"], "the file with the lowest priority comes first");
    shell.check_no_secret();
    shell.run("packages.select-listed-source", &[("row", "Lake")]);
    shell.check_no_secret();
    shell.run("packages.type-source-address", &[("text", "https://bea:word-of-sea@lake.invalid/v3")]);
    shell.check_no_secret();
}

/// Covers OPTNUGET-010, OPTNUGET-013, OPTNUGET-014 and OPTNUGET-021: a new source is written with OK, everything else stays, and the open window follows.
#[test]
fn accept_when_a_source_was_added_should_write_it_and_refresh_the_window() {
    // Arrange
    let shell = SourcesShell::new(SOLUTION_TEXT);
    let earlier_count = shell.listed_count();
    shell.open(SOURCES_PAGE);
    shell.run("packages.begin-listed-source", &[]);
    shell.run("packages.type-source-name", &[("text", "Brook")]);
    shell.run("packages.type-source-address", &[("text", "https://brook.invalid/v3")]);
    let before_accept = shell.texts();

    // Act
    let outcome = shell.run("options.accept", &[]);
    shell.wait_until(|waiting| waiting.names().contains(&json!("Brook")) && waiting.listed_count() > earlier_count);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(before_accept, (SOLUTION_TEXT.to_owned(), USER_TEXT.to_owned()), "nothing is written before OK");
    let (solution_text, user_text) = shell.texts();
    assert_eq!(solution_text, SOLUTION_TEXT);
    let left: String = user_text.split_inclusive('\n').filter(|line| !line.contains("Brook")).collect();
    assert_eq!((left.as_str(), user_text.matches("Brook").count()), (USER_TEXT, 1));
}

/// Covers OPTNUGET-010: Cancel forgets what was changed.
#[test]
fn cancel_when_a_source_was_removed_should_leave_the_files() {
    // Arrange
    let shell = SourcesShell::new(SOLUTION_TEXT);
    shell.open(SOURCES_PAGE);
    shell.run("packages.remove-listed-source", &[]);
    let count = shell.state("options.window", "/contents/0/rows").as_array().map(Vec::len);

    // Act
    shell.run("options.cancel", &[]);
    shell.open(SOURCES_PAGE);

    // Assert
    assert_eq!(count, Some(2));
    assert_eq!(shell.state("options.window", "/contents/0/rows").as_array().map(Vec::len), Some(3));
    assert_eq!(shell.texts(), (SOLUTION_TEXT.to_owned(), USER_TEXT.to_owned()));
}

/// Covers OPTNUGET-011: OK with a wrong address says so and keeps the window open.
#[test]
fn accept_when_the_address_is_wrong_should_keep_the_window_open() {
    // Arrange
    let shell = SourcesShell::new(SOLUTION_TEXT);
    shell.open(SOURCES_PAGE);
    shell.run("packages.type-source-address", &[("text", "nowhere")]);

    // Act
    let outcome = shell.run("options.accept", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(shell.state("options.window", "/page"), json!(SOURCES_PAGE));
    assert_eq!(shell.texts().0, SOLUTION_TEXT);
}

/// Covers OPTNUGET-019: a file that another program has changed meanwhile, or that has unsaved changes in a tab, stays as it is, and the status bar says why.
#[test]
fn accept_when_the_file_is_in_other_use_should_keep_it() {
    let other_text = SOLUTION_TEXT.replace("of the solution", "of somebody else");
    for is_in_tab in [false, true] {
        // Arrange
        let shell = SourcesShell::new(SOLUTION_TEXT);
        shell.open(SOURCES_PAGE);
        shell.run("packages.select-listed-source", &[("row", "River")]);
        shell.run("packages.remove-listed-source", &[]);
        if is_in_tab {
            shell.changing.open_unsaved(shell.solution_file());
        } else {
            fs::write(shell.solution_file(), &other_text).expect("the file can be written");
        }

        // Act
        shell.run("options.accept", &[]);
        let message = |waiting: &SourcesShell| waiting.changing.shell.context.read(|app| StatusMessage::text(app).to_string());
        shell.wait_until(|waiting| message(waiting).contains("were not saved"));

        // Assert
        let expected = if is_in_tab { SOLUTION_TEXT } else { &other_text };
        assert_eq!(shell.texts().0, expected, "in a tab: {is_in_tab}");
        assert!(SECRETS.iter().all(|secret| !message(&shell).contains(secret)));
    }
}

/// Covers OPTNUGET-019 and OPTNUGET-020: a broken file is told by its name and without its contents, and is not written.
#[test]
fn change_when_a_file_is_broken_should_say_so_and_keep_it() {
    // Arrange
    let broken = "<configuration><packageSources><add key=\"River\" value=\"word-of-lake\"";
    let shell = SourcesShell::new(broken);

    // Act
    shell.open(SOURCES_PAGE);
    let page = shell.state("options.window", "/contents").to_string();
    shell.run("options.cancel", &[]);
    let message = shell.change(CommandOrigin::User, "packages.remove-source", &[("source", "River")]).expect("nothing can be changed");

    // Assert
    for told in [&page, &message] {
        assert!(told.contains("nuget.config") && !told.contains("word-of-lake"), "{told}");
    }
    assert_eq!(shell.texts(), (broken.to_owned(), USER_TEXT.to_owned()));
}

/// Covers OPTNUGET-014 to OPTNUGET-018, OPTNUGET-031, OPTNUGET-032 and OPTNUGET-040: every change works without the options window.
#[test]
fn commands_when_run_should_change_the_files() {
    // Arrange
    let shell = SourcesShell::new(SOLUTION_TEXT);
    let steps: [(&'static str, &[(&str, &str)]); 7] = [
        ("packages.move-source", &[("source", "River"), ("direction", "down")]),
        ("packages.change-source", &[("source", "River"), ("name", "Stream")]),
        ("packages.switch-source", &[("source", "Stream"), ("value", "false")]),
        ("packages.add-source", &[("name", "Brook"), ("address", "https://brook.invalid/v3")]),
        ("packages.map-source", &[("pattern", "Own.*"), ("source", "Brook")]),
        ("packages.unmap-pattern", &[("pattern", "Own.*")]),
        ("packages.remove-source", &[("source", "Lake")]),
    ];

    // Act
    let mut mapped = Vec::new();
    for (id, pairs) in steps {
        assert_eq!(shell.change(CommandOrigin::User, id, pairs), None, "{id}");
        mapped.push(shell.state("packages.sources", "/mappings"));
    }

    // Assert
    let sources = shell.state("packages.sources", "/sources");
    let shown: Vec<(&Value, &Value)> = sources.as_array().into_iter().flatten().filter_map(|source| source.get("name").zip(source.get("isEnabled"))).collect();
    assert_eq!(shown, [(&json!("Sea"), &json!(true)), (&json!("Brook"), &json!(true)), (&json!("Stream"), &json!(false))]);
    assert_eq!(mapped.get(4), Some(&json!([{ "pattern": "Own.*", "sources": ["Brook"] }])));
    assert_eq!(mapped.last(), Some(&json!([])));
    let (solution_text, user_text) = shell.texts();
    assert!(solution_text.contains("<!-- of the solution -->") && solution_text.contains("key-of-river"), "{solution_text}");
    assert!(user_text.contains("word-of-sea"), "an account is never lost: {user_text}");
}

/// Covers OPTNUGET-041 and NUGET-043: an agent needs both permissions for a change, none for reading, and never gets outside its folders.
#[test]
fn commands_when_an_agent_runs_them_should_need_the_permissions() {
    // Arrange
    let shell = SourcesShell::new(SOLUTION_TEXT);
    let remove = |permissions: &[&str]| {
        shell.changing.shell.allow_agents(permissions);
        shell.changing.shell.run_for(AGENT, "packages.remove-source", &[("source", "River")])
    };

    // Act
    let refused = [remove(&[]), remove(&[ASK_PACKAGE_SOURCES])].map(failure_of);
    let read = shell.change(AGENT, "packages.read-sources", &[]);
    let names = shell.names();
    shell.changing.shell.allow_agents(&["Run Programs", ASK_PACKAGE_SOURCES]);
    let inside = shell.change(AGENT, "packages.remove-source", &[("source", "River")]);
    let outside = shell.change(AGENT, "packages.remove-source", &[("source", "Sea")]);
    let page_command = failure_of(shell.changing.shell.run_for(AGENT, "packages.begin-listed-source", &[]));

    // Assert
    assert!(refused.iter().all(|reason| reason.contains("Run Programs")), "{refused:?}");
    assert_eq!((read, names.len(), inside), (None, 3, None));
    assert!(!shell.texts().0.contains("River"));
    assert!(outside.is_some(), "the file of the user is outside the folders of the agent");
    assert_eq!(shell.texts().1, USER_TEXT);
    assert!(page_command.contains("Options"), "{page_command}");
    shell.check_no_secret();
}

/// Covers OPTNUGET-031 and OPTNUGET-032: a pattern with its sources is added on the page and written with OK.
#[test]
fn accept_when_a_pattern_was_added_should_write_the_mapping() {
    // Arrange
    let shell = SourcesShell::new(SOLUTION_TEXT);
    shell.open(MAPPING_PAGE);
    shell.run("packages.type-mapping-pattern", &[("text", "Own.*")]);
    shell.run("packages.switch-mapping-source", &[("row", "Lake")]);

    // Act
    shell.run("packages.add-listed-mapping", &[]);
    let row = shell.state("options.window", "/contents/0/rows/0/id");
    shell.run("options.accept", &[]);
    let expected = json!([{ "pattern": "Own.*", "sources": ["Lake"] }]);
    shell.wait_until(|waiting| waiting.state("packages.sources", "/mappings") == expected);

    // Assert
    assert_eq!(row, json!("Own.*"));
    let (solution_text, user_text) = shell.texts();
    assert_eq!([&solution_text, &user_text].map(|text| text.matches("Own.*").count()).iter().sum::<usize>(), 1);
}

/// Covers OPTNUGET-012 and OPTNUGET-030: the files stand in the order in which they count, agents read only their names, and Open needs a selected one.
#[test]
fn page_when_it_lists_the_files_should_open_the_selected_one() {
    // Arrange
    let shell = SourcesShell::new(SOLUTION_TEXT);
    shell.open(FILES_PAGE);

    // Act
    let without_selection = failure_of(shell.run("packages.open-configuration-file", &[]));
    shell.run("packages.select-configuration-file", &[("row", "0")]);
    let with_selection = failure_of(shell.run("packages.open-configuration-file", &[]));

    // Assert
    let state = shell.state("options.window", "/contents/0").to_string();
    assert!(state.contains("nuget.config") && state.contains("NuGet.Config"), "{state}");
    let home = shell.home.path().file_name().unwrap_or_default().to_string_lossy().into_owned();
    assert!(!state.contains(&home), "{state}");
    // No editor is registered in this shell, which is what the second attempt fails with.
    assert!(!without_selection.contains("nuget.config") && with_selection.contains("nuget.config"), "{without_selection}, {with_selection}");
}

/// Covers OPTNUGET-022 and NUGET-005: the pages are there, so that the gear of the NuGet window is an ordinary button.
#[test]
fn pages_when_registered_should_count_as_implemented() {
    // Arrange
    let shell = SourcesShell::new(SOLUTION_TEXT);

    // Act
    let are_implemented = [SOURCES_PAGE, MAPPING_PAGE, FILES_PAGE].map(|page| shell.changing.shell.context.read(|app| is_options_page_implemented(app, page)));

    // Assert
    assert_eq!(are_implemented, [true; 3]);
}

/// Covers OPTNUGET-042 and NUGET-061: of a source agents read the scheme, the host and the port alone, also when it is called by its address, and why a file
/// of the user was not changed does not say where that file is.
#[test]
fn sources_when_an_address_holds_an_account_and_a_key_should_tell_the_server_alone() {
    // Arrange
    let address = "https://ann:word-of-lake@lake.invalid:8443/v3/key-of-river?token=key-of-river#key-of-river";
    let shell =
        SourcesShell::new(&SOLUTION_TEXT.replace("\"Lake\" value=\"https://ann:word-of-lake@lake.invalid/v3\"", &format!("\"{address}\" value=\"{address}\"")));
    shell.changing.shell.allow_agents(&["Run Programs", ASK_PACKAGE_SOURCES]);

    // Act
    let read = shell.change(AGENT, "packages.read-sources", &[]);
    let source = shell.state("packages.sources", "/sources/2");
    let refused = shell.change(AGENT, "packages.remove-source", &[("source", "Sea")]).expect("the file of the user is outside the folders of the agent");

    // Assert
    let told = json!("https://lake.invalid:8443");
    assert_eq!((read, source.get("name"), source.get("place")), (None, Some(&told), Some(&told)), "{source}");
    let home = shell.home.path().to_string_lossy();
    assert!(!refused.contains(&*home), "{refused}");
    assert!(!shell.state("packages.sources", "").to_string().contains(&*home.replace('\\', "\\\\")));
    shell.check_no_secret();
}
