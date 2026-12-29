//! End-to-end tests of what a user types while a C# program is paused, with the real language host and the real debugger
//! (specs/debugger/reading-expressions.md). They need the .NET SDK, the host that `dotnet build host` makes, and the debugger that Rustide ships.

use std::{cell::RefCell, collections::BTreeMap, process::Command, rc::Rc};

use gpui::{Entity, Subscription};
use rustide_commands::CommandOrigin;
use rustide_debug_adapter::{DebugAdapterLaunchOptions, LaunchRequest};
use rustide_user_interface::{
    DebugService, DebugStart, EffectsRule, EvaluatedExpression, ExpressionEnd, ExpressionRequest, ExpressionService, LanguageKnowledge, PausedCall, RunPlace,
};
use rustide_workspace::SourcePosition;

use crate::colors_after_loading::{CSharpShell, dotnet, real_host, restore};

/// The program that these tests debug. It is paused on [`PAUSE_LINE`].
const PROGRAM: &str = "namespace Shop;

public enum Kind { Small, Large }

public class Shelf
{
    public int Width { get; set; } = 3;
    public Shelf? Next { get; set; } public System.Collections.Generic.List<int> Sizes { get; } = [1, 2];
    public int Grow() { return ++Width; }
}

internal static class Program
{
    private static void Main()
    {
        bool isOpen = true;
        double sum = 0.1 + 0.2;
        string text = \"\";
        Kind kind = Kind.Large;
        short low = -3;
        Shelf shelf = new();
        Shelf? none = null;
        sum += isOpen ? 0 : 1;
        System.Console.WriteLine(sum + text + kind + low + shelf.Width + none);
    }
}
";

/// The line of [`PROGRAM`], counted from one, on which it is paused.
const PAUSE_LINE: u32 = 24;

/// A paused C# program in the application, with the language service that has loaded its solution.
struct PausedCSharp {
    /// The application.
    shell: CSharpShell,
    /// The service.
    service: Entity<ExpressionService>,
    /// The call that the program is in.
    call: PausedCall,
    /// What has ended.
    ended: Rc<RefCell<Vec<EvaluatedExpression>>>,
    /// What keeps the test told.
    _subscription: Subscription,
}

impl PausedCSharp {
    /// Builds [`PROGRAM`], opens its solution and lets it run to [`PAUSE_LINE`] in the debugger.
    fn new() -> Result<Self, String> {
        let host = real_host()?;
        let project = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net11.0</TargetFramework><Nullable>enable</Nullable></PropertyGroup></Project>"#;
        let files = [
            ("Shop.slnx", r#"<Solution><Project Path="Shop/Shop.csproj" /></Solution>"#),
            ("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>"),
            ("Shop/Shop.csproj", project),
            ("Shop/Program.cs", PROGRAM),
        ];
        let language_host = host.clone();
        let shell = CSharpShell::new(move || language_host.spawn(), host, &files)?;
        restore(&shell)?;
        build(&shell)?;
        let has_opened = shell.open_solution()
            && shell.wait_until(|waiting| waiting.context.read(|app| LanguageKnowledge::change_count(app) > 0 && !LanguageKnowledge::lacks_solution(app)));
        if !has_opened {
            return Err("the language service has not loaded the solution".to_owned());
        }
        let start = DebugStart {
            number: 1,
            project: shell.path_of("Shop/Shop.csproj"),
            name: "Shop".to_owned(),
            launch: LaunchRequest {
                program: dotnet().to_string_lossy().into_owned(),
                arguments: vec![shell.path_of("Shop/bin/Debug/net11.0/Shop.dll").to_string_lossy().into_owned()],
                working_directory: shell.folder.path().to_string_lossy().into_owned(),
                environment: BTreeMap::new(),
                should_stop_at_entry: false,
                is_limited_to_user_code: true,
                should_step_over_properties: true,
            },
            connect: Box::new(|| DebugAdapterLaunchOptions::from_environment().spawn()),
        };
        let place = RunPlace { path: shell.path_of("Shop/Program.cs"), start: SourcePosition { line: PAUSE_LINE, column: Some(9) }, is_forced: false };
        let debug = shell.context.update(DebugService::global);
        shell.context.update(|app| debug.update(app, |service, context| service.begin_to(start, &place, context))).map_err(|error| error.to_string())?;
        let current = || shell.context.read(|app| debug.read(app).current_call().ok());
        shell.wait_until(|_| current().is_some());
        let call = current().ok_or("the program is not paused")?;
        let service = shell.context.update(ExpressionService::global);
        let ended: Rc<RefCell<Vec<EvaluatedExpression>>> = Rc::default();
        let receiver = Rc::clone(&ended);
        let subscription =
            shell.context.update(|app| app.subscribe(&service, move |_, told: &EvaluatedExpression, _| receiver.borrow_mut().push(told.clone())));
        Ok(Self { shell, service, call, ended, _subscription: subscription })
    }

    /// Evaluates `expression`, after setting it to `value` when there is one, and returns how that has ended.
    fn evaluate(&self, expression: &str, value: Option<&str>) -> Result<EvaluatedExpression, String> {
        let request =
            ExpressionRequest { expression: expression.to_owned(), value: value.map(str::to_owned), effects: EffectsRule::Run, origin: CommandOrigin::User };
        let begun = self.shell.context.update(|app| self.service.update(app, |service, context| service.evaluate(self.call, request, context)));
        let number = begun.map_err(|error| error.to_string())?;
        self.shell.wait_until(|_| self.ended.borrow().iter().any(|ended| ended.number == number));
        let found = self.ended.borrow().iter().find(|ended| ended.number == number).cloned();
        found.ok_or_else(|| format!("`{expression}` has not ended"))
    }
}

/// Builds the project of `shell` as a user's build would have done.
///
/// # Errors
///
/// Returns why it failed.
fn build(shell: &CSharpShell) -> Result<(), String> {
    let output = Command::new(dotnet())
        .args(["build", "--nologo", "--no-restore", "--disable-build-servers", "-nodeReuse:false", "-c", "Debug"])
        .current_dir(shell.path_of("Shop"))
        .env("NUGET_PACKAGES", shell.path_of("packages"))
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&output.stdout).into_owned()) }
}

