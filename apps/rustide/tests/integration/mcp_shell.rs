//! [`McpShell`]: the desktop app with a settings folder, an endpoint and agents that attach to it, for the tests of specs/options/mcp-page.md.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs, io,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

use gpui::{TestAppContext, VisualTestContext};
use rustide::{Workbench, main_window_bounds, start_desktop};
use rustide_automation::{
    AutomationClient as _, AutomationEndpoint, AutomationError, AutomationRequest, AutomationResponse, RunOutcome, TcpAutomationClient, answer_request,
};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandOutcome, PermissionNeed};
use rustide_git::COMMIT;
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, DELETE_FILES, DISCARD_UNSAVED_WORK, LanguageHost, PUSH, SettingsRegistry, SolutionState, StateRegistry,
    fixtures::expect_other_threads,
};
use rustide_workspace::fixtures::FakeLanguageHost;
use serde_json::{Map, Value, json};
use tempfile::TempDir;

use crate::workbench::{git_that_reads_nothing, open_solution_in};

/// The main switch.
pub(crate) const ENABLED: &str = "mcp.enabled";

/// The page with the main switch.
pub(crate) const GENERAL: &str = "mcp.general";

/// The page with the permissions.
pub(crate) const DANGEROUS_ACTIONS: &str = "mcp.dangerous-actions";

/// The longest time that something which happens on another thread gets, which takes a moment in fact.
const PATIENCE: Duration = Duration::from_secs(20);

/// A permission as MCPOPTIONS-022 and MCPOPTIONS-030 word it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Permission {
    /// The group it is in.
    pub(crate) group: &'static str,
    /// Its name.
    pub(crate) name: &'static str,
    /// Its setting.
    pub(crate) setting: &'static str,
    /// What its risk is called in the question of Enable All.
    pub(crate) risk: &'static str,
    /// The text below its check box.
    pub(crate) description: &'static str,
}

