//! Behavior tests for Sort Usings and Remove and Sort Usings (specs/editor/sort-usings.md), with a language whose answers the tests choose.

use std::{fs, path::PathBuf, sync::Arc};

use gpui::App;
use rustide_commands::{AgentAccess, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};
use rustide_language::{FormattedCode, ImportsAction, ImportsLeftUndone, ImportsReport, LanguageServiceError, OrganizedImports, fixtures::FakeLanguageService};
use rustide_text::{ByteOffset, ComparedSide, TextEdit};
use rustide_user_interface::{CommandDispatcher, StateRegistry, StatusMessage};
use rustide_workspace::SolutionLoadEvent;
use serde_json::{Value, json};

use crate::{
    comparison_document::{compare, side},
    editor_fixture::EditorFixture,
};

/// A file with directives that are out of order, and the caret in its class.
const MARKED: &str = "using System.Text;\nusing System;\n\nclass U¦se;\n";

/// The first directive of [`MARKED`], with its line break.
const FIRST: &str = "using System.Text;\n";

/// The second directive of [`MARKED`], with its line break.
const SECOND: &str = "using System;\n";

/// The command that sorts.
const SORT: &str = "edit.sort-usings";

/// The command that removes and sorts.
const REMOVE_AND_SORT: &str = "edit.remove-and-sort-usings";

/// The shell with an open C# file, whose language answers when the tests tell it to.
struct UsingsFixture {
    /// The shell.
    editor: EditorFixture,
    /// The language.
    service: Arc<FakeLanguageService>,
}

impl UsingsFixture {
    /// Opens `marked` without its `¦`, where the caret is put, as a file of a loaded project.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    fn open(marked: &str) -> Result<Self, String> {
        let fixture = Self::open_without_project(marked)?;
        fixture.load_project(&["Use.cs"])?;
        Ok(fixture)
    }

    /// Opens `marked` without its `¦`, where the caret is put, while no solution is open.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    fn open_without_project(marked: &str) -> Result<Self, String> {
        let service = Arc::new(FakeLanguageService::default());
        service.offer_organizing_imports();
        let editor = EditorFixture::new()?;
        editor.classify_csharp_semantically_with(&service);
        editor.open("Use.cs", &marked.replace('¦', ""))?;
        let caret = marked.find('¦').unwrap_or(0).to_string();
        editor.run("editor.set-selection", &[("anchor", &caret), ("head", &caret)]);
        Ok(Self { editor, service })
    }

    /// Opens a solution whose only project has the files `names` of the fixture's folder.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    fn load_project(&self, names: &[&str]) -> Result<(), String> {
        let project = self.editor.file("Shop.csproj", "")?;
        let items = names.iter().map(|name| ProjectItem {
            item_type: "Compile".to_owned(),
            path: project.with_file_name(name).to_string_lossy().into_owned(),
            link: None,
            dependent_upon: None,
        });
        let evaluated = EvaluatedProject {
            is_web_project: false,
            is_test_project: false,
            is_sdk_style: true,
            properties_folder: None,
            target_frameworks: Vec::new(),
            root_namespace: None,
            language_version: None,
            items: items.collect(),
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
        self.load(project, ProjectEvaluationOutcome::Evaluated { project: Box::new(evaluated) })
    }

    /// Opens a solution whose only project is `project`, and which came to `outcome`.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    fn load(&self, project: PathBuf, outcome: ProjectEvaluationOutcome) -> Result<(), String> {
        let evaluated = SolutionLoadEvent::ProjectEvaluated { project_path: project, outcome };
        self.editor.open_solution(r#"<Solution><Project Path="Shop.csproj" /></Solution>"#, [evaluated])
    }

    /// Answers the request numbered `call` with `edits` and what `report` says.
    fn answer(&self, call: usize, edits: Vec<TextEdit>, report: ImportsReport) {
        let version = self.service.organize_calls().get(call).map_or_default(|(text, _)| text.version());
        self.service.answer_organize_with(call, Ok(OrganizedImports { code: FormattedCode { version, edits }, report }));
        self.editor.settle();
    }

    /// Returns the text with a `¦` at the caret.
    fn marked_text(&self) -> String {
        let mut text = self.editor.text();
        let head = usize::try_from(self.editor.selection().1).unwrap_or(usize::MAX);
        text.insert(head.min(text.len()), '¦');
        text
    }

    /// Returns what the status bar says.
    fn status(&self) -> String {
        self.editor.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Returns the entry of the operation that `outcome` started in the state of the formatting.
    fn operation(&self, outcome: &CommandOutcome) -> Value {
        let CommandOutcome::Started { operation } = outcome else { return Value::Null };
        let state = self.editor.context.read(|app| StateRegistry::read(app, "editor.formatting")).unwrap_or_default();
        let operations = state.get("operations").and_then(Value::as_array).cloned().unwrap_or_default();
        operations.into_iter().find(|entry| entry.get("operation") == Some(&json!(operation))).unwrap_or_default()
    }

    /// Returns the names of the steps that Undo takes back, the next one first.
    fn undo_steps(&self) -> Vec<String> {
        let state = self.editor.context.read(|app| StateRegistry::read(app, "shell.undo-steps")).unwrap_or_default();
        let steps = state.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
        steps.iter().filter_map(|step| step.get("name")?.as_str().map(str::to_owned)).collect()
    }

    /// Returns whether Sort Usings and Remove and Sort Usings can run now.
    fn are_enabled(&self) -> [bool; 2] {
        [SORT, REMOVE_AND_SORT].map(|id| self.editor.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id))))
    }
}

