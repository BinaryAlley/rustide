//! [`CompletionShell`]: the shell with the Immediate window and an editor with the file that the program is paused in, whose language is a fake, for the tests
//! of the completion list of the last line (specs/debugger/immediate.md, IMMEDIATE-030 to IMMEDIATE-037).

use std::{sync::Arc, time::Duration};

use gpui::VisualTestContext;
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_editor_view::{LanguageSupport, register_language, register_text_editor};
use rustide_language::{
    Accessibility, CompletionInsertion, CompletionItem, CompletionItemKind, LanguageService,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use rustide_user_interface::{DebugService, Setting, SettingsRegistry};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::immediate_shell::{ImmediateShell, text_in};

/// How long the tests let pass so that a list can open: longer than the short moment that it may take (COMPLETION-001), shorter than the delay before the
/// description shows.
const COMPLETION_WAIT: Duration = Duration::from_millis(200);

/// How long the tests let the chosen row stay the same, so that its description is asked for (COMPLETION-140).
const DESCRIPTION_WAIT: Duration = Duration::from_secs(1);

/// The file that the program is paused in, with characters of several bytes in front of the places.
pub(crate) const GARDEN: &str = "// é𝄞\nclass Garden\n{\n    void Grow(int amount)\n    {\n        int depth = 4;\n        Water(depth);\n    }\n\n    void Tend()\n    {\n        Grow(2);\n    }\n}\n";

/// The statement that the program is paused at, on the line 7.
pub(crate) const PAUSED: &str = "Water(depth);";

/// The statement that the call returns to that called the paused method, on the line 12.
pub(crate) const CALLER: &str = "Grow(2);";

/// What the calls of the paused program are, the newest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Calls {
    /// The paused method in [`GARDEN`] and the one there that called it.
    InGarden,
    /// A method without a source, and below it the paused method in [`GARDEN`].
    WithoutSource,
}

/// The shell with the sheet, which has the keyboard, the editor and the language.
pub(crate) struct CompletionShell {
    /// The shell.
    pub(crate) shell: ImmediateShell,
    /// The program.
    pub(crate) program: FakeDebuggedProgram,
    /// The language of the file.
    pub(crate) language: Arc<FakeLanguageService>,
    /// The main window.
    pub(crate) window: VisualTestContext,
    /// The files.
    files: SolutionOnDisk,
}

impl CompletionShell {
    /// Opens [`GARDEN`] in the editor and the sheet, with a program that is paused in it. The language offers [`garden_items`].
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn paused() -> Result<Self, String> {
        let shell = Self::running(Calls::InGarden)?;
        shell.pause()?;
        Ok(shell)
    }

