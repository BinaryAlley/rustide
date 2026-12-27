//! Integration tests for [`ComparisonOfVersions`], which a tab of another feature holds (COMPARE-073, COMPARE-101, COMPARE-105).

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{AnyView, App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement as _, Render, SharedString, Task, Window, div};
use rustide_commands::{CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::fixtures::FakeStructureProvider;
use rustide_editor_view::{
    ComparedFileList, ComparedVersion, ComparisonDocument, ComparisonOfVersions, EarlierText, LanguageSupport, SameVersionCheck, StepDirection, StepUnderWay,
    VersionReading, VersionWithoutText, register_language,
};
use rustide_language::{LanguageService, ReferenceCount, fixtures::FakeLanguageService};
use rustide_text::{ComparedSide, TextEncoding};
use rustide_user_interface::{CommandDispatcher, DocumentEntry, DocumentView, StateRegistry, StatusMessage, active_document, register_indicator_margin};
use rustide_workspace::TextFile;
use serde_json::{Value, json};

use crate::{
    comparison_document::{place, status},
    editor_fixture::EditorFixture,
    indicator_margin::{Presses, margin},
};

/// A tab that holds a comparison.
struct Holder {
    /// The comparison.
    comparison: Entity<ComparisonDocument>,
    /// What the document well keeps the tab as.
    path: PathBuf,
    /// The focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for Holder {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Holder {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div().child(self.comparison.clone())
    }
}

impl DocumentView for Holder {
    fn title(&self) -> SharedString {
        "Held".into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _: &App) -> Value {
        Value::Null
    }

    fn held_view(&self, _: &App) -> Option<AnyView> {
        Some(self.comparison.clone().into())
    }
}

/// Returns `text` as a version written in `encoding`.
fn text_in(text: &str, encoding: TextEncoding) -> EarlierText {
    TextFile { text: text.to_owned(), encoding, line_ending: None }.into()
}

/// Returns a version without a text, of which `is_same` says whether the other one is the same.
fn without_text(is_same: Option<bool>) -> EarlierText {
    let check = SameVersionCheck::new(move |_| is_same);
    EarlierText::NotShown(VersionWithoutText { reason: "It is a picture.".into(), size: Some(81_234), date: None, check })
}

/// Returns what reading a version from the file at `source` finds.
fn reading_of(source: PathBuf) -> EarlierText {
    match fs::read_to_string(&source) {
        Ok(text) => text_in(&text, TextEncoding::Utf8),
        Err(_) => EarlierText::Unreadable { reason: "The version is not there.".into(), reading: VersionReading::new(move || reading_of(source.clone())) },
    }
}

/// Returns the version called `version` of `Sample.cs` in the folder of `fixture`, with `text`.
fn version(fixture: &EditorFixture, name: &str, text: &str) -> Result<ComparedVersion, String> {
    let path = fixture.file("Sample.cs", "the file itself\n")?;
    Ok(ComparedVersion { path, version: name.to_owned().into(), text: text_in(text, TextEncoding::Utf8) })
}

/// Opens a tab that holds the comparison of `left` with `right`.
///
/// # Errors
///
/// Returns why there is none.
fn hold(fixture: &EditorFixture, left: &str, right: &str) -> Result<Entity<ComparisonDocument>, String> {
    hold_versions(fixture, text_in(left, TextEncoding::Utf8), text_in(right, TextEncoding::Utf8))
}

/// Opens a tab that holds the comparison of `left` with `right`, whatever these are.
///
/// # Errors
///
/// Returns why there is none.
fn hold_versions(fixture: &EditorFixture, left: EarlierText, right: EarlierText) -> Result<Entity<ComparisonDocument>, String> {
    hold_created(fixture, (left, right), ComparisonOfVersions::create)
}