/// Returns the text that `marked` stands for.
fn plain(marked: &str) -> String {
    marked.replace('¦', "")
}

/// Returns the edit that takes the first directive out.
fn without_first() -> TextEdit {
    TextEdit::new(ByteOffset::new(0)..ByteOffset::new(FIRST.len()), "")
}

/// Returns the edits that exchange both directives.
fn exchanged() -> Vec<TextEdit> {
    vec![without_first(), TextEdit::insert(ByteOffset::new(FIRST.len() + SECOND.len()), FIRST)]
}

/// Returns the report of `removed_count` removed directives, with nothing left undone.
fn removed(removed_count: u32) -> ImportsReport {
    ImportsReport { removed_count, left_undone: Vec::new() }
}

/// Covers USINGS-001: both commands have their names and shortcuts, take a path, and agents need no permission for them.
#[test]
fn commands_when_registered_should_have_their_names_and_shortcuts() {
    // Arrange
    let fixture = UsingsFixture::open(MARKED).expect("the file opens");
    let expected = [(SORT, "Sort Usings", None), (REMOVE_AND_SORT, "Remove and Sort Usings", Some("Ctrl+R, Ctrl+G"))];

    for (id, label, shortcut) in expected {
        // Act
        let command = fixture.editor.command(id).expect("the command is registered");

        // Assert
        assert_eq!((command.label, command.shortcut), (label, shortcut), "{id}");
        assert_eq!(command.agent_access, AgentAccess::Harmless, "{id}");
        assert!(command.parameters.iter().any(|parameter| parameter.name == "path" && !parameter.is_required), "{id}");
    }
}

/// Covers USINGS-002: the commands need a loaded project that has the file.
#[test]
fn commands_when_the_file_is_in_no_loaded_project_should_be_disabled_and_say_why() {
    // Arrange
    let fixture = UsingsFixture::open_without_project(MARKED).expect("the file opens");
    let without_solution = fixture.are_enabled();
    fixture.load_project(&["Other.cs"]).expect("the solution opens");
    let in_no_project = fixture.are_enabled();
    let project = fixture.editor.file("Shop.csproj", "").expect("the file can be written");
    let path = project.with_file_name("Use.cs");
    fixture.load(project, ProjectEvaluationOutcome::Failed { message: "broken".to_owned() }).expect("the solution opens");
    let in_failed_project = fixture.are_enabled();

    // Act
    let outcome = fixture.editor.run(SORT, &[("path", &path.to_string_lossy())]);
    fixture.load_project(&["Use.cs"]).expect("the solution opens");

    // Assert
    assert_eq!((without_solution, in_no_project, in_failed_project), ([false; 2], [false; 2], [false; 2]));
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Use.cs")), "{outcome:?}");
    assert_eq!(fixture.service.organize_calls().len(), 0, "the language was asked");
    assert_eq!(fixture.are_enabled(), [true; 2], "in a loaded project");
}

