//! Integration tests for the inheritance margin (specs/editor/inheritance-margin.md): its icons, what is asked of the language service and when, its
//! settings, its commands and the list that opens from an icon.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{App, Modifiers, Pixels, Point, ScrollDelta, ScrollEvent, point, px};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{
    CompletionItemKind, GlobalImports, InheritanceMarginItem, InheritancePlace, InheritanceRelationship, InheritanceTarget, LanguageServiceError, Utf16Column,
    fixtures::FakeLanguageService,
};
use rustide_text::{ByteOffset, ComparedSide, LineIndex, TextVersion};
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, DocumentView as _, FolderPlace, GroupPlace, LanguageKnowledge, OptionsEntry, StateRegistry, register_options_entry,
};
use serde_json::{Value, json};

use crate::{
    comparison_document::compare,
    editor_fixture::EditorFixture,
    text_surface_shell::{SurfaceShell, surface_of},
};

const SHOW_MARGIN: &str = "editor.show-inheritance-margin";
const COMBINE_MARGIN: &str = "editor.combine-inheritance-margin-with-indicator-margin";
const INCLUDE_IMPORTS: &str = "editor.include-global-imports-in-inheritance-margin";

const SAMPLE: &str = "using System;\n\nclass Artist : BaseArtist, IArtist\n{\n    public override void Draw() { }\n}\n";

fn place(path: &Path, line: usize, column: u32) -> InheritancePlace {
    InheritancePlace { path: path.to_path_buf(), line: LineIndex::new(line), column: Utf16Column::new(column) }
}

fn target(relationship: InheritanceRelationship, name: &str, kind: CompletionItemKind, at: Option<InheritancePlace>) -> InheritanceTarget {
    InheritanceTarget { relationship, name: name.to_owned(), kind, place: at }
}

fn item(line: usize, name: &str, kind: CompletionItemKind, title: Option<&str>, targets: Vec<InheritanceTarget>) -> InheritanceMarginItem {
    InheritanceMarginItem { line: LineIndex::new(line), name: name.to_owned(), kind, title: title.map(str::to_owned), targets }
}

fn editor_with(items: Vec<InheritanceMarginItem>) -> Result<(EditorFixture, Arc<FakeLanguageService>, PathBuf), String> {
    let fixture = EditorFixture::new()?;
    let service = Arc::new(FakeLanguageService::default());
    service.inherit(items);
    fixture.classify_csharp_semantically_with(&service);
    let path = fixture.file("Sample.cs", SAMPLE)?;
    fixture.open("Sample.cs", SAMPLE)?;
    Ok((fixture, service, path))
}

/// Returns a text of `count` numbered lines, each ending in a line break.
#[expect(clippy::expect_used, reason = "writing to a string cannot fail")]
fn numbered_lines(count: usize) -> String {
    let mut text = String::new();
    for number in 1..=count {
        writeln!(text, "// line {number}").expect("writing to a string cannot fail");
    }
    text
}

fn inheritance_margin(fixture: &EditorFixture) -> Value {
    fixture.state().get("inheritanceMargin").cloned().unwrap_or(Value::Null)
}

fn menu_state(fixture: &EditorFixture) -> Value {
    fixture.state().get("inheritanceMarginMenu").cloned().unwrap_or(Value::Null)
}

#[test]
fn open_file_with_inheritance_should_ask_once_and_list_the_icons_in_view() {
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    let other = fixture.file("Other.cs", "class BaseArtist {}\ninterface IArtist {}\n").expect("the file is written");
    service.inherit(vec![item(
        2,
        "Artist",
        CompletionItemKind::Class,
        None,
        vec![
            target(InheritanceRelationship::ImplementedInterface, "IArtist", CompletionItemKind::Interface, Some(place(&other, 1, 0))),
            target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, None),
        ],
    )]);
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Sample.cs", SAMPLE).expect("the file opens");
    fixture.settle();
    let expected = json!([{
        "line": 3,
        "icon": "inheritance-interface-and-class-up",
        "name": "Artist",
        "groups": [
            {
                "relationship": "implementedInterface",
                "title": "Implemented interfaces",
                "targets": [{
                    "name": "IArtist",
                    "kind": "interface",
                    "path": other.to_string_lossy(),
                    "line": 2,
                    "column": 1,
                    "isNavigable": true,
                }],
            },
            {
                "relationship": "baseType",
                "title": "Base types",
                "targets": [{
                    "name": "BaseArtist",
                    "kind": "class",
                    "path": null,
                    "line": null,
                    "column": null,
                    "isNavigable": false,
                }],
            },
        ],
    }]);
    assert_eq!(inheritance_margin(&fixture), expected);
    let calls = service.inheritance_calls();
    assert_eq!(calls.len(), 1, "asked once for the text in view and below");
    let (_, snapshot, range, global_imports) = &calls[0];
    assert_eq!(*range, ByteOffset::new(0)..snapshot.length());
    assert_eq!(*global_imports, GlobalImports::Included);
    for name in [SHOW_MARGIN, COMBINE_MARGIN, INCLUDE_IMPORTS] {
        assert!(fixture.setting_names().contains(&name), "{name} is registered");
    }
    let window = fixture.open_window();
    drop(window);
    fixture.settle();
    assert_eq!(service.inheritance_calls().len(), 1, "drawing asks for nothing more");
}

/// Lets `milliseconds` pass in `fixture`'s clock, and everything ready after that happen.
fn wait(fixture: &EditorFixture, milliseconds: u64) {
    fixture.context.executor().advance_clock(Duration::from_millis(milliseconds));
    fixture.context.run_until_parked();
}

/// Returns the paths of the files that the state `inheritanceMargin` lists inside `field`, or the nested paths from `pointer`.
fn margin_lines(fixture: &EditorFixture) -> Vec<u64> {
    let margin = inheritance_margin(fixture);
    let Some(icons) = margin.as_array() else { return Vec::new() };
    icons.iter().filter_map(|icon| icon.get("line").and_then(Value::as_u64)).collect()
}

