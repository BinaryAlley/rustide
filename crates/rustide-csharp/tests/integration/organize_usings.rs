//! Behavior tests for Sort Usings and Remove and Sort Usings with the C# language service (specs/editor/sort-usings.md): with a language host that the test
//! plays, and with the real one.

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};
use rustide_user_interface::{CommandDispatcher, GroupPlace, OptionsEntry, Setting, SettingsRegistry, StateRegistry, StatusMessage, register_options_entry};
use rustide_workspace::{SolutionFile, SolutionLoad, SolutionLoadEvent};
use serde_json::{Value, json};

use crate::{
    colors_after_loading::{CSharpShell, no_host, real_host, restore},
    scripted_host::ScriptedHost,
};

/// A file with directives that are out of order, one of which nothing needs.
const USE: &str = "using System.Text;\nusing System;\n\nnamespace Shop;\n\npublic class  Use\n{\n    public StringBuilder All = new();\n}\n";

/// The same with the directives in order, so that only removing one changes the file.
const IN_ORDER: &str = "using System;\nusing System.Text;\n\nnamespace Shop;\n\npublic class  Use\n{\n    public StringBuilder All = new();\n}\n";

/// The project file of the real solution.
const PROJECT: &str = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup></Project>"#;

/// The setting for `System`, and the field of the request that carries it.
const SYSTEM_FIRST: (Setting<bool>, &str) = (Setting { name: "csharp.sort-system-usings-first", default: true, description: "" }, "systemFirst");

/// The setting for empty lines, and the field of the request that carries it.
const SEPARATE_GROUPS: (Setting<bool>, &str) = (Setting { name: "csharp.separate-using-groups", default: false, description: "" }, "separateGroups");

/// Returns the application with [`USE`] open in the project of a solution that the test has loaded, and the language host that the test plays.
///
/// # Errors
///
/// Returns why that did not work.
fn scripted_shell() -> Result<(CSharpShell, ScriptedHost), String> {
    let host = ScriptedHost::default();
    let shell = CSharpShell::new(host.connector(), no_host(), &[("Use.cs", USE), ("Shop.csproj", "")])?;
    let solution =
        SolutionFile::parse(&shell.path_of("Shop.slnx"), r#"<Solution><Project Path="Shop.csproj" /></Solution>"#).map_err(|error| error.to_string())?;
    let item = ProjectItem { item_type: "Compile".to_owned(), path: shell.path_of("Use.cs").to_string_lossy().into_owned(), link: None, dependent_upon: None };
    let project = EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: Vec::new(),
        root_namespace: None,
        language_version: None,
        items: vec![item],
        item_patterns: Vec::new(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    };
    let (sender, events) = async_channel::unbounded();
    let load = SolutionLoad::with_events(events);
    shell.context.update(|app| shell.solution.update(app, |service, context| service.open_load(load, context)));
    for event in [
        SolutionLoadEvent::SolutionRead(solution),
        SolutionLoadEvent::ProjectEvaluated {
            project_path: shell.path_of("Shop.csproj"),
            outcome: ProjectEvaluationOutcome::Evaluated { project: Box::new(project) },
        },
        SolutionLoadEvent::Finished,
    ] {
        sender.try_send(event).map_err(|error| error.to_string())?;
    }
    shell.settle();
    shell.open_file("Use.cs");
    if shell.wait_until(|waiting| waiting.active_state("text") == json!(USE)) { Ok((shell, host)) } else { Err("the file did not open".to_owned()) }
}

/// Runs the command `id`, and returns the request with the 1-based `number` that it makes.
///
/// # Errors
///
/// Returns that it did not come.
fn ask(shell: &CSharpShell, host: &ScriptedHost, id: &'static str, number: usize) -> Result<Value, String> {
    let outcome = shell.context.update(|app| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app));
    shell.wait_until(|_| host.received("organizeUsingsRequest").len() >= number);
    host.received("organizeUsingsRequest").get(number - 1).cloned().ok_or_else(|| format!("no request came: {outcome:?}"))
}

/// Covers USINGS-022 and USINGS-040: the request names the document, its version, the action, and what the two settings say now.
#[test]
fn organize_usings_when_run_should_ask_with_the_action_and_the_settings() {
    // Arrange
    let (shell, host) = scripted_shell().expect("the solution opens");
    let steps = [
        ("edit.sort-usings", None, ("sort", true, false)),
        ("edit.remove-and-sort-usings", Some((&SYSTEM_FIRST.0, false)), ("removeAndSort", false, false)),
        ("edit.sort-usings", Some((&SEPARATE_GROUPS.0, true)), ("sort", false, true)),
    ];

    for (index, (id, choice, (action, system_first, separate_groups))) in steps.into_iter().enumerate() {
        if let Some((setting, is_on)) = choice {
            shell.context.update(|app| SettingsRegistry::set(app, setting, is_on));
        }

        // Act
        let request = ask(&shell, &host, id, index + 1).expect("the command asks");

        // Assert
        let opened = host.received("documentOpenedNotification").pop().expect("the document was opened");
        let expected = json!({
            "requestId": request.get("requestId"),
            "path": opened.get("path"),
            "version": opened.get("version"),
            "action": action,
            SYSTEM_FIRST.1: system_first,
            SEPARATE_GROUPS.1: separate_groups,
        });
        assert_eq!(request, expected);
    }
}