    /// Does what [`Self::paused`] does with a program that still runs and that will be paused in `calls`.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn running(calls: Calls) -> Result<Self, String> {
        let mut shell = ImmediateShell::new()?;
        shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
        let language = Arc::new(FakeLanguageService::default());
        language.offer_completions(garden_items());
        let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(&language);
        shell.context.update(|app| {
            register_language(
                app,
                LanguageSupport {
                    can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                    structure_provider: None,
                    line_comment: None,
                    classifier: None,
                    language_service: Some(registered),
                    indentation_provider: None,
                    bracket_pairs: None,
                    opening_brace_style: None,
                    new_file_contents: None,
                },
            );
        });
        let files = SolutionOnDisk::new();
        files.write("Garden.cs", GARDEN);
        let path = files.path("Garden.cs").to_string_lossy().into_owned();
        let opened = shell.run("file.open-file", &[("path", &path)]);
        if opened != CommandOutcome::Completed {
            return Err(format!("the file does not open: {opened:?}"));
        }
        let in_garden =
            |id: u32, name: &str, line: u32| json!({"id": id, "name": name, "line": line, "column": 9, "source": {"name": "Garden.cs", "path": path}});
        let without_source = json!({"id": 1, "name": "Hidden", "line": 0, "column": 0});
        shell.fake_adapter.set_frames(match calls {
            Calls::InGarden => vec![in_garden(1, "Grow", 7), in_garden(2, "Tend", 12)],
            Calls::WithoutSource => vec![without_source, in_garden(2, "Grow", 7)],
        });
        for (name, value) in [("depth", "4"), ("name", "\"Tamsel\"")] {
            shell.fake_adapter.set_values(name, &[value]);
        }
        let program = shell.begin()?;
        let window = shell.open_window();
        Ok(Self { shell, program, language, window, files })
    }

    /// Returns the path of the file with [`GARDEN`].
    pub(crate) fn garden_path(&self) -> String {
        self.files.path("Garden.cs").to_string_lossy().into_owned()
    }

    /// Pauses the program, and gives the sheet the keyboard.
    ///
    /// # Errors
    ///
    /// Returns that the program does not pause.
    pub(crate) fn pause(&self) -> Result<(), String> {
        self.program.pause("breakpoint");
        if !self.shell.wait_until(|waiting| waiting.context.update(|app| DebugService::global(app).read(app).paused_frames().is_some())) {
            return Err("the program does not pause".to_owned());
        }
        self.shell.run("view.immediate", &[]);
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

    /// Puts `text` in the last line without the keyboard, with the caret behind it.
    pub(crate) fn put(&self, text: &str) {
        self.shell.run("immediate.set-last-line", &[("text", text)]);
        self.settle();
    }

    /// Lets a list open that was asked for, without letting a description show.
    pub(crate) fn settle(&self) {
        self.shell.context.run_until_parked();
        self.shell.context.executor().advance_clock(COMPLETION_WAIT);
        self.shell.context.run_until_parked();
    }

    /// Lets the chosen row stay the same until its description is there.
    pub(crate) fn wait_for_description(&self) {
        self.shell.context.executor().advance_clock(DESCRIPTION_WAIT);
        self.shell.context.run_until_parked();
    }

    /// Chooses the call at `index` of the call stack.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be chosen.
    pub(crate) fn choose_call(&self, index: usize) -> Result<(), String> {
        let chosen = self.shell.context.update(|app| DebugService::global(app).update(app, |service, context| service.choose_frame(index, context)));
        self.settle();
        chosen.map_err(|error| error.to_string())
    }

    /// Gives the setting `name` the value `value`, as the user chose it.
    pub(crate) fn choose_setting(&self, name: &'static str, value: Value) {
        let setting = Setting { name, default: Value::Null, description: "" };
        self.shell.context.update(|app| SettingsRegistry::set(app, &setting, value));
        self.settle();
    }

    /// Returns the text of the input, its caret and the place in the document of every request for a list, the oldest first.
    pub(crate) fn asked(&self) -> Vec<(String, usize, usize)> {
        self.language.input_completions().into_iter().map(|call| (call.input.to_text(), call.caret.get(), call.place.get())).collect()
    }

    /// Returns the open list of the sheet, or null when there is none or the state has no such field.
    pub(crate) fn list(&self) -> Value {
        self.shell.sheet().get("completionList").cloned().unwrap_or_default()
    }

    /// Returns the texts of the rows of the open list.
    pub(crate) fn rows(&self) -> Vec<String> {
        self.list().get("items").and_then(Value::as_array).map_or_default(|items| items.iter().map(|item| text_in(item, "text")).collect())
    }

    /// Returns the text of the row that has the outline or is chosen, and whether it only has the outline.
    pub(crate) fn marked_row(&self) -> Option<(String, bool)> {
        let selection = self.list().get("selection").cloned()?;
        let index = usize::try_from(selection.get("index")?.as_u64()?).ok()?;
        Some((self.rows().get(index)?.clone(), selection.get("isSoft")?.as_bool()?))
    }
}

/// Returns the row called `text` as [`CompletionShell::marked_row`] does when it only has the outline.
pub(crate) fn outlined(text: &str) -> (String, bool) {
    (text.to_owned(), true)
}

/// Returns the row called `text` as [`CompletionShell::marked_row`] does when it is chosen.
pub(crate) fn chosen(text: &str) -> (String, bool) {
    (text.to_owned(), false)
}

/// Returns the place of `statement` in [`GARDEN`].
pub(crate) fn place_of(statement: &str) -> usize {
    GARDEN.find(statement).unwrap_or_default()
}

/// Returns the items that the language offers: names of the paused method, and one of a namespace that is not imported.
pub(crate) fn garden_items() -> Vec<CompletionItem> {
    let mut item_fixture = CompletionItemFixture::default();
    let mut item = |text: &str, kind| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(text.to_owned()),
            display_suffix: Override::Fixed(String::new()),
            secondary_text: Override::Fixed(String::new()),
            kind: Override::Fixed(kind),
            accessibility: Override::Fixed(Accessibility::Public),
            ..CompletionItemOverrides::default()
        })
    };
    let mut items = vec![
        item("amount", CompletionItemKind::LocalOrParameter),
        item("delta", CompletionItemKind::LocalOrParameter),
        item("depth", CompletionItemKind::LocalOrParameter),
        item("Length", CompletionItemKind::Property),
        item("Water", CompletionItemKind::Method),
    ];
    items.push(CompletionItem {
        secondary_text: "System.Diagnostics".to_owned(),
        is_from_unimported_namespace: true,
        insertion: CompletionInsertion::Text("System.Diagnostics.Debug".to_owned()),
        ..item("Debug", CompletionItemKind::Class)
    });
    items
}
