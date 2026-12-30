//! Unit tests for what stays outside of the projects when it gets another name or place (specs/solution-explorer/file-operations.md, FILEOP-223).

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{EvaluatedProject, ItemPattern, ProjectEvaluationOutcome, ProjectItem};
use rustide_text::EncodingDetection;
use tempfile::TempDir;

use crate::{ChangedFiles, ProjectFileChange, RenamePlan, SolutionFile, SolutionSession, Transfer, TransferPlan, fixtures::project_of};

/// The project that takes its files by patterns.
const GARDEN: &str = "Garden/Garden.csproj";

/// The project that lists its files.
const LISTING: &str = "Listing/Listing.csproj";

/// The entries of [`GARDEN`]: one file and one folder are out.
const ENTRIES: [&str; 3] = [r#"<None Remove="words.txt" />"#, r#"<Compile Remove="Fruit\Pear.cs" />"#, r#"<Compile Remove="Plants\**" />"#];

/// A solution with [`GARDEN`] and [`LISTING`] in a folder of its own.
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
        let solution = format!(r#"<Solution><Project Path="{GARDEN}" /><Project Path="{LISTING}" /></Solution>"#);
        let solution = SolutionFile::parse(&folder.path().join("Shop.slnx"), &solution).expect("the solution is valid");
        let mut desk = Self { folder, session: SolutionSession::new(solution) };
        let pattern = |item_type: &str, include: &str, excludes: &[&str]| ItemPattern {
            item_type: item_type.to_owned(),
            includes: vec![include.to_owned()],
            excludes: excludes.iter().map(|&exclude| exclude.to_owned()).collect(),
        };
        let compiled = pattern("Compile", "**/*.cs", &["bin/**", "Fruit\\Pear.cs", "Plants\\**"]);
        let others = pattern("None", "**/*.txt", &["bin/**", "words.txt"]);
        desk.load(GARDEN, &text_with(&ENTRIES), &["Garden/Fruit/Plum.cs", "Garden/notes.txt"], vec![compiled, others]);
        desk.load(LISTING, &text_with(&[r#"<Compile Include="One.cs" />"#]), &["Listing/One.cs"], Vec::new());
        desk
    }

    /// Writes the project file `name` with `text` and lets it have `files` and `item_patterns`.
    fn load(&mut self, name: &str, text: &str, files: &[&str], item_patterns: Vec<ItemPattern>) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().expect("it is in a folder")).expect("the folder can be made");
        fs::write(&path, text).expect("the file can be written");
        let item = |file: &&str| ProjectItem {
            item_type: if Path::new(file).extension().is_some_and(|extension| extension == "cs") { "Compile" } else { "None" }.to_owned(),
            path: self.path(file).to_string_lossy().into_owned(),
            link: None,
            dependent_upon: None,
        };
        let items = files.iter().map(item).collect();
        let input_files = Some(vec![path.to_string_lossy().into_owned()]);
        let project = Box::new(EvaluatedProject { items, input_files, item_patterns, ..project_of(&[]) });
        self.session.apply_project_outcome(&path, ProjectEvaluationOutcome::Evaluated { project });
    }

    /// Returns the path of `name`, written with `/`.
    fn path(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.folder.path().to_path_buf(), |path, part| path.join(part))
    }

    /// Returns the text that `changes` have for the project file `name`, or the one that it has.
    fn text_after(&self, changes: &[ProjectFileChange], name: &str) -> String {
        let path = self.path(name);
        let change = changes.iter().find(|change| change.path() == path);
        change.map_or_else(|| fs::read_to_string(&path).unwrap_or_default(), |change| change.after().to_owned())
    }

    /// Returns the plan that renames `old`, a folder when it ends in `/`, to `new_name`.
    fn rename(&self, old: &str, new_name: &str) -> RenamePlan {
        let path = self.path(old.trim_end_matches('/'));
        RenamePlan::new(&self.session, &path, new_name, old.ends_with('/'), EncodingDetection::default()).expect("nothing is in the way")
    }

    /// Returns the plan that copies the files of `pairs`, of which `chosen` were chosen, into [`GARDEN`].
    fn copy(&self, pairs: &[(&str, &str)], chosen: &[&str]) -> TransferPlan {
        self.transfer(&Transfer {
            project: self.path(GARDEN),
            copied: pairs.iter().map(|(old, new)| (self.path(old), self.path(new))).collect(),
            chosen: chosen.iter().map(|name| self.path(name)).collect(),
            ..Transfer::default()
        })
    }

    /// Returns the plan for `transfer`.
    fn transfer(&self, transfer: &Transfer) -> TransferPlan {
        TransferPlan::new(&self.session, transfer, EncodingDetection::default()).expect("nothing is in the way")
    }

    /// Has [`GARDEN`] show all files.
    fn show_all(&mut self) {
        let project = self.path(GARDEN);
        self.session.show_all_files(&project);
    }
}

/// Returns the text of a project file with `entries` in one group.
fn text_with(entries: &[&str]) -> String {
    let lines: String = entries.iter().flat_map(|entry| ["    ", *entry, "\n"]).collect();
    format!("<Project>\n  <ItemGroup>\n{lines}  </ItemGroup>\n</Project>\n")
}