/// Covers INHERIT-008, INHERIT-014, INHERIT-022 and INHERIT-040: the three settings show, hide, combine and include global imports at once, close the list, and
/// ask again when what is asked changes.
#[test]
fn settings_when_changed_should_show_hide_combine_and_include_global_imports() {
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    let other = fixture.file("Other.cs", "class BaseArtist {}\n").expect("the file is written");
    service.inherit(vec![
        item(
            0,
            "Global using directives",
            CompletionItemKind::Namespace,
            Some("Global using directives"),
            vec![target(InheritanceRelationship::InheritedImport, "System", CompletionItemKind::Namespace, None)],
        ),
        item(
            2,
            "Artist",
            CompletionItemKind::Class,
            None,
            vec![target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, Some(place(&other, 0, 6)))],
        ),
    ]);
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Sample.cs", SAMPLE).expect("the file opens");
    fixture.settle();
    assert_eq!(margin_lines(&fixture), [1, 3]);
    assert_eq!(service.inheritance_calls().len(), 1);

    let outcome = fixture.run("editor.open-inheritance-menu", &[("line", "3")]);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_ne!(menu_state(&fixture), Value::Null);

    // Combining moves the icons without asking anything and closes the list.
    fixture.choose_setting(COMBINE_MARGIN, json!(true));
    assert_eq!(menu_state(&fixture), Value::Null, "the list closes when a setting changes");
    assert_eq!(margin_lines(&fixture), [1, 3], "the same icons stay");
    assert_eq!(service.inheritance_calls().len(), 1, "combining asks nothing");
    fixture.choose_setting(COMBINE_MARGIN, json!(false));
    assert_eq!(service.inheritance_calls().len(), 1);

    // Turning the margin off hides everything at once and asks nothing, even after an edit and new knowledge.
    fixture.choose_setting(SHOW_MARGIN, json!(false));
    assert_eq!(inheritance_margin(&fixture), json!([]));
    let refused = fixture.run("editor.open-inheritance-menu", &[("line", "3")]);
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "a hidden icon cannot open the list");
    fixture.run("editor.insert-text", &[("text", "\n")]);
    wait(&fixture, 300);
    fixture.context.update(LanguageKnowledge::mark_changed);
    fixture.settle();
    assert_eq!(service.inheritance_calls().len(), 1, "nothing is asked while the margin is off");

    // Turning it on asks at once, even though the text was edited while it was off.
    fixture.choose_setting(SHOW_MARGIN, json!(true));
    assert_eq!(margin_lines(&fixture), [1, 3]);
    assert_eq!(service.inheritance_calls().len(), 2);
    let version = fixture.version();
    assert_eq!(service.inheritance_calls()[1].1.version(), TextVersion::new(version), "asked for the current text");

    // Leaving global imports out asks again without them, and including them asks again with them.
    fixture.choose_setting(INCLUDE_IMPORTS, json!(false));
    assert_eq!(margin_lines(&fixture), [3], "no global imports are shown");
    let left_out = service.inheritance_calls();
    assert_eq!(left_out.len(), 3);
    assert_eq!(left_out[2].3, GlobalImports::LeftOut);
    fixture.choose_setting(INCLUDE_IMPORTS, json!(true));
    assert_eq!(margin_lines(&fixture), [1, 3]);
    let included = service.inheritance_calls();
    assert_eq!(included.len(), 4);
    assert_eq!(included[3].3, GlobalImports::Included);
}

/// Covers OPTCSHARP-004 and INHERIT-040: the three settings are on Text Editor > C# > Advanced under Inference Margin, labelled as the page names them.
#[test]
fn options_page_should_show_the_inheritance_margin_settings_in_their_group() {
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.context.update(|app| {
        for (id, name, parent, place) in [("text-editor", "Text Editor", None, None), ("text-editor.c-sharp", "C#", Some("text-editor"), Some(10))] {
            let entry = OptionsEntry { id, name, parent, place: place.map(GroupPlace::new), search_words: &[] };
            register_options_entry(app, entry).expect("the option entry is new");
        }
    });
    let outcome = fixture.run("tools.options", &[("page", "text-editor.c-sharp.advanced")]);
    assert_eq!(outcome, CommandOutcome::Completed);
    let window = fixture.context.read(|app| StateRegistry::read(app, "options.window")).unwrap_or(Value::Null);
    let contents = window.get("contents").and_then(Value::as_array).cloned().unwrap_or_default();
    let group =
        contents.iter().find(|entry| entry.get("heading") == Some(&json!("Inheritance Margin"))).cloned().expect("the page has the group Inheritance Margin");
    let Some(shown_items) = group.get("items").and_then(Value::as_array) else {
        panic!("the group has items: {group}");
    };
    let items: Vec<(String, String, bool, bool)> = shown_items
        .iter()
        .filter_map(|item| {
            Some((
                item.get("setting")?.as_str()?.to_owned(),
                item.get("label")?.as_str()?.to_owned(),
                item.get("value")?.as_bool()?,
                item.get("isImplemented")?.as_bool()?,
            ))
        })
        .collect();
    assert_eq!(
        items,
        [
            (SHOW_MARGIN.to_owned(), "Show inheritance margin".to_owned(), true, true),
            (COMBINE_MARGIN.to_owned(), "Combine inheritance margin with indicator margin".to_owned(), false, true),
            (INCLUDE_IMPORTS.to_owned(), "Include global imports".to_owned(), true, true),
        ]
    );
    let settings = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or(Value::Null);
    for name in [SHOW_MARGIN, COMBINE_MARGIN, INCLUDE_IMPORTS] {
        let listed = settings.as_array().and_then(|all| all.iter().find(|setting| setting.get("name") == Some(&json!(name)))).cloned().unwrap_or(Value::Null);
        assert_eq!(listed.get("page"), Some(&json!("text-editor.c-sharp.advanced")), "{name}");
        assert_eq!(listed.get("isForUserOnly"), Some(&json!(false)), "{name} can be changed by agents");
    }
}