/// The permissions in the order of the page: Rustide's own groups, and below them the group of the Containers window (MCPOPTIONS-022, CONTAINERS-100).
pub(crate) const PERMISSIONS: [Permission; 16] = [
    Permission {
        group: "Your Files",
        name: "Discard Unsaved Work",
        setting: "mcp.allow-discard-unsaved-work",
        risk: "throw away work you have not saved or committed",
        description: "Agents may throw away work that is not saved or not committed: close documents without saving them, undo changes to files, delete stashes, and clear text such as the build output. Nothing brings it back.",
    },
    Permission {
        group: "Your Files",
        name: "Delete Files",
        setting: "mcp.allow-delete-files-and-snapshots",
        risk: "delete and replace files and projects, and throw away memory snapshots",
        description: "Agents may delete files and folders, replace a file with another one, remove projects and build configurations, and throw away snapshots of the memory of programs. Rustide cannot bring them back.",
    },
    Permission {
        group: "Your Files",
        name: "Rename and Move Files",
        setting: "mcp.allow-rename-and-move-files",
        risk: "rename and move files and projects",
        description: "Agents may rename and move files, folders and projects, and take files out of a project. Nothing is deleted, but Rustide cannot undo it, and code that uses the old names may stop working.",
    },
    Permission {
        group: "Your Files",
        name: "Change Closed Files",
        setting: "mcp.allow-change-closed-files",
        risk: "replace text in many files that are not open",
        description: "Agents may replace text in files that are not open, many at once, without showing them to you. Rustide can take this back only until it is closed.",
    },
    Permission {
        group: "Git",
        name: "Commit",
        setting: "mcp.allow-commit",
        risk: "make, change and remove commits in your name",
        description: "Agents may make, change and remove commits in your name. This includes merging, rebasing, resetting, pulling from a server, and deleting branches and tags on this computer. A removed commit is hard to get back.",
    },
    Permission {
        group: "Git",
        name: "Push",
        setting: "mcp.allow-push",
        risk: "send your work to a server, where others see it, and delete what is there",
        description: "Agents may send commits, branches and tags to a server, and replace or delete what is there. Other people can see it at once, and you may not be able to take it back.",
    },
    Permission {
        group: "Programs",
        name: "Open Solutions",
        setting: "mcp.allow-open-solutions",
        risk: "open and close solutions, which can run programs on this computer",
        description: "Agents may open and close solutions, projects and folders, also ones you have never seen. A solution decides what runs on this computer when it is opened, built or started. Switch this on only if you trust the folders your agents may use.",
    },
    Permission {
        group: "Programs",
        name: "Run Programs",
        setting: "mcp.allow-run-and-profile-programs",
        risk: "run any program on this computer, with everything you are allowed to do",
        description: "Agents may build, run, test and debug, install packages, open a terminal and open web addresses. They may also attach to your running programs, take snapshots of their memory and make them collect garbage, which stops them for a while, and end them. A program can do everything you can do on this computer, even what the other switches on this page forbid. Switch this on only if you trust the agent and the solution.",
    },
    Permission {
        group: "Programs",
        name: "Read Program Output",
        setting: "mcp.allow-read-program-contents",
        risk: "read what a debugged program writes, such as a password, which programs run, and what is in their memory",
        description: "Agents may read what a program writes while it is debugged, which programs run on this computer, and which types and objects are in the memory of a program. That can hold passwords and other private text, and tells what you work on.",
    },
    Permission {
        group: "Programs",
        name: "Read Program Memory",
        setting: "mcp.allow-read-program-memory",
        risk: "read the texts and values in the memory of a program, such as passwords and the data of people",
        description: "Agents may read the texts and values that a snapshot with contents holds of the memory of a program, and save them to a file. That can be anything the program works with, such as passwords, keys and the data of people.",
    },
    Permission {
        group: "Rustide",
        name: "Exit Rustide",
        setting: "mcp.allow-exit-rustide",
        risk: "close Rustide while you are working",
        description: "Agents may close Rustide while you are working in it. This also stops what is still running, such as a build.",
    },
    Permission {
        group: "Rustide",
        name: "Read the Clipboard",
        setting: "mcp.allow-read-the-clipboard",
        risk: "read what you copied, also in other programs, such as a password",
        description: "Agents may read and paste what you copied, also in other programs. That can be private, such as a password.",
    },
    Permission {
        group: "Containers",
        name: "Run Containers",
        setting: "mcp.allow-run-containers",
        risk: "start and stop containers, which run programs on this computer",
        description: "Agents may start and stop containers, make new ones from images, and download images. A container runs programs on this computer with whatever its image and its settings give it, such as your files and your network.",
    },
    Permission {
        group: "Containers",
        name: "Remove Containers and Images",
        setting: "mcp.allow-remove-containers-and-images",
        risk: "remove containers and images, with everything in them",
        description: "Agents may remove containers and images, prune both, and give an image a name that another image had. The files and the log of a removed container are gone, and nothing brings them back.",
    },
    Permission {
        group: "Containers",
        name: "Read Container Contents",
        setting: "mcp.allow-read-container-contents",
        risk: "read the environment, labels, mounts, volumes, layers, logs and files of containers and images, such as a password",
        description: "Agents may read the values of a container's environment variables and labels, the paths of its mounts and volumes, how the layers of an image were made, and descriptions, logs and files. These can hold passwords and other private text, and they lie outside the solution's folder.",
    },
    Permission {
        group: "Packages",
        name: "Ask Package Sources",
        setting: "mcp.allow-ask-package-sources",
        risk: "ask package sources such as nuget.org, which sends them what an agent looks for",
        description: "Agents may search the package sources, such as nuget.org, and load versions, details, texts and pictures of packages from them. What an agent searches for leaves this computer, and nobody can take it back. Agents also read what you have searched for in the NuGet windows and what was found.",
    },
];

/// The commands that [`McpShell::add_commands`] registers, with what an agent needs for each.
const TEST_COMMANDS: [(&str, AgentAccess); 6] = [
    ("test.work", AgentAccess::Harmless),
    ("test.commit", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT)])),
    ("test.push", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&PUSH)])),
    ("test.commit-and-push", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT), PermissionNeed::Always(&PUSH)])),
    ("test.delete", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DELETE_FILES)])),
    ("test.discard", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)])),
];

/// Two folders that Rustides share or have of their own.
#[derive(Debug, Clone)]
pub(crate) struct Home {
    /// The folder that holds them; removed with the last clone.
    root: Rc<TempDir>,
}

impl Home {
    /// Creates the folders, with a settings file that holds `settings`, unless that is `None`.
    ///
    /// # Errors
    ///
    /// Returns why they could not be written.
    pub(crate) fn new(settings: Option<&[u8]>) -> Result<Self, String> {
        let home = Self { root: Rc::new(tempfile::tempdir().map_err(|error| error.to_string())?) };
        for folder in ["configuration", "files", "endpoints"] {
            fs::create_dir_all(home.root.path().join(folder)).map_err(|error| error.to_string())?;
        }
        if let Some(bytes) = settings {
            fs::write(home.settings_file(), bytes).map_err(|error| error.to_string())?;
        }
        Ok(home)
    }

