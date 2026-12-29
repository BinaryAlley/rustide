//! [`ChangingShell`]: the shell with a NuGet window whose project file is on the disk, for the tests that change packages.

use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Context, FocusHandle, Focusable, IntoElement, Render, SharedString, Task, Window, div};
use rustide_host_protocol::{MessageToHost, PackageChange, PackageReference, ProjectEvaluationOutcome, RestoreFiles};
use rustide_user_interface::{DocumentEntry, DocumentView, PackageRestoreEnd, set_package_turns};
use rustide_workspace::fixtures::SampleSolutionFolder;
use serde_json::{Value, json};

use crate::{fake_turns::FakeTurns, packages_shell::PackagesShell, shop_host::ShopHost};

/// The name of the project whose packages change.
const PROJECT: &str = "Sample.Library";

/// Its project file before.
pub(crate) const PROJECT_TEXT: &str = "<Project Sdk=\"Microsoft.NET.Sdk\">\r\n  <!-- The shop -->\r\n  <ItemGroup>\r\n    <PackageReference Include=\"Alpha\" Version=\"1.0.0\" />\r\n  </ItemGroup>\r\n</Project>\r\n";

/// The files that say which packages the project has. Without a central file each project names its own versions.
#[derive(Debug, Clone)]
pub(crate) struct ProjectFiles {
    /// The text of the project file.
    pub(crate) project_text: String,
    /// The version that evaluating the project finds for Alpha, or `None` when it is only in the central file.
    pub(crate) alpha_version: Option<String>,
    /// The text of the central file, which every project follows. Sample.Listing references Alpha in the version there, and Sample.Standard overrides it.
    pub(crate) central_text: Option<String>,
    /// The folder with the central file, when that is not the one of the solution.
    pub(crate) outer_folder: Option<PathBuf>,
}

impl Default for ProjectFiles {
    fn default() -> Self {
        Self { project_text: PROJECT_TEXT.to_owned(), alpha_version: Some("1.0.0".to_owned()), central_text: None, outer_folder: None }
    }
}

/// The shell with the window open and everything loaded.
pub(crate) struct ChangingShell {
    /// The shell with the window.
    pub(crate) shell: PackagesShell,
    /// The solution on the disk.
    pub(crate) folder: SampleSolutionFolder,
    /// Where the central file is, if there is one.
    pub(crate) central_path: PathBuf,
    /// What restores the packages.
    pub(crate) turns: Rc<FakeTurns>,
}