/// Covers INHERIT-030: an edit drops the old icons and cancels the request; the text is asked about again only after it has been still for 200 ms, and a
/// request for text edited meanwhile is cancelled too.
#[test]
fn edit_when_the_text_changes_should_drop_icons_cancel_and_ask_after_200_quiet_milliseconds() {
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    service.hold_inheritance();
    service.inherit(vec![item(
        2,
        "Artist",
        CompletionItemKind::Class,
        None,
        vec![target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, None)],
    )]);
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Sample.cs", SAMPLE).expect("the file opens");
    fixture.settle();
    assert_eq!(service.inheritance_calls().len(), 1, "the first text is asked about at once");
    assert_eq!(service.inheritance_calls()[0].1.version(), TextVersion::new(0));

    // Editing cancels the request for the old text.
    fixture.run("editor.insert-text", &[("text", "\n")]);
    assert!(service.is_inheritance_cancelled(0), "the request for the old text is cancelled");
    assert_eq!(inheritance_margin(&fixture), json!([]), "the old icons are gone at once");
    service.inherit(vec![item(
        3,
        "Artist",
        CompletionItemKind::Class,
        None,
        vec![target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, None)],
    )]);
    wait(&fixture, 150);
    assert_eq!(service.inheritance_calls().len(), 1, "less than 200 ms of quiet asks nothing");

    // Another edit restarts the quiet time.
    fixture.run("editor.insert-text", &[("text", " ")]);
    wait(&fixture, 150);
    assert_eq!(service.inheritance_calls().len(), 1, "the quiet time restarts after another edit");
    wait(&fixture, 60);
    assert_eq!(service.inheritance_calls().len(), 2, "after the quiet time the new text is asked about");
    assert_eq!(service.inheritance_calls()[1].1.version(), TextVersion::new(fixture.version()));
    let moved = service.inheritance_calls()[1].0;
    assert_eq!(moved, 0, "the same document is asked");
    service.answer_inheritance(1);
    fixture.settle();
    assert_eq!(margin_lines(&fixture), [4], "the icon moved with its line");

    // A request for text that changes before it is answered is cancelled, and the new text is asked about after its own quiet time.
    fixture.run("editor.insert-text", &[("text", "x")]);
    wait(&fixture, 210);
    assert_eq!(service.inheritance_calls().len(), 3);
    fixture.run("editor.insert-text", &[("text", "y")]);
    assert!(service.is_inheritance_cancelled(2), "the request for the text edited again is cancelled");
    wait(&fixture, 210);
    assert_eq!(service.inheritance_calls().len(), 4);
    assert_eq!(inheritance_margin(&fixture), json!([]), "nothing is shown until an answer is there");
}

/// Covers INHERIT-030 and INHERIT-032: a failure keeps the icons it had and is tried again when the language services know something new or the document is
/// shown again, never in a loop by itself.
#[test]
fn failure_should_keep_the_icons_and_retry_when_knowledge_changes_or_the_document_shows_again() {
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    let base = fixture.file("Base.cs", "class BaseArtist {}\n").expect("the file is written");
    let items = vec![item(
        2,
        "Artist",
        CompletionItemKind::Class,
        None,
        vec![target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, Some(place(&base, 0, 6)))],
    )];
    service.inherit(items);
    service.hold_inheritance();
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Sample.cs", SAMPLE).expect("the file opens");
    fixture.settle();
    assert_eq!(service.inheritance_calls().len(), 1);
    service.answer_inheritance_with(0, Err(LanguageServiceError::Failed { message: "no".to_owned() }));
    fixture.settle();
    wait(&fixture, 500);
    assert_eq!(service.inheritance_calls().len(), 1, "a failure is not tried again by itself");
    assert_eq!(inheritance_margin(&fixture), json!([]));

    // New knowledge asks again at once.
    fixture.context.update(LanguageKnowledge::mark_changed);
    fixture.settle();
    assert_eq!(service.inheritance_calls().len(), 2, "new knowledge asks again");
    service.answer_inheritance(1);
    fixture.settle();
    assert_eq!(margin_lines(&fixture), [3]);

    // A failure after an answer keeps the old icons while waiting for the new knowledge.
    fixture.context.update(LanguageKnowledge::mark_changed);
    fixture.settle();
    assert_eq!(service.inheritance_calls().len(), 3);
    let before = inheritance_margin(&fixture);
    service.answer_inheritance_with(2, Err(LanguageServiceError::Failed { message: "still no".to_owned() }));
    fixture.settle();
    assert_eq!(inheritance_margin(&fixture), before, "the old icons stay when the host fails");
    let other = fixture.file("Other.cs", "class Other {}\n").expect("the file is written");
    fixture.open("Other.cs", "class Other {}\n").expect("the other file opens");
    fixture.settle();
    let asked_for_other = service.inheritance_calls().len();
    // Opening the first file again shows it again, which asks again for its icons after the failure.
    let shown_other = fixture.run("file.open-file", &[("path", &other.to_string_lossy())]);
    assert_eq!(shown_other, CommandOutcome::Completed);
    let sample = fixture.file("Sample.cs", SAMPLE).expect("the file can be found");
    let shown_sample = fixture.run("file.open-file", &[("path", &sample.to_string_lossy())]);
    assert_eq!(shown_sample, CommandOutcome::Completed);
    fixture.settle();
    assert!(service.inheritance_calls().len() > asked_for_other, "showing the document again asks again");
    let last = service.inheritance_calls().len() - 1;
    service.answer_inheritance(last);
    fixture.settle();
    assert_eq!(margin_lines(&fixture), [3]);
}

/// Covers INHERIT-030: scrolling asks only for text not yet asked about, keeps icons for text already answered, and cancels a request for text that scrolls out
/// of need.
#[test]
fn scroll_should_ask_for_uncovered_text_and_cancel_a_request_no_longer_needed() {
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    let text = numbered_lines(200);
    let target_file = fixture.file("Base.cs", "class BaseArtist {}\n").expect("the file is written");
    let target_of = || target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, Some(place(&target_file, 0, 6)));
    service.inherit(vec![
        item(2, "Top", CompletionItemKind::Class, None, vec![target_of()]),
        item(190, "Low", CompletionItemKind::Class, None, vec![target_of()]),
    ]);
    fixture.classify_csharp_semantically_with(&service);
    service.hold_inheritance();
    fixture.open("Long.cs", &text).expect("the file opens");
    fixture.settle();
    assert_eq!(service.inheritance_calls().len(), 1);
    let (_, first_snapshot, first_range, _) = service.inheritance_calls()[0].clone();
    assert_eq!(first_range.start, ByteOffset::new(0));
    assert!(first_range.end < first_snapshot.length(), "only the view and a screenful below are asked for");
    service.answer_inheritance(0);
    fixture.settle();
    assert_eq!(margin_lines(&fixture), [3]);
    let _window = fixture.open_window();
    // A window shows more rows than the headless default, so the screenful below may grow once when it is drawn.
    let after_window = service.inheritance_calls().len();
    if after_window > 1 {
        service.answer_inheritance(after_window - 1);
        fixture.settle();
    }
    let covered = service.inheritance_calls()[after_window - 1].2.end;
    let baseline = service.inheritance_calls().len();

    // Scrolling to the end asks for the new text, which the covered range does not cover.
    fixture.run("editor.caret-document-end", &[]);
    fixture.settle();
    assert_eq!(service.inheritance_calls().len(), baseline + 1);
    let (_, _, second_range, _) = service.inheritance_calls()[baseline].clone();
    assert!(second_range.start >= covered, "only the text not asked about yet is asked for: {second_range:?} after {covered:?}");
    assert!(margin_lines(&fixture).is_empty(), "nothing is shown for the lines out of view");

    // Scrolling back before the answer cancels the request for text that is no longer needed, and asks nothing new for text already covered.
    fixture.run("editor.caret-document-start", &[]);
    fixture.settle();
    assert!(service.is_inheritance_cancelled(baseline), "the request for the far text is cancelled");
    assert_eq!(service.inheritance_calls().len(), baseline + 1);
    assert_eq!(margin_lines(&fixture), [3], "the icon already known is shown again");

    // Going back asks again, and the answer shows the icon there.
    fixture.run("editor.caret-document-end", &[]);
    fixture.settle();
    assert_eq!(service.inheritance_calls().len(), baseline + 2);
    service.answer_inheritance(baseline + 1);
    fixture.settle();
    let shown = inheritance_margin(&fixture);
    let lines = margin_lines(&fixture);
    assert!(lines.contains(&191), "{shown}");
}

