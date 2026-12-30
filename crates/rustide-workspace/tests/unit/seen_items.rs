//! Unit tests for [`SeenItems`] (specs/solution-explorer/toolbar.md, SETOOL-028).

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};
use tempfile::TempDir;

use crate::{SeenItems, SolutionFile, SolutionSession, fixtures::project_of};

/// The project.
const PROJECT: &str = "Garden/Garden.csproj";

/// A project that takes its files by the usual patterns, in a folder of its own.
struct Desk {
    /// The folder.
    folder: TempDir,
    /// The solution.
    session: SolutionSession,
}

impl Desk {
    /// Makes the project, which has the files `known`, and writes `on_disk`; those that end in `/` are folders.
    fn new(known: &[&str], on_disk: &[&str]) -> Self {
        let folder = TempDir::new().expect("a folder can be made");
        let solution = format!(r#"<Solution><Project Path="{PROJECT}" /></Solution>"#);
        let solution = SolutionFile::parse(&folder.path().join("Garden.slnx"), &solution).expect("the solution is valid");
        let mut desk = Self { folder, session: SolutionSession::new(solution) };
        for name in on_disk {
            let path = desk.path(name);
            let made = if name.ends_with('/') { path.as_path() } else { path.parent().expect("it is in a folder") };
            fs::create_dir_all(made).expect("the folder can be made");
            if !name.ends_with('/') {
                fs::write(&path, "").expect("the file can be written");
            }
        }
        let item = |name: &&str| ProjectItem {
            item_type: if name.ends_with('/') { "Folder" } else { "Compile" }.to_owned(),
            path: desk.path(name).to_string_lossy().into_owned(),
            link: None,
            dependent_upon: None,
        };
        let project = Box::new(EvaluatedProject { items: known.iter().map(item).collect(), ..project_of(&[]) });
        let project_path = desk.path(PROJECT);
        desk.session.apply_project_outcome(&project_path, ProjectEvaluationOutcome::Evaluated { project });
        desk
    }

    /// Returns the path of `name`, written with `/`.
    fn path(&self, name: &str) -> PathBuf {
        name.split('/').filter(|part| !part.is_empty()).fold(self.folder.path().to_path_buf(), |path, part| path.join(part))
    }

    /// Returns the names of the files and of the folders that changes at `names` can mean, each in order.
    fn seen_at(&self, names: &[&str]) -> (Vec<String>, Vec<String>) {
        let paths: Vec<PathBuf> = names.iter().map(|name| self.path(name)).collect();
        let SeenItems { files, folders } = SeenItems::at(&self.session, &paths);
        (self.names(files), self.names(folders))
    }

    /// Returns the names of `paths`, written with `/`, in order.
    fn names(&self, paths: Vec<PathBuf>) -> Vec<String> {
        let name = |path: PathBuf| path.strip_prefix(self.folder.path()).unwrap_or_else(|_| Path::new("")).to_string_lossy().replace('\\', "/");
        let mut names: Vec<String> = paths.into_iter().map(name).collect();
        names.sort();
        names
    }
}

/// Covers SETOOL-028: everything in a folder that is new counts, with empty folders, but for what the project leaves out.
#[test]
fn at_when_a_folder_was_moved_in_should_name_everything_in_it() {
    // Arrange
    let on_disk = ["Garden/Data/One.cs", "Garden/Data/Old/Two.txt", "Garden/Data/Empty/", "Garden/Data/.cache/three.txt"];
    let desk = Desk::new(&[], &on_disk);

    // Act
    let (files, folders) = desk.seen_at(&["Garden/Data"]);

    // Assert
    assert_eq!(files, ["Garden/Data/Old/Two.txt", "Garden/Data/One.cs"]);
    assert_eq!(folders, ["Garden/Data/Empty"]);
}

/// Covers SETOOL-028: a folder that the project knows files in, or that it leaves out, is not read, and a file is itself.
#[test]
fn at_when_nothing_was_moved_in_should_read_no_folder() {
    // Arrange
    let desk = Desk::new(&["Garden/Models/One.cs"], &["Garden/Models/One.cs", "Garden/Models/Two.cs", "Garden/bin/Debug/a.txt", "Elsewhere/b.txt"]);

    // Act
    let of_folders = desk.seen_at(&["Garden/Models", "Garden/bin", "Garden/bin/Debug", "Elsewhere"]);
    let of_file = desk.seen_at(&["Garden/Models/Two.cs"]);

    // Assert
    assert_eq!(of_folders, (Vec::new(), Vec::new()));
    assert_eq!(of_file, (vec!["Garden/Models/Two.cs".to_owned()], Vec::new()));
}

/// Covers SETOOL-028: of a folder that is gone, everything counts that the project had there.
#[test]
fn at_when_a_folder_is_gone_should_name_what_the_project_had_there() {
    // Arrange
    let known = ["Garden/Data/One.cs", "Garden/Data/Empty/", "Garden/DataOfOthers/Two.cs"];
    let desk = Desk::new(&known, &["Garden/DataOfOthers/Two.cs"]);

    // Act
    let (files, folders) = desk.seen_at(&["Garden/Data"]);

    // Assert
    assert_eq!(files, ["Garden/Data", "Garden/Data/One.cs"]);
    assert_eq!(folders, ["Garden/Data/Empty"]);
}

/// Covers SETOOL-028: when changes were lost, the folder of the project is looked at as a whole, for what came and for what went.
#[test]
fn at_when_the_folder_of_the_project_is_named_should_look_at_all_of_it() {
    // Arrange
    let desk = Desk::new(&["Garden/One.cs", "Garden/Gone.cs"], &["Garden/One.cs", "Garden/Models/New.cs", "Garden/obj/a.cs"]);

    // Act
    let (files, folders) = desk.seen_at(&["Garden"]);

    // Assert
    assert_eq!(files, ["Garden/Gone.cs", "Garden/Models/New.cs", "Garden/One.cs"]);
    assert_eq!(folders, Vec::<String>::new());
}