/// Opens a tab that holds the comparison of both `texts` that `create` makes.
///
/// # Errors
///
/// Returns why there is none.
fn hold_created(
    fixture: &EditorFixture,
    (left, right): (EarlierText, EarlierText),
    create: impl FnOnce(ComparisonOfVersions, &mut App) -> Result<Entity<ComparisonDocument>, String>,
) -> Result<Entity<ComparisonDocument>, String> {
    let left = ComparedVersion { text: left, ..version(fixture, "a1b2c3d4", "")? };
    let right = ComparedVersion { text: right, ..version(fixture, "e5f6a7b8", "")? };
    let versions = ComparisonOfVersions { left, right };
    let comparison = fixture.context.update(|app| {
        let comparison = create(versions, app)?;
        let held = comparison.clone();
        let holder = app.new(|context| Holder { comparison: held, path: "held:1".into(), focus_handle: context.focus_handle() });
        let entry = DocumentEntry::new(&holder, app);
        fixture.documents.update(app, |well, context| well.open(entry, context));
        Ok::<_, String>(comparison)
    })?;
    fixture.wait_for_structure();
    Ok(comparison)
}

/// Covers COMPARE-073 and COMPARE-101: the state and the commands of comparisons find the one that a tab holds, with a version at both sides.
#[test]
fn create_when_a_tab_holds_the_comparison_should_be_the_active_one() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let comparison = hold(&fixture, "one\ntwo\nthree\n", "one\nchanged\nthree\nfour\n").expect("the comparison is created");

    // Assert
    let state = fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default();
    assert_eq!(state["differenceCount"], 2, "{state}");
    assert_eq!((&state["left"]["version"], &state["right"]["version"]), (&json!("a1b2c3d4"), &json!("e5f6a7b8")), "{state}");
    assert_eq!((&state["left"]["canEdit"], &state["right"]["canEdit"]), (&json!(false), &json!(false)), "{state}");
    assert_eq!(fixture.run("comparison.go-to-difference", &[("index", "1")]), CommandOutcome::Completed);
    let line = fixture.context.read(|app| comparison.read(app).editor(ComparedSide::Right).read(app).model().map(|model| model.caret_line().get()));
    assert_eq!(line, Some(3));
}

/// Covers COMPARE-073: typing changes neither version, and the file is not opened.
#[test]
fn type_text_when_versions_are_compared_should_change_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = hold(&fixture, "one\n", "two\n").expect("the comparison is created");

    // Act
    fixture.type_text("x");

    // Assert
    let texts = fixture.context.read(|app| {
        [ComparedSide::Left, ComparedSide::Right].map(|side| comparison.read(app).editor(side).read(app).model().map(|model| model.snapshot().to_text()))
    });
    assert_eq!(texts, [Some("one\n".to_owned()), Some("two\n".to_owned())]);
    let is_held = fixture.context.read(|app| active_document(app).is_some_and(|entry| entry.path() == Path::new("held:1")));
    assert!(is_held && fixture.context.read(|app| fixture.documents.read(app).documents().len()) == 1);
}

/// Returns the state of the active comparison as the user reads it.
fn state(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default()
}

/// Covers COMPARE-062 and COMPARE-073: a version without a text is told at either side and at both, and the upper line says whether the versions differ.
#[test]
fn create_when_a_version_has_no_text_should_tell_it_at_its_side() {
    let text = || text_in("one\n", TextEncoding::Utf8);
    let cases = [
        ("left", without_text(Some(false)), text(), [true, false], "The versions differ."),
        ("right", text(), without_text(Some(false)), [false, true], "The versions differ."),
        ("both, the same", without_text(Some(true)), without_text(Some(true)), [true, true], "The versions are the same."),
        ("both, not known", without_text(None), without_text(None), [true, true], "Not compared"),
        ("right, new", EarlierText::Missing, without_text(Some(true)), [false, true], "The versions differ."),
        ("left, deleted", without_text(Some(true)), EarlierText::Missing, [true, false], "The versions differ."),
    ];
    for (case, left, right, is_told, expected) in cases {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");

        // Act
        hold_versions(&fixture, left, right).expect("the comparison is created");

        // Assert
        let state = state(&fixture);
        let told = json!({ "reason": "It is a picture.", "size": 81_234, "date": null });
        let expected_sides = is_told.map(|is_one| if is_one { told.clone() } else { Value::Null });
        assert_eq!([&state["left"]["withoutText"], &state["right"]["withoutText"]], expected_sides.each_ref(), "{case}: {state}");
        assert_eq!((&state["message"], &state["differenceCount"], &state["isComputing"]), (&json!(expected), &Value::Null, &json!(false)), "{case}: {state}");
        let mut window = fixture.open_window();
        let drawn = ["comparison-without-text-left", "comparison-without-text-right"].map(|selector| window.debug_bounds(selector).is_some());
        assert_eq!(drawn, is_told, "{case}");
    }
}

