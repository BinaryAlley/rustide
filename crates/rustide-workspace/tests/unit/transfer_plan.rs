//! Unit tests for [`TransferPlan`].

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{EvaluatedProject, ItemPattern, ProjectEvaluationOutcome, ProjectItem};
use rustide_text::EncodingDetection;
use tempfile::TempDir;

use crate::{ChangedFiles, ItemPlanError, LinkTransfer, SolutionFile, SolutionSession, Transfer, TransferPlan, fixtures::project_of};

/// The project that lists its files.
const LISTING: &str = "Listing/Listing.csproj";

/// The project that takes its files by a pattern.
const PATTERN: &str = "Pattern/Pattern.csproj";

/// The text of [`LISTING`].
const LISTING_TEXT: &str = r#"<Project>
  <ItemGroup>
    <Compile Include="Models\Order.cs" />
    <Compile Include="Models\Order.Texts.cs">
      <DependentUpon>Order.cs</DependentUpon>
    </Compile>
    <Compile Include="..\shared\One.cs" />
  </ItemGroup>
</Project>
"#;

/// The text of [`PATTERN`].
const PATTERN_TEXT: &str = "<Project>\n</Project>\n";

/// The solution with [`LISTING`] and [`PATTERN`] in a folder of its own.
struct Desk {
    /// The folder.
    folder: TempDir,
    /// The solution.
    session: SolutionSession,
}

impl Desk {
    /// Makes the solution.
    fn new() -> Self {
        let folder = TempDir::new().expect("a folder can be made");
        let solution = format!(r#"<Solution><Project Path="{LISTING}" /><Project Path="{PATTERN}" /></Solution>"#);
        let solution = SolutionFile::parse(&path_in(&folder, "Shop.slnx"), &solution).expect("the solution is valid");
        let mut desk = Self { folder, session: SolutionSession::new(solution) };
        desk.load(
            LISTING,
            LISTING_TEXT,
            &[("Listing/Models/Order.cs", None), ("Listing/Models/Order.Texts.cs", Some("Order.cs")), ("shared/One.cs", None)],
            &[],
        );
        let pattern = ItemPattern { item_type: "Compile".to_owned(), includes: vec!["**/*.cs".to_owned()], excludes: vec!["Left/**".to_owned()] };
        desk.load(PATTERN, PATTERN_TEXT, &[("Pattern/Program.cs", None)], &[pattern]);
        desk
    }

    /// Writes the project file `name` with `text` and lets it have `items`, each with what it is tied to, and `patterns`.
    fn load(&mut self, name: &str, text: &str, items: &[(&str, Option<&str>)], patterns: &[ItemPattern]) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().expect("it is in a folder")).expect("the folder can be made");
        fs::write(&path, text).expect("the file can be written");
        let item = |(name, tie): &(&str, Option<&str>)| ProjectItem {
            item_type: "Compile".to_owned(),
            path: self.path(name).to_string_lossy().into_owned(),
            link: None,
            dependent_upon: tie.map(str::to_owned),
        };
        let project = Box::new(EvaluatedProject {
            items: items.iter().map(item).collect(),
            input_files: Some(vec![path.to_string_lossy().into_owned()]),
            item_patterns: patterns.to_vec(),
            ..project_of(&[])
        });
        self.session.apply_project_outcome(&path, ProjectEvaluationOutcome::Evaluated { project });
    }

    /// Returns the path of `name`, written with `/`.
    fn path(&self, name: &str) -> PathBuf {
        path_in(&self.folder, name)
    }

    /// Returns the paths of each of `pairs`.
    fn paths(&self, pairs: &[(&str, &str)]) -> Vec<(PathBuf, PathBuf)> {
        pairs.iter().map(|(old, new)| (self.path(old), self.path(new))).collect()
    }

    /// Returns the plan for `transfer`.
    fn plan(&self, transfer: &Transfer) -> Result<TransferPlan, ItemPlanError> {
        TransferPlan::new(&self.session, transfer, EncodingDetection::default())
    }

    /// Returns the new text that `plan` has for the project file `name`, if it changes it.
    fn text_after(&self, plan: &TransferPlan, name: &str) -> Option<String> {
        let path = self.path(name);
        plan.project_files().iter().find(|change| change.path() == path).map(|change| change.after().to_owned())
    }

    /// Returns the paths of the items that the project `name` has once `plan` was followed, with `present` and `gone` files.
    fn items_after(&mut self, plan: &TransferPlan, name: &str, (present, gone): (&[PathBuf], &[PathBuf])) -> Vec<PathBuf> {
        let mut changed = ChangedFiles::new(present.to_vec(), gone.to_vec());
        for (project, removal) in plan.without_entry() {
            changed = changed.with_removed_entries(project.clone(), removal.clone());
        }
        for (project, items) in plan.with_entry() {
            changed = changed.with_added_entries(project.clone(), items.clone());
        }
        for revision in self.session.compare(&changed) {
            assert!(self.session.revise(&revision), "nothing else has changed the project");
        }
        let project = self.session.project_state(&self.path(name)).and_then(|state| state.last_evaluated()).expect("the project is loaded");
        project.items.iter().map(|item| PathBuf::from(&item.path)).collect()
    }
}

