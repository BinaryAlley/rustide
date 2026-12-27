//! Integration tests for [`TextWithNotes`]: a text with notes beside its lines, held by the tab of a feature (GITLINK-040, GITLINK-041, GITLINK-044).

use std::{
    cell::RefCell,
    error::Error,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use gpui::{
    AnyView, App, AppContext as _, ClipboardItem, Context, Entity, FocusHandle, Focusable, IntoElement, Modifiers, MouseButton, ParentElement as _, Render,
    SharedString, Styled as _, Task, VisualTestContext, Window, div,
};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome, MenuItem};
use rustide_editor_view::{EditorView, MarginNote, MarginNoteActions, TextWithNotes};
use rustide_platform::PathDestination;
use rustide_testkit::link_folder;
use rustide_text::TextEncoding;
use rustide_user_interface::{AgentFolders, CommandDispatcher, DocumentEntry, DocumentView, FolderPlace, OUTSIDE_REFUSAL, StatusMessage, TooltipView};
use rustide_workspace::TextFile;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{agent_operations::operation_of, comparison_document::status, editor_fixture::EditorFixture};

/// A tab that holds an editor with notes.
struct Holder {
    /// The editor.
    editor: Entity<EditorView>,
    /// What the document well keeps the tab as.
    path: PathBuf,
}

impl Focusable for Holder {
    fn focus_handle(&self, app: &App) -> FocusHandle {
        self.editor.focus_handle(app)
    }
}

impl Render for Holder {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().child(self.editor.clone())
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
        Some(self.editor.clone().into())
    }
}

/// Returns `text` as a file has it.
fn file_of(text: &str) -> TextFile {
    TextFile { text: text.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }
}

/// Opens a tab that holds an editor of `text` with a margin for notes.
///
/// # Errors
///
/// Returns why there is none.
fn hold(fixture: &EditorFixture, text: &str) -> Result<Entity<EditorView>, String> {
    Ok(hold_file(fixture, fixture.file("Sample.cs", "the file itself\n")?, None, text))
}

/// Does what [`hold`] does for the file at `path`, which was found to lead to `destination`.
fn hold_file(fixture: &EditorFixture, path: PathBuf, destination: Option<PathDestination>, text: &str) -> Entity<EditorView> {
    let editor = fixture.context.update(|app| {
        let editor = TextWithNotes { path, text: file_of(text), destination }.create(app);
        let held = editor.clone();
        let holder = app.new(|_| Holder { editor: held, path: "held:1".into() });
        let entry = DocumentEntry::new(&holder, app);
        fixture.documents.update(app, |well, context| well.open(entry, context));
        editor
    });
    fixture.wait_for_structure();
    editor
}

/// Returns the text of `editor` and the line of its caret, from 0.
fn text_and_caret(fixture: &EditorFixture, editor: &Entity<EditorView>) -> Option<(String, usize)> {
    fixture.context.read(|app| editor.read(app).model().map(|model| (model.snapshot().to_text(), model.caret_line().get())))
}

/// Covers GITLINK-041: nobody can change the text, and the status bar says what to do instead.
#[test]
fn type_text_when_the_text_has_notes_should_change_nothing_and_say_why() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\n").expect("the editor is created");

    // Act
    fixture.type_text("x");

    // Assert
    assert_eq!(text_and_caret(&fixture, &editor), Some(("one\ntwo\n".to_owned(), 0)));
    let said = status(&fixture);
    assert!(said.contains("Sample.cs") && said.contains("Open the file to edit it"), "{said}");
}

/// Covers GITLINK-041: commands that move act on the text in the active tab.
#[test]
fn go_to_line_when_the_tab_is_active_should_move_in_its_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\nthree\n").expect("the editor is created");

    // Act
    let outcome = fixture.run("edit.go-to-line", &[("line", "3")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(text_and_caret(&fixture, &editor).map(|(_, line)| line), Some(2));
}

/// Covers GITLINK-044: a feature learns which lines are in view, and hands its notes in while the editor is drawn, also in a very long text.
#[test]
fn set_margin_notes_when_the_text_is_very_long_should_draw_them_beside_the_lines_in_view() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, &"line\n".repeat(100_000)).expect("the editor is created");
    let mut window = fixture.open_window();
    assert_eq!(fixture.run("edit.go-to-line", &[("line", "50000")]), CommandOutcome::Completed);
    fixture.wait_for_structure();
    let note = |line| MarginNote {
        lines: line..line + 1,
        link: "a1b2c3d4".into(),
        text: "A name that is much longer than the margin is wide".into(),
        end: "2026-01-02".into(),
    };

    // Act
    window.update(|_, app| editor.update(app, |view, context| view.set_margin_notes((0..100_000).map(note).collect(), context)));
    window.run_until_parked();

    // Assert
    let shown = fixture.context.read(|app| editor.read(app).shown_lines());
    assert!(shown.contains(&49_999) && shown.len() < 1_000, "{shown:?}");
}