/// Covers USINGS-002: with a path the reason names the file, whether its project or its language is what is missing.
#[test]
fn sort_usings_when_a_path_cannot_be_sorted_should_name_the_file() {
    // Arrange
    let fixture = UsingsFixture::open(MARKED).expect("the file opens");
    let cases = [("notes.txt", "a language that cannot do it"), ("Alone.cs", "a file in no project")];

    for (name, case) in cases {
        let path = fixture.editor.open(name, "using B;\n").unwrap_or_else(|reason| panic!("{case}: {reason}"));
        let enabled = fixture.are_enabled();

        // Act
        let outcome = fixture.editor.run(SORT, &[("path", &path.to_string_lossy())]);

        // Assert
        assert_eq!(enabled, [false; 2], "{case}");
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(name)), "{case}: {outcome:?}");
    }
    assert_eq!(fixture.service.organize_calls().len(), 0, "the language was asked");
}

/// Covers USINGS-001 and USINGS-040: each command asks for its own action.
#[test]
fn commands_when_run_should_ask_for_their_action() {
    // Arrange
    let cases = [(SORT, ImportsAction::Sort), (REMOVE_AND_SORT, ImportsAction::RemoveAndSort)];

    for (id, action) in cases {
        let fixture = UsingsFixture::open(MARKED).unwrap_or_else(|reason| panic!("{id}: {reason}"));

        // Act
        fixture.editor.run(id, &[]);

        // Assert
        let asked: Vec<(String, ImportsAction)> = fixture.service.organize_calls().into_iter().map(|(text, asked)| (text.to_text(), asked)).collect();
        assert_eq!(asked, [(plain(MARKED), action)], "{id}");
    }
}

/// Covers USINGS-030, USINGS-031 and USINGS-034: the change is one step with the name of the command, the caret stays before the same character, one Undo
/// takes everything back, and the state says what was done.
#[test]
fn remove_and_sort_usings_when_answered_should_make_one_step() {
    // Arrange
    let fixture = UsingsFixture::open(MARKED).expect("the file opens");
    let outcome = fixture.editor.run(REMOVE_AND_SORT, &[]);

    // Act
    fixture.answer(0, vec![without_first()], removed(1));

    // Assert
    assert_eq!(fixture.marked_text(), MARKED.replace(FIRST, ""));
    assert_eq!(fixture.undo_steps(), ["Remove and Sort Usings"]);
    let entry = fixture.operation(&outcome);
    let shown = ["status", "changedLineCount", "message", "removedCount", "leftUndone"].map(|field| entry.get(field).cloned());
    assert_eq!(shown, [Some(json!("finished")), Some(json!(1)), Some(Value::Null), Some(json!(1)), Some(json!([]))]);
    fixture.editor.run("edit.undo", &[]);
    assert_eq!(fixture.marked_text(), MARKED);
    assert_eq!(fixture.editor.state().get("isModified"), Some(&json!(false)));
}

/// Covers USINGS-030: the first line in view stays the first when a directive above it goes.
#[test]
fn remove_and_sort_usings_when_a_line_above_goes_should_keep_the_view() {
    // Arrange
    let marked = format!("{}{}", plain(MARKED), "// a line\n".repeat(80));
    let fixture = UsingsFixture::open(&marked).expect("the file opens");
    for _ in 0..5 {
        fixture.editor.run("editor.scroll-line-down", &[]);
    }
    let first_line = |state: &Value| state.get("firstVisibleLine").and_then(Value::as_u64);
    let before = first_line(&fixture.editor.state()).expect("the state has the first line");
    fixture.editor.run(REMOVE_AND_SORT, &[]);

    // Act
    fixture.answer(0, vec![without_first()], removed(1));

    // Assert
    assert_eq!(first_line(&fixture.editor.state()).map(|line| line + 1), Some(before), "the line that was the first is one further up now");
}

