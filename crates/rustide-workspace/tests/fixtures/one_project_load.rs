//! The [`one_project_load`] function.

use std::path::{Path, PathBuf};

use rustide_host_protocol::ProjectEvaluationOutcome;

use crate::{SolutionFile, SolutionLoad, SolutionLoadEvent, fixtures::fake_host_program::project_of};

/// Returns the finished load of the solution `Shop` in `folder`, whose only project `Shop.csproj` lies there too, compiles `files`, given by their names, and
/// takes in every further file by pattern. Nothing is read or written, so `folder` can be that of a repository.
///
/// # Panics
///
/// Panics when the solution cannot be made, which makes the test fail.
#[expect(clippy::expect_used, reason = "a fixture that cannot make its solution must fail the test that uses it")]
pub fn one_project_load(folder: &Path, files: &[&str]) -> SolutionLoad {
    let text = "<Solution><Project Path=\"Shop.csproj\" /></Solution>";
    let solution = SolutionFile::parse(&folder.join("Shop.slnx"), text).expect("the text is a valid solution file");
    let paths: Vec<PathBuf> = files.iter().map(|file| folder.join(file)).collect();
    let mut project = project_of(&paths.iter().map(PathBuf::as_path).collect::<Vec<_>>());
    project.items.iter_mut().for_each(|item| "Compile".clone_into(&mut item.item_type));
    let evaluated = SolutionLoadEvent::ProjectEvaluated {
        project_path: folder.join("Shop.csproj"),
        outcome: ProjectEvaluationOutcome::Evaluated { project: Box::new(project) },
    };
    let (sender, events) = async_channel::unbounded();
    for event in [SolutionLoadEvent::SolutionRead(solution), evaluated, SolutionLoadEvent::Finished] {
        sender.try_send(event).expect("the receiver is open");
    }
    SolutionLoad::with_events(events)
}
