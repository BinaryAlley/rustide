//! Unit tests for what Exclude From Project and Include In Project write (specs/solution-explorer/file-operations.md, FILEOP-220 and FILEOP-221).

use std::{fs, path::PathBuf};

use rustide_host_protocol::{EvaluatedProject, ItemPattern, ProjectEvaluationOutcome, ProjectItem};
use rustide_text::EncodingDetection;
use tempfile::TempDir;

use super::patterns_after;
use crate::{ItemPlanError, SolutionFile, SolutionSession, TransferPlan, fixtures::project_of};

/// The text of the project file without any entry.
const PLAIN: &str = "<Project Sdk=\"Sample.Sdk\">\n\n  <PropertyGroup>\n    <Nullable>enable</Nullable>\n  </PropertyGroup>\n\n</Project>\n";

/// A solution with the project `Garden`, in a folder of its own.
struct Desk {
    /// The folder.
    folder: TempDir,
    /// The solution.
    session: SolutionSession,
}

impl Desk {
    /// Makes the project with `text` in its file, the files `files`, and `excludes` that its patterns leave out.
    fn new(text: &str, files: &[(&str, &str)], excludes: &[&str]) -> Self {
        let pattern = |item_type: &str, include: &str| ItemPattern {
            item_type: item_type.to_owned(),
            includes: vec![include.to_owned()],
            excludes: excludes.iter().map(|exclude| (*exclude).to_owned()).collect(),
        };
        Self::with_patterns(text, files, vec![pattern("Compile", "**/*.cs"), pattern("None", "**/*.txt")])
    }

    /// Makes the project with `text` in its file, the files `files`, each with the type of its item, and `item_patterns`.
    fn with_patterns(text: &str, files: &[(&str, &str)], item_patterns: Vec<ItemPattern>) -> Self {
        let folder = TempDir::new().expect("a folder can be made");
        let project_path = folder.path().join("Garden").join("Garden.csproj");
        fs::create_dir_all(folder.path().join("Garden")).expect("the folder can be made");
        fs::write(&project_path, text).expect("the file can be written");
        let solution = SolutionFile::parse(&folder.path().join("Garden.slnx"), r#"<Solution><Project Path="Garden/Garden.csproj" /></Solution>"#);
        let mut desk = Self { folder, session: SolutionSession::new(solution.expect("the solution is valid")) };
        let item = |(name, item_type): &(&str, &str)| ProjectItem {
            item_type: (*item_type).to_owned(),
            path: desk.path(name).to_string_lossy().into_owned(),
            link: None,
            dependent_upon: None,
        };
        let items = files.iter().map(item).collect();
        let input_files = Some(vec![project_path.to_string_lossy().into_owned()]);
        let project = Box::new(EvaluatedProject { items, input_files, item_patterns, ..project_of(&[]) });
        desk.session.apply_project_outcome(&project_path, ProjectEvaluationOutcome::Evaluated { project });
        desk
    }

    /// Lets the project import `shared.props` with `text`, which lies beside its file.
    fn import(&mut self, text: &str) {
        let (project_path, imported) = (self.path("Garden.csproj"), self.path("shared.props"));
        fs::write(&imported, text).expect("the file can be written");
        let mut project = Box::new(EvaluatedProject::clone(self.session.evaluated_projects().next().expect("the project is there")));
        project.input_files = Some([&project_path, &imported].map(|path| path.to_string_lossy().into_owned()).to_vec());
        self.session.apply_project_outcome(&project_path, ProjectEvaluationOutcome::Evaluated { project });
    }

    /// Returns the path of `name`, written with `/` from the folder of the project.
    fn path(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.folder.path().join("Garden"), |path, part| path.join(part))
    }

    /// Returns `names` as a plan takes them. Those that end in `/` are folders.
    fn items(&self, names: &[&str]) -> Vec<(PathBuf, bool)> {
        names.iter().map(|name| (self.path(name.trim_end_matches('/')), name.ends_with('/'))).collect()
    }

