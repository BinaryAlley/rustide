//! Integration tests for a text that is changed in very many places at once, in the whole workbench: its regions, its colors, its steps and its horizontal
//! scroll bar (FINDFILES-052, QUICKFIND-024, UNDOREDO-035 to UNDOREDO-038, SYNTAX-004 and EDITOR-136).
//!
//! A large text may be worked on in the background, and a small one at once. Nobody is to see a difference afterwards, so the tests compare the large text with
//! a small one or with the same text opened anew.

use std::{collections::BTreeMap, fs, iter, time::Duration};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use serde_json::Value;

use crate::edit_shell::EditShell;

/// What each replacement here is called in the list of steps.
const STEP: &str = "Replace 'Total' with 'Sum'";

/// How many methods a small text has.
const FEW: usize = 6;

/// How many methods a large text has: with three matches in most of them more than 1,000 places, and with more than 64 KB.
const MANY: usize = 800;

/// The 1-based line of the header of the first method.
const FIRST_HEADER: usize = 3;

/// How many lines a method takes.
const METHOD_LINES: usize = 4;

/// What a method without a match does.
const QUIET_BODY: &str = "int price = 1; // nothing to replace in this line";

/// What the other methods do, with three matches.
const BODY_WITH_MATCHES: &str = "int Total = Total + 1; // Total, in a comment";

/// The workbench with C# files in its editor.
struct LargeTextShell {
    /// The workbench and its window.
    shell: EditShell,
    /// How many files were opened, so that each has a name of its own.
    file_count: usize,
}

/// What a person sees of a document.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    /// The text.
    text: String,
    /// The carets and selections.
    selections: Value,
    /// The colors of the lines in view.
    colors: Value,
    /// Whether it has changes that are not saved.
    is_dirty: bool,
    /// The steps that can be undone, and those that can be redone.
    steps: [Vec<String>; 2],
}

/// When the lines of a long text, which was just opened, have all been measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Measured {
    /// Before the replacement starts.
    BeforeReplacing,
    /// After the replacement and before that is undone.
    BeforeUndoing,
    /// After both.
    AfterUndoing,
}

impl LargeTextShell {
    /// Creates the workbench.
    ///
    /// # Errors
    ///
    /// Returns why it could not be created.
    fn new() -> Result<Self, String> {
        Ok(Self { shell: EditShell::new().map_err(|error| error.to_string())?, file_count: 0 })
    }

    /// Opens a new C# file that holds `text`, and lets everything end that this starts.
    fn open(&mut self, text: &str) {
        self.start_opening(text);
        self.settle();
        assert!(self.text() == text, "the file was not opened");
    }

    /// Opens a new C# file that holds `text`, but lets what runs go on only until the editor has the text.
    fn open_meanwhile(&mut self, text: &str) {
        self.start_opening(text);
        self.step_until("the document has its text", |shown| shown == text);
    }

    /// Starts opening a new C# file that holds `text`.
    fn start_opening(&mut self, text: &str) {
        // The states show every open document, so each one more makes everything slower.
        self.close();
        self.file_count += 1;
        let path = self.shell.folder().join(format!("Shelf{}.cs", self.file_count));
        assert!(fs::write(&path, text).is_ok(), "{} cannot be written", path.display());
        self.start("file.open-file", &[("path", &path.to_string_lossy())]);
    }

    /// Closes the active document, if there is one, without saving it.
    fn close(&self) {
        let CommandOutcome::Asked { question } = self.run("window.close-document", &[]) else { return };
        self.run("window.answer-question", &[("question", &question.to_string()), ("answer", "dont-save")]);
    }

    /// Returns the text of the active document, without the other states, so that it can be asked for after every piece of work.
    fn text(&self) -> String {
        let text = self.shell.context.read(|app| self.shell.workbench.documents.read(app).active().and_then(|entry| entry.text_snapshot(app)));
        text.map_or_default(|snapshot| snapshot.to_text())
    }