/// Covers INHERIT-042: the open command refuses a line without an icon and arguments that are missing or wrong, and the choose command refuses a place
/// without a path or a number at least one.
#[test]
fn commands_should_refuse_missing_icons_and_bad_arguments() {
    let (fixture, _, _) = editor_with(vec![item(
        2,
        "Artist",
        CompletionItemKind::Class,
        None,
        vec![target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, None)],
    )])
    .expect("the editor opens");

    let failed = |outcome: CommandOutcome| match outcome {
        CommandOutcome::Failed { message } => message,
        other @ (CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => panic!("expected a failure, got {other:?}"),
    };
    let message = failed(fixture.run("editor.open-inheritance-menu", &[("line", "1")]));
    assert!(message.contains("No inheritance icon") && message.contains("line 1"), "{message}");
    assert!(failed(fixture.run("editor.open-inheritance-menu", &[])).contains("line"));
    assert!(failed(fixture.run("editor.open-inheritance-menu", &[("line", "0")])).contains("from 1"));
    assert!(failed(fixture.run("editor.open-inheritance-menu", &[("line", "3"), ("x", "10")])).contains("together"));
    assert!(failed(fixture.run("editor.open-inheritance-menu", &[("line", "3"), ("x", "ten"), ("y", "2")])).contains("number"));
    assert!(failed(fixture.run("editor.open-inheritance-menu", &[("path", "missing.cs"), ("line", "3")])).contains("not open"));
    assert!(failed(fixture.run("editor.choose-inheritance-target", &[("line", "1"), ("column", "1")])).contains("path"));
    assert!(failed(fixture.run("editor.choose-inheritance-target", &[("path", "a.cs"), ("line", "0"), ("column", "1")])).contains("from 1"));
    assert!(failed(fixture.run("editor.choose-inheritance-target", &[("path", "a.cs"), ("line", "1")])).contains("column"));
    assert!(failed(fixture.run("editor.choose-inheritance-target", &[("path", "a.cs"), ("line", "1"), ("column", "1")])).contains("absolute"));
    let command = fixture.command("editor.open-inheritance-menu").expect("the command is registered");
    assert_eq!(command.agent_access, rustide_commands::AgentAccess::Harmless);
    let choose = fixture.command("editor.choose-inheritance-target").expect("the command is registered");
    assert_eq!(choose.agent_access, rustide_commands::AgentAccess::Harmless);
    let enabled = fixture.context.read(|app| CommandDispatcher::is_enabled(app, command.id));
    assert!(enabled, "the open command is enabled while a text editor is active");

    // With an icon the command opens the list without a window, and the state shows its rows.
    let opened = fixture.run("editor.open-inheritance-menu", &[("line", "3")]);
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!(
        menu_state(&fixture),
        json!({
            "line": 3,
            "rows": [
                { "kind": "heading", "text": "Base types", "icon": "inheritance-class-up", "isEnabled": false },
                { "kind": "target", "text": "BaseArtist", "icon": "completion-class", "isEnabled": false },
            ],
        })
    );

    // Editing the text closes the list.
    fixture.run("editor.insert-text", &[("text", " ")]);
    assert_eq!(menu_state(&fixture), Value::Null);
}

/// Covers INHERIT-005, INHERIT-012 and INHERIT-015: several declarations on a line share one icon, their list names each with its symbol icon, and global
/// imports have their own headings without member rows.
#[test]
fn several_declarations_and_global_imports_should_have_their_rows_and_one_icon_per_line() {
    let (fixture, _, _) = editor_with(vec![
        item(
            0,
            "Global using directives",
            CompletionItemKind::Namespace,
            Some("Global using directives"),
            vec![target(InheritanceRelationship::InheritedImport, "System.IO", CompletionItemKind::Namespace, None)],
        ),
        item(
            0,
            "Global usings in Shared.cs",
            CompletionItemKind::Namespace,
            Some("Global usings in Shared.cs"),
            vec![target(InheritanceRelationship::InheritedImport, "System.Text", CompletionItemKind::Class, Some(place(Path::new("C:/Code/Shared.cs"), 0, 0)))],
        ),
        item(
            2,
            "Alpha",
            CompletionItemKind::Class,
            None,
            vec![target(InheritanceRelationship::ImplementedInterface, "IThing", CompletionItemKind::Interface, None)],
        ),
        item(2, "Beta", CompletionItemKind::Interface, None, vec![target(InheritanceRelationship::ImplementingType, "Gamma", CompletionItemKind::Class, None)]),
    ])
    .expect("the editor opens");
    let margin = inheritance_margin(&fixture);
    let line_of = |number: u64| {
        let Some(icons) = margin.as_array() else { return Value::Null };
        icons.iter().find(|icon| icon.get("line") == Some(&json!(number))).cloned().unwrap_or(Value::Null)
    };
    assert_eq!(line_of(1).get("icon"), Some(&json!("inheritance-global-imports")));
    assert_eq!(line_of(1).get("name"), Some(&json!("Global imports")));
    assert_eq!(line_of(3).get("icon"), Some(&json!("inheritance-interface-both")));
    assert_eq!(line_of(3).get("name"), Some(&json!("Alpha, Beta")));
    let Some(groups) = line_of(3).get("groups").and_then(Value::as_array).cloned() else {
        panic!("the icon of line 3 has groups");
    };
    let titles: Vec<&str> = groups.iter().filter_map(|group| group.get("title")?.as_str()).collect();
    assert_eq!(titles, ["Implemented interfaces", "Implementing types"]);

    fixture.run("editor.open-inheritance-menu", &[("line", "1")]);
    let expected: Vec<(String, String, Option<String>, bool)> = vec![
        ("heading".into(), "Global using directives".into(), Some("inheritance-global-imports".into()), false),
        ("target".into(), "System.IO".into(), Some("completion-namespace".into()), false),
        ("heading".into(), "Global usings in Shared.cs".into(), Some("inheritance-global-imports".into()), false),
        ("target".into(), "System.Text".into(), Some("completion-class".into()), true),
    ];
    assert_eq!(menu_rows(&fixture), expected);

    fixture.run("editor.open-inheritance-menu", &[("line", "3")]);
    let expected_rows: Vec<(String, String, Option<String>, bool)> = vec![
        ("member".into(), "Alpha".into(), Some("completion-class".into()), false),
        ("heading".into(), "Implemented interfaces".into(), Some("inheritance-interface-up".into()), false),
        ("target".into(), "IThing".into(), Some("completion-interface".into()), false),
        ("member".into(), "Beta".into(), Some("completion-interface".into()), false),
        ("heading".into(), "Implementing types".into(), Some("inheritance-interface-down".into()), false),
        ("target".into(), "Gamma".into(), Some("completion-class".into()), false),
    ];
    assert_eq!(menu_rows(&fixture), expected_rows);
    fixture.run("editor.open-inheritance-menu", &[("line", "3")]);
    assert_ne!(menu_state(&fixture), Value::Null);
}