    /// Returns the path of the settings file.
    pub(crate) fn settings_file(&self) -> PathBuf {
        self.root.path().join("configuration").join("settings.json")
    }

    /// Returns the path of the file `name` that Rustide may open.
    pub(crate) fn file(&self, name: &str) -> PathBuf {
        self.root.path().join("files").join(name)
    }

    /// Returns what the settings file holds, or null when there is none.
    pub(crate) fn on_disk(&self) -> Value {
        fs::read(self.settings_file()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    /// Gives the names in `changes` their values in the settings file, as another program or the user does.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written.
    pub(crate) fn edit(&self, changes: &Value) -> io::Result<()> {
        let mut values = self.on_disk().as_object().cloned().unwrap_or_default();
        values.extend(changes.as_object().cloned().unwrap_or_default());
        fs::write(self.settings_file(), Value::Object(values).to_string())
    }

    /// Keeps everybody from reading the settings file in `way`, on every system, until [`Self::release`]. What it holds is kept beside it.
    ///
    /// # Errors
    ///
    /// Returns why the files could not be changed.
    pub(crate) fn hold(&self, way: Hold) -> io::Result<()> {
        let file = self.settings_file();
        fs::rename(&file, self.held_file())?;
        match way {
            Hold::Folder => fs::create_dir_all(&file),
            Hold::HalfWritten => fs::write(&file, "{\"mcp.enabled\": tr"),
        }
    }

    /// Lets the settings file be read again, with what it held before [`Self::hold`].
    ///
    /// # Errors
    ///
    /// Returns why the files could not be changed.
    pub(crate) fn release(&self) -> io::Result<()> {
        let file = self.settings_file();
        if file.is_dir() {
            fs::remove_dir(&file)?;
        } else {
            fs::remove_file(&file)?;
        }
        fs::rename(self.held_file(), file)
    }

    /// Returns where the settings file is while it is held.
    fn held_file(&self) -> PathBuf {
        self.root.path().join("held.json")
    }
}

/// How somebody keeps the settings file from being read.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Hold {
    /// Something stands in its place that no program can read as a file, whatever the system and the user.
    Folder,
    /// Another program has written only the beginning of it so far.
    HalfWritten,
}

/// Returns settings with MCP and the permissions `names` on, and every other permission off, so that none is new.
pub(crate) fn settings_with(names: &[&str]) -> Value {
    let permissions = PERMISSIONS.iter().map(|permission| (permission.setting.to_owned(), json!(names.contains(&permission.name))));
    Value::Object(permissions.chain([(ENABLED.to_owned(), json!(true))]).collect::<Map<String, Value>>())
}

/// An agent that is attached to a Rustide.
#[derive(Clone)]
pub(crate) struct Agent {
    /// Its connection.
    client: Arc<TcpAutomationClient>,
}

/// The desktop app, whose endpoint is published in a file of its own.
pub(crate) struct McpShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// What it shows.
    pub(crate) workbench: Workbench,
    /// Its folders.
    pub(crate) home: Home,
    /// Where it publishes how agents reach it.
    pub(crate) endpoint_file: PathBuf,
    /// The test commands that ran, in order.
    pub(crate) ran: Rc<RefCell<Vec<&'static str>>>,
    /// The language host that stands in for the real one, whose messages come at any time, or `None` when nothing does.
    language_host: Option<FakeLanguageHost>,
}

impl McpShell {
    /// Starts the app with a settings file that holds `settings`, which is read. There is none when it is null.
    ///
    /// # Errors
    ///
    /// Returns why the app could not be started.
    pub(crate) fn new(settings: &Value) -> Result<Self, String> {
        let text = settings.to_string();
        let shell = Self::unread(Home::new((!settings.is_null()).then_some(text.as_bytes()))?, "first")?;
        shell.settle();
        Ok(shell)
    }

    /// Starts an app in `home`, which publishes its endpoint under `name`. Its settings have not been read yet.
    ///
    /// # Errors
    ///
    /// Returns why the app could not be started.
    pub(crate) fn unread(home: Home, name: &str) -> Result<Self, String> {
        Self::start(home, name, None)
    }