    /// Runs the command `id` with the arguments `pairs`. What it starts has not run yet.
    fn start(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        self.shell.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app))
    }

    /// Runs the command `id` as [`Self::start`] does, and lets everything end that it started.
    fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start(id, pairs);
        self.settle();
        outcome
    }

    /// Starts replacing every `text` by `new_text` in the active document.
    fn start_replacing(&self, text: &str, new_text: &str) {
        let options = [("matchCase", "true"), ("matchWholeWord", "false"), ("useRegularExpressions", "false"), ("lookIn", "current-document")];
        let outcome = self.start("find-in-files.replace-all", &[&[("text", text), ("newText", new_text)], &options[..]].concat());
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    }

    /// Replaces every `Total` by `Sum` in the active document, to the end.
    fn replace(&self) {
        self.start_replacing("Total", "Sum");
        self.settle();
    }

    /// Runs `count` pieces of the work that waits, and lets time pass where it waits for that.
    fn go_on(&self, count: usize) {
        for _ in 0..count {
            if !self.shell.context.executor().tick() {
                self.shell.context.dispatcher.advance_clock_to_next_timer();
            }
        }
    }

    /// Lets everything end that was started, also what waits for a moment, and draws the window.
    fn settle(&self) {
        for _ in 0..2 {
            self.shell.context.run_until_parked();
            self.shell.context.executor().advance_clock(Duration::from_secs(2));
        }
        self.shell.context.run_until_parked();
    }

    /// Runs the work that waits piece by piece until `is_reached`, which the words `aim` name.
    fn step_until(&self, aim: &str, is_reached: impl Fn(&str) -> bool) {
        let has_come = (0..10_000).any(|_| {
            let is_there = is_reached(&self.text());
            if !is_there {
                self.go_on(1);
            }
            is_there
        });
        assert!(has_come, "it never came to this: {aim}");
    }

    /// Returns whether the replacement has not ended.
    fn is_replacing(&self) -> bool {
        self.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new("find-in-files.stop")))
    }

    /// Puts `text` at the byte `offset` of the active document, as typing does. What follows has not run yet.
    fn type_at(&self, offset: usize, text: &str) {
        self.start("editor.set-selection", &[("anchor", &offset.to_string())]);
        assert_eq!(self.start("editor.insert-text", &[("text", text)]), CommandOutcome::Completed);
    }

    /// Returns the names of the steps of the active document that the state `state` lists.
    fn steps(&self, state: &str) -> Vec<String> {
        let value = self.shell.state(state);
        let steps = value.get("steps").and_then(Value::as_array);
        steps.into_iter().flatten().filter_map(|step| step.get("name")?.as_str().map(str::to_owned)).collect()
    }

    /// Returns what a person sees of the active document.
    fn seen(&self) -> Seen {
        let documents = self.shell.state("shell.documents");
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        let active = all.into_iter().find(|document| document.get("isActive") == Some(&Value::Bool(true))).unwrap_or_default();
        let field = |name: &str| active.pointer(&format!("/state/{name}")).cloned().unwrap_or_default();
        Seen {
            text: field("text").as_str().unwrap_or_default().to_owned(),
            selections: field("selections"),
            colors: field("classifiedLines"),
            is_dirty: active.get("isDirty") == Some(&Value::Bool(true)),
            steps: ["shell.undo-steps", "shell.redo-steps"].map(|state| self.steps(state)),
        }
    }

    /// Returns the 1-based header lines of the regions of the active document that are collapsed.
    fn collapsed(&self) -> Vec<usize> {
        let editor = self.shell.editor();
        let regions = editor.get("regions").and_then(Value::as_array).cloned().unwrap_or_default();
        let is_collapsed = |region: &&Value| region.get("isCollapsed") == Some(&Value::Bool(true));
        regions.iter().filter(is_collapsed).filter_map(|region| usize::try_from(region.get("headerLine")?.as_u64()?).ok()).collect()
    }

    /// Clicks the glyphs of the methods at `indexes`, which collapses or expands each. What follows has not run yet.
    fn toggle_methods(&self, indexes: &[usize]) {
        for index in indexes {
            let outcome = self.start("editor.toggle-outlining-at-line", &[("line", &header_of(*index).to_string())]);
            assert_eq!(outcome, CommandOutcome::Completed, "the method at {index} has no region");
        }
    }

    /// Returns the colors of the active document at its start, in its middle and at its end: what each line looks like, by its text without the numbers.
    fn colors(&self) -> BTreeMap<String, Value> {
        let text = self.text();
        let lines: Vec<String> = text.lines().map(|line| line.chars().filter(|letter| !letter.is_ascii_digit()).collect()).collect();
        let mut colors = BTreeMap::new();
        for offset in [0, text.len() / 2, text.len()] {
            self.run("editor.set-selection", &[("anchor", &text.floor_char_boundary(offset).to_string())]);
            let editor = self.shell.editor();
            let number = |value: &Value| value.as_u64().and_then(|known| usize::try_from(known).ok());
            let field = |name: &str| editor.get(name).and_then(number).unwrap_or_default();
            let colored: BTreeMap<usize, Value> = editor
                .get("classifiedLines")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|line| Some((line.get("line").and_then(number)?, line.get("spans")?.clone())))
                .collect();
            let first = field("firstVisibleLine");
            for (number_of_line, shown) in (1..).zip(&lines).skip(first.saturating_sub(1)).take(field("visibleRowCount")) {
                let spans = colored.get(&number_of_line).cloned().unwrap_or_default();
                let known = colors.entry(shown.clone()).or_insert_with(|| spans.clone());
                assert_eq!(*known, spans, "line {number_of_line} looks different from another one with the same text: {shown:?}");
            }
        }
        colors
    }

    /// Returns which share of the horizontal scroll bar its thumb takes with the view at the start of the text, or `None` when the bar is not shown. The bar
    /// also makes room for a view that is scrolled farther right than the text, so its thumb is smaller then.
    fn thumb_share(&mut self) -> Option<f32> {
        self.settle();
        self.run("editor.caret-document-start", &[]);
        let thumb = self.shell.window.debug_bounds("editor-horizontal-scroll-thumb")?;
        Some(thumb.size.width / self.shell.window.debug_bounds("editor-horizontal-scroll-bar")?.size.width)
    }
}