/// Returns which of `entries` stand in `text` exactly once.
fn has_once(text: &str, entries: &[&str]) -> Vec<bool> {
    entries.iter().map(|entry| text.matches(entry).count() == 1).collect()
}

/// Covers FILEOP-223: the entry gets the new name, and the one of the new kind after a new extension.
#[test]
fn rename_when_the_file_is_out_should_keep_it_out() {
    for (old, new_name, before, after) in [
        ("Garden/Fruit/Pear.cs", "Apple.cs", ENTRIES[1], r#"<Compile Remove="Fruit\Apple.cs" />"#),
        ("Garden/words.txt", "terms.txt", ENTRIES[0], r#"<None Remove="terms.txt" />"#),
        ("Garden/words.txt", "words.cs", "words.txt", r#"<Compile Remove="words.cs" />"#),
    ] {
        // Arrange
        let desk = Desk::new();

        // Act
        let plan = desk.rename(old, new_name);

        // Assert
        let text = desk.text_after(plan.project_files(), GARDEN);
        assert_eq!(has_once(&text, &[before, after]), [false, true], "{old} to {new_name}: {text}");
        assert!(!text.contains(r#"<None Remove="words.cs" />"#), "{old} to {new_name}: {text}");
    }
}

/// Covers FILEOP-223: what a project includes gets no exclusion, and neither does what no pattern takes under the new name.
#[test]
fn rename_when_nothing_would_come_in_should_write_nothing() {
    for (old, new_name) in [("Garden/notes.txt", "terms.txt"), ("Garden/bin/a.cs", "b.cs"), ("Garden/bin/obj/", "other"), ("Listing/Two.cs", "Three.cs")] {
        // Arrange
        let desk = Desk::new();

        // Act
        let plan = desk.rename(old, new_name);

        // Assert
        assert_eq!(plan.project_files(), [], "{old} to {new_name}");
    }
}

/// Covers FILEOP-223: the pattern of an excluded folder follows its name, and a folder that a pattern of nobody's own leaves out gets entries.
#[test]
fn rename_when_the_folder_is_out_should_keep_it_out() {
    // Arrange
    let desk = Desk::new();

    // Act
    let [excluded, output] = [("Garden/Plants/", "Herbs"), ("Garden/bin/", "output")].map(|(old, new_name)| desk.rename(old, new_name));

    // Assert
    let text = desk.text_after(excluded.project_files(), GARDEN);
    assert_eq!(has_once(&text, &[r#"<Compile Remove="Herbs\**" />"#, "Plants"]), [true, false], "{text}");
    let output_text = desk.text_after(output.project_files(), GARDEN);
    let entries = [r#"<Compile Remove="output\**" />"#, r#"<EmbeddedResource Remove="output\**" />"#, r#"<None Remove="output\**" />"#];
    assert_eq!(has_once(&output_text, &entries), [true; 3], "{output_text}");
}

/// Covers FILEOP-223: a copy of what is out is out too, while the original keeps its entry; what the project includes comes in.
#[test]
fn copy_when_the_file_is_out_should_keep_it_out() {
    // Arrange
    let mut desk = Desk::new();
    desk.show_all();
    let pairs = [("Garden/Fruit/Pear.cs", "Garden/Pear.cs"), ("Garden/Fruit/Plum.cs", "Garden/Plum.cs")];

    // Act
    let plan = desk.copy(&pairs, &["Garden/Fruit/Pear.cs", "Garden/Fruit/Plum.cs"]);

    // Assert
    let text = desk.text_after(plan.project_files(), GARDEN);
    assert_eq!(has_once(&text, &[r#"<Compile Remove="Pear.cs" />"#, ENTRIES[1]]), [true, true], "{text}");
    assert!(!text.contains("Plum.cs"), "{text}");
}

/// Covers FILEOP-223: the excluded files in a copied folder of the project are out in the copy, by one entry for a whole folder that is out, also while the
/// project does not show all files.
#[test]
fn copy_when_a_folder_has_excluded_files_should_keep_these_out() {
    // Arrange
    let mut desk = Desk::new();
    let pattern = |excludes: &[&str]| ItemPattern {
        item_type: "Compile".to_owned(),
        includes: vec!["**/*.cs".to_owned()],
        excludes: excludes.iter().map(|&exclude| exclude.to_owned()).collect(),
    };
    desk.load(GARDEN, &text_with(&[ENTRIES[1]]), &["Garden/Fruit/Plum.cs"], vec![pattern(&["Fruit\\Pear.cs", "Fruit\\Old\\**"])]);
    let names = ["Pear.cs", "Plum.cs", "Old/One.cs", "Old/More/Two.cs"];
    let pairs = names.map(|name| (format!("Garden/Fruit/{name}"), format!("Garden/Copy/{name}")));
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(old, new)| (old.as_str(), new.as_str())).collect();

    // Act
    let plan = desk.copy(&pairs, &["Garden/Fruit"]);

    // Assert
    let text = desk.text_after(plan.project_files(), GARDEN);
    assert_eq!(has_once(&text, &[r#"<Compile Remove="Copy\Pear.cs" />"#, r#"<Compile Remove="Copy\Old\**" />"#]), [true, true], "{text}");
    assert!(!text.contains("One.cs") && !text.contains("Two.cs") && !text.contains("Plum.cs"), "{text}");
}

/// Covers FILEOP-223: a file that was chosen where no row says that it is out comes in, and so does one that is added as an existing item.
#[test]
fn copy_when_the_file_was_chosen_elsewhere_should_take_it_in() {
    // Arrange
    let mut desk = Desk::new();
    let pair = [("Garden/Fruit/Pear.cs", "Garden/Pear.cs")];

    // Act
    let not_shown = desk.copy(&pair, &["Garden/Fruit/Pear.cs"]);
    desk.show_all();
    let added = desk.transfer(&Transfer {
        project: desk.path(GARDEN),
        copied: vec![(desk.path("Garden/Fruit/Pear.cs"), desk.path("Garden/Pear.cs"))],
        chosen: vec![desk.path("Garden/Fruit/Pear.cs")],
        takes_in_left_out: true,
        ..Transfer::default()
    });

    // Assert
    assert_eq!((not_shown.project_files().len(), added.project_files().len()), (0, 0));
}

/// Covers FILEOP-223: in a project that lists its files, what is out gets no entry when it is copied there.
#[test]
fn copy_when_the_project_lists_its_files_should_write_no_entry() {
    // Arrange
    let mut desk = Desk::new();
    desk.show_all();

    // Act
    let plan = desk.transfer(&Transfer {
        project: desk.path(LISTING),
        copied: ["Pear.cs", "Plum.cs"].map(|name| (desk.path(&format!("Garden/Fruit/{name}")), desk.path(&format!("Listing/{name}")))).to_vec(),
        chosen: ["Pear.cs", "Plum.cs"].map(|name| desk.path(&format!("Garden/Fruit/{name}"))).to_vec(),
        ..Transfer::default()
    });

    // Assert
    let text = desk.text_after(plan.project_files(), LISTING);
    assert_eq!((text.contains("Pear.cs"), text.contains("Plum.cs")), (false, true), "{text}");
}

/// Covers FILEOP-223 and FILEOP-012: once the project file is written, the project does not take the file by its pattern, before it was read again too.
#[test]
fn compare_when_a_file_that_is_out_was_renamed_should_not_take_it_in() {
    // Arrange
    let mut desk = Desk::new();
    let plan = desk.rename("Garden/Fruit/Pear.cs", "Apple.cs");
    let new = desk.path("Garden/Fruit/Apple.cs");
    let changed = ChangedFiles::new([new.clone()], [desk.path("Garden/Fruit/Pear.cs")]).with_project_files(plan.project_files().iter().cloned());

    // Act
    for revision in desk.session.compare(&changed) {
        assert!(desk.session.revise(&revision), "nothing else has changed the project");
    }
    let later = desk.session.compare(&ChangedFiles::new([new.clone()], []));

    // Assert
    let project = desk.session.project_state(&desk.path(GARDEN)).and_then(|state| state.last_evaluated()).expect("the project is loaded");
    assert!(!project.items.contains(&new) && project.items.contains(&desk.path("Garden/Fruit/Plum.cs")));
    assert!(later.is_empty(), "{later:?}");
}

/// Covers FILEOP-223: a watch of the folders can report the new name before Rustide has taken in what it wrote into the project file, and the pattern takes the
/// file then. The file is out again as soon as the entry is known, and what the project includes stays.
#[test]
fn compare_when_a_file_that_is_out_was_seen_before_its_entry_should_put_it_out_again() {
    // Arrange
    let mut desk = Desk::new();
    let plan = desk.rename("Garden/Fruit/Pear.cs", "Apple.cs");
    let new = desk.path("Garden/Fruit/Apple.cs");
    let seen = ChangedFiles::new([new.clone()], [desk.path("Garden/Fruit/Pear.cs")]);
    let has_new = |session: &SolutionSession, project: &Path| {
        session.project_state(project).and_then(|state| state.last_evaluated()).is_some_and(|loaded| loaded.items.contains(&new))
    };
    for revision in desk.session.compare(&seen) {
        assert!(desk.session.revise(&revision), "nothing else has changed the project");
    }
    let was_taken = has_new(&desk.session, &desk.path(GARDEN));

    // Act
    for revision in desk.session.compare(&seen.with_project_files(plan.project_files().iter().cloned())) {
        assert!(desk.session.revise(&revision), "nothing else has changed the project");
    }

    // Assert
    assert_eq!((was_taken, has_new(&desk.session, &desk.path(GARDEN))), (true, false));
    let project = desk.session.project_state(&desk.path(GARDEN)).and_then(|state| state.last_evaluated()).expect("the project is loaded");
    assert!(project.items.contains(&desk.path("Garden/Fruit/Plum.cs")) && project.items.contains(&desk.path("Garden/notes.txt")));
}
