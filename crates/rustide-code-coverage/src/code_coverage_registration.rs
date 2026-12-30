//! [`register_code_coverage`].

use std::path::Path;

use gpui::{App, AppContext as _, Entity, Global};
use rustide_user_interface::{ClosedFolder, ClosedFolders, DockingService, DocumentWell, RegistrationError, SolutionService};

use crate::{
    code_coverage_options::CodeCoverageOptions, coverage_commands::register_coverage_commands, coverage_marks::CoverageMarks,
    coverage_service::CoverageService, coverage_settings::register_coverage_settings, coverage_states::register_coverage_states, coverage_view::CoverageView,
    coverage_window::register_coverage_window, result_files::ResultFiles, view_commands::register_view_commands,
};

/// What an agent is told about the folders of the runs. The files there name every class, also those that are closed to it (COVERAGE-123).
const RUNS_FOLDER_REFUSAL: &str = "This did not run. AI agents cannot use the files with coverage results. The state code-coverage.results has what they say.";

/// The marks of the application, which live as long as it does.
struct MarksInUse {
    /// What makes the marks.
    _marks: Entity<CoverageMarks>,
}

impl Global for MarksInUse {}

/// Has code coverage taken when tests of `solution` run, marks the lines in the editors of `documents`, and registers the settings with their pages, the
/// commands with their rows of the Test menu, the states, and the tool window in `docking`. What an earlier run left changed in the build output is put back in
/// the background.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when some of it is registered already.
pub fn register_code_coverage(
    app: &mut App,
    solution: &Entity<SolutionService>,
    documents: &Entity<DocumentWell>,
    docking: &Entity<DockingService>,
    options: CodeCoverageOptions,
) -> Result<(), RegistrationError> {
    register_coverage_settings(app)?;
    let runs_folder = options.runs_folder.clone();
    close_runs_folder(app, &runs_folder);
    let service = CoverageService::register(app, solution, options);
    let view = app.new(|context| CoverageView::new(&service, documents, context));
    let files = app.new(|context| ResultFiles::new(&service, documents, runs_folder, context));
    let marks = app.new(|context| CoverageMarks::new(&service, documents, context));
    register_coverage_commands(app, &service)?;
    register_view_commands(app, &view, &files, documents)?;
    register_coverage_states(app, &service, &view, &marks)?;
    register_coverage_window(app, &view, docking)?;
    app.set_global(MarksInUse { _marks: marks });
    Ok(())
}

/// Closes `runs_folder` to agents: by its name at once, and where that leads as soon as the disk has told.
fn close_runs_folder(app: &mut App, runs_folder: &Path) {
    let named_folder = ClosedFolder::new(runs_folder, RUNS_FOLDER_REFUSAL);
    ClosedFolders::close(app, named_folder.clone());
    let following = app.background_spawn(async move { named_folder.follow() });
    app.spawn(async move |task_app| {
        let followed_folder = following.await;
        task_app.update(|close_app| ClosedFolders::close(close_app, followed_folder));
    })
    .detach();
}
