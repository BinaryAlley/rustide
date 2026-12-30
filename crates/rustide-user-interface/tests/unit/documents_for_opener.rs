//! Unit tests for the rule which remembered documents come back.

use std::path::{Path, PathBuf};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_workspace::{RememberedDocument, RememberedDocuments, fixtures::SolutionOnDisk};

use super::documents_for_opener;
use crate::{AgentFolders, FileAccess, FolderPlace};

/// The agent of these tests.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(7)));

/// Returns what of the documents at `paths`, remembered for `files`, comes back for `origin`, when the agent has the folder of the solution.
fn coming_back(files: &SolutionOnDisk, paths: &[PathBuf], origin: CommandOrigin) -> Vec<PathBuf> {
    let document = |(recency, path): (usize, &PathBuf)| RememberedDocument { path: path.clone(), is_pinned: false, recency, place: None, floating: None };
    let remembered = RememberedDocuments { documents: paths.iter().enumerate().map(document).collect() };
    remembered.write(&files.state_folder()).expect("the folder is writable");
    let context = TestAppContext::single();
    context.update(|app| AgentFolders::give(app, AgentConnectionId::new(7), vec![FolderPlace::new(files.solution_folder())]));
    let access = context.read(|app| FileAccess::of(app, origin));
    documents_for_opener(&files.state_folder(), &access).documents.into_iter().map(|returned| returned.path).collect()
}

/// Covers SOLSTATE-027: a person gets everything back; an agent what is in its folders, but nothing of a closed folder.
#[test]
fn documents_for_opener_when_an_agent_opens_should_return_only_those_it_may_use() {
    // Arrange
    let files = SolutionOnDisk::new();
    let names = ["Shop/A.cs", "Outside/B.cs", "Shop/.git/config", "Shop/.rt/notes.txt", "Shop/C.cs"];
    let paths = names.map(|name| files.write(name, "text"));

    // Act
    let returned = [CommandOrigin::User, CommandOrigin::Rustide, AGENT].map(|origin| coming_back(&files, &paths, origin));

    // Assert
    assert_eq!(returned, [paths.to_vec(), paths.to_vec(), vec![paths[0].clone(), paths[4].clone()]]);
}

/// Covers SOLSTATE-027 with MCPOPTIONS-055: a path in the agent's folder that a link leads out of it does not come back.
#[test]
fn documents_for_opener_when_a_link_leads_out_of_the_folders_should_leave_the_document_out() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("Outside/B.cs", "text");
    let own = files.write("Shop/A.cs", "text");
    files.link_folder("Shop/Linked", "Outside");
    let linked: &Path = &files.path("Shop/Linked/B.cs");

    // Act
    let returned = coming_back(&files, &[linked.to_path_buf(), own.clone()], AGENT);

    // Assert
    assert_eq!(returned, [own]);
}
