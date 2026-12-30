//! Behavior tests for the colors by meaning of C# files that were opened before their solution was loaded (SYNTAX-083 in specs/editor/syntax-coloring.md), from
//! the command that opens a file to the language host. The last one runs the real host: run `dotnet build host` first. None needs a network.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use gpui::{AppContext as _, Entity, TestAppContext};
use parking_lot::Mutex;
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_csharp::register_csharp;
use rustide_editor_view::register_text_editor;
use rustide_host_protocol::{
    ClassifiedRange, ClassifyOutcome, ClassifyResponse, EvaluationCompletion, LanguageKnowledgeChangedNotification, MessageFromHost, MessageToHost,
    OpenWorkspaceResponse, Utf16Offset,
};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DocumentWell, LanguageHost, SolutionService, StateRegistry, StatusMessage, register_shell_commands, register_shell_states,
};
use rustide_workspace::{HostConnection, HostLaunchOptions, LanguageHostClient, WorkspaceError, fixtures::FakeLanguageHost};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::held_load::HeldLoad;

/// How long to wait for something the application or the host should do. It only guards against a test hanging; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// A C# file of our own. The stand-in for the host knows what `Shelf` on line 3 means once the solution has been loaded.
const USE: &str = "class Use\n{\n    Shelf Own;\n}\n";

/// The file that the real host colors: it declares the type of line 7 itself, that of line 8 is in another file of its project, and that of line 9 in a library
/// of .NET.
const REAL_USE: &str = "using System.Text;\n\nnamespace Shop;\n\npublic class Use\n{\n    public Kind Near;\n    public Shelf? Own;\n    public StringBuilder? Library;\n}\n\npublic enum Kind\n{\n    Small,\n}\n";

/// The application with the text editor, C# and a solution that can be opened.
pub(crate) struct CSharpShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The open documents.
    pub(crate) documents: Entity<DocumentWell>,
    /// The folder of the solution; removed when the shell is dropped.
    pub(crate) folder: TempDir,
}