/// Returns the path of `name`, written with `/`, in `folder`.
fn path_in(folder: &TempDir, name: &str) -> PathBuf {
    name.split('/').fold(folder.path().to_path_buf(), |path, part| path.join(part))
}

/// Covers FILEOP-091 and FILEOP-122: a copy gets an entry where files are listed, with its tie, and none where a pattern takes it.
#[test]
fn new_when_files_are_copied_should_add_entries_only_where_files_are_listed() {
    // Arrange
    let mut desk = Desk::new();
    let pairs = [("Listing/Models/Order.cs", "Listing/Order.cs"), ("Listing/Models/Order.Texts.cs", "Listing/Order.Texts.cs")];
    let listed = Transfer { project: desk.path(LISTING), copied: desk.paths(&pairs), ..Transfer::default() };
    let by_pattern = Transfer { project: desk.path(PATTERN), copied: desk.paths(&[("Listing/Models/Order.cs", "Pattern/Order.cs")]), ..Transfer::default() };

    // Act
    let plan = desk.plan(&listed).expect("nothing is in the way");
    let pattern_plan = desk.plan(&by_pattern).expect("nothing is in the way");

    // Assert
    let text = desk.text_after(&plan, LISTING).expect("the entries are new");
    let new_lines = "    <Compile Include=\"Order.cs\" />\n    <Compile Include=\"Order.Texts.cs\"><DependentUpon>Order.cs</DependentUpon></Compile>\n";
    assert_eq!(text, LISTING_TEXT.replace("  </ItemGroup>", &format!("{new_lines}  </ItemGroup>")));
    let items = desk.items_after(&plan, LISTING, (&[], &[]));
    assert!(items.contains(&desk.path("Listing/Order.cs")) && items.contains(&desk.path("Listing/Models/Order.cs")), "{items:?}");
    assert!(pattern_plan.project_files().is_empty() && pattern_plan.with_entry().is_empty());
}

/// Covers FILEOP-091 and FILEOP-125: a file that moves inside its project keeps its entry in its place, with the new path.
#[test]
fn new_when_a_file_moves_inside_its_project_should_change_its_entry() {
    // Arrange
    let desk = Desk::new();
    let pairs = [("Listing/Models/Order.cs", "Listing/Data/Order.cs"), ("Listing/Models/Order.Texts.cs", "Listing/Data/Order.Texts.cs")];
    let transfer = Transfer { project: desk.path(LISTING), moved: desk.paths(&pairs), ..Transfer::default() };

    // Act
    let plan = desk.plan(&transfer).expect("nothing is in the way");

    // Assert
    assert_eq!(desk.text_after(&plan, LISTING), Some(LISTING_TEXT.replace("Models\\", "Data\\")));
    assert!(plan.with_entry().is_empty() && plan.without_entry().is_empty());
}

/// Covers FILEOP-091 and FILEOP-125: a file that moves to another project leaves the entries of the first one, and one that replaces another gets no second
/// entry.
#[test]
fn new_when_a_file_leaves_its_project_should_take_its_entry_out() {
    // Arrange
    let mut desk = Desk::new();
    let elsewhere = desk.paths(&[("Listing/Models/Order.Texts.cs", "Pattern/Order.Texts.cs")]);
    let transfer = Transfer { project: desk.path(PATTERN), moved: elsewhere.clone(), ..Transfer::default() };
    let replacing = Transfer { project: desk.path(LISTING), moved: desk.paths(&[("Pattern/Program.cs", "Listing/Models/Order.cs")]), ..Transfer::default() };

    // Act
    let plan = desk.plan(&transfer).expect("nothing is in the way");
    let replacing_plan = desk.plan(&replacing).expect("nothing is in the way");

    // Assert
    let text = desk.text_after(&plan, LISTING).expect("the entry goes");
    assert!(!text.contains("Order.Texts.cs") && text.contains("Models\\Order.cs"), "{text}");
    assert_eq!(desk.text_after(&plan, PATTERN), None);
    assert_eq!(desk.text_after(&replacing_plan, LISTING), None);
    let (old, new) = elsewhere.first().cloned().expect("one file moves");
    let items = desk.items_after(&plan, PATTERN, (slice(&new), slice(&old)));
    assert!(items.contains(&new) && !desk.items_after(&plan, LISTING, (&[], &[])).contains(&old));
}

/// Returns `path` as a list of one.
fn slice(path: &PathBuf) -> &[PathBuf] {
    std::slice::from_ref(path)
}