    /// Returns the plan that takes `names` out of the project.
    fn exclude(&self, names: &[&str]) -> Result<TransferPlan, ItemPlanError> {
        TransferPlan::of_exclusion(&self.session, &self.path("Garden.csproj"), &self.items(names), EncodingDetection::default())
    }

    /// Returns the plan that takes `names` into the project.
    fn include(&self, names: &[&str]) -> Result<TransferPlan, ItemPlanError> {
        TransferPlan::of_inclusion(&self.session, &self.path("Garden.csproj"), &self.items(names), EncodingDetection::default())
    }
}

/// Returns the text that `plan` writes, or an empty one when it writes none.
fn text_of(plan: Result<TransferPlan, ItemPlanError>) -> String {
    let made = plan.expect("nothing is in the way");
    made.project_files().first().map(|change| change.after().to_owned()).unwrap_or_default()
}

/// Returns [`PLAIN`] with `groups` behind its property group, each with its lines.
fn with_groups(groups: &[&[&str]]) -> String {
    let group = |lines: &&[&str]| {
        let inner: String = lines.iter().map(|line| format!("    {line}\n")).collect();
        format!("\n  <ItemGroup>\n{inner}  </ItemGroup>\n")
    };
    let written: String = groups.iter().map(group).collect();
    PLAIN.replace("  </PropertyGroup>\n", &format!("  </PropertyGroup>\n{written}"))
}