/// Returns a class with `count` methods of [`METHOD_LINES`] lines each, whose headers are from [`FIRST_HEADER`] on. Every third one, beginning with the second,
/// has no match; the others have three.
fn class_with(count: usize) -> String {
    let method = |index: usize| {
        let body = if is_quiet(index) { QUIET_BODY } else { BODY_WITH_MATCHES };
        format!("    void Fill{index:04}()\n    {{\n        {body}\n    }}\n")
    };
    let methods = (0..count).map(method).collect::<Vec<_>>().concat();
    format!("class Shelf\n{{\n{methods}}}\n")
}

/// Returns whether the method at `index` of [`class_with`] has no match.
const fn is_quiet(index: usize) -> bool {
    index % 3 == 1
}

/// Returns the 1-based line of the header of the method at `index`.
const fn header_of(index: usize) -> usize {
    FIRST_HEADER + index * METHOD_LINES
}

/// Returns the moments at which something else happens in a text with `count` methods, as numbers of pieces of work before it: each of the first ones, and
/// later ones further apart. A large text takes long, so it gets fewer of them.
fn moments(count: usize) -> impl Iterator<Item = usize> {
    let share = if count == FEW { 8 } else { 1 };
    iter::successors(Some(0), move |moment: &usize| Some(moment + 1 + moment / share)).take_while(|moment| *moment < 2_000)
}

/// Fails with a short message when `actual` is not `expected`. A whole text of 100 KB would hide what is different.
fn assert_same(actual: &Seen, expected: &Seen, case: &str) {
    let first_difference = actual.text.lines().zip(expected.text.lines()).position(|(one, other)| one != other);
    assert!(actual.text == expected.text, "{case}: the text is different from line {first_difference:?} on");
    assert_eq!(actual.selections, expected.selections, "{case}: the carets");
    assert_eq!(actual.colors, expected.colors, "{case}: the colors");
    assert_eq!(actual.is_dirty, expected.is_dirty, "{case}: whether it is saved");
    assert_eq!(actual.steps, expected.steps, "{case}: the steps");
}