/// Returns the text of the value that `ended` has told.
fn value_of(ended: &EvaluatedExpression) -> Option<&str> {
    if let ExpressionEnd::Value(value) = &ended.end { Some(value.text.as_str()) } else { None }
}

/// Covers EXPREAD-001, EXPREAD-003, EXPREAD-013, EXPREAD-014 and VARIABLES-092 with the real language host and the real debugger: expressions that the debugger
/// alone would get wrong or refuse have the value that C# gives them, a wrong one is told with its place, and what is set has the new value afterwards.
#[test]
fn evaluate_when_a_real_csharp_program_is_paused_should_give_the_values_of_csharp() {
    // Arrange
    let paused = PausedCSharp::new().expect("the program is paused");
    let cases = [
        ("isOpen", "true"),
        ("(isOpen ? 0.1 : sum) + 0.2 == sum", "true"),
        ("(isOpen ? sum : 0.1) == sum", "true"),
        ("(isOpen ? sum : 0.1) == 0.3", "false"),
        ("text == null", "false"),
        ("text == \"\"", "true"),
        ("kind", "Large"),
        ("(isOpen ? kind : Kind.Small) == Kind.Large", "true"),
        ("shelf?.Width", "3"),
        ("none?.Width ?? 7", "7"),
        ("none?.Next == null", "true"),
        ("shelf.Grow() + shelf.Width", "8"),
    ];

    for (expression, expected) in cases {
        // Act
        let ended = paused.evaluate(expression, None).expect("it ends");

        // Assert
        assert_eq!(value_of(&ended), Some(expected), "{expression}: {ended:?}");
        assert!(ended.facts.is_some(), "{expression} was not read by the language service");
    }
    let wrong = paused.evaluate("shelf.Widht", None).expect("it ends");
    let ExpressionEnd::Wrong { code, range, is_in_value, .. } = &wrong.end else { panic!("{wrong:?}") };
    assert_eq!((code.as_str(), range.start.get(), range.end.get(), *is_in_value), ("CS1061", 6, 11, false));
    // A property is set by a call, which has no result (EXPREAD-022).
    let settings = [
        ("shelf.Width", "2 + 3", None, "5"),
        ("low", "7", Some("7"), "7"),
        ("sum", "isOpen ? 0.25 : sum", Some("0.25"), "0.25"),
        ("kind", "Kind.Small", Some("Small"), "Small"),
    ];
    for (expression, value, told, expected) in settings {
        let set = paused.evaluate(expression, Some(value)).expect("it ends");
        let read = paused.evaluate(expression, None).expect("it ends");
        assert_eq!((value_of(&set), value_of(&read)), (told, Some(expected)), "{expression}: {set:?}");
        assert!(matches!(set.end, ExpressionEnd::Value(_) | ExpressionEnd::NoValue), "{expression}: {set:?}");
    }
    let not_convertible = paused.evaluate("low", Some("\"a\"")).expect("it ends");
    assert!(matches!(not_convertible.end, ExpressionEnd::Wrong { is_in_value: true, .. }), "{not_convertible:?}");
}

/// Covers EXPREAD-022: an expression that is itself an assignment shows the new value, also where the debugger sets it by a call, which has no result.
#[test]
fn evaluate_when_the_expression_sets_a_property_should_tell_the_new_value() {
    // Arrange
    let paused = PausedCSharp::new().expect("the program is paused");

    for (expression, expected) in [("low = 7", "7"), ("shelf.Width = 5", "5"), ("shelf.Width += 2", "7"), ("shelf.Width++", "8")] {
        // Act
        let ended = paused.evaluate(expression, None).expect("it ends");

        // Assert
        assert_eq!(value_of(&ended), Some(expected), "{expression}: {ended:?}");
    }
}

/// Covers EXPREAD-022: an assignment to an element of a list, which is a call without a result too, shows the new value.
#[test]
fn evaluate_when_the_expression_sets_an_element_of_a_list_should_tell_the_new_value() {
    // Arrange
    let paused = PausedCSharp::new().expect("the program is paused");

    for (expression, expected) in [("shelf.Sizes[1] = 9", "9"), ("shelf.Sizes[1] += 2", "11"), ("(shelf.Sizes[0] = 4)", "4"), ("shelf.Sizes[0]", "4")] {
        // Act
        let ended = paused.evaluate(expression, None).expect("it ends");

        // Assert
        assert_eq!(value_of(&ended), Some(expected), "{expression}: {ended:?}");
    }
}