/// Covers INHERIT-006: a declaration hidden in a collapsed region has no icon, while the header of the region keeps its own.
#[test]
fn collapse_when_declarations_are_hidden_should_hide_their_icons() {
    let (fixture, _, _) = editor_with(vec![
        item(2, "Artist", CompletionItemKind::Class, None, vec![target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, None)]),
        item(
            4,
            "Artist.Draw",
            CompletionItemKind::Method,
            None,
            vec![target(InheritanceRelationship::OverriddenMember, "BaseArtist.Draw", CompletionItemKind::Method, None)],
        ),
    ])
    .expect("the editor opens");
    assert_eq!(margin_lines(&fixture), [3, 5]);
    let collapsed = fixture.run("edit.toggle-all-outlining", &[]);
    assert_eq!(collapsed, CommandOutcome::Completed);
    assert_eq!(margin_lines(&fixture), [3], "the hidden method has no icon");
    let failed = fixture.run("editor.open-inheritance-menu", &[("line", "5")]);
    assert!(matches!(failed, CommandOutcome::Failed { .. }), "the hidden line has no icon to click: {failed:?}");
    let expanded = fixture.run("edit.toggle-all-outlining", &[]);
    assert_eq!(expanded, CommandOutcome::Completed);
    assert_eq!(margin_lines(&fixture), [3, 5], "expanding shows the icon again without asking anything");
}

/// Covers INHERIT-031 and AGENTS.md rule 40: items with impossible lines, no targets or from outside the asked range are dropped; nothing panics.
#[test]
fn hostile_items_should_be_dropped_or_kept_safely() {
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    let text = numbered_lines(200);
    service.inherit(vec![
        item(9999, "Beyond", CompletionItemKind::Class, None, vec![target(InheritanceRelationship::BaseType, "Base", CompletionItemKind::Class, None)]),
        item(2, "Empty", CompletionItemKind::Class, None, vec![]),
        item(4, "Fine", CompletionItemKind::Class, None, vec![target(InheritanceRelationship::BaseType, "Base", CompletionItemKind::Class, None)]),
    ]);
    fixture.classify_csharp_semantically_with(&service);
    service.hold_inheritance();
    fixture.open("Long.cs", &text).expect("the file opens");
    fixture.settle();
    service.answer_inheritance_with(
        0,
        Ok(vec![
            item(2, "Empty", CompletionItemKind::Class, None, vec![]),
            item(9999, "Beyond", CompletionItemKind::Class, None, vec![target(InheritanceRelationship::BaseType, "Base", CompletionItemKind::Class, None)]),
            item(2, "Fine", CompletionItemKind::Class, None, vec![target(InheritanceRelationship::BaseType, "Base", CompletionItemKind::Class, None)]),
            item(190, "Outside", CompletionItemKind::Class, None, vec![target(InheritanceRelationship::BaseType, "Base", CompletionItemKind::Class, None)]),
        ]),
    );
    fixture.settle();
    assert_eq!(margin_lines(&fixture), [3], "only the item with a line in view and a target is kept");
    let state = inheritance_margin(&fixture);
    assert_eq!(state[0]["name"], "Fine");
}

/// Returns the surface of the main window with `Sample.cs` open and the items that `build` creates for it from the fixture's files.
fn shell_with(build: impl FnOnce(&EditorFixture) -> Result<Vec<InheritanceMarginItem>, String>) -> Result<(SurfaceShell, Arc<FakeLanguageService>), String> {
    let mut shell = SurfaceShell::new("Start.txt", "nothing\n")?;
    let service = Arc::new(FakeLanguageService::default());
    let items = build(&shell.fixture)?;
    service.inherit(items);
    shell.fixture.classify_csharp_semantically_with(&service);
    shell.fixture.open("Sample.cs", SAMPLE)?;
    shell.surface = surface_of(&shell.fixture)?;
    shell.draw();
    Ok((shell, service))
}

/// Clicks at `position` in `shell`, drawing until what the click caused has been drawn.
fn click_at(shell: &mut SurfaceShell, position: Point<Pixels>) {
    shell.window.simulate_click(position, Modifiers::none());
    shell.draw();
    shell.draw();
}

/// Returns the bounds of the element with `selector`, which must be drawn.
#[expect(clippy::expect_used, reason = "the test has drawn the element it asks for")]
fn bounds(shell: &mut SurfaceShell, selector: &'static str) -> gpui::Bounds<Pixels> {
    shell.window.debug_bounds(selector).expect("the element is drawn")
}

/// Returns the color of the list's fill, for finding the hover box and the list when painted.
fn menu_fill(colors: &ThemeColors) -> ThemeColor {
    colors.menu_fill
}

/// Returns the name, kind, icon and enabled state of each row in the open list's state.
fn menu_rows(fixture: &EditorFixture) -> Vec<(String, String, Option<String>, bool)> {
    let state = menu_state(fixture);
    let Some(rows) = state.get("rows").and_then(Value::as_array) else { return Vec::new() };
    rows.iter()
        .map(|row| {
            (
                row.get("kind").and_then(Value::as_str).unwrap_or_default().to_owned(),
                row.get("text").and_then(Value::as_str).unwrap_or_default().to_owned(),
                row.get("icon").and_then(Value::as_str).map(str::to_owned),
                row.get("isEnabled").and_then(Value::as_bool).unwrap_or_default(),
            )
        })
        .collect()
}