impl CSharpShell {
    /// Sets the application up with a language host that `connect` starts, and the files `files`, each with its path in the solution's folder and its text. The
    /// projects are read by a host of their own, that `project_options` start.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    pub(crate) fn new(
        connect: impl Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync + 'static,
        project_options: HostLaunchOptions,
        files: &[(&str, &str)],
    ) -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        for (name, text) in files {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap_or_else(|| folder.path())).and_then(|()| fs::write(&path, text)).map_err(|error| error.to_string())?;
        }
        let context = TestAppContext::single();
        context.executor().allow_parking();
        let (solution, documents) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            LanguageHost::set(app, LanguageHostClient::with_connection(connect));
            let solution = app.new(|_| SolutionService::new(project_options));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_text_editor(app).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_csharp(app).map_err(|error| error.to_string())?;
            Ok::<_, String>((solution, documents))
        })?;
        Ok(Self { context, solution, documents, folder })
    }

    /// Returns the path of `name` in the solution's folder, whose parts `/` separates, with the separators of the operating system, as the host names it.
    pub(crate) fn path_of(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.folder.path().to_path_buf(), |path, part| path.join(part))
    }

    /// Opens the file `name`, as a person does.
    pub(crate) fn open_file(&self, name: &str) -> CommandOutcome {
        let arguments = CommandArguments::default().with("path", self.path_of(name).to_string_lossy());
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new("file.open-file"), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` without arguments, as a person does.
    pub(crate) fn run(&self, id: &'static str) -> CommandOutcome {
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app));
        self.context.run_until_parked();
        outcome
    }

    /// Scrolls a line down and up again, which makes the editor look at what its view lacks.
    fn look(&self) {
        self.run("editor.scroll-line-down");
        self.run("editor.scroll-line-up");
    }

    /// Starts opening the solution, and returns whether its tree was complete in time.
    pub(crate) fn open_solution(&self) -> bool {
        let path = self.path_of("Shop.slnx");
        self.context.update(|app| self.solution.update(app, |service, context| service.open(path, context)));
        self.wait_until(|shell| {
            shell.context.read(|app| {
                let service = shell.solution.read(app);
                service.session().is_some() && !service.is_loading()
            })
        })
    }

    /// Returns the classifications on the 1-based `line` of the active document, in order.
    fn classifications_on(&self, line: u64) -> Vec<String> {
        let documents = self.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
        let active = documents.get("active").cloned().unwrap_or_default();
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        let lines = all.iter().find(|document| document.get("path") == Some(&active)).and_then(|document| document.pointer("/state/classifiedLines"));
        let lines = lines.and_then(Value::as_array).cloned().unwrap_or_default();
        let spans = lines.iter().find(|found| found.get("line") == Some(&json!(line))).and_then(|found| found.get("spans")).and_then(Value::as_array);
        spans.cloned().unwrap_or_default().iter().filter_map(|span| span.get("classification")?.as_str().map(str::to_owned)).collect()
    }

    /// Returns the hints in view above the declarations of the active document (REFHINT-041).
    fn reference_hints(&self) -> Value {
        self.active_state("referenceHints")
    }

    /// Returns what the state of the active document has under `name`.
    pub(crate) fn active_state(&self, name: &str) -> Value {
        let documents = self.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
        let all = documents.get("documents").and_then(Value::as_array);
        let active = all.and_then(|entries| entries.iter().find(|document| document.get("path") == documents.get("active")));
        active.and_then(|document| document.get("state")?.get(name)).cloned().unwrap_or_default()
    }

    /// Returns whether a type on the 1-based `line` has the color of `classification`.
    pub(crate) fn has_classification(&self, line: u64, classification: &str) -> bool {
        self.classifications_on(line).iter().any(|found| found == classification)
    }

    /// Lets the application work until `is_met` holds, and returns whether that happened. Timers run on as real time passes.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        while Instant::now() < deadline {
            self.context.run_until_parked();
            if is_met(self) {
                return true;
            }
            thread::park_timeout(Duration::from_millis(5));
            self.context.executor().advance_clock(Duration::from_millis(5));
        }
        false
    }

    /// Lets a few seconds pass for the application and a moment for its threads, so that what must not happen has had the time to.
    pub(crate) fn settle(&self) {
        for _ in 0..8 {
            self.context.run_until_parked();
            thread::park_timeout(Duration::from_millis(5));
            self.context.executor().advance_clock(Duration::from_millis(500));
        }
        self.context.run_until_parked();
    }
}

/// What the stand-in for the host was asked to classify: the name of each file, and whether the solution had been loaded by then, oldest first.
type AskedFiles = Arc<Mutex<Vec<(String, bool)>>>;

/// Plays a language host on a thread of its own, which loads every solution at once, says so, and knows what `Shelf` in [`USE`] means from then on. Returns
/// what starts it, and what it was asked.
fn play_host() -> (impl Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync + 'static, AskedFiles) {
    let fake_host = FakeLanguageHost::default();
    let connector = fake_host.connector();
    let asked = AskedFiles::default();
    let record = Arc::clone(&asked);
    thread::spawn(move || {
        let Some(mut host) = fake_host.next_start() else { return };
        let mut is_loaded = false;
        let mut can_go_on = host.send_ready().is_ok();
        while can_go_on && let Some(message) = host.receive() {
            if let MessageToHost::OpenWorkspaceRequest(request) = &message {
                is_loaded = true;
                let notification = MessageFromHost::LanguageKnowledgeChangedNotification(LanguageKnowledgeChangedNotification {});
                let response = OpenWorkspaceResponse { request_id: request.request_id, completion: EvaluationCompletion::Completed };
                can_go_on = host.send(&notification).and_then(|()| host.send(&MessageFromHost::OpenWorkspaceResponse(response))).is_ok();
            }
            if let MessageToHost::ClassifyRequest(request) = &message {
                let name = Path::new(&request.path).file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
                record.lock().push((name, is_loaded));
                let start = USE.find("Shelf").and_then(|start| u32::try_from(start).ok()).unwrap_or_default();
                let shelf = ClassifiedRange { start: Utf16Offset::new(start), length: 5, classification: "type.class".to_owned() };
                let ranges = if is_loaded { vec![shelf] } else { Vec::new() };
                let response = ClassifyResponse { request_id: request.request_id, outcome: ClassifyOutcome::Classified { ranges } };
                can_go_on = host.send(&MessageFromHost::ClassifyResponse(response)).is_ok();
            }
        }
    });
    (connector, asked)
}

/// Plays two language hosts on a thread of their own. The first cannot classify anything and stops when it is asked for a completion list; the second knows
/// what `Shelf` in [`USE`] means, and does not say that it knows more. Returns what starts them, and the number of the host that got each request to classify.
fn play_failing_host_and_its_successor() -> (impl Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync + 'static, Arc<Mutex<Vec<usize>>>) {
    let fake_host = FakeLanguageHost::default();
    let connector = fake_host.connector();
    let asked = Arc::<Mutex<Vec<usize>>>::default();
    let record = Arc::clone(&asked);
    thread::spawn(move || {
        for number in 1..=2 {
            let Some(mut host) = fake_host.next_start() else { return };
            let mut can_go_on = host.send_ready().is_ok();
            while can_go_on && let Some(message) = host.receive() {
                if let MessageToHost::CompletionRequest(_) = &message {
                    can_go_on = number > 1;
                }
                if let MessageToHost::ClassifyRequest(request) = &message {
                    record.lock().push(number);
                    let start = USE.find("Shelf").and_then(|start| u32::try_from(start).ok()).unwrap_or_default();
                    let shelf = ClassifiedRange { start: Utf16Offset::new(start), length: 5, classification: "type.class".to_owned() };
                    let failed = ClassifyOutcome::Failed { message: "the file cannot be classified".to_owned() };
                    let outcome = if number > 1 { ClassifyOutcome::Classified { ranges: vec![shelf] } } else { failed };
                    let response = ClassifyResponse { request_id: request.request_id, outcome };
                    can_go_on = host.send(&MessageFromHost::ClassifyResponse(response)).is_ok();
                }
            }
        }
    });
    (connector, asked)
}

/// Returns how to start a host that does not exist: the tree then shows the projects as not loaded, which is nothing these tests are about.
pub(crate) fn no_host() -> HostLaunchOptions {
    HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"))
}

/// Covers SYNTAX-083: the operator's defect, from the command to the messages the host gets. The file is asked for once before and once after the load.
#[test]
fn open_file_when_the_solution_is_loaded_later_should_get_its_colors_by_itself() {
    // Arrange
    let (connect, asked) = play_host();
    let load = HeldLoad::default();
    let held = load.clone();
    let shell = CSharpShell::new(move || connect().map(|connection| held.hold(connection)), no_host(), &[("Shop.slnx", "<Solution />"), ("Use.cs", USE)])
        .expect("the shell can be set up");

    // Act
    let outcome = shell.open_file("Use.cs");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(shell.wait_until(|_| asked.lock().len() == 1), "the file was not asked for");
    assert!(shell.open_solution(), "the solution did not open");
    shell.settle();
    assert!(load.is_holding(), "the host was not asked to load the solution");
    assert!(!shell.has_classification(3, "type.class"), "the name is not known before the solution is loaded");
    load.release().expect("the host reads");
    shell.settle();
    assert_eq!(*asked.lock(), [("Use.cs".to_owned(), false), ("Use.cs".to_owned(), true)], "the file was not asked for once before and once after the load");
    assert!(shell.wait_until(|waiting| waiting.has_classification(3, "type.class")), "line 3 has {:?}", shell.classifications_on(3));
}

/// Covers SYNTAX-083: a file that is opened after the solution has been loaded gets all its colors with the first answer.
#[test]
fn open_file_when_the_solution_has_been_loaded_should_be_asked_for_once() {
    // Arrange
    let (connect, asked) = play_host();
    let shell = CSharpShell::new(connect, no_host(), &[("Shop.slnx", "<Solution />"), ("Use.cs", USE)]).expect("the shell can be set up");
    assert!(shell.open_solution(), "the solution did not open");
    shell.settle();

    // Act
    shell.open_file("Use.cs");

    // Assert
    assert!(shell.wait_until(|waiting| waiting.has_classification(3, "type.class")), "line 3 has {:?}", shell.classifications_on(3));
    shell.settle();
    assert_eq!(*asked.lock(), [("Use.cs".to_owned(), true)]);
}

/// Covers SYNTAX-083: after three failures a file is asked for again once another host runs. No solution is open, so the new host has nothing to load and does
/// not say that it knows more.
#[test]
fn list_members_when_the_host_that_failed_is_replaced_should_color_the_file_again() {
    // Arrange
    let (connect, asked) = play_failing_host_and_its_successor();
    let shell = CSharpShell::new(connect, no_host(), &[("Use.cs", USE)]).expect("the shell can be set up");
    shell.open_file("Use.cs");
    let has_failed = shell.wait_until(|waiting| {
        waiting.look();
        asked.lock().len() == 3
    });
    assert!(has_failed, "the failing host was asked {} times", asked.lock().len());
    shell.look();
    shell.settle();
    assert_eq!(*asked.lock(), [1, 1, 1], "the failing host is asked no more");
    shell.run("edit.list-members");
    // The status bar says that the host stopped, and then that there is no completion list because of it. Either says that the stop was noticed.
    let has_stopped = shell.wait_until(|waiting| {
        let text = waiting.context.read(StatusMessage::text);
        text.contains("stopped") || text.contains("could not be made")
    });
    assert!(has_stopped, "the stop of the first host was not noticed: {}", shell.context.read(StatusMessage::text));

    // Act
    shell.run("edit.list-members");

    // Assert
    let has_colors = shell.wait_until(|waiting| {
        waiting.look();
        waiting.has_classification(3, "type.class")
    });
    assert!(has_colors, "line 3 has {:?}", shell.classifications_on(3));
    assert_eq!(*asked.lock(), [1, 1, 1, 2]);
}

/// Returns how to start the real host: the one `RUSTIDE_HOST_PATH` names, or else the one `dotnet build host` makes.
///
/// # Errors
///
/// Returns what to do when there is none.
pub(crate) fn real_host() -> Result<HostLaunchOptions, String> {
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../host/Rustide.Host/bin/Debug/net11.0/Rustide.Host.dll");
    let assembly = env::var_os("RUSTIDE_HOST_PATH").map_or(built, PathBuf::from);
    if !assembly.exists() {
        return Err(format!("{} does not exist; run `dotnet build host` first", assembly.display()));
    }
    Ok(HostLaunchOptions::new(dotnet(), assembly))
}

/// Returns the `dotnet` program to use.
pub(crate) fn dotnet() -> PathBuf {
    env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from)
}

/// Restores the solution of `shell` as a user's solution would have been, without a network and without the user's package folder.
///
/// # Errors
///
/// Returns why it failed.
pub(crate) fn restore(shell: &CSharpShell) -> Result<(), String> {
    let output = Command::new(dotnet())
        .arg("restore")
        .arg(shell.path_of("Shop.slnx"))
        .arg("--disable-build-servers")
        .current_dir(shell.folder.path())
        .env("NUGET_PACKAGES", shell.path_of("packages"))
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&output.stdout).into_owned()) }
}

/// Covers SYNTAX-083 with the real host: types of the project and of .NET get their colors in a file that was opened while the solution was still loading.
#[test]
fn open_file_when_the_real_host_is_still_loading_the_solution_should_get_its_colors_in_the_end() {
    // Arrange
    let host = real_host().expect("the host was built");
    let load = HeldLoad::default();
    let held = load.clone();
    let language_host = host.clone();
    let project =
        r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net11.0</TargetFramework><Nullable>enable</Nullable></PropertyGroup></Project>"#;
    let files = [
        ("Shop.slnx", r#"<Solution><Project Path="Shop/Shop.csproj" /></Solution>"#),
        ("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>"),
        ("Shop/Shop.csproj", project),
        ("Shop/Shelf.cs", "namespace Shop;\n\npublic class Shelf;\n"),
        ("Shop/Use.cs", REAL_USE),
    ];
    let shell = CSharpShell::new(move || language_host.spawn().map(|connection| held.hold(connection)), host, &files).expect("the shell can be set up");
    restore(&shell).expect("the sample can be restored");

    // Act
    let outcome = shell.open_file("Shop/Use.cs");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(shell.wait_until(|waiting| waiting.has_classification(7, "type.enum")), "the file was not classified by itself: {:?}", shell.classifications_on(7));
    assert!(shell.open_solution(), "the solution did not open");
    assert!(shell.wait_until(|_| load.is_holding()), "the host was not asked to load the solution");
    let before = [8, 9].map(|line| shell.has_classification(line, "type.class"));
    assert_eq!(before, [false, false], "the names are not known before the solution is loaded");
    load.release().expect("the host reads");
    let has_colors = shell.wait_until(|waiting| [8, 9].iter().all(|line| waiting.has_classification(*line, "type.class")));
    assert!(has_colors, "the lines have {:?}", [8, 9].map(|line| shell.classifications_on(line)));
}

/// Covers REFHINT-010, REFHINT-015, REFHINT-020 and REFHINT-041 with the real host: the hint above a type has no number while the solution is loading, and then
/// that of its uses in the whole project.
#[test]
fn reference_hint_when_the_real_host_has_loaded_the_solution_should_have_the_number_of_uses_in_other_files() {
    // Arrange
    let host = real_host().expect("the host was built");
    let load = HeldLoad::default();
    let held = load.clone();
    let language_host = host.clone();
    let project = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup></Project>"#;
    let files = [
        ("Shop.slnx", r#"<Solution><Project Path="Shop/Shop.csproj" /></Solution>"#),
        ("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>"),
        ("Shop/Shop.csproj", project),
        ("Shop/Shelf.cs", "namespace Shop;\n\npublic class Shelf\n{\n    public int Width { get; set; }\n}\n"),
        ("Shop/Use.cs", "namespace Shop;\n\npublic class Use\n{\n    public Shelf First = new();\n    public Shelf Second = new() { Width = 2 };\n}\n"),
    ];
    let shell = CSharpShell::new(move || language_host.spawn().map(|connection| held.hold(connection)), host, &files).expect("the shell can be set up");
    restore(&shell).expect("the sample can be restored");
    assert!(shell.open_solution(), "the solution did not open");
    assert!(shell.wait_until(|_| load.is_holding()), "the host was not asked to load the solution");

    // Act
    shell.open_file("Shop/Shelf.cs");

    // Assert
    assert!(shell.wait_until(|waiting| waiting.reference_hints().as_array().is_some_and(|all| all.len() == 2)), "{}", shell.reference_hints());
    shell.settle();
    let while_loading: Vec<Value> = shell.reference_hints().as_array().into_iter().flatten().filter_map(|hint| hint.get("text").cloned()).collect();
    assert_eq!(while_loading, ["- references", "- references"]);
    load.release().expect("the host reads");
    let expected = json!([{ "line": 3, "text": "4 references", "count": 4, "parts": [] }, { "line": 5, "text": "1 reference", "count": 1, "parts": [] }]);
    assert!(shell.wait_until(|waiting| waiting.reference_hints() == expected), "{}", shell.reference_hints());
}

/// Covers SYMHIGH-001, SYMHIGH-010, SYMHIGH-022 and SYMHIGH-030 with the real host: a click on a parameter marks its declaration and its uses, also the one in
/// the documentation comment, and a double click marks the same letters elsewhere too.
#[test]
fn symbol_highlights_when_a_parameter_is_clicked_with_the_real_host_should_be_its_declaration_and_uses() {
    // Arrange
    let host = real_host().expect("the host was built");
    let language_host = host.clone();
    let text = "/// <summary>Text.</summary>\npublic class Shelf\n{\n    /// <param name=\"wide\">How Wide.</param>\n    public int Twice(int wide) => wide + wide;\n}\n";
    let shell = CSharpShell::new(move || language_host.spawn(), host, &[("Shelf.cs", text)]).expect("the shell can be set up");
    shell.open_file("Shelf.cs");
    let places: Vec<usize> = text.match_indices("wide").map(|(place, _)| place).collect();
    let [comment, parameter, first, second] = places.try_into().expect("the text has the name four times in small letters");
    let place = |start: usize, kind: &str| json!({ "start": start, "end": start + 4, "kind": kind });
    let symbol = json!([place(comment, "reference"), place(parameter, "definition"), place(first, "reference"), place(second, "reference")]);
    let select = |anchor: usize, head: usize| {
        let arguments = CommandArguments::default().with("anchor", anchor.to_string()).with("head", head.to_string());
        shell.context.update(|app| CommandDispatcher::run(CommandId::new("editor.set-selection"), &arguments, app))
    };

    // Act and Assert
    select(first, first);
    let clicked = json!({ "symbol": symbol, "selection": { "count": 0 } });
    assert!(shell.wait_until(|waiting| waiting.active_state("symbolHighlights") == clicked), "{}", shell.active_state("symbolHighlights"));
    select(first, first + 4);
    let selected = json!({ "symbol": symbol, "selection": { "count": 4 } });
    assert!(shell.wait_until(|waiting| waiting.active_state("symbolHighlights") == selected), "{}", shell.active_state("symbolHighlights"));
}

/// Covers SYMINFO-005, SYMINFO-010 to SYMINFO-012, SYMINFO-032 and SYMINFO-040 with the real host: the command tells what the name at the caret is, its
/// documentation and whether it may be null.
#[test]
fn quick_info_when_the_caret_is_in_a_parameter_with_the_real_host_should_describe_it() {
    // Arrange
    let host = real_host().expect("the host was built");
    let language_host = host.clone();
    let text = "#nullable enable\npublic class Shelf\n{\n    /// <param name=\"label\">What it says.</param>\n    public int Read(string? label) => label.Length;\n}\n";
    let shell = CSharpShell::new(move || language_host.spawn(), host, &[("Shelf.cs", text)]).expect("the shell can be set up");
    shell.open_file("Shelf.cs");
    let place = text.rfind("label").expect("the text uses the parameter");
    let arguments = CommandArguments::default().with("anchor", place.to_string()).with("head", place.to_string());
    shell.context.update(|app| CommandDispatcher::run(CommandId::new("editor.set-selection"), &arguments, app));

    // Act
    shell.run("edit.quick-info");

    // Assert
    assert!(shell.wait_until(|waiting| !waiting.active_state("symbolInformation").is_null()), "no box opened");
    let shown = shell.active_state("symbolInformation");
    let section = |kind: &str| {
        let sections = shown.get("sections").and_then(Value::as_array).cloned().unwrap_or_default();
        sections.iter().find(|section| section.get("kind") == Some(&json!(kind))).and_then(|section| section.get("text")?.as_str().map(str::to_owned))
    };
    assert_eq!((shown.get("start"), shown.get("end")), (Some(&json!(place)), Some(&json!(place + 5))), "{shown}");
    assert_eq!(shown.get("kind"), Some(&json!("localOrParameter")), "{shown}");
    assert!(section("signature").is_some_and(|signature| signature.contains("(parameter)") && signature.contains("label")), "{shown}");
    assert_eq!(section("documentation").as_deref(), Some("What it says."), "{shown}");
    assert!(section("more").is_some_and(|more| more.contains("null")), "{shown}");
}
