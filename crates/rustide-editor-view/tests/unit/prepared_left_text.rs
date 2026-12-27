//! Unit tests for the step that undoes the last difference of a comparison, worked out ahead: when there is one, when it is forgotten, and that nobody sees
//! whether it was there (COMPARE-086, COMPARE-110).

use std::{cell::RefCell, fs, rc::Rc, time::Duration};

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_commands::CommandArguments;
use rustide_editor::{EditorModel, Selection};
use rustide_text::{ComparedSide, LineIndex, TextEncoding};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, DocumentEdits, DocumentEditsEvent, DocumentVisibility, DocumentWell, SolutionService, StatusMessage, register_shell_commands,
};
use rustide_workspace::{HostLaunchOptions, TextFile};
use tempfile::TempDir;

use crate::{ComparisonDocument, ComparisonWithFile, register_text_editor};

/// More lines than have to differ for the step to be worked out ahead.
const LINE_COUNT: usize = 1_500;

/// Where the caret is, and the line that a feature keeps.
const KEPT_LINE: usize = 700;

/// Longer than anything waits before it begins in the background.
const LONG: Duration = Duration::from_secs(2);

/// A comparison in a shell.
struct Compared {
    /// The application.
    context: TestAppContext,
    /// The comparison.
    comparison: Entity<ComparisonDocument>,
    /// The lines and the numbers of lines of every edit that was told, as whoever keeps places gets them.
    told: Rc<RefCell<Vec<String>>>,
    /// The folder of the file, which is there as long as this is.
    _folder: TempDir,
}

/// What is seen of the document and of the editor that shows it.
#[derive(Debug, PartialEq)]
struct Seen {
    /// The text of the document and that of the editor.
    texts: [String; 2],
    /// The lines of their carets.
    caret_lines: [usize; 2],
    /// How many differences there are.
    difference_count: Option<usize>,
    /// Whether the document has unsaved changes.
    is_modified: bool,
}

impl Compared {
    /// Opens the comparison of `left` with a file that has the text `right`, and lets the differences be found without any more time passing.
    ///
    /// # Errors
    ///
    /// Returns why there is none.
    fn open(left: &str, right: &str) -> Result<Self, String> {
        let context = TestAppContext::single();
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let file = folder.path().join("Shelf.txt");
        fs::write(&file, right).map_err(|error| error.to_string())?;
        let told = Rc::new(RefCell::new(Vec::new()));
        let documents = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(HostLaunchOptions::from_environment()));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).and_then(|()| register_text_editor(app)).map_err(|error| error.to_string())?;
            let kept = Rc::clone(&told);
            DocumentEdits::follow(
                app,
                Rc::new(move |event, _| {
                    if let DocumentEditsEvent::Edited { edit, .. } = event {
                        kept.borrow_mut().push(format!("{edit:?}"));
                    }
                }),
            );
            let earlier_text = TextFile { text: left.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into();
            let earlier_path = file.clone();
            ComparisonWithFile { earlier_path, file, earlier_version: "a1b2c3d4".into(), earlier_text, version: "Working tree".into() }.open(app)?;
            Ok::<_, String>(documents)
        })?;
        context.run_until_parked();
        let entry = context.read(|app| documents.read(app).active().cloned()).ok_or("no tab is open")?;
        let comparison = entry.view().clone().downcast().map_err(|_| "the tab is no comparison")?;
        Ok(Self { context, comparison, told, _folder: folder })
    }

    /// Lets time pass, in which what waits is done.
    fn wait(&self) {
        self.context.executor().advance_clock(LONG);
        self.context.run_until_parked();
    }

    /// Returns whether the step is there and fits.
    fn is_prepared(&self) -> bool {
        self.comparison.update(&mut self.context.clone(), |view, context| view.has_prepared_left_text(context))
    }

    /// Puts the caret at the right into the line [`KEPT_LINE`].
    fn go_to_kept_line(&self) {
        self.comparison.update(&mut self.context.clone(), |view, context| {
            for editor in [view.document().clone(), view.editor(ComparedSide::Right).clone()] {
                editor.update(context, |shown, _| {
                    let model = shown.model_mut().expect("the text is there");
                    let start = model.snapshot().line_start(LineIndex::new(KEPT_LINE)).expect("the line is there");
                    model.set_selection(Selection::new(start, start));
                });
            }
        });
    }

    /// Undoes the first difference.
    fn undo_difference(&self) -> Result<(), String> {
        let undone = self.comparison.update(&mut self.context.clone(), |view, context| {
            let first = view.comparison(context).ok_or("the texts are not compared")?;
            let version = |side| first.text(side).version().get().to_string();
            let arguments = CommandArguments::default().with("index", "0");
            let arguments = arguments.with("leftVersion", version(ComparedSide::Left)).with("rightVersion", version(ComparedSide::Right));
            let difference = view.chosen_difference(&arguments, "undone", context)?;
            view.take_left_lines(&difference, "Undo Change", context)
        });
        self.context.run_until_parked();
        undone
    }

    /// Returns what is seen now.
    fn seen(&self) -> Seen {
        self.comparison.read_with(&self.context, |view, app| {
            let models = [view.document(), view.editor(ComparedSide::Right)].map(|editor| editor.read(app).model().expect("the text is there"));
            Seen {
                texts: models.map(|model| model.snapshot().to_text()),
                caret_lines: models.map(|model| model.caret_line().get()),
                difference_count: view.comparison(app).map(|comparison| comparison.difference_count()),
                is_modified: view.document().read(app).model().is_some_and(EditorModel::is_modified),
            }
        })
    }

    /// Takes the last step of the document back, or makes it again.
    fn go_through_history(&self, is_undo: bool) {
        let document = self.comparison.read_with(&self.context, |view, _| view.document().clone());
        document.update(&mut self.context.clone(), |view, context| {
            let model = view.model_mut().expect("the text is there");
            assert_eq!(if is_undo { model.undo() } else { model.redo() }, Ok(true));
            context.notify();
        });
        self.wait();
    }
}

