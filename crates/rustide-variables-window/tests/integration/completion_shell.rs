//! [`CompletionShell`]: the shell with Watch 1 and an editor with the file that the program is paused in, whose language is a fake, for the tests of the
//! completion list in the boxes of expressions (specs/debugger/variables.md, VARIABLES-137).

use std::{sync::Arc, time::Duration};

use gpui::VisualTestContext;
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_editor_view::{LanguageSupport, register_language, register_text_editor};
use rustide_language::{
    CompletionItem, CompletionItemKind, LanguageService,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    variables_shell::text_in,
    watch_shell::{QUICK_WATCH, WATCH, WatchShell},
};

/// How long the tests let pass so that a list can open: longer than the short moment that it may take (COMPLETION-001), shorter than the delay before the
/// description shows.
const COMPLETION_WAIT: Duration = Duration::from_millis(200);

/// The file that the program is paused in, with characters of several bytes in front of the places.
pub(crate) const GARDEN: &str = "// é𝄞\nclass Garden\n{\n    void Grow(int amount)\n    {\n        int depth = 4;\n        Water(depth);\n    }\n\n    void Tend()\n    {\n        Grow(2);\n    }\n}\n";

/// The statement that the program is paused at, on the line 7.
pub(crate) const PAUSED: &str = "Water(depth);";

/// The shell with Watch 1, which has the keyboard, the editor and the language.
pub(crate) struct CompletionShell {
    /// The shell.
    pub(crate) watched: WatchShell,
    /// The program.
    pub(crate) program: FakeDebuggedProgram,
    /// The language of the file.
    pub(crate) language: Arc<FakeLanguageService>,
    /// The window in which the tests type.
    pub(crate) window: VisualTestContext,
    /// The files.
    _files: SolutionOnDisk,
}

impl CompletionShell {
    /// Opens [`GARDEN`] in the editor, and Watch 1 with the keyboard, with a program that is paused in that file. The language offers [`garden_items`].
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn paused() -> Result<Self, String> {
        let shell = Self::running()?;
        shell.watched.pause(&shell.program)?;
        shell.watched.shell.run("view.watch-1", &[]);
        shell.settle();
        Ok(shell)
    }