/// Covers COMPARE-064 and COMPARE-073: a version that does not exist is empty at either side, and all lines of the other one are added or removed.
#[test]
fn create_when_a_version_does_not_exist_should_be_empty_there() {
    let text = || text_in("one\ntwo\n", TextEncoding::Utf8);
    for (case, left, right, counts) in [("new", EarlierText::Missing, text(), (0, 2)), ("deleted", text(), EarlierText::Missing, (2, 0))] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");

        // Act
        hold_versions(&fixture, left, right).expect("the comparison is created");

        // Assert
        let state = state(&fixture);
        assert_eq!((&state["removedLineCount"], &state["addedLineCount"]), (&json!(counts.0), &json!(counts.1)), "{case}: {state}");
        assert_eq!(state["message"], Value::Null, "{case}: {state}");
    }
}

/// Covers COMPARE-063 and COMPARE-073: "Try Again" reads each version that could not be read, at either side and at both, and compares them then.
#[test]
fn read_again_when_versions_can_be_read_now_should_compare_them() {
    for (case, is_unread) in [("left", [true, false]), ("right", [false, true]), ("both", [true, true])] {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let sources = ["Left.txt", "Right.txt"].map(|name| fixture.file(name, "").expect("the file can be written"));
        let [left_source, right_source] = &sources;
        fs::write(left_source, "one\nold\n").expect("the file can be written");
        fs::write(right_source, "one\nnew\n").expect("the file can be written");
        for (source, _) in sources.iter().zip(is_unread).filter(|(_, is_one)| *is_one) {
            fs::remove_file(source).expect("the file is there");
        }
        let comparison = hold_versions(&fixture, reading_of(left_source.clone()), reading_of(right_source.clone())).expect("the comparison is created");
        let failed = (state(&fixture), fixture.context.read(|app| comparison.read(app).counts_text(app)));
        let is_link_drawn = fixture.open_window().debug_bounds("comparison.read-again-button").is_some();
        for (source, text) in sources.iter().zip(["one\nold\n", "one\nnew\n"]) {
            fs::write(source, text).expect("the file can be written");
        }

        // Act
        let outcome = fixture.run("comparison.read-again", &[]);

        // Assert
        fixture.wait_for_structure();
        let read = state(&fixture);
        assert_eq!((&failed.0["message"], failed.1.as_ref(), is_link_drawn), (&json!("The version is not there."), "Not compared", true), "{case}");
        assert_eq!((outcome, &read["differenceCount"], &read["message"]), (CommandOutcome::Completed, &json!(1), &Value::Null), "{case}: {read}");
        assert_eq!((&read["left"]["canEdit"], &read["right"]["canEdit"]), (&json!(false), &json!(false)), "{case}: {read}");
    }
}

/// Covers COMPARE-061 and COMPARE-101: both versions are told with their encodings, and equal texts say that these differ.
#[test]
fn message_when_versions_differ_in_their_encoding_should_name_both() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    hold_versions(&fixture, text_in("one\n", TextEncoding::Utf8), text_in("one\n", TextEncoding::Utf16LittleEndian)).expect("the comparison is created");

    // Assert
    let state = state(&fixture);
    assert_eq!((&state["left"]["encoding"], &state["right"]["encoding"]), (&json!("UTF-8"), &json!("UTF-16 LE")), "{state}");
    assert_eq!(state["message"], json!("The texts are the same. Only the encoding differs: UTF-8 and UTF-16 LE."), "{state}");
}