/// Covers USINGS-030: a caret, and a selection, in a directive that goes are put to the nearest place that is left, and what is typed then comes there.
#[test]
fn remove_and_sort_usings_when_the_caret_is_in_a_directive_that_goes_should_put_it_to_the_nearest_place() {
    for (anchor, head) in [(9, 9), (3, 12)] {
        // Arrange
        let fixture = UsingsFixture::open(MARKED).expect("the file opens");
        fixture.editor.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
        fixture.editor.run(REMOVE_AND_SORT, &[]);

        // Act
        fixture.answer(0, vec![without_first()], removed(1));

        // Assert
        let left = plain(MARKED).replace(FIRST, "");
        assert_eq!((fixture.editor.text(), fixture.editor.selection()), (left.clone(), (0, 0)), "{anchor}-{head}");
        fixture.editor.run("editor.insert-text", &[("text", "x")]);
        assert_eq!(fixture.editor.text(), format!("x{left}"), "{anchor}-{head}: nothing but the typed text is new");
    }
}

/// Covers USINGS-003 and USINGS-030: in a split editor both parts show the result, each with its caret at the same place in the code.
#[test]
fn remove_and_sort_usings_when_the_editor_is_split_should_change_both_parts() {
    // Arrange
    let fixture = UsingsFixture::open(MARKED).expect("the file opens");
    fixture.editor.run("window.split-editor", &[]);
    fixture.editor.run("window.next-split-pane", &[]);
    let end = plain(MARKED).len().to_string();
    fixture.editor.run("editor.set-selection", &[("anchor", &end), ("head", &end)]);
    fixture.editor.run(REMOVE_AND_SORT, &[]);

    // Act
    fixture.answer(0, vec![without_first()], removed(1));

    // Assert
    let left = MARKED.replace(FIRST, "");
    let mut shown = vec![fixture.marked_text()];
    fixture.editor.run("window.next-split-pane", &[]);
    shown.push(fixture.marked_text());
    assert_eq!(shown, [format!("{}¦", plain(&left)), left]);
}

/// Covers USINGS-003: at the right of a comparison the document changes in one step, unsaved text and all, the earlier version at the left stays, and Undo
/// takes back only that.
#[test]
fn sort_usings_when_the_file_is_compared_should_change_the_document_and_lose_nothing() {
    // Arrange
    let service = Arc::new(FakeLanguageService::default());
    service.offer_organizing_imports();
    let editor = EditorFixture::new().expect("the shell can be set up");
    editor.classify_csharp_semantically_with(&service);
    let now = plain(MARKED);
    let earlier = now.replace("Use", "Earlier");
    let (file, comparison) = compare(&editor, &earlier, &now).expect("the comparison opens");
    let fixture = UsingsFixture { editor, service };
    fixture.load_project(&["Sample.cs"]).expect("the solution opens");
    fixture.editor.type_text("z");
    let text_at = |compared: ComparedSide| side(&fixture.editor, &comparison, compared).map_or_default(|(text, ..)| text);
    let typed = text_at(ComparedSide::Right);
    let outcome = fixture.editor.run(SORT, &[]);

    // Act
    fixture.answer(0, exchanged(), removed(0));

    // Assert
    let sorted = text_at(ComparedSide::Right);
    assert!(typed != now && typed.contains('z'), "{typed}");
    assert_eq!(sorted, typed.replace(&format!("{FIRST}{SECOND}"), &format!("{SECOND}{FIRST}")), "{outcome:?}, {}", fixture.status());
    assert_eq!(text_at(ComparedSide::Left), earlier);
    assert_eq!(fs::read_to_string(file).ok(), Some(now), "nothing is written");
    fixture.editor.run("edit.undo", &[]);
    assert_eq!(text_at(ComparedSide::Right), typed);
}

/// Covers USINGS-031 and USINGS-032: with nothing to change there is no step, and the document does not count as changed.
#[test]
fn sort_usings_when_nothing_has_to_change_should_make_no_step() {
    // Arrange
    let fixture = UsingsFixture::open(MARKED).expect("the file opens");
    let outcome = fixture.editor.run(SORT, &[]);

    // Act
    fixture.answer(0, Vec::new(), removed(0));

    // Assert
    assert_eq!((fixture.undo_steps(), fixture.editor.state().get("isModified").cloned()), (Vec::new(), Some(json!(false))));
    assert_eq!(fixture.status(), "No using directive had to be changed.");
    assert_eq!(fixture.operation(&outcome).get("changedLineCount"), Some(&json!(0)));
}