    /// Does what [`Self::paused`] does with a program that still runs.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn running() -> Result<Self, String> {
        let mut watched = WatchShell::new()?;
        let context = &mut watched.shell.context;
        context.update(register_text_editor).map_err(|error| error.to_string())?;
        let language = Arc::new(FakeLanguageService::default());
        language.offer_completions(garden_items());
        let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(&language);
        let support = LanguageSupport {
            can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
            structure_provider: None,
            line_comment: None,
            classifier: None,
            language_service: Some(registered),
            indentation_provider: None,
            bracket_pairs: None,
            opening_brace_style: None,
            new_file_contents: None,
        };
        context.update(|app| register_language(app, support));
        let files = SolutionOnDisk::new();
        files.write("Garden.cs", GARDEN);
        let path = files.path("Garden.cs").to_string_lossy().into_owned();
        let opened = watched.shell.run("file.open-file", &[("path", &path)]);
        if opened != CommandOutcome::Completed {
            return Err(format!("the file does not open: {opened:?}"));
        }
        let in_garden =
            |id: u32, name: &str, line: u32| json!({"id": id, "name": name, "line": line, "column": 9, "source": {"name": "Garden.cs", "path": path}});
        watched.shell.fake_adapter.set_frames(vec![in_garden(1, "Grow", 7), in_garden(2, "Tend", 12)]);
        let program = watched.shell.begin()?;
        let window = watched.shell.open_window();
        Ok(Self { watched, program, language, window, _files: files })
    }

    /// Opens Quick Watch with `expression` in its box, and types in its window from then on.
    ///
    /// # Errors
    ///
    /// Returns that no window opens.
    pub(crate) fn open_quick_watch(&mut self, expression: &str) -> Result<(), String> {
        self.watched.shell.run("debug.quick-watch", &[("expression", expression)]);
        self.type_in_last_window()?;
        self.watched.settle();
        self.settle();
        Ok(())
    }

    /// Types in the window that was opened last from now on.
    ///
    /// # Errors
    ///
    /// Returns that there is only the main window.
    pub(crate) fn type_in_last_window(&mut self) -> Result<(), String> {
        let windows = self.watched.shell.context.windows();
        let newest = windows.last().filter(|_| windows.len() == 2).ok_or("there is no second window")?;
        self.window = VisualTestContext::from_window(*newest, &self.watched.shell.context);
        self.settle();
        Ok(())
    }

    /// Types `text` with the keyboard, one character after the other, and lets a list open.
    pub(crate) fn type_text(&mut self, text: &str) {
        self.window.simulate_input(text);
        self.settle();
    }

    /// Presses the keys `keys`, and lets a list open.
    pub(crate) fn press(&mut self, keys: &str) {
        self.window.simulate_keystrokes(keys);
        self.settle();
    }

    /// Lets a list open that was asked for, without letting a description show.
    pub(crate) fn settle(&self) {
        self.watched.shell.context.run_until_parked();
        self.watched.shell.context.executor().advance_clock(COMPLETION_WAIT);
        self.watched.shell.context.run_until_parked();
    }

    /// Returns the text of the input, its caret and the place in the document of every request for a list, the oldest first.
    pub(crate) fn asked(&self) -> Vec<(String, usize, usize)> {
        self.language.input_completions().into_iter().map(|call| (call.input.to_text(), call.caret.get(), call.place.get())).collect()
    }

    /// Returns the open list in the state `state`, or null when there is none or the state has no such field.
    pub(crate) fn list_in(&self, state: &str) -> Value {
        self.watched.shell.state(state).get("completionList").cloned().unwrap_or_default()
    }

    /// Returns the text of the row of the list in `state` that has the outline or is chosen, and whether it is chosen.
    pub(crate) fn marked_row(&self, state: &str) -> Option<(String, bool)> {
        let list = self.list_in(state);
        let index = usize::try_from(list.pointer("/selection/index")?.as_u64()?).ok()?;
        Some((text_in(list.get("items")?.get(index)?, "text"), !list.pointer("/selection/isSoft")?.as_bool()?))
    }

    /// Returns the text in the open box of the window with the state `state`, or `None` without a box.
    pub(crate) fn text_in_box(&self, state: &str) -> Option<String> {
        let shown = self.watched.shell.state(state);
        if state == QUICK_WATCH {
            return shown.get("expression")?.as_str().map(str::to_owned);
        }
        shown.get("textBox").filter(|text_box| text_box.is_object()).map(|text_box| text_in(text_box, "text"))
    }

    /// Returns the text in the open box of Watch 1.
    pub(crate) fn typed(&self) -> Option<String> {
        self.text_in_box(WATCH)
    }
}

/// Returns the place of [`PAUSED`] in [`GARDEN`].
pub(crate) fn place_of_pause() -> usize {
    GARDEN.find(PAUSED).unwrap_or_default()
}

/// Returns the items that the language offers: names of the paused method.
pub(crate) fn garden_items() -> Vec<CompletionItem> {
    let mut item_fixture = CompletionItemFixture::default();
    let mut item = |text: &str, kind| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(text.to_owned()),
            display_suffix: Override::Fixed(String::new()),
            kind: Override::Fixed(kind),
            ..CompletionItemOverrides::default()
        })
    };
    vec![
        item("amount", CompletionItemKind::LocalOrParameter),
        item("delta", CompletionItemKind::LocalOrParameter),
        item("depth", CompletionItemKind::LocalOrParameter),
        item("Length", CompletionItemKind::Property),
        item("Water", CompletionItemKind::Method),
    ]
}