/// Covers FILEOP-220: what a pattern takes gets an entry in the kind that the pattern gives it, and a folder one for each of three kinds in one group.
#[test]
fn of_exclusion_when_patterns_take_the_items_should_write_entries_that_take_them_out() {
    let cases: [(&[&str], &[&str]); 4] = [
        (&["Fruit/Pear.cs"], &[r#"<Compile Remove="Fruit\Pear.cs" />"#]),
        (&["words.txt"], &[r#"<None Remove="words.txt" />"#]),
        (&["Fruit/Pear.cs", "Fruit/Plum.cs"], &[r#"<Compile Remove="Fruit\Pear.cs" />"#, r#"<Compile Remove="Fruit\Plum.cs" />"#]),
        (&["Fruit/", "Fruit/Pear.cs"], &[r#"<Compile Remove="Fruit\**" />"#, r#"<EmbeddedResource Remove="Fruit\**" />"#, r#"<None Remove="Fruit\**" />"#]),
    ];
    let files = [("Fruit/Pear.cs", "Compile"), ("Fruit/Plum.cs", "Compile"), ("words.txt", "None")];
    for (names, lines) in cases {
        // Arrange
        let desk = Desk::new(PLAIN, &files, &[]);

        // Act
        let plan = desk.exclude(names);

        // Assert
        assert_eq!(text_of(plan), with_groups(&[lines]), "items: {names:?}");
    }
}

/// Covers FILEOP-220: a second file of the same kind joins the group of the first.
#[test]
fn of_exclusion_when_one_of_the_kind_is_out_already_should_join_its_group() {
    // Arrange
    let desk = Desk::new(&with_groups(&[&[r#"<Compile Remove="Apple.cs" />"#]]), &[("Pear.cs", "Compile")], &["Apple.cs"]);

    // Act
    let plan = desk.exclude(&["Pear.cs"]);

    // Assert
    assert_eq!(text_of(plan), with_groups(&[&[r#"<Compile Remove="Apple.cs" />"#, r#"<Compile Remove="Pear.cs" />"#]]));
}

/// Covers FILEOP-220: the entry of a file in an excluded folder goes, and a folder entry keeps the folder only while nothing else of the project is in it.
#[test]
fn of_exclusion_when_an_entry_includes_the_file_should_take_it_away_and_keep_the_folder() {
    let removes: &[&str] = &[r#"<Compile Remove="Plants\**" />"#];
    let fern = r#"<Compile Include="Plants\Fern.cs" />"#;
    let moss = r#"<Compile Include="Plants\Moss.cs" />"#;
    let cases: [(&[&str], &[&str]); 2] = [(&[fern], &[r#"<Folder Include="Plants\" />"#]), (&[fern, moss], &[moss])];
    for (before, after) in cases {
        // Arrange
        let files: Vec<(&str, &str)> = [("Plants/Fern.cs", "Compile"), ("Plants/Moss.cs", "Compile")].into_iter().take(before.len()).collect();
        let desk = Desk::new(&with_groups(&[removes, before]), &files, &["Plants/**"]);

        // Act
        let plan = desk.exclude(&["Plants/Fern.cs"]);

        // Assert
        assert_eq!(text_of(plan), with_groups(&[removes, after]), "entries before: {before:?}");
    }
}

/// Covers FILEOP-220: an exclusion from one kind that belongs to an entry of another one stays, or the pattern would take the file again.
#[test]
fn of_exclusion_when_the_file_has_another_kind_than_its_pattern_should_keep_what_takes_it_out_of_that() {
    // Arrange
    let out: &[&str] = &[r#"<None Remove="words.txt" />"#];
    let text = with_groups(&[out, &[r#"<Content Include="words.txt" />"#]]);
    let desk = Desk::new(&text, &[("words.txt", "Content")], &["words.txt"]);

    // Act
    let plan = desk.exclude(&["words.txt"]);

    // Assert
    assert_eq!(text_of(plan), with_groups(&[out]));
}

/// Covers FILEOP-220: a folder that only a folder entry keeps loses that.
#[test]
fn of_exclusion_when_a_folder_entry_keeps_an_excluded_folder_should_take_the_entry_away() {
    // Arrange
    let out: &[&str] = &[r#"<Compile Remove="Plants\**" />"#];
    let desk = Desk::new(&with_groups(&[out, &[r#"<Folder Include="Plants\" />"#]]), &[("Plants", "Folder")], &["Plants/**"]);

    // Act
    let plan = desk.exclude(&["Plants/"]);

    // Assert
    assert_eq!(text_of(plan), with_groups(&[out]));
}

/// Covers FILEOP-220: an exclusion counts only behind the pattern that takes the file.
#[test]
fn of_exclusion_when_the_file_itself_has_the_pattern_should_stand_behind_it() {
    // Arrange
    let text = "<Project>\n  <PropertyGroup />\n  <ItemGroup>\n    <Compile Include=\"**\\*.cs\" />\n  </ItemGroup>\n</Project>\n";
    let desk = Desk::new(text, &[("Pear.cs", "Compile")], &[]);

    // Act
    let after = text_of(desk.exclude(&["Pear.cs"]));

    // Assert
    let places = ["**\\*.cs", "Remove=\"Pear.cs\""].map(|part| after.find(part));
    assert!(places[0].is_some() && places[0] < places[1], "text: {after}");
}

/// Covers FILEOP-221: the entry goes, and the project file is as it was before the exclusion.
#[test]
fn of_inclusion_when_an_entry_takes_the_item_out_should_leave_the_file_as_it_was() {
    let without_blank_lines = PLAIN.replace("\n\n", "\n");
    let cases = [("Pear.cs", "Pear.cs", PLAIN), ("Fruit/", "Fruit/**", PLAIN), ("words.txt", "words.txt", without_blank_lines.as_str())];
    for (name, exclude, before) in cases {
        // Arrange
        let files = [("Pear.cs", "Compile"), ("Fruit/Plum.cs", "Compile"), ("words.txt", "None")];
        let excluded = text_of(Desk::new(before, &files, &[]).exclude(&[name]));
        let desk = Desk::new(&excluded, &[], &[exclude]);

        // Act
        let plan = desk.include(&[name]);

        // Assert
        assert_ne!(excluded, before, "item: {name}");
        assert_eq!(text_of(plan), before, "item: {name}");
    }
}

/// Covers FILEOP-221: a file in an excluded folder gets an entry behind the exclusions, which stay, and so does an empty folder in one.
#[test]
fn of_inclusion_when_the_folder_stays_out_should_write_an_entry_for_the_item() {
    let out: &[&str] = &[r#"<Compile Remove="Plants\**" />"#, r#"<EmbeddedResource Remove="Plants\**" />"#, r#"<None Remove="Plants\**" />"#];
    let cases = [("Plants/Fern.cs", r#"<Compile Include="Plants\Fern.cs" />"#), ("Plants/Empty/", r#"<Folder Include="Plants\Empty\" />"#)];
    for (name, line) in cases {
        // Arrange
        let desk = Desk::new(&with_groups(&[out]), &[], &["Plants/**"]);

        // Act
        let plan = desk.include(&[name]);

        // Assert
        assert_eq!(text_of(plan), with_groups(&[out, &[line]]), "item: {name}");
    }
}

/// Covers FILEOP-221: a list keeps what else it takes out, and an exclusion of one file stays when its folder comes back.
#[test]
fn of_inclusion_when_other_things_are_out_too_should_leave_them_out() {
    let cases = [
        ("Pear.cs", r#"<Compile Remove="Apple.cs;Pear.cs" />"#, r#"<Compile Remove="Apple.cs" />"#),
        ("Fruit/", r#"<Compile Remove="Fruit\Plum.cs;Fruit\**" />"#, r#"<Compile Remove="Fruit\Plum.cs" />"#),
    ];
    for (name, before, after) in cases {
        // Arrange
        let desk = Desk::new(&with_groups(&[&[before]]), &[], &["Apple.cs", "Pear.cs", "Fruit/Plum.cs", "Fruit/**"]);

        // Act
        let plan = desk.include(&[name]);

        // Assert
        assert_eq!(text_of(plan), with_groups(&[&[after]]), "item: {name}");
    }
}

/// Covers FILEOP-097: a project file that is no valid XML is refused.
#[test]
fn of_exclusion_when_the_project_file_is_no_valid_xml_should_be_refused() {
    // Arrange
    let desk = Desk::new("<Project><ItemGroup></Project>", &[("Pear.cs", "Compile")], &[]);

    // Act
    let plan = desk.exclude(&["Pear.cs"]);

    // Assert
    assert!(matches!(plan, Err(ItemPlanError::Entry(_))), "plan: {plan:?}");
}

/// Covers FILEOP-012 and FILEOP-223: what a project file takes out from now on is an exclusion of the patterns of that kind alone, and what it takes out no
/// more is none, but for what another file takes out too.
#[test]
fn patterns_after_when_exclusions_change_should_follow_them_in_their_kind() {
    // Arrange
    let pattern = |item_type: &str, excludes: &[&str]| ItemPattern {
        item_type: item_type.to_owned(),
        includes: vec!["**/*".to_owned()],
        excludes: excludes.iter().map(|&exclude| exclude.to_owned()).collect(),
    };
    let patterns = [pattern("Compile", &["bin/**", "Old.cs", "old.cs"]), pattern("None", &["Old.cs"])];
    let before = with_groups(&[&[r#"<Compile Remove="Old.cs" />"#]]);
    let after = with_groups(&[&[r#"<Compile Remove="Sub\New.cs; $(Other)" />"#]]);

    // Act
    let changed = patterns_after(&patterns, &before, &after);
    let same = patterns_after(&patterns, &before, &before.replace("Old.cs", "OLD.cs"));

    // Assert
    assert_eq!(changed, Some(vec![pattern("Compile", &["bin/**", "old.cs", "Sub\\New.cs"]), pattern("None", &["Old.cs"])]));
    assert_eq!(same, None);
}

/// Covers FILEOP-092, FILEOP-096 and FILEOP-221: an entry in a file that the project imports is not changed, whether it brings the item in or takes it out,
/// and one such item among several stops all of them.
#[test]
fn of_exclusion_and_of_inclusion_when_an_imported_file_names_the_item_should_be_refused_with_its_name() {
    let brings_in = r#"<Project><ItemGroup><Compile Include="Fruit\Pear.cs" /></ItemGroup></Project>"#;
    let takes_out = r#"<Project><ItemGroup><Compile Remove="Fruit\Pear.cs" /></ItemGroup></Project>"#;
    let file = "Pear.cs is named in shared.props. Change it there first.";
    let cases: [(&str, bool, &[&str], &str); 4] = [
        (brings_in, true, &["Fruit/Pear.cs"], file),
        (brings_in, true, &["words.txt", "Fruit/Pear.cs"], file),
        (brings_in, true, &["Fruit/"], "Fruit is named in shared.props. Change it there first."),
        (takes_out, false, &["Fruit/Pear.cs"], file),
    ];
    for (imported, is_exclusion, names, expected) in cases {
        // Arrange
        let files = [("words.txt", "None"), ("Fruit/Pear.cs", "Compile")];
        let (count, excludes): (usize, &[&str]) = if is_exclusion { (2, &[]) } else { (1, &["Fruit/Pear.cs"]) };
        let mut desk = Desk::new(PLAIN, &files[..count], excludes);
        desk.import(imported);

        // Act
        let plan = if is_exclusion { desk.exclude(names) } else { desk.include(names) };

        // Assert
        let refusal = plan.map(|_| "a plan".to_owned()).unwrap_or_else(|error| error.to_string());
        assert_eq!(refusal, expected, "exclusion: {is_exclusion}, items: {names:?}");
    }
}

/// Covers FILEOP-092 and FILEOP-220: an item goes out whatever the configuration is, so its entry does not join a group with a condition, which stays as it is.
#[test]
fn of_exclusion_when_a_group_of_the_kind_has_a_condition_should_not_join_it() {
    // Arrange
    let group = "  <ItemGroup Condition=\"'$(Configuration)' == 'Debug'\">\n    <Compile Remove=\"Apple.cs\" />\n  </ItemGroup>\n";
    let text = PLAIN.replace("</Project>", &format!("{group}\n</Project>"));
    let desk = Desk::new(&text, &[("Pear.cs", "Compile")], &["Apple.cs"]);

    // Act
    let after = text_of(desk.exclude(&["Pear.cs"]));

    // Assert
    assert!(after.contains(group), "text: {after}");
    assert_eq!(after.matches(r#"<Compile Remove="Pear.cs" />"#).count(), 1, "text: {after}");
}

/// Covers FILEOP-092 and FILEOP-221: an entry inside a condition is changed where it is, and the others in its group, its condition and its comment stay.
#[test]
fn of_inclusion_when_the_entry_stands_in_a_condition_should_take_it_away_there() {
    // Arrange
    let entry = "    <Compile Remove=\"Pear.cs\" />\n";
    let rest = "    <!-- not now: <Compile Remove=\"Pear.cs\" /> -->\n    <Compile Remove=\"Apple.cs\" />\n";
    let group = format!("  <ItemGroup Condition=\"'$(Configuration)' == 'Debug'\">\n{entry}{rest}  </ItemGroup>\n\n</Project>");
    let text = PLAIN.replace("</Project>", &group);
    let desk = Desk::new(&text, &[], &["Apple.cs", "Pear.cs"]);

    // Act
    let after = text_of(desk.include(&["Pear.cs"]));

    // Assert
    assert_eq!(after, text.replacen(entry, "", 1));
}

/// Covers FILEOP-096: however many items of a project go out or come in, its file is written once.
#[test]
fn of_exclusion_and_of_inclusion_when_there_are_a_thousand_items_should_change_one_file_once() {
    // Arrange
    let names: Vec<String> = (0..1_000).map(|number| format!("Item{number:04}.cs")).collect();
    let items: Vec<&str> = names.iter().map(String::as_str).collect();
    let files: Vec<(&str, &str)> = items.iter().map(|name| (*name, "Compile")).collect();

    // Act
    let out = Desk::new(PLAIN, &files, &[]).exclude(&items).expect("nothing is in the way");
    let text = out.project_files().first().map(|change| change.after().to_owned()).unwrap_or_default();
    let back = Desk::new(&text, &[], &items).include(&items).expect("nothing is in the way");

    // Assert
    assert_eq!((out.project_files().len(), back.project_files().len()), (1, 1));
    assert_eq!(text.matches("<Compile Remove=\"Item").count(), items.len());
    assert_eq!(back.project_files().first().map(|change| change.after()), Some(PLAIN));
}
