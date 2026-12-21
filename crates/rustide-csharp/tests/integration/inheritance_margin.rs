//! Behavior tests for the inheritance margin with the real language host (INHERIT-030, INHERIT-031, INHERIT-041, INHERIT-042): from the command that opens
//! a file to the targets the host finds, the list that opens from an icon, and going to a target. Run `dotnet build host` first.

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::colors_after_loading::{CSharpShell, real_host, restore};

/// Returns the path of the active document of `shell`, as the state `shell.documents` names it.
fn active_path(shell: &CSharpShell) -> Option<String> {
    let documents = shell.context.read(|app| StateRegistry::read(app, "shell.documents"))?;
    documents.get("active").and_then(Value::as_str).map(str::to_owned)
}

/// Runs the command `id` with `arguments` in `shell`, as a person does, and lets what it started settle.
fn run_with(shell: &CSharpShell, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let arguments = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
    let outcome = shell.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
    shell.context.run_until_parked();
    outcome
}

const MODELS: &str = "namespace Shop;\n\npublic interface IGreeter\n{\n    string Greet();\n}\n\npublic class BaseGreeter : IGreeter\n{\n    public virtual string Greet() => \"\";\n}\n";

const PROGRAM: &str = "using System;\n\nnamespace Shop;\n\npublic class Greeter : BaseGreeter\n{\n    public override string Greet() => \"\";\n}\n";

/// Covers INHERIT-030, INHERIT-031, INHERIT-041 and INHERIT-042 with the real host: the class that derives from a base and implements its interface shows its
/// icon and groups, the global imports are listed on the first using line, the list opens from the command, and choosing a target opens its file at the
/// declaration's name.
#[test]
#[expect(clippy::too_many_lines, reason = "the test follows one document from its icons through the open list to the chosen target in order")]
fn inheritance_margin_with_the_real_host_should_show_icons_open_the_list_and_go_to_a_target() {
    let host = real_host().expect("the host was built");
    let language_host = host.clone();
    let project = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup><ItemGroup><Using Include="System.Buffers" /></ItemGroup></Project>"#;
    let files = [
        ("Shop.slnx", r#"<Solution><Project Path="Shop/Shop.csproj" /></Solution>"#),
        ("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>"),
        ("Shop/Shop.csproj", project),
        ("Shop/Models.cs", MODELS),
        ("Shop/Program.cs", PROGRAM),
    ];
    let shell = CSharpShell::new(move || language_host.spawn(), host, &files).expect("the shell can be set up");
    restore(&shell).expect("the sample can be restored");
    assert!(shell.open_solution(), "the solution did not open");
    shell.settle();
    assert_eq!(shell.open_file("Shop/Program.cs"), CommandOutcome::Completed);

    // The host answers with the icon of Greeter on line 5, with its implemented interface and base class, and the global imports on line 1.
    let has_icons = shell.wait_until(|waiting| {
        let icons = waiting.active_state("inheritanceMargin");
        icons.as_array().is_some_and(|icons| icons.iter().any(|icon| icon.get("line") == Some(&json!(5))))
            && icons.as_array().is_some_and(|icons| !icons.is_empty())
    });
    let icons = shell.active_state("inheritanceMargin");
    assert!(has_icons, "the icons did not arrive: {icons}");
    let greeter_line =
        icons.as_array().and_then(|icons| icons.iter().find(|icon| icon.get("line") == Some(&json!(5)))).cloned().expect("the class Greeter has an icon");
    assert_eq!(greeter_line.get("icon"), Some(&json!("inheritance-interface-and-class-up")), "{greeter_line}");
    let groups = greeter_line.get("groups").and_then(Value::as_array).cloned().unwrap_or_default();
    let target_of = |relationship: &str| {
        groups
            .iter()
            .find(|group| group.get("relationship") == Some(&json!(relationship)))
            .and_then(|group| group.pointer("/targets/0"))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let interface = target_of("implementedInterface");
    assert_eq!(interface.get("name"), Some(&json!("IGreeter")), "{greeter_line}");
    assert_eq!(interface.get("line"), Some(&json!(3)));
    assert_eq!(interface.get("isNavigable"), Some(&json!(true)));
    let base = target_of("baseType");
    assert_eq!(base.get("name"), Some(&json!("BaseGreeter")), "{greeter_line}");
    let base_line = base.get("line").and_then(Value::as_u64).unwrap_or_default();
    let base_column = base.get("column").and_then(Value::as_u64).unwrap_or_default();
    assert_eq!((base_line, base_column), (8, 14));
    assert!(
        icons.as_array().is_some_and(|icons| icons
            .iter()
            .any(|icon| icon.get("line") == Some(&json!(1)) && icon.get("icon") == Some(&json!("inheritance-global-imports")))),
        "the global imports are on line 1: {icons}"
    );

    // Opening the list from the command shows the headings and targets of Greeter.
    let program_path = shell.path_of("Shop/Program.cs").to_string_lossy().into_owned();
    let outcome = run_with(&shell, "editor.open-inheritance-menu", &[("path", &program_path), ("line", "5")]);
    assert_eq!(outcome, CommandOutcome::Completed);
    let menu = shell.active_state("inheritanceMarginMenu");
    let rows = menu.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let summary: Vec<(String, String, bool)> = rows
        .iter()
        .map(|row| {
            (
                row.get("kind").and_then(Value::as_str).unwrap_or_default().to_owned(),
                row.get("text").and_then(Value::as_str).unwrap_or_default().to_owned(),
                row.get("isEnabled").and_then(Value::as_bool).unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("heading".to_owned(), "Implemented interfaces".to_owned(), false),
            ("target".to_owned(), "IGreeter".to_owned(), true),
            ("heading".to_owned(), "Base types".to_owned(), false),
            ("target".to_owned(), "BaseGreeter".to_owned(), true),
        ],
        "{menu}"
    );

    // Choosing the base target opens Models.cs with the caret at BaseGreeter's name and closes the list.
    let models_path = base.get("path").and_then(Value::as_str).unwrap_or_default().to_owned();
    assert_eq!(models_path, shell.path_of("Shop/Models.cs").to_string_lossy());
    let line = base_line.to_string();
    let column = base_column.to_string();
    let chosen = run_with(&shell, "editor.choose-inheritance-target", &[("path", &models_path), ("line", &line), ("column", &column)]);
    assert_eq!(chosen, CommandOutcome::Completed);
    let opened = shell.wait_until(|waiting| active_path(waiting).as_deref() == Some(models_path.as_str()));
    assert!(opened, "Models.cs did not open: {:?}", active_path(&shell));
    shell.settle();
    assert_eq!(shell.active_state("inheritanceMarginMenu"), Value::Null);
    let caret = shell.active_state("caret");
    assert_eq!(caret.get("line"), Some(&json!(8)), "{caret}");
    let character = caret.get("character").and_then(Value::as_u64).unwrap_or_default();
    assert!((14..=15).contains(&character), "the caret is at BaseGreeter's name: {caret}");
    let start = MODELS.lines().take(7).map(|each| each.len() + 1).sum::<usize>() + 13;
    let selection = shell.active_state("selection");
    assert_eq!(selection.get("head").and_then(Value::as_u64), Some(start as u64), "Selection: {selection}");
}