/// Covers COMPARE-104 and COMPARE-105: no comparison is created for an agent that may not use one of the paths.
#[test]
fn create_when_a_path_is_closed_to_the_agent_should_refuse() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let versions = ComparisonOfVersions {
        left: version(&fixture, "a1b2c3d4", "one\n").expect("the file is written"),
        right: version(&fixture, "e5f6a7b8", "two\n").expect("the file is written"),
    };

    // Act
    let result = fixture.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| versions.create(agent_app)));

    // Assert
    let refusal = result.err().unwrap_or_default();
    assert!(!refusal.is_empty(), "the agent is told why");
}

/// A list with a file in some directions, which notes what it is asked to open.
struct ListOfFiles {
    /// The directions in which there is another file.
    there: Vec<StepDirection>,
    /// The directions in which a file was opened.
    opened: RefCell<Vec<StepDirection>>,
}

impl ComparedFileList for ListOfFiles {
    fn has_file(&self, direction: StepDirection, _: &App) -> bool {
        self.there.contains(&direction)
    }

    fn open_file(&self, direction: StepDirection, _: &mut App) -> Result<Option<StepUnderWay>, String> {
        self.opened.borrow_mut().push(direction);
        Ok(None)
    }
}

/// Opens a tab that holds the comparison of both `texts`, gone to in `direction` in a list with files in the directions `there`, and returns both.
///
/// # Errors
///
/// Returns why there is none.
fn hold_in_list(
    fixture: &EditorFixture,
    texts: (EarlierText, EarlierText),
    direction: StepDirection,
    there: &[StepDirection],
) -> Result<(Entity<ComparisonDocument>, Rc<ListOfFiles>), String> {
    let list = Rc::new(ListOfFiles { there: there.to_vec(), opened: RefCell::default() });
    let given: Rc<dyn ComparedFileList> = Rc::<ListOfFiles>::clone(&list);
    let comparison = hold_created(fixture, texts, move |versions, app| versions.create_in_list(given, direction, app))?;
    Ok((comparison, list))
}

/// Returns two texts whose second and last lines differ.
fn two_differences() -> (EarlierText, EarlierText) {
    (text_in("one\ntwo\nthree\nfour\n", TextEncoding::Utf8), text_in("one\nTWO\nthree\nFOUR\n", TextEncoding::Utf8))
}

/// Covers COMPARE-041: at the last difference in a direction the first press says how to go on, the second one opens the next file, and a third one no other.
#[test]
fn step_when_the_file_is_in_a_list_should_go_on_with_the_second_press() {
    let cases = [
        ("comparison.next-difference", StepDirection::Previous, StepDirection::Next, "Press F8 again for the next file."),
        ("comparison.previous-difference", StepDirection::Next, StepDirection::Previous, "Press Shift+F8 again for the previous file."),
    ];
    for (command, arrival, direction, expected) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let (_comparison, list) = hold_in_list(&fixture, two_differences(), arrival, &[direction]).expect("the comparison is created");

        // Act
        let first = (fixture.run(command, &[]), status(&fixture), list.opened.borrow().len());
        let second = (fixture.run(command, &[]), list.opened.borrow().clone());
        let third = fixture.run(command, &[]);

        // Assert
        assert_eq!(first, (CommandOutcome::Completed, expected.to_owned(), 0), "{command}");
        assert_eq!(second, (CommandOutcome::Completed, vec![direction]), "{command}");
        assert!(matches!(third, CommandOutcome::Failed { .. }) && list.opened.borrow().len() == 1, "{command}: {third:?}");
    }
}

/// Covers COMPARE-041: a file that was gone to backwards begins at its last difference, any other at its first one.
#[test]
fn create_in_list_when_the_file_was_gone_to_should_begin_at_the_end_it_was_come_from() {
    for (direction, line) in [(StepDirection::Next, 2), (StepDirection::Previous, 4)] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");

        // Act
        let (comparison, _list) = hold_in_list(&fixture, two_differences(), direction, &[]).expect("the comparison is created");

        // Assert
        assert_eq!(place(&fixture, &comparison), (ComparedSide::Right, line), "{direction:?}");
    }
}

