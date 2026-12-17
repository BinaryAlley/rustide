//! The [`SolutionFileFixture`] type.

use std::{fs, path::Path};

use rustide_testkit::{DeterministicRandom, Override};
use tempfile::TempDir;

use crate::SolutionFile;

/// Creates [`SolutionFile`] values for tests, each written as a `.slnx` file, with the files it lists, into its own
/// temporary folder. The folders live as long as the fixture. The solutions hold solution folders and files but no
/// projects, so loading one needs no language host.
#[derive(Debug, Default)]
pub struct SolutionFileFixture {
    /// The random source for generated values.
    random: DeterministicRandom,
    /// The temporary folders of the solutions created so far.
    folders: Vec<TempDir>,
}

impl SolutionFileFixture {
    /// Creates a solution with a random name, holding random solution folders, each with random files.
    ///
    /// # Panics
    ///
    /// Panics when the temporary folder or the files cannot be written, which makes the test fail.
    pub fn create(&mut self) -> SolutionFile {
        self.create_with(SolutionFileOverrides::default())
    }

    /// Creates a solution from the values pinned in `overrides`, and random values for the rest.
    ///
    /// # Panics
    ///
    /// Panics when the temporary folder or the files cannot be written, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a fixture that cannot write its files must fail the test that asked for them")]
    pub fn create_with(&mut self, overrides: SolutionFileOverrides) -> SolutionFile {
        let name = overrides.name.resolve(|| self.random.identifier(1..=12));
        let solution_folders = overrides.solution_folders.resolve(|| {
            let folder_count = self.random.usize_in(1..=4);
            (0..folder_count)
                .map(|index| {
                    let file_count = self.random.usize_in(1..=3);
                    let files = (0..file_count).map(|file_index| format!("{}{file_index}.md", self.random.identifier(1..=8))).collect();
                    (format!("{}{index}", self.random.identifier(1..=8)), files)
                })
                .collect()
        });
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join(format!("{name}.slnx"));
        fs::write(&path, slnx_text(folder.path(), &solution_folders)).expect("the solution file can be written");
        let solution = SolutionFile::read(&path).expect("the written solution file is valid");
        self.folders.push(folder);
        solution
    }

    /// Creates `count` solutions with random values.
    pub fn create_many(&mut self, count: usize) -> Vec<SolutionFile> {
        (0..count).map(|_| self.create()).collect()
    }
}

/// Returns the text of a `.slnx` file holding `solution_folders`, writing each listed file under `folder`.
#[expect(clippy::expect_used, reason = "a fixture that cannot write its files must fail the test that asked for them")]
fn slnx_text(folder: &Path, solution_folders: &[(String, Vec<String>)]) -> String {
    let folder_elements: Vec<String> = solution_folders
        .iter()
        .map(|(folder_name, files)| {
            let file_elements: Vec<String> = files
                .iter()
                .map(|file| {
                    fs::write(folder.join(file), "").expect("a solution item can be written");
                    format!("    <File Path=\"{file}\" />\n")
                })
                .collect();
            format!("  <Folder Name=\"/{folder_name}/\">\n{}  </Folder>\n", file_elements.concat())
        })
        .collect();
    format!("<Solution>\n{}</Solution>\n", folder_elements.concat())
}

/// The values to pin when [`SolutionFileFixture::create_with`] creates a [`SolutionFile`]. Every field left at
/// [`Override::Random`] gets a random valid value.
#[derive(Debug, Default)]
pub struct SolutionFileOverrides {
    /// The solution's name, which is also its file name without the extension.
    pub name: Override<String>,
    /// The solution folders at the top of the solution, in order, each with the names of the files it lists. The
    /// names must be valid in an XML attribute and a file name.
    pub solution_folders: Override<Vec<(String, Vec<String>)>>,
}