/// Covers GITLINK-041: another text takes the place of the one that is there, and the caret stays in its line.
#[test]
fn take_text_with_notes_when_the_text_has_changed_should_show_it_with_the_caret_in_its_line() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\nthree\n").expect("the editor is created");
    assert_eq!(fixture.run("edit.go-to-line", &[("line", "2")]), CommandOutcome::Completed);

    // Act
    fixture.context.update(|app| editor.update(app, |view, context| view.take_text_with_notes(file_of("one\n2\n"), context)));
    fixture.wait_for_structure();

    // Assert
    assert_eq!(text_and_caret(&fixture, &editor), Some(("one\n2\n".to_owned(), 1)));
}

/// Gives `editor` two notes, one beside the first two lines and one without a link beside the third, whose actions write down what they are asked for.
fn with_actions(fixture: &mut EditorFixture, editor: &Entity<EditorView>) -> (VisualTestContext, Rc<RefCell<Vec<String>>>) {
    let asked: Rc<RefCell<Vec<String>>> = Rc::default();
    let note = |lines, link: &'static str| MarginNote { lines, link: link.into(), text: "Ada Example".into(), end: "2026-01-02".into() };
    let (linked, told, opened) = (Rc::clone(&asked), Rc::clone(&asked), Rc::clone(&asked));
    let actions = MarginNoteActions {
        open_link: Rc::new(move |line, _| linked.borrow_mut().push(format!("link {line}"))),
        tooltip: Rc::new(move |line, app| {
            told.borrow_mut().push(format!("tooltip {line}"));
            app.new(|_| TooltipView::wrapped("the whole note")).into()
        }),
        menu: Rc::new(move |line, _| {
            opened.borrow_mut().push(format!("menu {line}"));
            vec![MenuItem::Command(CommandId::new("edit.copy"))]
        }),
    };
    let mut window = fixture.open_window();
    window.update(|_, app| {
        editor.update(app, |view, context| {
            view.set_margin_note_actions(actions);
            view.set_margin_notes([note(0..2, "a1b2c3d4"), note(2..3, "")].into(), context);
        });
    });
    window.run_until_parked();
    (window, asked)
}

/// Covers GITLINK-043: a click on the link tells the feature the first line of the note and moves no caret, and one beside it is a press in the margin.
#[test]
fn set_margin_note_actions_when_the_link_is_clicked_should_open_it() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\nthree\nfour\n").expect("the editor is created");
    assert_eq!(fixture.run("edit.go-to-line", &[("line", "4")]), CommandOutcome::Completed);
    let (mut window, asked) = with_actions(&mut fixture, &editor);
    let link = window.debug_bounds("editor-margin-link-1").expect("the link takes the pointer");
    let block = window.debug_bounds("editor-margin-note-1").expect("the note takes the pointer");

    // Act
    window.simulate_click(link.center(), Modifiers::none());
    window.run_until_parked();
    let after_the_link = (asked.borrow().clone(), text_and_caret(&fixture, &editor).map(|(_, line)| line));
    window.simulate_click(block.bottom_right() - gpui::point(gpui::px(2.0), gpui::px(2.0)), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(after_the_link, (vec!["link 0".to_owned()], Some(3)));
    assert_eq!(asked.borrow().len(), 1, "{asked:?}");
    assert!(block.size.height > link.size.height * 1.5, "the note is as high as its lines: {block:?}, {link:?}");
    assert!(window.debug_bounds("editor-margin-link-3").is_none(), "a note without a link has none");
}

/// Covers GITLINK-043: the right button beside any line of a note opens the menu that the feature has for the note.
#[test]
fn set_margin_note_actions_when_the_right_button_is_pressed_should_open_the_menu_of_the_note() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\nthree\nfour\n").expect("the editor is created");
    let (mut window, asked) = with_actions(&mut fixture, &editor);
    let block = window.debug_bounds("editor-margin-note-1").expect("the note takes the pointer");

    // Act
    window.simulate_mouse_down(block.bottom_right() - gpui::point(gpui::px(2.0), gpui::px(2.0)), MouseButton::Right, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(*asked.borrow(), ["menu 0"]);
    assert!(window.debug_bounds("menu-0-row-0").is_some() && window.debug_bounds("menu-0-row-1").is_none(), "the menu has the row of the feature");
}