/// Covers INHERIT-002, INHERIT-006, INHERIT-007, INHERIT-010, INHERIT-011, INHERIT-012, INHERIT-013 and INHERIT-042: the icon is drawn in the margin, resting
/// on it shows a tooltip, a click opens the list at the pointer, and choosing a target opens its file at the declaration's name.
#[test]
#[expect(clippy::too_many_lines, reason = "the test follows one icon from its drawing and hover through the list to the chosen target in order")]
fn icon_click_should_open_the_list_and_choosing_a_target_go_to_its_declaration() {
    let other_text = "// head\n\ninterface IArtist { }\n";
    let mut other = PathBuf::new();
    let (mut shell, _) = shell_with(|fixture| {
        other = fixture.file("Other.cs", other_text)?;
        Ok(vec![item(
            2,
            "Artist",
            CompletionItemKind::Class,
            None,
            vec![
                target(InheritanceRelationship::ImplementedInterface, "IArtist", CompletionItemKind::Interface, Some(place(&other, 2, 10))),
                target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, None),
            ],
        )])
    })
    .expect("the shell and document open");

    // The icon is drawn for the third line, 18 by 18 logical pixels.
    let icon = bounds(&mut shell, "editor-inheritance-icon-3");
    assert_eq!(icon.size.width, icon.size.height);
    assert!(icon.size.width >= px(16.0), "the image fits inside the icon's box: {icon:?}");
    assert!(shell.window.debug_bounds("editor-inheritance-icon-2").is_none());

    // Resting on the icon shows a tooltip in our own words.
    shell.window.simulate_mouse_move(icon.center(), None, Modifiers::none());
    shell.draw();
    let scale = shell.window.update(|window, _| window.scale_factor());
    let hovered = shell.painted(menu_fill);
    let side = Theme::dark().metrics.editor_inheritance_margin.get() * scale;
    assert!(
        hovered.iter().any(|quad| (quad.bounds.size.width.as_f32() - side).abs() < 1.0 && (quad.bounds.size.height.as_f32() - side).abs() < 1.0),
        "an 18 px box is painted under the pointer: {hovered:?}"
    );
    shell.window.executor().advance_clock(Duration::from_secs(1));
    shell.window.run_until_parked();
    assert!(shell.window.debug_bounds("tooltip").is_some(), "a tooltip shows over the icon at {icon:?}");

    // Clicking it opens the list at the pointer.
    let pointer = icon.center();
    click_at(&mut shell, pointer);
    assert_eq!(
        menu_rows(&shell.fixture),
        [
            ("heading".to_owned(), "Implemented interfaces".to_owned(), Some("inheritance-interface-up".to_owned()), false),
            ("target".to_owned(), "IArtist".to_owned(), Some("completion-interface".to_owned()), true),
            ("heading".to_owned(), "Base types".to_owned(), Some("inheritance-class-up".to_owned()), false),
            ("target".to_owned(), "BaseArtist".to_owned(), Some("completion-class".to_owned()), false),
        ]
    );
    assert_eq!(menu_state(&shell.fixture).get("line"), Some(&json!(3)));
    let panel = bounds(&mut shell, "inheritance-menu");
    assert!((panel.left() - pointer.x).as_f32().abs() < 1.5, "the list starts at the pointer: {panel:?} vs {pointer:?}");
    assert!((panel.top() - pointer.y).as_f32().abs() < 1.5, "the list starts at the pointer: {panel:?} vs {pointer:?}");
    let max_height = Theme::dark().metrics.inheritance_menu_max_height.get();
    assert!(f32::from(panel.size.height) <= max_height, "the list is at most {max_height} px tall: {panel:?}");
    let heading = bounds(&mut shell, "inheritance-menu-row-0");
    let target = bounds(&mut shell, "inheritance-menu-row-1");
    assert!(heading.top() >= panel.top() && heading.bottom() <= panel.bottom(), "the heading is in the panel: {heading:?} in {panel:?}");
    assert!(target.top() >= heading.bottom() - px(1.0), "the target is under its heading: {target:?} vs {heading:?}");
    let disabled = bounds(&mut shell, "inheritance-menu-row-3");
    assert!(f32::from(disabled.size.height) > 0.0);
    let active_before = shell.fixture.active_path();
    click_at(&mut shell, disabled.center());
    assert_ne!(menu_state(&shell.fixture), Value::Null, "a dimmed target cannot be chosen");
    assert_eq!(shell.fixture.active_path(), active_before, "choosing a dimmed target goes nowhere");

    // Choosing the enabled target closes the list and opens the other file at IArtist's declaration.
    click_at(&mut shell, target.center());
    assert_eq!(menu_state(&shell.fixture), Value::Null, "the list closed");
    assert_eq!(shell.fixture.active_path(), Some(other.to_string_lossy().into_owned()));
    assert_eq!(shell.fixture.status(), "ready");
    let offset = other_text.find("IArtist").unwrap_or_default();
    assert_eq!(shell.fixture.selection(), (offset as u64, offset as u64), "the caret is at the declaration's name");
    assert!(shell.window.debug_bounds("inheritance-menu").is_none(), "the list is not drawn any more");
}

/// Covers INHERIT-008, INHERIT-010 and INHERIT-042: combining moves the icons into the indicator margin without losing them, zooming scales their box, and
/// turning the margin off removes the icons.
#[test]
fn icons_should_move_when_combined_scale_when_zoomed_and_disappear_when_off() {
    let (mut shell, _) = shell_with(|fixture| {
        let base = fixture.file("Base.cs", "class BaseArtist {}\n")?;
        Ok(vec![item(
            2,
            "Artist",
            CompletionItemKind::Class,
            None,
            vec![target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, Some(place(&base, 0, 6)))],
        )])
    })
    .expect("the shell and document open");
    let separate = bounds(&mut shell, "editor-inheritance-icon-3");
    shell.fixture.choose_setting(COMBINE_MARGIN, json!(true));
    shell.draw();
    let combined = bounds(&mut shell, "editor-inheritance-icon-3");
    assert!(combined.left() < separate.left(), "combined icon moves left into the indicator margin: {combined:?} vs {separate:?}");
    assert!(f32::from((combined.center().x - separate.center().x).abs()) > 0.0);
    assert!(f32::from(combined.size.width - separate.size.width).abs() < 0.01, "same size");
    click_at(&mut shell, combined.center());
    assert_ne!(menu_state(&shell.fixture), Value::Null, "the combined icon opens the list too");
    shell.run("editor.zoom-200", &[]);
    let zoomed = bounds(&mut shell, "editor-inheritance-icon-3");
    assert!(zoomed.size.width > combined.size.width, "the icon's box scales with the zoom: {zoomed:?} vs {combined:?}");
    shell.fixture.choose_setting(COMBINE_MARGIN, json!(false));
    shell.fixture.choose_setting(SHOW_MARGIN, json!(false));
    shell.draw();
    assert!(shell.window.debug_bounds("editor-inheritance-icon-3").is_none());
    assert_eq!(inheritance_margin(&shell.fixture), json!([]));
}