/// Covers FINDFILES-052 and QUICKFIND-024: the user collapses and expands regions while the new text is worked out. Each stays as they left it, also those
/// that they did not touch, and the text is replaced once.
#[test]
fn replace_all_when_regions_are_toggled_meanwhile_should_leave_them_as_the_user_did() {
    let mut shell = LargeTextShell::new().expect("the workbench opens");
    for count in [FEW, MANY] {
        let text = class_with(count);
        let mut toggled_before_count = 0;
        for moment in moments(count) {
            // Arrange
            shell.open(&text);
            shell.toggle_methods(&[0, 3]);
            shell.settle();
            shell.start_replacing("Total", "Sum");
            shell.go_on(moment);
            let was_replacing = shell.is_replacing();
            toggled_before_count += usize::from(shell.text() == text);

            // Act
            shell.toggle_methods(&[2, 3]);
            shell.settle();

            // Assert
            assert!(shell.text() == text.replace("Total", "Sum"), "{count} methods, moment {moment}");
            assert_eq!(shell.collapsed(), [0, 2].map(header_of), "{count} methods, moment {moment}");
            assert_eq!(shell.steps("shell.undo-steps").iter().filter(|name| *name == STEP).count(), 1, "{count} methods, moment {moment}");
            shell.run("edit.undo", &[]);
            assert!(shell.text() == text, "{count} methods, moment {moment}: after Undo");
            if !was_replacing {
                break;
            }
        }
        assert!(toggled_before_count > 1, "{count} methods: no region was toggled before the text was replaced");
    }
}

/// Covers UNDOREDO-035, UNDOREDO-036 and UNDOREDO-038: undoing and redoing a replacement gives exactly what was there, whether it has few or very many places:
/// the text, every caret, the colors, the steps before and after it, and whether the document counts as saved. The same holds for several steps at once.
#[test]
fn undo_when_a_replacement_has_very_many_places_should_give_back_what_was_there() {
    let mut shell = LargeTextShell::new().expect("the workbench opens");
    for count in [FEW, MANY] {
        // Arrange
        let original = class_with(count);
        shell.open(&original);
        shell.type_at(0, "// first\n");
        shell.settle();
        let saved = shell.run("file.save", &[]);
        let word = "// first\nclass Shelf\n{\n    ".len();
        shell.run("editor.set-selection", &[("anchor", &word.to_string()), ("head", &(word + "void".len()).to_string())]);
        for _ in 0..3 {
            shell.run("edit.insert-next-matching-caret", &[]);
        }
        let before = shell.seen();
        shell.replace();
        let after = shell.seen();

        // Act
        shell.run("edit.undo", &[]);
        let undone = shell.seen();
        shell.run("edit.redo", &[]);
        let redone = shell.seen();
        shell.run("edit.undo-steps", &[("count", "2")]);
        let at_start = shell.seen();
        shell.run("edit.redo-steps", &[("count", "2")]);
        let redone_at_once = shell.seen();
        shell.run("edit.undo", &[]);
        let undone_again = shell.seen();

        // Assert
        assert_eq!(saved, CommandOutcome::Completed, "{count} methods");
        assert_eq!(before.selections.as_array().map(Vec::len), Some(4), "{count} methods");
        assert!(after.text == before.text.replace("Total", "Sum"), "{count} methods");
        assert_eq!((before.is_dirty, after.is_dirty), (false, true), "{count} methods");
        assert_eq!(after.steps, [vec![STEP.to_owned(), "Typing".to_owned()], Vec::new()], "{count} methods");
        let expected = Seen { steps: [vec!["Typing".to_owned()], vec![STEP.to_owned()]], ..before };
        assert_same(&undone, &expected, &format!("{count} methods, undone"));
        assert_same(&redone, &after, &format!("{count} methods, redone"));
        assert!(at_start.text == original && at_start.is_dirty, "{count} methods: both steps undone at once");
        assert_eq!(at_start.steps, [Vec::new(), vec!["Typing".to_owned(), STEP.to_owned()]], "{count} methods");
        assert_same(&redone_at_once, &after, &format!("{count} methods, both redone at once"));
        assert_same(&undone_again, &expected, &format!("{count} methods, undone again"));
    }
}