/// Covers USINGS-032 and USINGS-034: the status bar says what was done, with a sentence for each thing that was not, which the state names.
#[test]
fn commands_when_finished_should_tell_what_was_done_and_what_was_not() {
    // Arrange
    let cases = [
        (exchanged(), 0, Vec::new(), "The using directives were sorted.", "", json!([])),
        (vec![without_first()], 1, Vec::new(), "1 using directive was removed.", "", json!([])),
        (vec![without_first()], 3, Vec::new(), "3 using directives were removed.", "", json!([])),
        (exchanged(), 0, vec![ImportsLeftUndone::NoProject], "The using directives were sorted. ", "not loaded", json!(["noProject"])),
        (Vec::new(), 0, vec![ImportsLeftUndone::MissingReferences], "No using directive had to be changed. ", "references", json!(["missingReferences"])),
        (
            exchanged(),
            0,
            vec![ImportsLeftUndone::Errors, ImportsLeftUndone::PreprocessorDirectives],
            "The using directives were sorted. ",
            "preprocessor",
            json!(["errors", "preprocessorDirectives"]),
        ),
        (exchanged(), 0, vec![ImportsLeftUndone::OtherProjects], "The using directives were sorted. ", "projects", json!(["otherProjects"])),
        (vec![without_first()], 1, vec![ImportsLeftUndone::Errors], "1 using directive was removed. ", "errors themselves", json!(["errors"])),
    ];

    for (edits, removed_count, left_undone, start, reason, names) in cases {
        let fixture = UsingsFixture::open(MARKED).unwrap_or_else(|problem| panic!("{names}: {problem}"));
        let outcome = fixture.editor.run(REMOVE_AND_SORT, &[]);

        // Act
        fixture.answer(0, edits, ImportsReport { removed_count, left_undone });

        // Assert
        let status = fixture.status();
        assert!(status.starts_with(start) && status.contains(reason), "{names}: {status}");
        assert_eq!(status == start, names == json!([]), "{names}: {status}");
        let entry = fixture.operation(&outcome);
        assert_eq!((entry.get("removedCount"), entry.get("leftUndone")), (Some(&json!(removed_count)), Some(&names)));
    }
}

/// Covers USINGS-032 and USINGS-033: while the language works the status bar says so, and a change of the text cancels the request and takes the message
/// back.
#[test]
fn commands_when_the_text_changes_meanwhile_should_be_cancelled() {
    // Arrange
    let cases = [(SORT, "Sorting using directives..."), (REMOVE_AND_SORT, "Removing and sorting using directives...")];

    for (id, message) in cases {
        let fixture = UsingsFixture::open(MARKED).unwrap_or_else(|reason| panic!("{id}: {reason}"));
        let outcome = fixture.editor.run(id, &[]);
        let waiting = (fixture.status(), fixture.operation(&outcome).get("status").cloned());

        // Act
        fixture.editor.run("editor.insert-text", &[("text", "x")]);

        // Assert
        assert_eq!(waiting, (message.to_owned(), Some(json!("running"))), "{id}");
        assert!(fixture.service.is_organize_cancelled(0), "{id}: the request was not cancelled");
        assert_eq!((fixture.status().as_str(), fixture.operation(&outcome).get("status")), (StatusMessage::READY, Some(&json!("cancelled"))), "{id}");
        assert_eq!(fixture.marked_text(), MARKED.replace("U¦se", "Ux¦se"), "{id}");
    }
}

/// Covers USINGS-033: the commands share their place with Format Document, so that the last one that was run is the one that goes on.
#[test]
fn commands_when_another_one_is_run_should_give_way_to_it() {
    // Arrange
    let fixture = UsingsFixture::open(MARKED).expect("the file opens");
    fixture.service.format_after(Vec::new());
    fixture.service.hold_formatting();
    let first = fixture.editor.run(SORT, &[]);

    // Act
    let second = fixture.editor.run("edit.format-document", &[]);
    let after_second = (fixture.service.is_organize_cancelled(0), fixture.status());
    let third = fixture.editor.run(REMOVE_AND_SORT, &[]);

    // Assert
    assert_eq!(after_second, (true, "Formatting...".to_owned()));
    assert!(fixture.service.is_format_cancelled(0), "Format Document goes on");
    let status = |outcome: &CommandOutcome| fixture.operation(outcome).get("status").cloned();
    assert_eq!([&first, &second, &third].map(status), [Some(json!("cancelled")), Some(json!("cancelled")), Some(json!("running"))]);
    assert_eq!(fixture.status(), "Removing and sorting using directives...");
}

