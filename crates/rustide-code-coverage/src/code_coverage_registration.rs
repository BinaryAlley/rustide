//! [`register_code_coverage`].

use gpui::{App, AppContext as _, Entity, Global};
use rustide_user_interface::{DockingService, DocumentWell, RegistrationError, SolutionService};

use crate::{
    code_coverage_options::CodeCoverageOptions, coverage_commands::register_coverage_commands, coverage_marks::CoverageMarks,
    coverage_service::CoverageService, coverage_settings::register_coverage_settings, coverage_states::register_coverage_states, coverage_view::CoverageView,
    coverage_window::register_coverage_window, result_files::ResultFiles, view_commands::register_view_commands,
};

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