/// Covers USINGS-025, USINGS-041 and USINGS-043: an answer that fits changes the text, and one that does not leaves it alone.
#[test]
fn organize_usings_when_the_host_answers_should_take_only_edits_that_fit() {
    // Arrange
    let cases = [
        ("an edit that fits", json!([{ "start": 19, "end": 33, "text": "" }]), USE.replace("using System;\n", ""), "1 using directive was removed."),
        ("an edit behind the text", json!([{ "start": 9_000, "end": 9_001, "text": "" }]), USE.to_owned(), "The using directives could not be changed: "),
    ];

    for (case, edits, expected, status) in cases {
        let (shell, host) = scripted_shell().expect("the solution opens");
        let request = ask(&shell, &host, "edit.remove-and-sort-usings", 1).expect("the command asks");

        // Act
        let outcome = json!({ "kind": "organized", "edits": edits, "removedCount": 1, "leftUndone": [] });
        host.respond("organizeUsingsResponse", &request, &outcome).expect("the application reads the answer");
        let told = |waiting: &CSharpShell| waiting.context.read(|app| StatusMessage::text(app).as_ref().to_owned());
        let is_told = shell.wait_until(|waiting| told(waiting).starts_with(status));

        // Assert
        assert!(is_told, "{case}: {}", told(&shell));
        assert_eq!(shell.active_state("text"), json!(expected), "{case}");
    }
}

/// Covers USINGS-044: a second run cancels the request of the first one.
#[test]
fn organize_usings_when_run_again_should_cancel_the_first_request() {
    // Arrange
    let (shell, host) = scripted_shell().expect("the solution opens");
    let first = ask(&shell, &host, "edit.sort-usings", 1).expect("the command asks");

    // Act
    let second = ask(&shell, &host, "edit.sort-usings", 2).expect("the command asks again");

    // Assert
    assert!(shell.wait_until(|_| host.is_cancelled(&first)), "the first request goes on");
    assert!(!host.is_cancelled(&second));
}

/// Covers USINGS-022: both settings are in the first group of the page of the options window, with their defaults, and agents may change them.
#[test]
fn options_page_when_opened_should_show_the_settings_of_using_directives() {
    // Arrange
    let shell = CSharpShell::new(ScriptedHost::default().connector(), no_host(), &[]).expect("the shell can be set up");
    shell.context.update(|app| {
        for (id, name, parent, place) in [("text-editor", "Text Editor", None, None), ("text-editor.c-sharp", "C#", Some("text-editor"), Some(10))] {
            let entry = OptionsEntry { id, name, parent, place: place.map(GroupPlace::new), search_words: &[] };
            register_options_entry(app, entry).expect("the option entry is new");
        }
    });
    let arguments = CommandArguments::default().with("page", "text-editor.c-sharp.advanced");

    // Act
    let outcome = shell.context.update(|app| CommandDispatcher::run(CommandId::new("tools.options"), &arguments, app));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let window = shell.context.read(|app| StateRegistry::read(app, "options.window")).unwrap_or_default();
    let group = window.pointer("/contents/0").cloned().unwrap_or_default();
    assert_eq!(group.get("heading"), Some(&json!("Using Directives")));
    let settings = shell.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();
    let expected = [("Place 'System' directives first when sorting usings", SYSTEM_FIRST.0), ("Separate using directive groups", SEPARATE_GROUPS.0)];
    for (index, (label, setting)) in expected.into_iter().enumerate() {
        let shown = ["label", "setting", "value", "isImplemented"].map(|field| group.pointer(&format!("/items/{index}/{field}")).cloned().unwrap_or_default());
        assert_eq!(shown, [json!(label), json!(setting.name), json!(setting.default), json!(true)]);
        let listed = settings.as_array().and_then(|all| all.iter().find(|listed| listed.get("name") == Some(&json!(setting.name)))).cloned();
        let listed = listed.unwrap_or_default();
        assert_eq!((listed.get("isForUserOnly"), listed.get("default")), (Some(&json!(false)), Some(&json!(setting.default))), "{label}");
    }
}

/// Covers USINGS-010, USINGS-025 and USINGS-031 with the real host: the directive that nothing needs goes, the rest of the file stays as it is, and one undo
/// takes it back.
#[test]
fn remove_and_sort_usings_with_the_real_host_should_change_only_the_directives() {
    // Arrange
    let host = real_host().expect("the language host is built");
    let language_host = host.clone();
    let files = [
        ("Shop.slnx", r#"<Solution><Project Path="Shop/Shop.csproj" /></Solution>"#),
        ("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>"),
        ("Shop/Shop.csproj", PROJECT),
        ("Shop/Use.cs", IN_ORDER),
    ];
    let shell = CSharpShell::new(move || language_host.spawn(), host, &files).expect("the shell can be set up");
    restore(&shell).expect("the solution can be restored");
    assert!(shell.open_solution(), "the solution did not open");
    shell.open_file("Shop/Use.cs");
    let id = CommandId::new("edit.remove-and-sort-usings");
    assert!(shell.wait_until(|waiting| waiting.context.read(|app| CommandDispatcher::is_enabled(app, id))), "the command stays disabled");
    let expected = IN_ORDER.replace("using System;\n", "");

    // Act
    let changed = shell.wait_until(|waiting| {
        // Until the host has loaded the project it answers that it does not know what is needed.
        let is_running = waiting.context.read(|app| StatusMessage::text(app).ends_with("..."));
        if !is_running && waiting.active_state("text") != json!(expected) {
            waiting.context.update(|app| CommandDispatcher::run(id, &CommandArguments::default(), app));
        }
        waiting.active_state("text") == json!(expected)
    });

    // Assert
    assert!(changed, "the text is {}", shell.active_state("text"));
    assert_eq!(shell.run("edit.undo"), CommandOutcome::Completed);
    assert_eq!(shell.active_state("text"), json!(IN_ORDER));
}