    /// Starts an app with settings that hold `settings`, which are read, and that remembers things about solutions with the key in `key_folder`, as the program
    /// does (SOLSTATE-005). A fake language host stands in for the real one.
    ///
    /// # Errors
    ///
    /// Returns why the app could not be started.
    pub(crate) fn remembering(settings: &Value, key_folder: PathBuf) -> Result<Self, String> {
        let mut shell = Self::start(Home::new(Some(settings.to_string().as_bytes()))?, "first", Some(key_folder))?;
        let language_host = FakeLanguageHost::default();
        shell.context.update(|app| LanguageHost::set(app, language_host.client()));
        shell.language_host = Some(language_host);
        shell.settle();
        Ok(shell)
    }

    /// Starts an app in `home`, which publishes its endpoint under `name`, and which remembers things about solutions if there is a `key_folder`.
    ///
    /// # Errors
    ///
    /// Returns why the app could not be started.
    fn start(home: Home, name: &str, key_folder: Option<PathBuf>) -> Result<Self, String> {
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let endpoint_file = home.root.path().join("endpoints").join(name);
        let folder = home.settings_file().parent().map(PathBuf::from);
        let workbench = context
            .update(|app| {
                SettingsRegistry::start(app, folder);
                if key_folder.is_some() {
                    SolutionState::start(app, key_folder);
                }
                let bounds = main_window_bounds(app, false);
                start_desktop(app, None, &endpoint_file, bounds, git_that_reads_nothing())
            })
            .map_err(|error| error.to_string())?;
        Ok(Self { context, workbench, home, endpoint_file, ran: Rc::default(), language_host: None })
    }