/// Covers COMPARE-041: another movement between two presses makes the second one a first one again.
#[test]
fn step_when_the_caret_moved_since_the_first_press_should_say_it_again() {
    let movements: [&[&'static str]; 3] =
        [&["editor.caret-right"], &["editor.caret-right", "editor.caret-left"], &["comparison.previous-difference", "comparison.next-difference"]];
    for movement in movements {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let (_comparison, list) =
            hold_in_list(&fixture, two_differences(), StepDirection::Previous, &[StepDirection::Next]).expect("the comparison is created");
        fixture.run("comparison.next-difference", &[]);
        for command in movement {
            assert_eq!(fixture.run(command, &[]), CommandOutcome::Completed, "{command}");
        }

        // Act
        fixture.run("comparison.next-difference", &[]);

        // Assert
        let after_one = list.opened.borrow().len();
        fixture.run("comparison.next-difference", &[]);
        assert_eq!((after_one, list.opened.borrow().len()), (0, 1), "{movement:?}");
    }
}

/// Covers COMPARE-041: without another file that way the status bar says that there are no more, however often the key is pressed.
#[test]
fn step_when_there_is_no_other_file_should_say_that_there_are_no_more() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (comparison, list) = hold_in_list(&fixture, two_differences(), StepDirection::Previous, &[StepDirection::Previous]).expect("the comparison is created");
    let before = place(&fixture, &comparison);

    // Act
    let told = [(); 2].map(|()| (fixture.run("comparison.next-difference", &[]), status(&fixture)));

    // Assert
    let expected = (CommandOutcome::Completed, "There are no more differences.".to_owned());
    assert_eq!(told, [expected.clone(), expected]);
    assert_eq!((place(&fixture, &comparison), list.opened.borrow().len()), (before, 0));
}

/// Covers COMPARE-041: a file without differences to go to is passed with two presses, and only in the direction in which there is another file.
#[test]
fn step_when_the_file_has_no_differences_should_go_on_where_another_file_is() {
    let equal = || text_in("one\n", TextEncoding::Utf8);
    let cases = [
        ("equal texts", equal(), equal()),
        ("no text", without_text(Some(false)), without_text(Some(false))),
        ("not to be read", equal(), reading_of("nothing is here".into())),
    ];
    for (case, left, right) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let (_comparison, list) = hold_in_list(&fixture, (left, right), StepDirection::Next, &[StepDirection::Next]).expect("the comparison is created");
        let commands = ["comparison.next-difference", "comparison.previous-difference"].map(CommandId::new);

        // Act
        let enabled = fixture.context.read(|app| commands.map(|id| CommandDispatcher::is_enabled(app, id)));
        fixture.run("comparison.next-difference", &[]);
        let told = (status(&fixture), list.opened.borrow().len());
        fixture.run("comparison.next-difference", &[]);

        // Assert
        assert_eq!((enabled, told), ([true, false], ("Press F8 again for the next file.".to_owned(), 0)), "{case}");
        assert_eq!(*list.opened.borrow(), [StepDirection::Next], "{case}");
    }
}