/// Covers FILEOP-036: a link that moves inside its project gets another place in the tree, and one that goes to another project leaves the first one.
#[test]
fn new_when_a_link_moves_should_change_entries_alone() {
    // Arrange
    let mut desk = Desk::new();
    let link = LinkTransfer { from_project: Some(desk.path(LISTING)), path: desk.path("shared/One.cs"), place: "Models/One.cs".to_owned() };
    let inside = Transfer { project: desk.path(LISTING), links: vec![link.clone()], ..Transfer::default() };
    let outside = Transfer { project: desk.path(PATTERN), links: vec![link], ..Transfer::default() };

    // Act
    let inside_plan = desk.plan(&inside).expect("nothing is in the way");
    let outside_plan = desk.plan(&outside).expect("nothing is in the way");

    // Assert
    let entry = r#"<Compile Include="..\shared\One.cs" />"#;
    let placed = r#"<Compile Include="..\shared\One.cs" Link="Models\One.cs" />"#;
    assert_eq!(desk.text_after(&inside_plan, LISTING), Some(LISTING_TEXT.replace(entry, placed)));
    assert_eq!(desk.text_after(&outside_plan, LISTING), Some(LISTING_TEXT.replace(&format!("    {entry}\n"), "")));
    assert!(desk.text_after(&outside_plan, PATTERN).is_some_and(|text| text.contains(placed)));
    let count = desk.items_after(&inside_plan, LISTING, (&[], &[])).len();
    assert_eq!(count, 3, "the link is still one item");
}

/// Covers FILEOP-010, FILEOP-082 and FILEOP-097: what cannot follow is refused as a whole.
#[test]
fn new_when_something_cannot_follow_should_refuse_it() {
    // Arrange
    let mut desk = Desk::new();
    let left_out = Transfer { project: desk.path(PATTERN), copied: desk.paths(&[("Listing/Models/Order.cs", "Pattern/Left/Order.cs")]), ..Transfer::default() };
    let folder = Transfer {
        project: desk.path(PATTERN),
        moved_items: vec![desk.path("Listing")],
        moved_folders: desk.paths(&[("Listing", "Pattern/Listing")]),
        ..Transfer::default()
    };
    let moving = Transfer { project: desk.path(PATTERN), moved: desk.paths(&[("Listing/Models/Order.cs", "Pattern/Order.cs")]), ..Transfer::default() };

    // Act
    let refusals = [desk.plan(&left_out), desk.plan(&folder)].map(|plan| plan.err());
    desk.load(LISTING, "<Project><ItemGroup><Compile Include=\"$(Folder)\\Order.cs\" /></ItemGroup></Project>", &[("Listing/Models/Order.cs", None)], &[]);
    let unclear = desk.plan(&moving).err();

    // Assert
    let [left_out, folder] = refusals;
    assert!(matches!(left_out, Some(ItemPlanError::FolderLeftOut { .. })), "{left_out:?}");
    assert!(matches!(folder, Some(ItemPlanError::WouldChange { .. })), "{folder:?}");
    assert!(unclear.as_ref().is_some_and(|error| error.path() == Path::new(&desk.path(LISTING))), "{unclear:?}");
}

/// Covers SECTX-041 and FILEOP-224: in a project that lists its files, what comes into a folder that is not in the project gets no entry while all files are
/// shown, and a file that is moved there loses its own.
#[test]
fn new_when_the_folder_of_a_listing_project_is_outside_should_write_no_entry() {
    // Arrange
    let mut desk = Desk::new();
    let into = |desk: &Desk, moved: &[(&str, &str)], copied: &[(&str, &str)]| Transfer {
        project: desk.path(LISTING),
        folder: desk.path("Listing/Old"),
        moved: desk.paths(moved),
        copied: desk.paths(copied),
        ..Transfer::default()
    };
    let copying = into(&desk, &[], &[("Pattern/Program.cs", "Listing/Old/Program.cs")]);
    let moving = into(&desk, &[("Listing/Models/Order.Texts.cs", "Listing/Old/Order.Texts.cs")], &[]);
    let not_shown = desk.plan(&copying).expect("nothing is in the way");
    let listing = desk.path(LISTING);
    desk.session.show_all_files(&listing);

    // Act
    let copied = desk.plan(&copying).expect("nothing is in the way");
    let moved = desk.plan(&moving).expect("nothing is in the way");

    // Assert
    assert!(desk.text_after(&not_shown, LISTING).is_some_and(|text| text.contains("Old\\Program.cs")));
    assert_eq!((copied.project_files().len(), copied.with_entry().len()), (0, 0));
    let text = desk.text_after(&moved, LISTING).expect("the entry goes");
    assert!(!text.contains("Order.Texts.cs") && text.contains("Models\\Order.cs"), "{text}");
}