/// Covers GITLINK-043: resting on a note shows the tooltip of the feature, which is asked for only then.
#[test]
fn set_margin_note_actions_when_the_pointer_rests_on_a_note_should_show_its_tooltip() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\nthree\nfour\n").expect("the editor is created");
    let (mut window, asked) = with_actions(&mut fixture, &editor);
    let block = window.debug_bounds("editor-margin-note-3").expect("the note takes the pointer");
    let before = asked.borrow().len();

    // Act
    window.simulate_mouse_move(block.center(), None, Modifiers::none());
    window.executor().advance_clock(Duration::from_secs(1));
    window.run_until_parked();

    // Assert
    assert_eq!((before, asked.borrow().first().cloned()), (0, Some("tooltip 2".to_owned())));
    assert!(window.debug_bounds("tooltip").is_some(), "the tooltip is drawn");
}

/// The agent that may use the folder of the files.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));

/// A file in a folder below that of an agent, whose text a tab shows with notes.
struct NotedInTab {
    /// The editor with the tab.
    fixture: EditorFixture,
    /// The editor in the tab.
    editor: Entity<EditorView>,
    /// The folder of the file.
    lane: PathBuf,
    /// A folder that the agent may not use.
    outside: TempDir,
}

impl NotedInTab {
    /// Opens the tab, with the whole text selected, and puts "kept" onto the clipboard.
    ///
    /// # Errors
    ///
    /// Returns what could not be made.
    fn new() -> Result<Self, Box<dyn Error>> {
        let fixture = EditorFixture::new()?;
        let folder = fixture.file("Seed.cs", "")?.with_file_name("");
        let lane = folder.join("Lane");
        fs::create_dir_all(&lane)?;
        fixture.context.update(|app| AgentFolders::give(app, AgentConnectionId::new(1), vec![FolderPlace::new(&folder).follow()]));
        let path = lane.join("Sample.cs");
        fs::write(&path, "one\ntwo\n")?;
        let destination = PathDestination::of(&path);
        let editor = hold_file(&fixture, path, Some(destination), "one\ntwo\n");
        fixture.run("edit.select-all", &[]);
        fixture.context.update(|app| app.write_to_clipboard(ClipboardItem::new_string("kept".to_owned())));
        Ok(Self { fixture, editor, lane, outside: TempDir::new()? })
    }

    /// Puts a link that leads outside in the place of the folder of the file.
    ///
    /// # Errors
    ///
    /// Returns why that failed.
    fn lead_outside(&self) -> Result<(), Box<dyn Error>> {
        fs::remove_dir_all(&self.lane)?;
        link_folder(self.outside.path(), &self.lane)?;
        Ok(())
    }

    /// Returns what is on the clipboard.
    fn clipboard(&self) -> Option<String> {
        self.fixture.context.read(App::read_from_clipboard).and_then(|item| item.text())
    }

    /// Goes to the tab of the document at path and returns its text.
    fn text_at(&self, path: &Path) -> String {
        let gone = self.fixture.context.update(|app| self.fixture.documents.update(app, |well, context| well.activate(path, context)));
        assert_eq!(gone, Ok(()), "the document is open");
        self.fixture.text()
    }

    /// Runs the command `id` for `origin`, without waiting for what it leaves for later.
    fn run(&self, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |known, &(name, value)| known.with(name, value));
        self.fixture.context.update(|app| {
            StatusMessage::set(app, "nothing yet");
            CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(CommandId::new(id), &arguments, origin_app))
        })
    }
}

/// Covers GITLINK-041 and COMPARE-105: a link leads the file outside after the tab was opened, and the agent has read nothing since. It copies nothing.
#[test]
fn run_when_a_link_closes_a_text_with_notes_unread_should_copy_nothing_for_an_agent() {
    // Arrange
    let noted = NotedInTab::new().expect("the tab opens");
    noted.lead_outside().expect("the folder can be replaced");

    // Act
    let outcome = noted.run(AGENT, "edit.copy", &[]);
    noted.fixture.wait_for_structure();

    // Assert
    assert_eq!(noted.clipboard().as_deref(), Some("kept"), "{outcome:?}");
    assert!(status(&noted.fixture).contains(OUTSIDE_REFUSAL), "{outcome:?} {}", status(&noted.fixture));
}