/// Covers QUICKFIND-024, EDITOR-123 and UNDOREDO-037: a replacement leaves every region collapsed. Undoing it, and redoing it, expands those in which text
/// comes back, so that the user sees it, and no others, however many places there are.
#[test]
fn undo_when_a_replacement_has_very_many_places_should_expand_only_the_regions_that_it_changes() {
    let mut shell = LargeTextShell::new().expect("the workbench opens");
    for count in [FEW, MANY] {
        // Arrange
        shell.open(&class_with(count));
        let chosen = [0, 1, 2, count - 2, count - 1];
        shell.toggle_methods(&chosen);
        shell.settle();
        let all = chosen.map(header_of).to_vec();
        let quiet: Vec<usize> = chosen.into_iter().filter(|index| is_quiet(*index)).map(header_of).collect();

        // Act
        shell.replace();
        let replaced = shell.collapsed();
        shell.run("edit.undo", &[]);
        let undone = shell.collapsed();
        shell.toggle_methods(&[0]);
        shell.settle();
        let toggled = shell.collapsed();
        shell.run("edit.redo", &[]);
        let redone = shell.collapsed();

        // Assert
        assert!(!quiet.is_empty() && quiet.len() < all.len());
        assert_eq!((replaced, undone), (all, quiet.clone()), "{count} methods");
        assert_eq!((toggled, redone), ([vec![header_of(0)], quiet.clone()].concat(), quiet), "{count} methods");
    }
}

/// Covers SYNTAX-002 and SYNTAX-004: the lines of a text of more than 64 KB have the same colors as in a small one, at its start, in its middle and at its end,
/// after it was opened, replaced in, undone and redone.
#[test]
fn colors_when_a_text_is_large_should_be_those_of_a_small_one() {
    // Arrange
    let mut shell = LargeTextShell::new().expect("the workbench opens");
    let large = class_with(MANY);
    let [small_colors, small_replaced] = [class_with(FEW), class_with(FEW).replace("Total", "Sum")].map(|text| {
        shell.open(&text);
        shell.colors()
    });

    // Act
    shell.open(&large);
    let opened = shell.colors();
    shell.replace();
    let replaced = shell.colors();
    shell.run("edit.undo", &[]);
    let undone = shell.colors();
    shell.run("edit.redo", &[]);
    let redone = shell.colors();

    // Assert
    assert!(large.len() > 64 * 1024, "{}", large.len());
    assert!(small_colors.values().any(|spans| spans.as_array().is_some_and(|all| all.len() > 2)), "{small_colors:?}");
    assert_ne!(small_colors, small_replaced);
    assert_eq!((opened, undone), (small_colors.clone(), small_colors));
    assert_eq!((replaced, redone), (small_replaced.clone(), small_replaced));
}

/// Covers SYNTAX-004 and AGENTS.md rule 25: the user types while the colors of a large text are worked out, after opening it and after a replacement. In the
/// end the colors are those of the text as it is then. One edit opens a comment over everything behind it, so colors of the old text would show. The other
/// makes a comment of one line, so that the colors of all others have to come from the work that was under way.
#[test]
fn colors_when_typing_goes_on_while_they_are_worked_out_should_be_those_of_the_text_in_the_end() {
    let mut shell = LargeTextShell::new().expect("the workbench opens");
    let large = class_with(MANY);
    // A name and a number become a text, so that the colors of the old text are wrong in the new one.
    let (old, new) = ("Total + 1", "\"a longer text\"");
    for (is_replaced, second) in [(false, "*"), (false, "/"), (true, "*"), (true, "/")] {
        let small = if is_replaced { class_with(FEW).replace(old, new) } else { class_with(FEW) };
        shell.open(&format!("/{second}{small}"));
        let expected = shell.colors();
        for moment in [0, 1, 3, 8] {
            // Arrange
            if is_replaced {
                shell.open(&large);
                shell.start_replacing(old, new);
                shell.step_until("the text is replaced", |shown| !shown.contains(old));
            } else {
                shell.open_meanwhile(&large);
            }
            shell.go_on(moment);

            // Act
            shell.type_at(0, "/");
            shell.go_on(1);
            shell.type_at(1, second);
            shell.settle();

            // Assert
            assert!(shell.text().starts_with(&format!("/{second}class")), "{:?}", shell.text().get(..10));
            assert_eq!(shell.colors(), expected, "replaced: {is_replaced}, typed: /{second}, moment {moment}");
        }
    }
}

