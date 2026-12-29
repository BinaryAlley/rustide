//! Unit tests for [`ProjectFileChange`]. What the entries of one project say is tested with [`RenamePlan`](crate::RenamePlan).

use std::{fs, path::PathBuf};

use rustide_text::EncodingDetection;
use tempfile::TempDir;

use crate::{ProjectFileChange, SolutionFile, SolutionSession};

/// Covers FILEOP-091: every project that names a file follows, also one that links it from another folder and one that was never evaluated, in the order of
/// their paths, and each keeps the text that it was read with.
#[test]
fn of_renames_when_several_projects_name_a_file_should_change_each() {
    // Arrange
    let folder = TempDir::new().expect("a folder can be made");
    let path = |name: &str| name.split('/').fold(folder.path().to_path_buf(), |path: PathBuf, part| path.join(part));
    let texts = [
        ("A/A.csproj", r#"<Project><ItemGroup><None Update="Shared.txt" /></ItemGroup></Project>"#),
        ("B/B.csproj", r#"<Project><ItemGroup><None Include="..\A\Shared.txt" Link="Shared.txt" /></ItemGroup></Project>"#),
        ("C/C.csproj", r#"<Project><ItemGroup><None Update="Shared.txt" /></ItemGroup></Project>"#),
    ];
    for (name, text) in texts {
        fs::create_dir_all(path(name).parent().expect("the file is in a folder")).expect("the folder can be made");
        fs::write(path(name), text).expect("the file can be written");
    }
    let projects = r#"<Solution><Project Path="C/C.csproj" /><Project Path="B/B.csproj" /><Project Path="A/A.csproj" /></Solution>"#;
    let session = SolutionSession::new(SolutionFile::parse(&path("Shop.slnx"), projects).expect("the solution is valid"));

    // Act
    let changes = ProjectFileChange::of_renames(&session, &[(path("A/Shared.txt"), path("A/Common.txt"))], false, EncodingDetection::default());

    // Assert
    let changes = changes.expect("the entries can follow");
    let found: Vec<_> = changes.iter().map(|change| (change.path().to_path_buf(), change.before(), change.after())).collect();
    let [first, second, _] = texts;
    let expected = [
        (path(first.0), first.1, r#"<Project><ItemGroup><None Update="Common.txt" /></ItemGroup></Project>"#),
        (path(second.0), second.1, r#"<Project><ItemGroup><None Include="..\A\Common.txt" Link="Shared.txt" /></ItemGroup></Project>"#),
    ];
    assert_eq!(found, expected);
}
