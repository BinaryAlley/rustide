//! [`ValueShell`]: the shell with the variables windows and an editor with the file that the program is paused in, for the tests of the box with the value at
//! the pointer.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{App, Task};
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_editor::fixtures::FakeStructureProvider;
use rustide_editor_view::{LanguageSupport, register_language, register_text_editor};
use rustide_text::ByteOffset;
use rustide_user_interface::{PointedText, PointedValue, PointedValues, Setting, SettingsRegistry, ValueEnding, ValueRequester};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::variables_shell::{VariablesShell, text_in};

/// The state of the box.
pub(crate) const VALUE: &str = "debug.value-at-pointer";

/// The file of the tests. The program is paused at the line with `count;`, which is the fourth.
pub(crate) const CART: &str = "class Cart\n{\n    void Add() {\n        count;\n        basket.Label.Length;\n        _total;\n        this;\n    }\n}\n";

/// The line that the program is paused at.
const PAUSED_LINE: u32 = 4;

/// The shell with the editor, in which a program is paused.
pub(crate) struct ValueShell {
    /// The shell.
    pub(crate) shell: VariablesShell,
    /// The program.
    pub(crate) program: FakeDebuggedProgram,
    /// The files.
    pub(crate) files: SolutionOnDisk,
}

/// What the feature with the values answered, once it has.
pub(crate) type Answer = Rc<RefCell<Option<Option<PointedValue>>>>;

impl ValueShell {
    /// Opens [`CART`] in the editor and pauses a program in it with `variables`.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn paused_with(variables: Vec<Value>) -> Result<Self, String> {
        let (shell, files) = Self::with_editor()?;
        shell.fake_adapter.set_variables(1, variables);
        let program = shell.begin()?;
        shell.pause(&program)?;
        Ok(Self { shell, program, files })
    }

    /// Opens [`CART`] in the editor, and lets the debugger tell that the newest frame is in it and the one before in another file.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn with_editor() -> Result<(VariablesShell, SolutionOnDisk), String> {
        let shell = VariablesShell::new()?;
        shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
        shell.context.update(register_csharp_stand_in);
        let files = SolutionOnDisk::new();
        files.write("Cart.cs", CART);
        files.write("Other.cs", CART);
        for name in ["Other.cs", "Cart.cs"] {
            shell.run("file.open-file", &[("path", &files.path(name).to_string_lossy())]);
        }
        let frame = |id: u32, method: &str, file: &str| {
            let path = files.path(file).to_string_lossy().into_owned();
            json!({"id": id, "name": method, "line": PAUSED_LINE, "column": 9, "source": {"name": file, "path": path}})
        };
        shell.fake_adapter.set_frames(vec![frame(1, "Add", "Cart.cs"), frame(2, "Main", "Other.cs")]);
        Ok((shell, files))
    }

    /// Returns the path of the file with [`CART`] that the program is paused in.
    pub(crate) fn cart(&self) -> PathBuf {
        self.files.path("Cart.cs")
    }

    /// Asks for the value at the first `name` in the file, as `requester` does, and returns where the answer comes. Dropping the task inside of it is up to the
    /// application, so what is asked is answered some day.
    pub(crate) fn begin_asking(&self, name: &str, requester: ValueRequester) -> Answer {
        self.begin_asking_in(&self.cart(), name, requester)
    }

    /// Does what [`Self::begin_asking`] does in the file at `path`.
    pub(crate) fn begin_asking_in(&self, path: &Path, name: &str, requester: ValueRequester) -> Answer {
        let (asking, answer) = self.asking_in(path, name, requester);
        asking.detach();
        answer
    }

    /// Rests the pointer on the first `name` in the file. The pointer goes on when the task is dropped.
    pub(crate) fn rest_on(&self, name: &str) -> (Task<()>, Answer) {
        self.asking_in(&self.cart(), name, ValueRequester::Pointer)
    }

    /// Asks as [`Self::begin_asking_in`] does, for as long as the task is kept.
    fn asking_in(&self, path: &Path, name: &str, requester: ValueRequester) -> (Task<()>, Answer) {
        let answer = Answer::default();
        let taken = Rc::clone(&answer);
        let asking = self.shell.context.update(|app| {
            let finding = self.text_at(path, name, requester, app).zip(PointedValues::of(app)).map(|(text, values)| (values.find)(text, app));
            // Without the feature nothing has a value.
            let finding = finding.unwrap_or_else(|| Task::ready(None));
            app.spawn(async move |_| {
                let found = finding.await;
                taken.replace(Some(found));
            })
        });
        self.shell.context.run_until_parked();
        (asking, answer)
    }

    /// Returns where it will stand how a value ended, for which the editor waits with `until`.
    pub(crate) fn ending_of(&self, until: Task<ValueEnding>) -> Rc<Cell<Option<ValueEnding>>> {
        let ending = Rc::new(Cell::new(None));
        let told = Rc::clone(&ending);
        self.shell.context.update(|app| app.spawn(async move |_| told.set(Some(until.await))).detach());
        ending
    }

    /// Returns what the editor would ask with at the first `name` in the file at `path`.
    fn text_at(&self, path: &Path, name: &str, requester: ValueRequester, app: &App) -> Option<PointedText> {
        let entry = self.shell.documents.read(app).find(path)?;
        let surface = entry.text_surface(app).ok()??;
        let snapshot = surface.text_snapshot(app)?;
        let all = snapshot.text_in(ByteOffset::new(0)..snapshot.length()).ok()?;
        let position = ByteOffset::new(all.find(name)?);
        Some(PointedText { path: path.to_path_buf(), position, provider: surface.structure_provider(app)?, snapshot, requester })
    }

    /// Asks for the value at the first `name` in the file, as `requester` does, and returns it once the answer is there.
    pub(crate) fn ask(&self, name: &str, requester: ValueRequester) -> Option<PointedValue> {
        let answer = self.begin_asking(name, requester);
        self.shell.wait_until(|_| answer.borrow().is_some());
        answer.take().flatten()
    }

    /// Returns the names and the values in the rows of the box.
    pub(crate) fn rows(&self) -> Vec<(String, String)> {
        self.shell.rows(VALUE).iter().map(|row| (text_in(row, "name"), text_in(row, "value"))).collect()
    }

    /// Gives the setting `name` the value `value`, as the user chose it.
    pub(crate) fn choose_setting(&self, name: &'static str, value: Value) {
        let setting = Setting { name, default: Value::Null, description: "" };
        self.shell.context.update(|app| SettingsRegistry::set(app, &setting, value));
        self.shell.context.run_until_parked();
    }

    /// Returns whether the box is there.
    pub(crate) fn is_shown(&self) -> bool {
        self.shell.state(VALUE).get("isShown") == Some(&json!(true))
    }

    /// Opens or closes the row of the box called `name`, and waits until what it fetches is there.
    pub(crate) fn toggle(&self, name: &str) {
        let id = self.shell.rows(VALUE).iter().find(|row| text_in(row, "name") == name).map_or_default(|row| text_in(row, "id"));
        self.shell.run("variables.toggle-row", &[("row", &id), ("window", "value")]);
        self.shell.wait_until(VariablesShell::is_settled);
    }
}

/// Registers what knows the names in files whose names end in `.cs`.
fn register_csharp_stand_in(app: &mut App) {
    register_language(
        app,
        LanguageSupport {
            can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
            structure_provider: Some(Arc::new(FakeStructureProvider)),
            line_comment: None,
            classifier: None,
            language_service: None,
            indentation_provider: None,
            bracket_pairs: None,
            opening_brace_style: None,
            new_file_contents: None,
        },
    );
}