/// Covers EDITOR-136: the horizontal scroll bar goes by the widest line of the text as it is, when a large replacement makes that wider or narrower, and when
/// this is undone and redone. It makes no difference whether the lines of the long text had been measured by then.
#[test]
fn horizontal_scroll_bar_when_a_large_replacement_is_undone_should_fit_the_widest_line() {
    let mut shell = LargeTextShell::new().expect("the workbench opens");
    let text = format!("{}// {}\n", class_with(MANY), "Total ".repeat(100));
    for new_text in ["TotalTotalTotal", "Sums"] {
        let replaced_text = text.replace("Total", new_text);
        let [expected, expected_replaced] = [&text, &replaced_text].map(|whole| {
            shell.open(whole);
            shell.thumb_share()
        });
        for measured in [Measured::BeforeReplacing, Measured::BeforeUndoing, Measured::AfterUndoing] {
            // Arrange
            if measured == Measured::BeforeReplacing {
                shell.open(&text);
            } else {
                shell.open_meanwhile(&text);
            }
            shell.start_replacing("Total", new_text);
            shell.step_until("the text is replaced", |shown| shown == replaced_text);
            let replaced = (measured != Measured::AfterUndoing).then(|| shell.thumb_share());

            // Act
            shell.start("edit.undo", &[]);
            let has_old_text = shell.text() == text;
            let undone = shell.thumb_share();
            shell.run("edit.redo", &[]);
            let redone = shell.thumb_share();

            // Assert
            assert!(has_old_text, "{new_text}, measured: {measured:?}");
            assert!(expected.is_some() && expected_replaced.is_some() && expected_replaced != expected, "{expected:?}, {expected_replaced:?}");
            assert_eq!(replaced.unwrap_or(expected_replaced), expected_replaced, "{new_text}, measured: {measured:?}");
            assert_eq!((undone, redone), (expected, expected_replaced), "{new_text}, measured: {measured:?}");
        }
    }
}

/// Covers EDITOR-136 and AGENTS.md rule 25: an edit made right after a long text was opened, before its lines were measured, counts as well, and so does
/// undoing it then or later.
#[test]
fn horizontal_scroll_bar_when_a_long_text_is_edited_at_once_should_fit_the_widest_line() {
    // Arrange
    let mut shell = LargeTextShell::new().expect("the workbench opens");
    let text = format!("{}// {}\n", class_with(MANY), "Total ".repeat(100));
    let added = "Sum ".repeat(50);
    let edited = format!("{}{added}\n", text.trim_end_matches('\n'));
    let [expected, expected_edited] = [&text, &edited].map(|whole| {
        shell.open(whole);
        shell.thumb_share()
    });

    // Act
    shell.open_meanwhile(&text);
    shell.type_at(text.len() - 1, &added);
    let after_editing = shell.thumb_share();
    shell.run("edit.undo", &[]);
    let after_undoing = shell.thumb_share();
    shell.open_meanwhile(&text);
    shell.type_at(text.len() - 1, &added);
    shell.start("edit.undo", &[]);
    let undone_at_once = shell.thumb_share();

    // Assert
    assert!(expected.is_some() && expected_edited.is_some() && expected_edited != expected, "{expected:?}, {expected_edited:?}");
    assert_eq!((after_editing, after_undoing, undone_at_once), (expected_edited, expected, expected));
}