/// Returns `line_count` lines that end with `line_break`, of which those at `changed` have another text.
fn lines(line_count: usize, line_break: &str, changed: &[usize]) -> String {
    (0..line_count).flat_map(|line| [if changed.contains(&line) { "new" } else { "same" }, line_break]).collect()
}

/// Covers COMPARE-110: only the undoing of a last difference that changes very many places is worked out ahead.
#[test]
fn prepare_left_text_when_time_passes_should_work_out_only_a_last_difference_of_many_places() {
    let cases = [
        ("all line breaks differ", lines(LINE_COUNT, "\r\n", &[3]), true),
        ("one line differs", lines(LINE_COUNT, "\n", &[3]), false),
        ("two differences are left", lines(LINE_COUNT, "\r\n", &[3, 9]), false),
        ("the text is short", lines(30, "\r\n", &[3]), false),
    ];
    for (case, right, expected) in cases {
        // Arrange
        let left = lines(right.lines().count(), "\n", &[]);
        let compared = Compared::open(&left, &right).expect("the comparison opens");
        let before = compared.is_prepared();

        // Act
        compared.wait();

        // Assert
        assert_eq!((before, compared.is_prepared()), (false, expected), "case: {case}");
    }
}

/// Covers COMPARE-082, COMPARE-086 and COMPARE-110: whether the step was worked out ahead or not, the same texts, carets and edits come out of it.
#[test]
fn take_left_lines_when_the_step_was_worked_out_ahead_should_do_the_same_as_without() {
    // Arrange
    let (left, right) = (lines(LINE_COUNT, "\n", &[]), lines(LINE_COUNT, "\r\n", &[3]));
    let results = [false, true].map(|is_ahead| {
        let compared = Compared::open(&left, &right).expect("the comparison opens");
        compared.go_to_kept_line();
        if is_ahead {
            compared.wait();
        }
        assert_eq!(compared.is_prepared(), is_ahead);

        // Act
        let undone = compared.undo_difference();
        compared.wait();
        let after = compared.seen();
        compared.go_through_history(true);
        let after_undo = compared.seen();
        compared.go_through_history(false);
        (undone, after, after_undo, compared.seen(), compared.told.borrow().clone())
    });

    // Assert
    let [without, ahead] = results;
    assert_eq!(ahead.0, Ok(()));
    assert!(ahead.1.texts.iter().all(|text| *text == left) && ahead.2.texts.iter().all(|text| *text == right), "the bytes are not the same");
    assert_eq!((ahead.1.caret_lines, ahead.1.difference_count, ahead.1.is_modified), ([KEPT_LINE; 2], Some(0), true));
    assert!(!ahead.4.is_empty(), "whoever keeps places is told");
    assert!(ahead == without, "both ways do the same");
}

/// Covers COMPARE-110: what is found out about the text later, and an edit, make the step outdated; it is worked out again when it is still of use.
#[test]
fn prepare_left_text_when_something_happens_to_the_text_should_begin_again() {
    // Arrange
    let compared = Compared::open(&lines(LINE_COUNT, "\n", &[]), &lines(LINE_COUNT, "\r\n", &[3])).expect("the comparison opens");
    compared.wait();
    let document = compared.comparison.read_with(&compared.context, |view, _| view.document().clone());

    // Act
    document.update(&mut compared.context.clone(), |view, context| {
        let model = view.model_mut().expect("the text is there");
        model.set_unnecessary_code(Vec::new(), model.version());
        context.notify();
    });
    let after_finding = compared.is_prepared();
    compared.wait();

    // Assert
    assert_eq!((after_finding, compared.is_prepared()), (false, true));
}

/// Covers COMPARE-110: nothing is kept for a comparison that nobody sees.
#[test]
fn set_visibility_when_the_comparison_is_hidden_should_forget_the_step_until_it_is_shown() {
    // Arrange
    let compared = Compared::open(&lines(LINE_COUNT, "\n", &[]), &lines(LINE_COUNT, "\r\n", &[3])).expect("the comparison opens");
    compared.wait();
    let show = |visibility| {
        compared
            .comparison
            .update(&mut compared.context.clone(), |view, context| rustide_user_interface::DocumentView::set_visibility(view, visibility, context));
        compared.wait();
        compared.is_prepared()
    };

    // Act
    let states = [show(DocumentVisibility::Hidden), show(DocumentVisibility::Shown)];

    // Assert
    assert_eq!(states, [false, true]);
}