impl ChangingShell {
    /// Opens the window of the project, with a host that answers as `answers` say.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    pub(crate) fn new(answers: ShopHost) -> Result<Self, String> {
        Self::with_files(answers, &ProjectFiles::default())
    }

    /// Opens the window as [`Self::new`] does, for a project with `files`.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    pub(crate) fn with_files(answers: ShopHost, files: &ProjectFiles) -> Result<Self, String> {
        let folder = SampleSolutionFolder::new(0).map_err(|error| error.to_string())?;
        fs::write(folder.project_path(PROJECT), &files.project_text).map_err(|error| error.to_string())?;
        let central_path = files.outer_folder.as_ref().map_or_else(|| folder.path("Directory.Packages.props"), |outer| outer.join("Directory.Packages.props"));
        if let Some(text) = &files.central_text {
            fs::write(&central_path, text).map_err(|error| error.to_string())?;
        }
        let central_versions_file = files.central_text.as_ref().map(|_| central_path.to_string_lossy().into_owned());
        let alpha = |version: Option<String>| vec![PackageReference { name: "Alpha".to_owned(), version }];
        let projects = [(PROJECT, alpha(files.alpha_version.clone())), ("Sample.Listing", alpha(None)), ("Sample.Standard", alpha(Some("0.9.0".to_owned())))];
        let shell = PackagesShell::with_load(answers, folder.load(), || {
            folder.read_solution();
            for (project, references) in projects {
                if let ProjectEvaluationOutcome::Evaluated { project: mut evaluated } = folder.evaluation(project) {
                    evaluated.package_references = references;
                    evaluated.restore =
                        Some(RestoreFiles { folder: "C:/notes".to_owned(), inputs: Vec::new(), central_versions_file: central_versions_file.clone() });
                    folder.report(project, ProjectEvaluationOutcome::Evaluated { project: evaluated });
                }
            }
            folder.finish();
        })?;
        let turns = Rc::new(FakeTurns::default());
        let used = Rc::clone(&turns);
        shell.context.update(|app| set_package_turns(app, used));
        shell.run("packages.manage", &[("project", &folder.project_path(PROJECT).to_string_lossy())]);
        shell.settle();
        Ok(Self { shell, folder, central_path, turns })
    }

    /// Opens the window as [`Self::new`] does, with the package Alpha selected.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    pub(crate) fn with_alpha_selected(answers: ShopHost) -> Result<Self, String> {
        let changing = Self::new(answers)?;
        changing.shell.run("packages.select-package", &[("package", "Alpha")]);
        changing.shell.settle();
        Ok(changing)
    }

    /// Selects the package River.tea on Browse, which is found in version 1.0.0.
    pub(crate) fn find_tea(&self) {
        self.shell.run("packages.show-page", &[("page", "browse")]);
        self.shell.run("packages.search", &[("text", "tea")]);
        self.shell.settle();
        self.shell.run("packages.select-package", &[("package", "River.tea")]);
        self.shell.settle();
    }

    /// Returns the path of the project file.
    pub(crate) fn project_path(&self) -> PathBuf {
        self.folder.project_path(PROJECT)
    }

    /// Returns what the project file holds now.
    pub(crate) fn project_text(&self) -> String {
        fs::read_to_string(self.project_path()).unwrap_or_default()
    }

    /// Returns what the central file holds now.
    pub(crate) fn central_text(&self) -> String {
        fs::read_to_string(&self.central_path).unwrap_or_default()
    }

    /// Lets the next restores end as `ends` say.
    pub(crate) fn restore_as(&self, ends: impl IntoIterator<Item = PackageRestoreEnd>) {
        self.turns.ends.borrow_mut().extend(ends);
    }

    /// Waits until the change is at `step`.
    pub(crate) fn wait_for_step(&self, step: &str) {
        self.shell.wait_until(|shell| shell.state("/change/step") == step);
    }

    /// Waits until the change has ended, and returns its result with the message.
    pub(crate) fn wait_for_end(&self) -> (String, String) {
        self.shell.wait_until(|shell| shell.state("/isChanging") == false);
        let text = |pointer| self.shell.state(pointer).as_str().unwrap_or_default().to_owned();
        (text("/change/result"), text("/change/message"))
    }

    /// Returns what the host was asked to try out, each time.
    pub(crate) fn tried_out(&self) -> Vec<Vec<PackageChange>> {
        self.shell.asked(|message| if let MessageToHost::PreparePackageChangeRequest(request) = message { Some(request.changes.clone()) } else { None })
    }

    /// Opens the project file in a tab with unsaved changes.
    pub(crate) fn edit_project_file(&self) {
        self.open_unsaved(self.project_path());
    }

    /// Opens the file at `path` in a tab with unsaved changes.
    pub(crate) fn open_unsaved(&self, path: PathBuf) {
        self.shell.context.update(|app| {
            let view = app.new(|context| UnsavedDocument { path, focus: context.focus_handle() });
            let entry = DocumentEntry::new(&view, app);
            self.shell.documents.update(app, |well, context| well.open(entry, context));
        });
    }
}

/// A document with unsaved changes.
struct UnsavedDocument {
    /// Its file.
    path: PathBuf,
    /// Its keyboard focus.
    focus: FocusHandle,
}

impl DocumentView for UnsavedDocument {
    fn title(&self) -> SharedString {
        "Unsaved".into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        true
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        json!({ "kind": "test" })
    }
}

impl Focusable for UnsavedDocument {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for UnsavedDocument {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}
