//! Unit tests for [`DeletionPlan`].

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{EvaluatedProject, ItemPattern, ProjectEvaluationOutcome, ProjectItem};
use rustide_text::EncodingDetection;
use tempfile::TempDir;

use crate::{
    ChangedFiles, DeletedItem, DeletionPlan, EntryChangeError, EntryRemoval, ItemPlanError, ProjectFileChange, SolutionFile, SolutionSession,
    fixtures::project_of,
};

/// The name of the project file.
const PROJECT: &str = "Shop.csproj";

/// The name of the file that the project imports.
const IMPORTED: &str = "shared.props";

/// A project file without entries.
const PLAIN: &str = "<Project />";

/// A project file that lists the files of [`desk`].
const LISTING: &str = r#"<Project>
  <ItemGroup>
    <Compile Include="Models\Order.cs" />
    <Compile Include="Models\Order.Texts.cs">
      <DependentUpon>Order.cs</DependentUpon>
    </Compile>
    <Compile Include="Program.cs" />
  </ItemGroup>
</Project>
"#;

/// Returns the path of `name`, written with `/`, in `folder`.
fn path_in(folder: &TempDir, name: &str) -> PathBuf {
    name.split('/').fold(folder.path().to_path_buf(), |path, part| path.join(part))
}

/// Returns a session whose solution has one project with `Models/Order.cs`, `Models/Order.Texts.cs` that is tied to it, `Models/Order.Texts.de.cs` that is tied
/// to that one, and `Program.cs`, with the folder that it is made in. The project takes its files by a pattern when `has_patterns`.
fn desk(has_patterns: bool, (project_text, imported_text): (&str, &str)) -> (TempDir, SolutionSession) {
    let folder = TempDir::new().expect("a folder can be made");
    let [project_path, imported] = [PROJECT, IMPORTED].map(|name| path_in(&folder, name));
    fs::write(&project_path, project_text).expect("the file can be written");
    fs::write(&imported, imported_text).expect("the file can be written");
    let solution = SolutionFile::parse(&path_in(&folder, "Shop.slnx"), r#"<Solution><Project Path="Shop.csproj" /></Solution>"#);
    let mut session = SolutionSession::new(solution.expect("the solution is valid"));
    let mut named = vec![("Models/Order.cs", None), ("Models/Order.Texts.cs", Some("Order.cs")), ("Program.cs", None)];
    if has_patterns {
        named.push(("Models/Other.de.cs", Some("order.texts.cs")));
    }
    let item = |(name, tie): (&str, Option<&str>)| {
        let path = path_in(&folder, name).to_string_lossy().into_owned();
        ProjectItem { item_type: "Compile".to_owned(), path, link: None, dependent_upon: tie.map(str::to_owned) }
    };
    let pattern = ItemPattern { item_type: "Compile".to_owned(), includes: vec!["**/*.cs".to_owned()], excludes: Vec::new() };
    let project = Box::new(EvaluatedProject {
        items: named.into_iter().map(item).collect(),
        input_files: Some([&project_path, &imported].map(|path| path.to_string_lossy().into_owned()).to_vec()),
        item_patterns: if has_patterns { vec![pattern] } else { Vec::new() },
        ..project_of(&[])
    });
    session.apply_project_outcome(&project_path, ProjectEvaluationOutcome::Evaluated { project });
    (folder, session)
}

/// Returns the plan that deletes `names`, of which those without a dot are folders.
fn plan_of((folder, session): &(TempDir, SolutionSession), names: &[&str]) -> Result<DeletionPlan, ItemPlanError> {
    let items: Vec<_> = names.iter().map(|name| (path_in(folder, name), !name.contains('.'))).collect();
    DeletionPlan::new(session, &items, EncodingDetection::default())
}

/// Covers FILEOP-055: what the project ties to the file, or to one that goes along, is deleted with it, whatever its name is, and after it.
#[test]
fn new_when_files_are_tied_to_the_file_should_delete_them_with_it() {
    // Arrange
    let desk = desk(true, (PLAIN, PLAIN));

    // Act
    let plan = plan_of(&desk, &["Models/Order.cs"]).expect("nothing is in the way");

    // Assert
    let paths: Vec<_> = plan.items().iter().flat_map(DeletedItem::paths).map(Path::to_path_buf).collect();
    assert_eq!(paths, ["Models/Order.cs", "Models/Order.Texts.cs", "Models/Other.de.cs"].map(|name| path_in(&desk.0, name)));
    assert_eq!((plan.items().len(), plan.project_files().len(), plan.file_paths().len(), plan.folder_paths().len()), (1, 0, 3, 0));
}

/// Covers FILEOP-125: the files that go along when a file is copied or moved are those that are tied to it, also through another one; others have none.
#[test]
fn with_tied_files_when_files_are_tied_to_one_should_return_them_after_it() {
    // Arrange
    let (folder, session) = desk(true, (PLAIN, PLAIN));
    let chosen = ["Models/Order.cs", "Program.cs", "Models"].map(|name| path_in(&folder, name));

    // Act
    let groups = session.with_tied_files(&chosen);

    // Assert
    let expected = [&["Models/Order.cs", "Models/Order.Texts.cs", "Models/Other.de.cs"][..], &["Program.cs"], &["Models"]];
    let expected: Vec<Vec<PathBuf>> = expected.iter().map(|names| names.iter().map(|name| path_in(&folder, name)).collect()).collect();
    assert_eq!(groups, expected);
}

/// Covers FILEOP-142: what lies in a chosen folder counts with it, and what was chosen twice counts once.
#[test]
fn new_when_an_item_lies_in_another_should_delete_it_with_that() {
    // Arrange
    let desk = desk(true, (PLAIN, PLAIN));

    // Act
    let plan = plan_of(&desk, &["Models/Order.cs", "Models", "Program.cs", "Program.cs"]).expect("nothing is in the way");

    // Assert
    let items: Vec<_> = plan.items().iter().map(|item| (item.path().to_path_buf(), item.is_folder(), item.tied().len())).collect();
    assert_eq!(items, [(path_in(&desk.0, "Models"), true, 0), (path_in(&desk.0, "Program.cs"), false, 0)]);
    assert_eq!(plan.folder_paths(), [path_in(&desk.0, "Models")]);
    assert_eq!(plan.file_paths().len(), 4);
}

/// Covers FILEOP-091 and FILEOP-143: in a project that lists its files all entries go in one change, and what could not be deleted gets its entry back as it
/// was.
#[test]
fn corrected_when_an_item_stayed_should_bring_its_entry_back() {
    // Arrange
    let desk = desk(false, (LISTING, PLAIN));
    let plan = plan_of(&desk, &["Models/Order.cs", "Program.cs"]).expect("nothing is in the way");
    let [change] = plan.project_files() else { panic!("one project file changes: {plan:?}") };

    // Act
    let corrected = change.corrected(&EntryRemoval::new([path_in(&desk.0, "Program.cs")])).expect("the text is known");
    let unchanged = change.corrected(&EntryRemoval::new(plan.items().iter().flat_map(DeletedItem::paths).map(Path::to_path_buf))).expect("the text is known");
    let undone = change.corrected(&EntryRemoval::default()).expect("the text is known").expect("everything comes back");

    // Assert
    assert_eq!((change.before(), change.after()), (LISTING, "<Project>\n</Project>\n"));
    let corrected = corrected.expect("one entry comes back");
    assert_eq!((corrected.before(), corrected.after()), (change.after(), LISTING.replace("    <Compile Include=\"Program.cs\" />\n", "").as_str()));
    assert_eq!(unchanged, None);
    assert_eq!(undone.after(), LISTING);
}

/// Covers FILEOP-092 and FILEOP-097: an entry in an imported file, one that only MSBuild can tell and an item without an entry that can be found stop it, with
/// the file that is the reason; and so does a folder with the solution file.
#[test]
fn new_when_the_entries_cannot_go_should_say_why() {
    let entry = |path: &str| format!(r#"<Project><ItemGroup><None Update="{path}" /></ItemGroup></Project>"#);
    let by_property = "Shop.csproj names Order.cs by a property, so it has to be changed there by hand first.";
    let folder_by_property = "Shop.csproj names Models by a property, so it has to be changed there by hand first.";
    let cases = [
        ("an import", "Models/Order.cs", true, (PLAIN.to_owned(), entry("Models/Order.cs")), "Order.cs is named in shared.props. Change it there first."),
        ("an import, for a folder", "Models", true, (PLAIN.to_owned(), entry("Models/Order.cs")), "Models is named in shared.props. Change it there first."),
        ("a property", "Models/Order.cs", true, (entry("$(Root)Order.cs"), PLAIN.to_owned()), by_property),
        ("no entry", "Models/Order.cs", false, (PLAIN.to_owned(), PLAIN.to_owned()), by_property),
        ("one file of the folder without an entry", "Models", false, (entry("Models/Order.cs"), PLAIN.to_owned()), folder_by_property),
        ("a broken project", "Models", true, ("<Project><Models".to_owned(), PLAIN.to_owned()), "Shop.csproj cannot be read as a project file: "),
    ];
    for (case, name, has_patterns, texts, expected) in cases {
        // Act
        let refusal = plan_of(&desk(has_patterns, (&texts.0, &texts.1)), &[name]).expect_err(case);

        // Assert
        assert!(refusal.to_string().starts_with(expected), "case: {case}: {refusal}");
    }
}

/// Covers the edge case of a folder that holds a project: the plan knows its file, and a folder that holds the solution file is refused.
#[test]
fn projects_inside_when_a_folder_holds_a_project_should_name_it() {
    // Arrange
    let folder = TempDir::new().expect("a folder can be made");
    let solution = SolutionFile::parse(&path_in(&folder, "Shop/Shop.slnx"), r#"<Solution><Project Path="Tools/Tools.csproj" /></Solution>"#);
    let desk = (folder, SolutionSession::new(solution.expect("the solution is valid")));

    // Act
    let (plan, refused) = (plan_of(&desk, &["Shop/Tools"]).expect("nothing is in the way"), plan_of(&desk, &["Shop"]));

    // Assert
    assert_eq!(plan.projects_inside(&desk.1), [path_in(&desk.0, "Shop/Tools/Tools.csproj")]);
    assert_eq!(refused, Err(ItemPlanError::WouldChange { path: path_in(&desk.0, "Shop/Shop.slnx") }));
}

/// Covers FILEOP-012 and FILEOP-170: once the entry is gone, the project does not have the item any more, although the file is still there, and other projects
/// and items keep theirs.
#[test]
fn compare_when_an_entry_was_taken_out_should_lose_the_item() {
    // Arrange
    let (folder, session) = desk(false, (LISTING, PLAIN));
    let [project, file] = [PROJECT, "Program.cs"].map(|name| path_in(&folder, name));
    let removal = EntryRemoval::new([file.clone()]);
    let nothing = || ChangedFiles::on_disk([]);

    // Act
    let revisions = session.compare(&nothing().with_removed_entries(project, removal.clone()));
    let of_another = session.compare(&nothing().with_removed_entries(path_in(&folder, "Other.csproj"), removal));

    // Assert
    let mut followed = session.clone();
    assert!(revisions.iter().all(|revision| followed.revise(revision)));
    let has_file =
        |looked_at: &SolutionSession| looked_at.evaluated_projects().any(|evaluated| evaluated.items.iter().any(|item| Path::new(&item.path) == file));
    assert_eq!((revisions.len(), of_another.len()), (1, 0));
    assert_eq!((has_file(&session), has_file(&followed)), (true, false));
    assert_eq!(followed.evaluated_projects().map(|evaluated| evaluated.items.len()).sum::<usize>(), 2);
}

/// Covers FILEOP-170: taking a link out changes the file of its own project alone.
#[test]
fn of_removed_links_when_two_projects_have_the_file_should_change_one() {
    // Arrange
    let folder = TempDir::new().expect("a folder can be made");
    for name in ["A", "B"] {
        fs::create_dir_all(path_in(&folder, name)).expect("the folder can be made");
        let text = r#"<Project><ItemGroup><None Include="..\Shared.txt" Link="Shared.txt" /></ItemGroup></Project>"#;
        fs::write(path_in(&folder, &format!("{name}/{name}.csproj")), text).expect("the file can be written");
    }
    let projects = r#"<Solution><Project Path="A/A.csproj" /><Project Path="B/B.csproj" /></Solution>"#;
    let session = SolutionSession::new(SolutionFile::parse(&path_in(&folder, "Shop.slnx"), projects).expect("the solution is valid"));

    // Act
    let change =
        ProjectFileChange::of_removed_links(&session, &path_in(&folder, "B/B.csproj"), &[path_in(&folder, "Shared.txt")], EncodingDetection::default());

    // Assert
    let change = change.expect("the entry can go").expect("the file has the entry");
    assert_eq!((change.path(), change.after()), (path_in(&folder, "B/B.csproj").as_path(), "<Project></Project>"));
}

/// Covers FILEOP-170: a plan of links deletes nothing and only changes the project file.
#[test]
fn of_links_when_the_project_file_names_the_link_should_only_change_that() {
    // Arrange
    let (folder, session) = desk(false, (LISTING, PLAIN));
    let links = vec![path_in(&folder, "Program.cs")];

    // Act
    let plan = DeletionPlan::of_links(&session, &path_in(&folder, PROJECT), links.clone(), EncodingDetection::default());

    // Assert
    let plan = plan.expect("nothing is in the way");
    assert_eq!((plan.items().len(), plan.file_paths().len(), plan.project_files().len()), (0, 0, 1));
    assert_eq!(plan.links(), links);
}

/// Covers FILEOP-170: a link that the project has, but that its file does not name, cannot be taken out, and the error says which one.
#[test]
fn of_links_when_the_project_file_does_not_name_the_link_should_fail() {
    // Arrange
    let (folder, session) = desk(false, (PLAIN, PLAIN));
    let project_path = path_in(&folder, PROJECT);

    // Act
    let plan = DeletionPlan::of_links(&session, &project_path, vec![path_in(&folder, "Program.cs")], EncodingDetection::default());

    // Assert
    let expected = EntryChangeError::Unclear { path: project_path, item: "Program.cs".to_owned() };
    assert!(matches!(&plan, Err(ItemPlanError::Entry(error)) if *error == expected), "{plan:?}");
}