    /// Registers [`TEST_COMMANDS`], each of which notes that it ran.
    ///
    /// # Errors
    ///
    /// Returns that one of them is there already.
    pub(crate) fn add_commands(&self) -> Result<(), String> {
        for (id, access) in TEST_COMMANDS {
            let ran = Rc::clone(&self.ran);
            let handler: CommandHandler = Rc::new(move |_, _| {
                ran.borrow_mut().push(id);
                Ok(())
            });
            let command = Command::new(CommandId::new(id), id).with_agent_access(access);
            self.context.update(|app| CommandDispatcher::register(app, command, Some(handler))).map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    /// Opens an empty solution in the folder of [`Home::file`] as a person, so that agents may use the files there (MCPOPTIONS-059).
    ///
    /// # Errors
    ///
    /// Returns why it was not opened.
    pub(crate) fn open_solution(&self) -> Result<(), String> {
        open_solution_in(&self.context, &self.workbench, &self.home.root.path().join("files"))
    }

    /// Lets everything that waits happen, and enough time pass for changed settings to be written.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(10));
        self.context.run_until_parked();
    }

    /// Lets time pass until `is_done` holds, which depends on another thread or program, and returns whether it ever does.
    pub(crate) fn wait_until(&self, is_done: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + PATIENCE;
        while Instant::now() < deadline {
            self.settle();
            if is_done(self) {
                return true;
            }
            thread::park_timeout(Duration::from_millis(20));
        }
        false
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, as a person's action, and lets what it started settle, but for what waits for time
    /// to pass.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.run_only(id, pairs);
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` as [`Self::run`] does and lets nothing else happen.
    pub(crate) fn run_only(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app))
    }

    /// Returns the state `state`, or null when it is not registered.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Opens the options window at `page`.
    pub(crate) fn open_at(&self, page: &str) -> CommandOutcome {
        self.run("tools.options", &[("page", page)])
    }

    /// Gives `setting` the value `is_on` in the options window, which has to show its page.
    pub(crate) fn choose(&self, setting: &str, is_on: bool) -> CommandOutcome {
        self.run("options.set-value", &[("setting", setting), ("value", if is_on { "true" } else { "false" })])
    }

    /// Opens the options window at the page of `setting`, gives it the value `is_on` there and presses OK. Nothing waits for the settings file to be written.
    ///
    /// # Panics
    ///
    /// Panics when the user cannot do this, which makes the test fail.
    pub(crate) fn switch(&self, setting: &str, is_on: bool) {
        let page = if setting == ENABLED { GENERAL } else { DANGEROUS_ACTIONS };
        let outcomes = [self.open_at(page), self.choose(setting, is_on), self.run("options.accept", &[])];
        assert!(outcomes.iter().all(|outcome| *outcome == CommandOutcome::Completed), "{setting}: {outcomes:?}");
    }

    /// Returns the items of the page that is shown, from top to bottom, with those in groups.
    pub(crate) fn items(&self) -> Vec<Value> {
        flattened(self.state("options.window").get("contents").unwrap_or(&Value::Null))
    }

    /// Returns the item of the page that is shown whose field `field` is `value`, or null.
    pub(crate) fn item(&self, field: &str, value: &str) -> Value {
        self.items().into_iter().find(|item| item.get(field) == Some(&json!(value))).unwrap_or_default()
    }

    /// Returns the texts that stand on the page that is shown, without labels and descriptions.
    pub(crate) fn texts(&self) -> Vec<String> {
        self.items().iter().filter(|item| item.get("kind") == Some(&json!("text"))).map(|item| text(item, "text").to_owned()).collect()
    }

    /// Returns the names of the permissions whose boxes are ticked on the page that is shown.
    pub(crate) fn ticked(&self) -> Vec<&'static str> {
        let is_ticked = |permission: &&Permission| self.item("label", permission.name).get("value") == Some(&json!(true));
        PERMISSIONS.iter().filter(is_ticked).map(|permission| permission.name).collect()
    }

    /// Returns the names of the permissions that are in force, in their order.
    pub(crate) fn permissions_on(&self) -> Vec<String> {
        let all = self.state("mcp.permissions").as_array().cloned().unwrap_or_default();
        all.iter().filter(|permission| permission.get("isOn") == Some(&json!(true))).map(|permission| text(permission, "name").to_owned()).collect()
    }

    /// Returns the names of the permissions that can be switched on because something needs them, in their order.
    pub(crate) fn permissions_needed(&self) -> Vec<String> {
        let all = self.state("mcp.permissions").as_array().cloned().unwrap_or_default();
        all.iter().filter(|permission| permission.get("isImplemented") == Some(&json!(true))).map(|permission| text(permission, "name").to_owned()).collect()
    }

    /// Returns how many agents are connected, as the state says it.
    pub(crate) fn connection_count(&self) -> Option<u64> {
        self.state("mcp.connections").get("count").and_then(Value::as_u64)
    }

    /// Returns the status bar's item that stands for MCP, or null while there is none.
    pub(crate) fn icon(&self) -> Value {
        let items = self.state("shell.status-bar").get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        items.into_iter().find(|item| text(item, "command") == "mcp.show-options").unwrap_or_default()
    }

    /// Returns the window that was opened last, if one is open.
    pub(crate) fn newest_window(&self) -> Option<VisualTestContext> {
        let handle = self.context.windows().into_iter().next_back()?;
        let window = VisualTestContext::from_window(handle, &self.context);
        window.run_until_parked();
        Some(window)
    }

    /// Runs `work` on another thread while the app goes on, and returns what it returned, or `None` when it does not end.
    pub(crate) fn on_another_thread<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let (sender, receiver) = async_channel::bounded(1);
        let _worker = thread::spawn(move || sender.send_blocking(work()).is_ok());
        let (waiting, has_ended) = mpsc::channel::<()>();
        let given_up = receiver.clone();
        let watcher = thread::spawn(move || {
            if has_ended.recv_timeout(PATIENCE) == Err(mpsc::RecvTimeoutError::Timeout) {
                given_up.close();
            }
        });
        self.context.executor().allow_parking();
        let result = self.context.foreground_executor().block_test(receiver.recv()).ok();
        drop(waiting);
        let _joined = watcher.join();
        self.context.run_until_parked();
        result
    }

    /// Attaches an agent by what the app has published, and waits until it is answered.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be attached, such as because nothing is published.
    pub(crate) fn attach(&self) -> Result<Agent, AutomationError> {
        let file = self.endpoint_file.clone();
        self.attach_to(move || AutomationEndpoint::read(&file))
    }

    /// Attaches an agent that was given `folders` when its program was started (MCPOPTIONS-059), and waits until it is answered.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be attached, such as because a folder does not exist.
    pub(crate) fn attach_with(&self, folders: Vec<PathBuf>) -> Result<Agent, AutomationError> {
        let file = self.endpoint_file.clone();
        let attached = self.on_another_thread(move || {
            let client = TcpAutomationClient::connect(&AutomationEndpoint::read(&file)?)?;
            client.announce_folders(&folders)?;
            client.send(AutomationRequest::ListStates)?;
            Ok(Agent { client: Arc::new(client) })
        });
        attached.unwrap_or_else(|| Err(AutomationError::Disconnected { reason: "nobody answered".to_owned() }))
    }

    /// Attaches an agent to the endpoint that `find` returns, and waits until it is answered.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be attached.
    pub(crate) fn attach_to(&self, find: impl FnOnce() -> Result<AutomationEndpoint, AutomationError> + Send + 'static) -> Result<Agent, AutomationError> {
        let attached = self.on_another_thread(move || {
            let client = TcpAutomationClient::connect(&find()?)?;
            client.send(AutomationRequest::ListStates)?;
            Ok(Agent { client: Arc::new(client) })
        });
        attached.unwrap_or_else(|| Err(AutomationError::Disconnected { reason: "nobody answered".to_owned() }))
    }

    /// Sends `request` as `agent`.
    ///
    /// # Errors
    ///
    /// Returns that the connection has ended, or that nobody answered.
    pub(crate) fn ask(&self, agent: &Agent, request: AutomationRequest) -> Result<AutomationResponse, AutomationError> {
        let client = Arc::clone(&agent.client);
        self.on_another_thread(move || client.send(request)).unwrap_or_else(|| Err(AutomationError::Disconnected { reason: "nobody answered".to_owned() }))
    }

    /// Runs the command `id` with the arguments `pairs` as `agent` and returns what it ended with, or `None` when the agent gets no answer.
    pub(crate) fn run_as(&self, agent: &Agent, id: &str, pairs: &[(&str, &str)]) -> Option<RunOutcome> {
        self.ask(agent, run_request(id, pairs)).ok().and_then(outcome_of)
    }

    /// Sends the command `id` as `agent` and returns where its answer arrives. The command has most likely reached the app then, and no time has passed for it.
    pub(crate) fn start_as(&self, agent: &Agent, id: &str) -> async_channel::Receiver<Option<RunOutcome>> {
        let receiver = Self::send_only(agent, id);
        for _ in 0..30 {
            self.context.run_until_parked();
            thread::park_timeout(Duration::from_millis(10));
        }
        receiver
    }

    /// Sends the command `id` as `agent`, lets nothing happen in the app, and returns where its answer arrives.
    pub(crate) fn send_only(agent: &Agent, id: &str) -> async_channel::Receiver<Option<RunOutcome>> {
        let (client, request) = (Arc::clone(&agent.client), run_request(id, &[]));
        let (sender, receiver) = async_channel::bounded(1);
        thread::spawn(move || {
            let outcome = client.send(request).ok().and_then(outcome_of);
            let _is_awaited = sender.send_blocking(outcome).is_ok();
        });
        receiver
    }

    /// Runs the command `id` with the arguments `pairs` as an agent that has reached the place where agents are answered, however it got there.
    pub(crate) fn run_directly(&self, id: &str, pairs: &[(&str, &str)]) -> Option<RunOutcome> {
        let response = self.context.update(|app| answer_request(run_request(id, pairs), app));
        self.context.run_until_parked();
        outcome_of(response)
    }
}

/// Returns the request to run the command `id` with the arguments `pairs`.
fn run_request(id: &str, pairs: &[(&str, &str)]) -> AutomationRequest {
    let arguments: BTreeMap<String, String> = pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    AutomationRequest::RunCommand { command: id.to_owned(), arguments: arguments.into_iter().collect() }
}

/// Returns the outcome in `response`, if it is that of a command.
fn outcome_of(response: AutomationResponse) -> Option<RunOutcome> {
    match response {
        AutomationResponse::CommandRun { outcome } => Some(outcome),
        AutomationResponse::Commands { .. } | AutomationResponse::States { .. } | AutomationResponse::State { .. } | AutomationResponse::Error { .. } => None,
    }
}

/// Returns the outcome that says `message` about a command that did not run.
pub(crate) fn refused(message: &str) -> RunOutcome {
    RunOutcome::Failed { message: message.to_owned() }
}

/// Returns the outcome of a command that needs the permission `name`, which is off (MCPOPTIONS-043).
pub(crate) fn refused_for(name: &str) -> RunOutcome {
    refused(&format!(
        "This did not run. It needs the permission {name}, which is off for AI agents. Only the user can turn it on, in Tools > Options > MCP > Dangerous Actions."
    ))
}

/// Returns the text in the field `name` of `value`, or an empty one when it has none.
pub(crate) fn text<'value>(value: &'value Value, name: &str) -> &'value str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// Returns the items of a page's `contents` in their order, with those inside groups.
fn flattened(contents: &Value) -> Vec<Value> {
    let mut all = Vec::new();
    for item in contents.as_array().into_iter().flatten() {
        all.push(item.clone());
        all.extend(item.get("items").map_or_else(Vec::new, flattened));
    }
    all
}