/// Covers INHERIT-013, INHERIT-014 and INHERIT-015: the keys move the highlight over the choosable rows only, skip dimmed rows, close on Esc, and Enter chooses
/// the highlighted target.
#[test]
fn menu_keys_should_move_over_enabled_rows_close_on_escape_and_choose_on_enter() {
    let mut gamma = PathBuf::new();
    let (mut shell, _) = shell_with(|fixture| {
        let alpha = fixture.file("Alpha.cs", "interface IAlpha { }\n")?;
        gamma = fixture.file("Gamma.cs", "// gamma\n\nclass BaseGamma { }\n")?;
        Ok(vec![item(
            2,
            "Artist",
            CompletionItemKind::Class,
            None,
            vec![
                target(InheritanceRelationship::ImplementedInterface, "IAlpha", CompletionItemKind::Interface, Some(place(&alpha, 0, 10))),
                target(InheritanceRelationship::ImplementedInterface, "IBeta", CompletionItemKind::Interface, None),
                target(InheritanceRelationship::BaseType, "BaseGamma", CompletionItemKind::Class, Some(place(&gamma, 2, 6))),
            ],
        )])
    })
    .expect("the shell and document open");
    let icon = bounds(&mut shell, "editor-inheritance-icon-3");

    // Down skips the disabled IBeta, and Enter goes to BaseGamma.
    click_at(&mut shell, icon.center());
    shell.window.simulate_keystrokes("escape");
    shell.draw();
    assert_eq!(menu_state(&shell.fixture), Value::Null, "Esc closes the list");

    click_at(&mut shell, icon.center());
    shell.window.simulate_keystrokes("down");
    shell.draw();
    shell.window.simulate_keystrokes("down");
    shell.draw();
    shell.window.simulate_keystrokes("enter");
    shell.draw();
    shell.draw();
    assert_eq!(menu_state(&shell.fixture), Value::Null, "Enter closes the list");
    assert_eq!(shell.fixture.active_path(), Some(gamma.to_string_lossy().into_owned()));
    let offset = "// gamma\n\nclass BaseGamma".len() - "BaseGamma".len();
    assert_eq!(shell.fixture.selection(), (offset as u64, offset as u64));
}

/// Covers INHERIT-010 and INHERIT-014: the list shows the scroll bar with its thumb when its rows are taller than it, scrolls with the wheel and the keys,
/// and Home and End move to the first and last choosable target.
#[test]
fn menu_when_many_targets_should_scroll_with_the_wheel_and_keys() {
    let mut targets_file = PathBuf::new();
    let (mut shell, _) = shell_with(|fixture| {
        let lines = numbered_lines(60);
        targets_file = fixture.file("Targets.cs", &lines)?;
        let targets = (0..60)
            .map(|number| {
                target(
                    InheritanceRelationship::ImplementedInterface,
                    &format!("ITarget{number:02}"),
                    CompletionItemKind::Interface,
                    Some(place(&targets_file, number, 0)),
                )
            })
            .collect();
        Ok(vec![item(2, "Artist", CompletionItemKind::Class, None, targets)])
    })
    .expect("the shell and document open");
    let icon = bounds(&mut shell, "editor-inheritance-icon-3");
    click_at(&mut shell, icon.center());
    assert_eq!(menu_rows(&shell.fixture).len(), 61);
    let panel = bounds(&mut shell, "inheritance-menu");
    let max_height = Theme::dark().metrics.inheritance_menu_max_height.get();
    assert!(f32::from(panel.size.height) <= max_height, "the list is at most {max_height} px tall: {panel:?}");
    assert!(shell.window.debug_bounds("inheritance-menu-scroll-thumb").is_some(), "the scroll bar is drawn");
    assert!(bounds(&mut shell, "inheritance-menu-row-0").top() >= panel.top());
    assert!(shell.window.debug_bounds("inheritance-menu-row-60").is_none(), "rows below the view are not drawn");

    // The wheel scrolls by rows.
    shell.window.simulate_event(ScrollEvent { position: panel.center(), delta: ScrollDelta::Lines(point(0.0, -3.0)), ..ScrollEvent::default() });
    shell.draw();
    assert!(shell.window.debug_bounds("inheritance-menu-row-0").is_none(), "the first row scrolled out");
    assert!(shell.window.debug_bounds("inheritance-menu-row-3").is_some(), "the fourth row is at the top");
    shell.window.simulate_event(ScrollEvent { position: panel.center(), delta: ScrollDelta::Lines(point(0.0, 3.0)), ..ScrollEvent::default() });
    shell.draw();
    assert!(shell.window.debug_bounds("inheritance-menu-row-0").is_some(), "the first row came back");

    // End brings the last target into view, and Enter chooses it.
    shell.window.simulate_keystrokes("end");
    shell.draw();
    let last = bounds(&mut shell, "inheritance-menu-row-60");
    assert!(last.bottom() <= panel.bottom() + px(1.0), "the last row is in view: {last:?} in {panel:?}");
    shell.window.simulate_keystrokes("home");
    shell.draw();
    assert!(shell.window.debug_bounds("inheritance-menu-row-1").is_some(), "Home brings the first target row back");
    shell.window.simulate_keystrokes("pagedown");
    shell.draw();
    shell.window.simulate_keystrokes("pagedown");
    shell.draw();
    shell.window.simulate_keystrokes("enter");
    shell.draw();
    shell.draw();
    assert_eq!(menu_state(&shell.fixture), Value::Null);
    assert_eq!(shell.fixture.active_path(), Some(targets_file.to_string_lossy().into_owned()));
    let state = shell.fixture.state();
    let caret_line = state.pointer("/caret/line").and_then(Value::as_u64).unwrap_or_default();
    assert!(caret_line > 1, "the chosen target is not the first: line {caret_line}");
}

