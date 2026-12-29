//! Unit tests for [`RenamePlan`].

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{EvaluatedProject, ItemPattern, ProjectEvaluationOutcome, ProjectItem};
use rustide_text::EncodingDetection;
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
    let plan = RenamePlan::new(&session, &path_in(&folder, "Customer.cs"), "Order.cs", false, EncodingDetection::default()).expect("nothing is in the way");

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
    let plan = RenamePlan::new(&session, &path_in(&folder, "Customer.cs"), "Customer.txt", false, EncodingDetection::default()).expect("nothing is in the way");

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
    let plan = RenamePlan::new(&session, &path_in(&folder, "Models"), "Data", true, EncodingDetection::default()).expect("nothing is in the way");

    // Assert
    let paths = |names: &[&str]| names.iter().map(|name| path_in(&folder, name)).collect::<Vec<_>>();
    assert!(plan.is_folder());
    assert_eq!(plan.renames(), moves(&folder, &[("Models", "Data")]));
    assert_eq!(plan.file_paths(), paths(&["Models/Old/Line.cs", "Models/Order.cs", "Data/Old/Line.cs", "Data/Order.cs"]));
    assert_eq!(plan.folder_paths(), paths(&["Models/Empty", "Data/Empty"]));
}

/// Returns a project file with an entry for `path`.
fn entry(path: &str) -> String {
    format!(r#"<Project><ItemGroup><None Update="{path}" CopyToOutputDirectory="Always" /></ItemGroup></Project>"#)
}

/// Returns the plan that gives `Models/Order.cs`, to which `Models/Order.Texts.cs` is tied, or whatever `name` is, the name `new_name`, with the folder that it
/// is made in. The project takes its files by a pattern when `has_patterns`, and has the text `texts.0`; what it imports has the other one.
fn plan_of((name, new_name): (&str, &str), has_patterns: bool, texts: (&str, &str)) -> (TempDir, Result<RenamePlan, RenamePlanError>) {
    let folder = TempDir::new().expect("a folder can be made");
    let items = vec![item(&folder, "Compile", ("Models/Order.cs", None)), item(&folder, "Compile", ("Models/Order.Texts.cs", Some("Order.cs")))];
    let session = session(&folder, items, has_patterns, texts);
    let plan = RenamePlan::new(&session, &path_in(&folder, name), new_name, name == "Models", EncodingDetection::default());
    (folder, plan)
}

/// Covers FILEOP-082: what the solution file names and what a project imports is not renamed yet, and the file that would have to change is told.
#[test]
fn new_when_the_solution_or_an_import_names_the_item_should_say_which_would_change() {
    let cases = [("the solution", "notes.md", SOLUTION), ("the solution, for a project file", PROJECT, SOLUTION), ("an import", IMPORTED, PROJECT)];
    for (case, name, naming) in cases {
        // Act
        let (folder, plan) = plan_of((name, "Renamed"), true, (PLAIN, PLAIN));

        // Assert
        assert_eq!(plan, Err(RenamePlanError::WouldChange { path: path_in(&folder, naming) }), "case: {case}");
    }
}

/// Covers FILEOP-090, FILEOP-091 and FILEOP-093: the entries that name the item, a file that goes along or something below a folder follow, and nothing else
/// changes; without such an entry no project file does.
#[test]
fn new_when_the_project_file_names_the_item_should_change_its_entries() {
    let listing = r#"<Project><ItemGroup><Compile Include="Models\Order.cs" />
        <Compile Include="Models\Order.Texts.cs"><DependentUpon>Order.cs</DependentUpon></Compile></ItemGroup></Project>"#;
    let listing_after = r#"<Project><ItemGroup><None Include="Models\Bill.txt" />
        <Compile Include="Models\Bill.Texts.cs"><DependentUpon>Bill.txt</DependentUpon></Compile></ItemGroup></Project>"#;
    let (file, folder_named) = (("Models/Order.cs", "Bill.txt"), ("Models", "Data"));
    let cases = [
        ("nothing", file, true, PLAIN.to_owned(), None),
        ("nothing, for a folder", folder_named, true, PLAIN.to_owned(), None),
        ("another folder", folder_named, true, entry("Old/Models.cs"), None),
        ("a pattern", file, true, entry("Models/*.cs"), None),
        ("the file", file, true, entry("Models/Order.cs"), Some(entry("Models/Bill.txt"))),
        ("a file that goes along", file, true, entry(r"Models\Order.Texts.cs"), Some(entry(r"Models\Bill.Texts.cs"))),
        ("below the folder", folder_named, true, entry(r"Models\Order.cs"), Some(entry(r"Data\Order.cs"))),
        ("the folder itself", folder_named, true, entry(r"Models\"), Some(entry(r"Data\"))),
        ("with characters by their numbers", folder_named, true, entry("%4dodels/Order.cs"), Some(entry("Data/Order.cs"))),
        ("a project that lists its files", file, false, listing.to_owned(), Some(listing_after.to_owned())),
    ];
    for (case, names, has_patterns, text, expected) in cases {
        // Act
        let (folder, plan) = plan_of(names, has_patterns, (&text, "<Models"));

        // Assert
        let changes = plan.map(|made| made.project_files().iter().map(|change| (change.path().to_path_buf(), change.after().to_owned())).collect::<Vec<_>>());
        let expected: Vec<_> = expected.into_iter().map(|after| (path_in(&folder, PROJECT), after)).collect();
        assert_eq!(changes, Ok(expected), "case: {case}");
    }
}

/// Covers FILEOP-079 and FILEOP-091: when the new name is the old one of a file that goes along, each entry gets the name of its own file.
#[test]
fn new_when_a_file_that_goes_along_had_the_new_name_should_not_mix_up_their_entries() {
    // Arrange
    let text =
        |file: &str, nested: &str| format!(r#"<Project><ItemGroup><None Update="Models/{file}" /><None Update="Models/{nested}" /></ItemGroup></Project>"#);

    // Act
    let (_folder, plan) = plan_of(("Models/Order.cs", "Order.Texts.cs"), true, (&text("Order.cs", "Order.Texts.cs"), PLAIN));

    // Assert
    let after = plan.map(|made| made.project_files().iter().map(|change| change.after().to_owned()).collect::<Vec<_>>());
    assert_eq!(after, Ok(vec![text("Order.Texts.cs", "Order.Texts.Texts.cs")]));
}

/// Covers FILEOP-092 and FILEOP-097: an entry in an imported file, one that only MSBuild can tell, a broken project file and an item without an entry that can
/// be found stop the rename, with the file that is the reason.
#[test]
fn new_when_the_entries_cannot_follow_should_say_why() {
    let by_property = "Shop.csproj names Models by a property, so it has to be changed there by hand first.";
    let (file, folder_named) = ("Models/Order.cs", "Models");
    let cases = [
        ("the imported file", file, true, PLAIN.to_owned(), entry(file), "Order.cs is named in shared.props. Change it there first.", IMPORTED),
        (
            "the imported file, below the folder",
            folder_named,
            true,
            PLAIN.to_owned(),
            entry(file),
            "Models is named in shared.props. Change it there first.",
            IMPORTED,
        ),
        ("by a property", folder_named, true, entry("$(Root)Models/Order.cs"), PLAIN.to_owned(), by_property, PROJECT),
        ("a broken project", folder_named, true, "<Project><Models".to_owned(), PLAIN.to_owned(), "Shop.csproj cannot be read as a project file: ", PROJECT),
        ("no entry in a project that lists its files", folder_named, false, PLAIN.to_owned(), PLAIN.to_owned(), by_property, PROJECT),
    ];
    for (case, name, has_patterns, project_text, imported_text, expected, naming) in cases {
        // Act
        let (folder, plan) = plan_of((name, "Renamed"), has_patterns, (&project_text, &imported_text));

        // Assert
        let refusal = plan.expect_err(case);
        assert!(refusal.to_string().starts_with(expected), "case: {case}: {refusal}");
        assert_eq!(refusal.path(), path_in(&folder, naming), "case: {case}");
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