/// Covers GITLINK-041 and COMPARE-105: a selected text is not dropped into a file of the agent either.
#[test]
fn run_when_a_link_closes_a_text_with_notes_should_not_drop_its_text_into_another_document() {
    // Arrange
    let noted = NotedInTab::new().expect("the tab opens");
    let target = noted.fixture.open("Target.cs", "mine\n").expect("the document opens");
    noted
        .fixture
        .context
        .update(|app| noted.fixture.documents.update(app, |well, context| well.activate(Path::new("held:1"), context)))
        .expect("the tab is open");
    noted.lead_outside().expect("the folder can be replaced");
    let named = target.display().to_string();

    // Act
    let outcome = noted.run(AGENT, "editor.move-selection", &[("toPath", &named), ("offset", "0"), ("copy", "true")]);
    noted.fixture.wait_for_structure();

    // Assert
    let text = noted.text_at(&target);
    assert_eq!(text, "mine\n", "{outcome:?}");
    assert!(status(&noted.fixture).contains(OUTSIDE_REFUSAL), "{outcome:?} {}", status(&noted.fixture));
}

/// Covers GITLINK-041 and COMPARE-105: of a file that is open to it an agent copies the text once it is known where the path leads, and a person at once.
#[test]
fn run_when_a_text_with_notes_is_open_should_copy_at_once_only_for_a_person() {
    for origin in [CommandOrigin::User, AGENT] {
        // Arrange
        let noted = NotedInTab::new().expect("the tab opens");
        let is_an_agent = origin == AGENT;

        // Act
        let outcome = noted.run(origin, "edit.copy", &[]);
        let at_once = noted.clipboard();
        let running = operation_of(&noted.fixture, origin, &outcome);
        noted.fixture.wait_for_structure();

        // Assert
        let ended = operation_of(&noted.fixture, origin, &outcome);
        if is_an_agent {
            assert_eq!((&running["status"], &ended["status"], &ended["message"]), (&json!("running"), &json!("finished"), &Value::Null), "{outcome:?}");
        } else {
            assert_eq!(outcome, CommandOutcome::Completed);
        }
        assert_eq!(at_once.as_deref() == Some("kept"), is_an_agent, "{at_once:?}");
        assert_eq!(noted.clipboard().map(|text| text.replace("\r\n", "\n")).as_deref(), Some("one\ntwo\n"), "an agent: {is_an_agent}");
    }
}

/// Covers GITLINK-041: that the text cannot be changed is the answer itself, for an agent as for a person.
#[test]
fn run_when_a_command_would_change_a_text_with_notes_should_answer_an_agent_as_a_person() {
    // Arrange
    let noted = NotedInTab::new().expect("the tab opens");

    // Act
    let answers = [CommandOrigin::User, AGENT].map(|origin| noted.run(origin, "editor.insert-text", &[("text", "x")]));

    // Assert
    assert!(matches!(&answers, [CommandOutcome::Failed { message }, other] if !message.is_empty() && *other == answers[0]), "{answers:?}");
}

/// Covers COMPARE-105: the command was for the tab that was shown then, so it does nothing once that is closed.
#[test]
fn run_when_another_tab_is_shown_meanwhile_should_copy_nothing_for_an_agent() {
    // Arrange
    let noted = NotedInTab::new().expect("the tab opens");
    let outcome = noted.run(AGENT, "edit.copy", &[]);

    // Act
    noted.fixture.open("Other.cs", "other\n").expect("the other document opens");

    // Assert
    let ended = operation_of(&noted.fixture, AGENT, &outcome);
    assert_eq!((&ended["status"], &ended["message"]), (&json!("failed"), &json!(status(&noted.fixture))), "{outcome:?}");
    assert_eq!(noted.clipboard().as_deref(), Some("kept"));
    assert!(status(&noted.fixture).contains("Another tab"), "{}", status(&noted.fixture));
}

/// Covers COMPARE-105: when the file was read again and its path leads into the folders of the agent by then, it copies again.
#[test]
fn set_noted_destination_when_the_file_is_open_again_should_let_an_agent_copy() {
    // Arrange
    let noted = NotedInTab::new().expect("the tab opens");
    noted.lead_outside().expect("the folder can be replaced");
    noted.run(AGENT, "edit.copy", &[]);
    noted.fixture.wait_for_structure();
    let refused = noted.clipboard();
    fs::remove_dir(&noted.lane).or_else(|_| fs::remove_file(&noted.lane)).expect("the link can be removed");
    fs::create_dir_all(&noted.lane).expect("the folder can be made");
    let path = noted.lane.join("Sample.cs");
    fs::write(&path, "one\ntwo\n").expect("the file can be written");

    // Act
    noted.fixture.context.update(|app| noted.editor.update(app, |view, _| view.set_noted_destination(PathDestination::of(&path))));

    // Assert
    noted.run(AGENT, "edit.copy", &[]);
    noted.fixture.wait_for_structure();
    assert_eq!(refused.as_deref(), Some("kept"));
    assert_ne!(noted.clipboard().as_deref(), Some("kept"));
}