/// Covers INHERIT-014: a press outside the list closes it without moving the caret or changing the text.
#[test]
fn press_outside_the_menu_should_close_it_without_moving_the_caret() {
    let (mut shell, _) = shell_with(|fixture| {
        let base = fixture.file("Base.cs", "class BaseArtist {}\n")?;
        Ok(vec![item(
            2,
            "Artist",
            CompletionItemKind::Class,
            None,
            vec![target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, Some(place(&base, 0, 6)))],
        )])
    })
    .expect("the shell and document open");
    shell.run("editor.set-selection", &[("anchor", "5"), ("head", "5")]);
    let before = (shell.fixture.selection(), shell.fixture.text());
    let icon = bounds(&mut shell, "editor-inheritance-icon-3");
    click_at(&mut shell, icon.center());
    assert_ne!(menu_state(&shell.fixture), Value::Null);

    click_at(&mut shell, point(px(2.0), px(2.0)));
    assert_eq!(menu_state(&shell.fixture), Value::Null, "a press outside closes the list");
    assert_eq!((shell.fixture.selection(), shell.fixture.text()), before, "nothing moved or changed");
}

/// Covers INHERIT-010, INHERIT-014 and INHERIT-042: without a pointer the list opens below the icon at its left edge, and opening it again replaces what it
/// shows without another list piling up.
#[test]
fn command_without_pointer_should_open_below_the_icon_and_reopening_should_replace_the_list() {
    let (mut shell, _) = shell_with(|fixture| {
        let base = fixture.file("Base.cs", "class BaseArtist {}\n")?;
        Ok(vec![item(
            2,
            "Artist",
            CompletionItemKind::Class,
            None,
            vec![target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, Some(place(&base, 0, 6)))],
        )])
    })
    .expect("the shell and document open");
    let icon = bounds(&mut shell, "editor-inheritance-icon-3");
    let opened = shell.fixture.run("editor.open-inheritance-menu", &[("line", "3")]);
    assert_eq!(opened, CommandOutcome::Completed);
    shell.draw();
    shell.draw();
    assert_ne!(menu_state(&shell.fixture), Value::Null);
    let panel = bounds(&mut shell, "inheritance-menu");
    assert!(panel.left().as_f32() - icon.left().as_f32() < 1.5, "the list starts at the icon's left edge: {panel:?} vs {icon:?}");
    assert!(panel.top() >= icon.bottom() - px(1.5), "the list opens below the icon: {panel:?} vs {icon:?}");
    assert!(shell.window.debug_bounds("inheritance-menu-row-0").is_some());

    // Opening it again while it is open replaces its rows in place.
    let reopened = shell.fixture.run("editor.open-inheritance-menu", &[("line", "3")]);
    assert_eq!(reopened, CommandOutcome::Completed);
    shell.draw();
    shell.draw();
    assert_eq!(menu_rows(&shell.fixture).len(), 2);
    let replaced = bounds(&mut shell, "inheritance-menu");
    assert!((f32::from(replaced.size.width) - f32::from(panel.size.width)).abs() < 0.01);
    assert!(shell.window.debug_bounds("inheritance-menu-row-0").is_some());
}

/// Covers INHERIT-043: a list that an agent opens leaves the keyboard to the person who types, and one that a person opens takes it.
#[test]
fn command_when_an_agent_opens_the_list_should_leave_the_keyboard_in_the_text() {
    let agent = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));
    for (origin, expected) in [(agent, format!("x{SAMPLE}")), (CommandOrigin::User, SAMPLE.to_owned())] {
        // Arrange
        let mut folder = PathBuf::new();
        let (mut shell, _) = shell_with(|fixture| {
            let base = fixture.file("Base.cs", "class BaseArtist {}\n")?;
            folder = base.with_file_name("");
            let targets = vec![target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, Some(place(&base, 0, 6)))];
            Ok(vec![item(2, "Artist", CompletionItemKind::Class, None, targets)])
        })
        .expect("the shell and document open");
        shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
        shell.fixture.context.update(|app| AgentFolders::give(app, AgentConnectionId::new(1), vec![FolderPlace::new(&folder).follow()]));

        // Act
        let named = CommandArguments::default().with("line", "3");
        let open = |app: &mut App| CommandDispatcher::run(CommandId::new("editor.open-inheritance-menu"), &named, app);
        shell.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, open));
        shell.draw();
        let is_open = menu_state(&shell.fixture) != Value::Null;
        shell.window.simulate_keystrokes("x");
        shell.draw();

        // Assert
        assert!(is_open, "{origin:?}");
        assert_eq!(shell.fixture.text(), expected, "{origin:?}");
    }
}

/// Covers INHERIT-009: beside the file in a comparison there are its icons, in every mode that shows it, and a click opens the list there, also while the file
/// has a tab of its own. The earlier text has none.
#[test]
fn comparison_with_the_file_when_its_icon_is_clicked_should_open_the_list_beside_the_right_text() {
    for (mode, has_tab) in [("sideBySide", false), ("inline", false), ("rightOnly", false), ("sideBySide", true)] {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let service = Arc::new(FakeLanguageService::default());
        service.inherit(vec![item(
            2,
            "Artist",
            CompletionItemKind::Class,
            None,
            vec![target(InheritanceRelationship::BaseType, "BaseArtist", CompletionItemKind::Class, None)],
        )]);
        fixture.classify_csharp_semantically_with(&service);
        if has_tab {
            fixture.open("Sample.cs", SAMPLE).expect("the file opens");
            fixture.settle();
        }
        let mut window = fixture.open_window();
        let (_, comparison) = compare(&fixture, &SAMPLE.replace("override ", ""), SAMPLE).expect("the comparison opens");
        fixture.run("comparison.set-view-mode", &[("mode", mode)]);
        fixture.settle();
        window.run_until_parked();

        // Act
        let icon = window.debug_bounds("editor-inheritance-icon-3").expect("the icon is drawn");
        window.simulate_click(icon.center(), Modifiers::default());
        window.run_until_parked();

        // Assert
        let states = fixture.context.read(|app| [ComparedSide::Left, ComparedSide::Right].map(|side| comparison.read(app).editor(side).read(app).state(app)));
        let [left, right] = states.each_ref().map(|state| (state["inheritanceMargin"].clone(), state["inheritanceMarginMenu"].is_null()));
        assert_eq!(left, (json!([]), true), "mode: {mode}, has a tab: {has_tab}");
        assert!(!right.1, "the list is open beside the right text, mode: {mode}, has a tab: {has_tab}");
        let text = window.debug_bounds("comparison-text-right").expect("the right text is drawn");
        assert!(text.contains(&icon.center()), "mode: {mode}, has a tab: {has_tab}");
    }
}
