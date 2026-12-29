//! Unit tests for [`RenamePlan`].

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{EvaluatedProject, ItemPattern, ProjectEvaluationOutcome, ProjectItem};
use tempfile::TempDir;

use crate::{RenamePlan, RenamePlanError, SolutionFile, SolutionSession, fixtures::project_of};

/// The name of the project file.
const PROJECT: &str = "Shop.csproj";

/// The name of the solution file.
const SOLUTION: &str = "Shop.slnx";

/// The name of the file that the project imports.
const IMPORTED: &str = "shared.props";

/// A project file without entries.
const PLAIN: &str = "<Project />";

/// Returns the path of `name`, written with `/`, in `folder`.
fn path_in(folder: &TempDir, name: &str) -> PathBuf {
    name.split('/').fold(folder.path().to_path_buf(), |path, part| path.join(part))
}

/// Returns the item of the type `item_type` for `name` in `folder`, which the project ties to `tie`, if there is one.
fn item(folder: &TempDir, item_type: &str, (name, tie): (&str, Option<&str>)) -> ProjectItem {
    let path = path_in(folder, name).to_string_lossy().into_owned();
    ProjectItem { item_type: item_type.to_owned(), path, link: None, dependent_upon: tie.map(str::to_owned) }
}

/// Returns a session whose solution, with a file `notes.md` of its own, has one project with `items` in `folder`. The project takes every file by a pattern
/// when `has_patterns`; its file has the text `project_text` and imports one with `imported_text`.
fn session(folder: &TempDir, items: Vec<ProjectItem>, has_patterns: bool, (project_text, imported_text): (&str, &str)) -> SolutionSession {
    let [project_path, imported] = [PROJECT, IMPORTED].map(|name| path_in(folder, name));
    fs::write(&project_path, project_text).expect("the file can be written");
    fs::write(&imported, imported_text).expect("the file can be written");
    let solution = SolutionFile::parse(&path_in(folder, SOLUTION), r#"<Solution><File Path="notes.md" /><Project Path="Shop.csproj" /></Solution>"#);
    let mut session = SolutionSession::new(solution.expect("the solution is valid"));
    let pattern = ItemPattern { item_type: "Compile".to_owned(), includes: vec!["**/*".to_owned()], excludes: Vec::new() };
    let input_files = Some([&project_path, &imported].map(|path| path.to_string_lossy().into_owned()).to_vec());
    let item_patterns = if has_patterns { vec![pattern] } else { Vec::new() };
    let project = Box::new(EvaluatedProject { items, input_files, item_patterns, ..project_of(&[]) });
    session.apply_project_outcome(&project_path, ProjectEvaluationOutcome::Evaluated { project });
    session
}

/// Returns the pairs of `names` as paths in `folder`.
fn moves(folder: &TempDir, names: &[(&str, &str)]) -> Vec<(PathBuf, PathBuf)> {
    names.iter().map(|(old, new)| (path_in(folder, old), path_in(folder, new))).collect()
}

/// Covers FILEOP-079: what the project ties to the file, or to one that goes along, and whose name begins with the name of the file goes along; the letter case
/// makes no difference, and the rest of each name stays.
#[test]
fn new_when_files_nest_under_the_file_should_rename_those_with_its_name() {
    // Arrange
    let folder = TempDir::new().expect("a folder can be made");
    let items = [
        ("Customer.cs", None),
        ("customer.Designer.cs", Some("CUSTOMER.cs")),
        ("Customer.Designer.Texts.resx", Some("Customer.Designer.cs")),
        ("CustomerList.cs", Some("Customer.cs")),
        ("Helper.cs", Some("Customer.cs")),
        ("Models/Customer.View.cs", Some("Customer.cs")),
        ("Customer.Free.cs", None),
    ];
    let items = items.map(|named| item(&folder, "Compile", named)).to_vec();
    let session = session(&folder, items, true, (PLAIN, PLAIN));

    // Act
    let plan = RenamePlan::new(&session, &path_in(&folder, "Customer.cs"), "Order.cs", false).expect("nothing is in the way");

    // Assert
    let names = [("Customer.cs", "Order.cs"), ("customer.Designer.cs", "Order.Designer.cs"), ("Customer.Designer.Texts.resx", "Order.Designer.Texts.resx")];
    let expected = moves(&folder, &names);
    assert_eq!(plan.renames(), expected);
    assert!(!plan.is_folder());
    let ends = expected.iter().map(|(old, _)| old).chain(expected.iter().map(|(_, new)| new));
    assert_eq!((plan.file_paths(), plan.folder_paths()), (ends.cloned().collect(), Vec::new()));
}

/// Covers FILEOP-077 and FILEOP-079: with another extension alone, the files under it keep their names.
#[test]
fn new_when_only_the_extension_changes_should_rename_the_file_alone() {
    // Arrange
    let folder = TempDir::new().expect("a folder can be made");
    let items = [("Customer.cs", None), ("Customer.Designer.cs", Some("Customer.cs"))].map(|named| item(&folder, "Compile", named)).to_vec();
    let session = session(&folder, items, true, (PLAIN, PLAIN));

    // Act
    let plan = RenamePlan::new(&session, &path_in(&folder, "Customer.cs"), "Customer.txt", false).expect("nothing is in the way");

    // Assert
    assert_eq!(plan.renames(), moves(&folder, &[("Customer.cs", "Customer.txt")]));
}

/// Covers FILEOP-012 and FILEOP-080: of a folder everything that the projects have below it gets another path, folders without files among it.
#[test]
fn new_when_a_folder_is_renamed_should_know_everything_below_it() {
    // Arrange
    let folder = TempDir::new().expect("a folder can be made");
    let mut items = ["Models/Order.cs", "Models/Old/Line.cs", "ModelsOfOthers/Other.cs"].map(|name| item(&folder, "Compile", (name, None))).to_vec();
    items.push(item(&folder, "Folder", ("Models/Empty", None)));
    let session = session(&folder, items, true, (PLAIN, PLAIN));

    // Act
    let plan = RenamePlan::new(&session, &path_in(&folder, "Models"), "Data", true).expect("nothing is in the way");

    // Assert
    let paths = |names: &[&str]| names.iter().map(|name| path_in(&folder, name)).collect::<Vec<_>>();
    assert!(plan.is_folder());
    assert_eq!(plan.renames(), moves(&folder, &[("Models", "Data")]));
    assert_eq!(plan.file_paths(), paths(&["Models/Old/Line.cs", "Models/Order.cs", "Data/Old/Line.cs", "Data/Order.cs"]));
    assert_eq!(plan.folder_paths(), paths(&["Models/Empty", "Data/Empty"]));
}

/// Covers FILEOP-082: what the solution file, a project file or a file that it imports names, itself or something below it, is not renamed, and the file that
/// would have to change is told. What only sounds alike is no reason.
#[test]
fn new_when_another_file_names_the_item_should_say_which_would_change() {
    let entry = |path: &str| format!(r#"<Project><ItemGroup><None Update="{path}" CopyToOutputDirectory="Always" /></ItemGroup></Project>"#);
    let (file, nested) = (("Models/Order.cs", false), ("Models/Order.Texts.cs", false));
    let folder_named = ("Models", true);
    let plain = PLAIN.to_owned();
    let cases = [
        ("nothing", file, plain.clone(), plain.clone(), true, None),
        ("nothing, for a folder", folder_named, plain.clone(), plain.clone(), true, None),
        ("the solution", ("notes.md", false), plain.clone(), plain.clone(), true, Some(SOLUTION)),
        ("the solution, for a project file", (PROJECT, false), plain.clone(), plain.clone(), true, Some(SOLUTION)),
        ("an import", (IMPORTED, false), plain.clone(), plain.clone(), true, Some(PROJECT)),
        ("the project", file, entry("Models/Order.cs"), plain.clone(), true, Some(PROJECT)),
        ("the project, a file that goes along", file, entry(nested.0), plain.clone(), true, Some(PROJECT)),
        ("the project, below the folder", folder_named, entry(r"Models\Order.cs"), plain.clone(), true, Some(PROJECT)),
        ("the project, the folder itself", folder_named, entry(r"Models\"), plain.clone(), true, Some(PROJECT)),
        ("the imported file", file, plain.clone(), entry("Models/Order.cs"), true, Some(IMPORTED)),
        ("the imported file, below the folder", folder_named, plain.clone(), entry("Models/Order.cs"), true, Some(IMPORTED)),
        ("by a property, below the folder", folder_named, entry("$(Root)Models/Order.cs"), plain.clone(), true, Some(PROJECT)),
        ("with characters by their numbers", folder_named, entry("%4dodels/Order.cs"), plain.clone(), true, Some(PROJECT)),
        ("another folder", folder_named, entry("Old/Models.cs"), entry("Old/Models/Order.cs"), true, None),
        ("a broken project", folder_named, "<Project><Models".to_owned(), plain.clone(), true, Some(PROJECT)),
        ("a broken file that is only looked for", folder_named, plain.clone(), "<Models".to_owned(), true, None),
        ("a project that lists its files", file, plain.clone(), plain.clone(), false, Some(PROJECT)),
        ("a project that lists its files, for a folder", folder_named, plain.clone(), plain, false, Some(PROJECT)),
    ];
    for (case, (name, is_folder), project_text, imported_text, has_patterns, expected) in cases {
        // Arrange
        let folder = TempDir::new().expect("a folder can be made");
        let items = vec![item(&folder, "Compile", (file.0, None)), item(&folder, "Compile", (nested.0, Some("Order.cs")))];
        let session = session(&folder, items, has_patterns, (&project_text, &imported_text));

        // Act
        let refusal = RenamePlan::new(&session, &path_in(&folder, name), "Renamed", is_folder).err();

        // Assert
        assert_eq!(refusal, expected.map(|naming| RenamePlanError::WouldChange { path: path_in(&folder, naming) }), "case: {case}");
    }
}

/// Covers FILEOP-082: the message names the file that would change.
#[test]
fn to_string_when_a_project_would_change_should_name_it() {
    // Arrange
    let refusal = RenamePlanError::WouldChange { path: Path::new("shop").join(PROJECT) };

    // Act
    let message = refusal.to_string();

    // Assert
    assert_eq!(message, "This would change Shop.csproj, which Rustide cannot do yet.");
}