/// Covers USINGS-029, USINGS-033 and USINGS-043: when the language fails or an edit does not fit, nothing changes, and the status bar and the state say why.
#[test]
fn sort_usings_when_it_fails_should_change_nothing_and_say_why() {
    // Arrange
    let version_of = |fixture: &UsingsFixture| fixture.service.organize_calls().first().map_or_default(|(text, _)| text.version());
    let cases = [("the language fails", true), ("an edit does not fit", false)];

    for (case, is_failure) in cases {
        let fixture = UsingsFixture::open(MARKED).unwrap_or_else(|reason| panic!("{case}: {reason}"));
        let outcome = fixture.editor.run(SORT, &[]);
        let edits = vec![without_first(), TextEdit::new(ByteOffset::new(9_000)..ByteOffset::new(9_001), "")];
        let code = FormattedCode { version: version_of(&fixture), edits };
        let answer = if is_failure {
            Err(LanguageServiceError::Failed { message: "a directive is not complete".to_owned() })
        } else {
            Ok(OrganizedImports { code, report: removed(1) })
        };

        // Act
        fixture.service.answer_organize_with(0, answer);
        fixture.editor.settle();

        // Assert
        let entry = fixture.operation(&outcome);
        let status = fixture.status();
        assert_eq!(fixture.marked_text(), MARKED, "{case}");
        assert_eq!((entry.get("status"), entry.get("message")), (Some(&json!("failed")), Some(&json!(status))), "{case}");
        assert!(status.starts_with("The using directives could not be changed: "), "{case}: {status}");
        assert_eq!(status.contains("a directive is not complete"), is_failure, "{case}: {status}");
    }
}

/// Covers USINGS-001, USINGS-002 and USINGS-034: an agent does not change a document that is closed to it, and the language is not asked. How the run of a
/// person ended is told to it in counts, which name nothing and quote nothing.
#[test]
fn sort_usings_when_the_document_is_closed_to_the_agent_should_refuse() {
    // Arrange
    let settings_folder = tempfile::tempdir().expect("a temporary folder can be made");
    let closed_path = settings_folder.path().join("Closed.cs");
    fs::write(&closed_path, plain(MARKED)).expect("the file can be written");
    let service = Arc::new(FakeLanguageService::default());
    service.offer_organizing_imports();
    let editor = EditorFixture::with_settings_folder(Some(settings_folder.path())).expect("the shell can be set up");
    editor.classify_csharp_semantically_with(&service);
    let fixture = UsingsFixture { editor, service };
    fixture.editor.run("file.open-file", &[("path", &closed_path.to_string_lossy())]);
    fixture.load_project(&[&closed_path.to_string_lossy()]).expect("the solution opens");
    let arguments = CommandArguments::default().with("path", closed_path.to_string_lossy());
    let run_as = |origin: CommandOrigin| {
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(SORT), &arguments, app);
        fixture.editor.context.update(|app| CommandDispatcher::run_for(app, origin, run))
    };

    // Act
    let refused = run_as(CommandOrigin::Agent(None));
    let calls_of_the_agent = fixture.service.organize_calls().len();
    let made = run_as(CommandOrigin::User);
    fixture.answer(0, vec![without_first()], removed(1));
    let read = |app: &mut App| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| StateRegistry::read(agent_app, "editor.formatting"));
    let told = fixture.editor.context.update(read).unwrap_or_default().to_string();

    // Assert
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
    assert_eq!(calls_of_the_agent, 0);
    assert!(matches!(made, CommandOutcome::Started { .. }), "{made:?}");
    assert!(told.contains("\"removedCount\":1") && !told.contains("Closed.cs") && !told.contains("System"), "{told}");
}