/// Covers COMPARE-036: a version from Git at the right is no text of a project, so the language service is not asked about it, it has no reference hints, and
/// its margin takes no marks. It keeps its own text also while the file is open in a tab.
#[test]
fn create_when_the_language_knows_declarations_should_ask_nothing_about_the_versions() {
    for is_file_open in [false, true] {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let service = Arc::new(FakeLanguageService::default());
        service.count_name("Shelf", ReferenceCount { count: 1, has_more: false });
        let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(&service);
        let support = LanguageSupport {
            can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
            structure_provider: Some(Arc::new(FakeStructureProvider)),
            line_comment: None,
            classifier: None,
            language_service: Some(registered),
            indentation_provider: None,
            bracket_pairs: None,
            opening_brace_style: None,
            new_file_contents: None,
        };
        fixture
            .context
            .update(|app| {
                register_language(app, support);
                register_indicator_margin(app, margin(&Presses::default()))
            })
            .expect("nothing else has registered a margin");
        if is_file_open {
            fixture.open("Sample.cs", "class Other\n{\n}\n").expect("the file opens");
            fixture.settle();
        }
        let asked_before = service.count_calls().len();

        // Act
        let comparison = hold(&fixture, "class Shelf\n{\n}\n", "class Shelf\n{\n    void Fill();\n}\n").expect("the comparison is created");
        fixture.settle();

        // Assert
        let states = fixture.context.read(|app| [ComparedSide::Left, ComparedSide::Right].map(|side| comparison.read(app).editor(side).read(app).state(app)));
        let texts = states.each_ref().map(|state| state["text"].as_str().unwrap_or_default().to_owned());
        assert_eq!(texts, ["class Shelf\n{\n}\n", "class Shelf\n{\n    void Fill();\n}\n"], "file open: {is_file_open}");
        let has_hints = states.each_ref().map(|state| state["referenceHints"].as_array().is_some_and(|hints| !hints.is_empty()));
        assert_eq!((has_hints, service.count_calls().len()), ([false; 2], asked_before), "file open: {is_file_open}");
        let mut window = fixture.open_window();
        assert!(window.debug_bounds("comparison-text-right").is_some(), "the comparison is drawn");
        assert!(window.debug_bounds("editor-indicator-margin-1").is_none(), "file open: {is_file_open}");
    }
}

/// Covers COMPARE-012: with one editor for both, the line above names both versions, also when the file kept its name.
#[test]
fn name_above_when_both_versions_are_shown_in_one_editor_should_name_both() {
    let cases = [
        ("renamed", "Ledger.cs", "inline", "Ledger.cs (a1b2c3d4) \u{2192} Sample.cs (e5f6a7b8)"),
        ("not renamed", "Sample.cs", "inline", "Sample.cs (a1b2c3d4) \u{2192} Sample.cs (e5f6a7b8)"),
        ("renamed, side by side", "Ledger.cs", "sideBySide", "Sample.cs (e5f6a7b8)"),
        ("renamed, only the right text", "Ledger.cs", "rightOnly", "Sample.cs (e5f6a7b8)"),
    ];
    for (case, old_name, mode, expected) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let old_path = fixture.file(old_name, "the file before\n").expect("the file can be written");
        let equal = || text_in("equal\n", TextEncoding::Utf8);
        let create = |mut versions: ComparisonOfVersions, app: &mut App| {
            versions.left.path = old_path;
            versions.create(app)
        };
        let comparison = hold_created(&fixture, (equal(), equal()), create).expect("the comparison is created");

        // Act
        let outcome = fixture.run("comparison.set-view-mode", &[("mode", mode)]);

        // Assert
        let name = fixture.context.read(|app| comparison.read(app).name_above(ComparedSide::Right, app));
        assert_eq!((outcome, name.as_ref()), (CommandOutcome::Completed, expected), "case: {case}");
    }
}

/// Opens the comparison of `left` with `right` in a tab of its own, kept as `name`, with `commit` in the title.
///
/// # Errors
///
/// Returns why there is none.
fn open_kept(fixture: &EditorFixture, texts: [EarlierText; 2], name: &str, commit: Option<&str>) -> Result<Entity<ComparisonDocument>, String> {
    let [left, right] = texts;
    let left = ComparedVersion { text: left, ..version(fixture, "a1b2c3d4", "")? };
    let right = ComparedVersion { text: right, ..version(fixture, "Staged", "")? };
    let opened = fixture.context.update(|app| ComparisonOfVersions { left, right }.open_kept_as(name, commit, app))?;
    fixture.wait_for_structure();
    opened.upgrade().ok_or_else(|| "the tab was closed".to_owned())
}

/// Returns the texts that `comparison` shows.
fn texts_of(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>) -> [Option<String>; 2] {
    fixture.context.read(|app| {
        [ComparedSide::Left, ComparedSide::Right].map(|side| comparison.read(app).editor(side).read(app).model().map(|model| model.snapshot().to_text()))
    })
}

/// Covers COMPARE-013 and COMPARE-051: the comparison kept under a name is one tab, which takes later versions over. Another name has its own tab.
#[test]
fn open_kept_as_when_the_tab_is_there_should_show_the_later_versions_in_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let texts = |left: &str, right: &str| [left, right].map(|text| text_in(text, TextEncoding::Utf8));
    let first = open_kept(&fixture, texts("one\n", "two\n"), "the staged version", None).expect("the comparison opens");

    // Act
    let again = open_kept(&fixture, texts("one\n", "three\n"), "the staged version", None).expect("the comparison opens");
    let other = open_kept(&fixture, texts("one\n", "two\n"), "another version", None).expect("the comparison opens");

    // Assert
    assert_eq!(first, again);
    assert_eq!(texts_of(&fixture, &first), [Some("one\n".to_owned()), Some("three\n".to_owned())]);
    assert_ne!(first, other);
}

/// Covers COMPARE-011 and COMPARE-105: the title names the commit of the right version for a person. What the tab is kept as names neither that nor the name.
#[test]
fn open_kept_as_when_the_right_version_is_of_a_commit_should_name_it_in_the_title() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    open_kept(&fixture, ["one\n", "two\n"].map(|text| text_in(text, TextEncoding::Utf8)), "commit e5f6a7b8", Some("e5f6a7b8")).expect("the comparison opens");

    // Assert
    let drawn = fixture.context.read(|app| active_document(app).map(|entry| (entry.title(app).to_string(), entry.path().display().to_string())));
    let (title, path) = drawn.expect("a tab is active");
    assert_eq!(title, "Diff - Sample.cs (e5f6a7b8)");
    assert!(!path.contains("e5f6a7b8"), "{path}");
}

/// Covers COMPARE-051 and COMPARE-064: versions that are handed in later replace both texts and both names, also with one that does not exist.
#[test]
fn take_versions_when_one_does_not_exist_any_more_should_be_empty_there() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = open_kept(&fixture, ["one\n", "two\n"].map(|text| text_in(text, TextEncoding::Utf8)), "kept", None).expect("the comparison opens");
    let left = version(&fixture, "Does not exist", "").expect("the file can be written");
    let right = version(&fixture, "e5f6a7b8", "two\nthree\n").expect("the file can be written");
    let versions = ComparisonOfVersions { left: ComparedVersion { text: EarlierText::Missing, ..left }, right };

    // Act
    fixture.context.update(|app| comparison.update(app, |view, context| view.take_versions(versions, context)));
    fixture.wait_for_structure();

    // Assert
    let state = state(&fixture);
    assert_eq!((&state["left"]["version"], &state["right"]["version"]), (&json!("Does not exist"), &json!("e5f6a7b8")), "{state}");
    assert_eq!((&state["removedLineCount"], &state["addedLineCount"]), (&json!(0), &json!(2)), "{state}");
}

/// Covers COMPARE-041: what the status bar says after the first press goes away when the caret moves and when the other file is opened, and another message
/// stays.
#[test]
fn step_when_something_else_is_done_should_take_back_what_the_status_bar_says() {
    let cases: [(&str, &[&'static str], &str); 4] = [
        ("the first press", &[], "Press F8 again for the next file."),
        ("the caret moves", &["editor.caret-right"], StatusMessage::READY),
        ("another difference", &["comparison.previous-difference"], StatusMessage::READY),
        ("the second press", &["comparison.next-difference"], StatusMessage::READY),
    ];
    for (case, commands, expected) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let (_comparison, _list) =
            hold_in_list(&fixture, two_differences(), StepDirection::Previous, &[StepDirection::Next]).expect("the comparison is created");
        fixture.run("comparison.next-difference", &[]);

        // Act
        for command in commands {
            fixture.run(command, &[]);
        }

        // Assert
        assert_eq!(status(&fixture), expected, "case: {case}");
    }
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (_comparison, _list) = hold_in_list(&fixture, two_differences(), StepDirection::Previous, &[StepDirection::Next]).expect("the comparison is created");
    fixture.run("comparison.next-difference", &[]);
    fixture.context.update(|app| StatusMessage::set(app, "Something else."));
    fixture.run("editor.caret-right", &[]);
    assert_eq!(status(&fixture), "Something else.");
}
