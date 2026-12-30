//! Unit tests for [`LoadedProject`].

use std::{
    env, fs,
    path::{Path, PathBuf},
    ptr, slice,
    sync::Arc,
};

use rustide_host_protocol::{EvaluatedProject, ItemPattern, PackageReference, ProjectItem, RestoreFiles, StartTarget};
use rustide_platform::is_same_path;
use tempfile::TempDir;

use crate::{ChangedFiles, LoadedProject, fixtures::project_of};

/// Returns the project file of the project the tests load.
fn project_path() -> PathBuf {
    Path::new("/solutions").join("App").join("App.csproj")
}

/// Returns the evaluation of a project that holds `files`.
fn evaluation_of(files: &[&Path]) -> EvaluatedProject {
    let item = |path: &&Path| ProjectItem { item_type: "Compile".to_owned(), path: path.to_string_lossy().into_owned(), link: None, dependent_upon: None };
    EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: Vec::new(),
        root_namespace: None,
        language_version: None,
        item_patterns: Vec::new(),
        items: files.iter().map(item).collect(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    }
}

#[test]
fn files_when_called_twice_should_return_the_projects_files_collected_once() {
    // Arrange
    let file = Path::new("/solutions").join("App").join("Program.cs");
    let project = LoadedProject::new(project_path(), evaluation_of(&[&file]));
    let first = Arc::clone(project.files());

    // Act
    let second = project.files();

    // Assert
    assert_eq!(second.iter().collect::<Vec<_>>(), [&file]);
    assert!(Arc::ptr_eq(&first, second), "every tree shares one set");
}

#[test]
fn eq_when_only_one_project_collected_its_files_should_compare_what_was_evaluated() {
    // Arrange
    let file = Path::new("/solutions").join("App").join("Program.cs");
    let collected = LoadedProject::new(project_path(), evaluation_of(&[&file]));
    assert_eq!(collected.files().len(), 1);
    let cases = [
        ("the same evaluation", LoadedProject::new(project_path(), evaluation_of(&[&file])), true),
        ("another evaluation", LoadedProject::new(project_path(), evaluation_of(&[])), false),
        ("another project file", LoadedProject::new(project_path().with_file_name("Other.csproj"), evaluation_of(&[&file])), false),
    ];

    for (case, other, expected) in cases {
        // Act
        let is_equal = collected == other;

        // Assert
        assert_eq!(is_equal, expected, "case: {case}");
    }
}

/// Covers FILEOP-012: a file that the project names already, also in another spelling, is not there twice.
#[test]
fn with_items_when_the_project_has_the_file_in_another_spelling_should_follow_the_disk() {
    // Arrange
    let folder = project_path().parent().map_or_default(Path::to_path_buf);
    let listed = folder.join("ORDER.cs");
    let mut evaluation = evaluation_of(&[&listed]);
    evaluation.item_patterns = vec![ItemPattern { item_type: "Compile".to_owned(), includes: vec!["**/*.cs".to_owned()], excludes: Vec::new() }];
    let project = LoadedProject::new(project_path(), evaluation);
    let added = folder.join("Order.cs");

    // Act
    let with_both = project.with_items(&[added.clone(), folder.join("New.cs")], &[]);
    let with_the_same = project.with_items(slice::from_ref(&listed), &[]);

    // Assert
    let count = with_both.map(|both| both.items.len());
    assert_eq!(count, Some(if is_same_path(&listed, &added) { 2 } else { 3 }));
    assert_eq!(with_the_same, None);
}

/// Covers OUTSIDE-066: what a pattern takes comes and goes with the disk; what the project names one by one stays, and so does what no pattern takes.
#[test]
fn following_when_files_came_and_went_should_change_only_what_the_patterns_take() {
    // Arrange
    let folder = project_path().parent().map_or_default(Path::to_path_buf);
    let [kept, gone, listed, new, note, generated] =
        ["Kept.cs", "Gone.cs", "Listed.cs", "New.cs", "note.txt", "obj/Generated.cs"].map(|name| folder.join(name));
    let mut evaluation = evaluation_of(&[&kept, &gone, &listed]);
    evaluation.items.iter_mut().skip(2).for_each(|item| "Content".clone_into(&mut item.item_type));
    let pattern = |item_type: &str, include: &str| ItemPattern {
        item_type: item_type.to_owned(),
        includes: vec![include.to_owned()],
        excludes: vec!["obj/**".to_owned()],
    };
    evaluation.item_patterns = vec![pattern("Compile", "**/*.cs"), pattern("None", "**/*.txt")];
    let project = LoadedProject::new(project_path(), evaluation);
    let files = ChangedFiles::new([kept.clone(), new.clone(), note.clone(), generated], [gone, listed.clone(), folder.join("Never.cs")]);

    // Act
    let followed = project.following(&files);

    // Assert
    let (after, new_sources) = followed.expect("the project changes");
    let items: Vec<PathBuf> = after.items.iter().map(|item| PathBuf::from(&item.path)).collect();
    assert_eq!(items, [kept, listed, new.clone(), note]);
    assert_eq!(new_sources, [new], "only what is compiled concerns the language services");
}

/// Covers OUTSIDE-061 and OUTSIDE-066: nothing changes in a project that lists its files, and none is made anew when it has everything already.
#[test]
fn following_when_nothing_differs_or_there_are_no_patterns_should_return_nothing() {
    // Arrange
    let folder = project_path().parent().map_or_default(Path::to_path_buf);
    let file = folder.join("Program.cs");
    let listing = LoadedProject::new(project_path(), evaluation_of(&[&file]));
    let mut evaluation = evaluation_of(&[&file]);
    evaluation.item_patterns = vec![ItemPattern { item_type: "Compile".to_owned(), includes: vec!["**/*.cs".to_owned()], excludes: Vec::new() }];
    let taking = LoadedProject::new(project_path(), evaluation);
    let cases = [
        ("a project that lists its files", &listing, ChangedFiles::new([folder.join("New.cs")], [file.clone()])),
        ("a file that it has", &taking, ChangedFiles::new([file], [])),
        ("a file that it never had", &taking, ChangedFiles::new([], [folder.join("Never.cs")])),
        ("files of another folder", &taking, ChangedFiles::new([PathBuf::from("/solutions/App2/New.cs")], [PathBuf::from("/solutions/Program.cs")])),
        ("no files", &taking, ChangedFiles::new([], [])),
    ];

    for (case, project, files) in cases {
        // Act
        let followed = project.following(&files);

        // Assert
        assert_eq!(followed, None, "case: {case}");
    }
}

/// Covers OUTSIDE-066: patterns that reach out of the project's folder, that lie within one another and that name one file are followed too, each file once.
#[test]
fn following_when_patterns_overlap_or_leave_the_folder_should_take_each_file_once() {
    // Arrange
    let mut evaluation = evaluation_of(&[]);
    let includes = ["**/*.cs", "Models/*.cs", "../Shared/*.cs", "../Version.cs"].map(str::to_owned).to_vec();
    evaluation.item_patterns = vec![ItemPattern { item_type: "Compile".to_owned(), includes, excludes: Vec::new() }];
    let project = LoadedProject::new(project_path(), evaluation);
    let taken = ["App/Models/Order.cs", "Shared/Text.cs", "Version.cs"].map(|name| Path::new("/solutions").join(name));
    let left_out = ["Shared/Deep/Text.cs", "Other.cs"].map(|name| Path::new("/solutions").join(name));
    let files = ChangedFiles::new(taken.iter().chain(&left_out).cloned(), []);

    // Act
    let followed = project.following(&files);

    // Assert
    let (_, mut new_sources) = followed.expect("the project changes");
    new_sources.sort();
    assert_eq!(new_sources, taken);
}

/// Covers FILEOP-194 and AGENTS.md rules 24 and 25: a file is added without copying the items that the project has, and the project from before stays as it is.
#[test]
fn with_items_when_the_project_takes_a_file_should_share_the_items_it_has() {
    // Arrange
    let folder = project_path().parent().map_or_default(Path::to_path_buf);
    let mut evaluation = evaluation_of(&[&folder.join("One.cs"), &folder.join("Two.cs")]);
    evaluation.item_patterns = vec![ItemPattern { item_type: "Compile".to_owned(), includes: vec!["**/*.cs".to_owned()], excludes: Vec::new() }];
    let project = LoadedProject::new(project_path(), evaluation);

    // Act
    let first = project.with_items(&[folder.join("Three.cs")], &[]).expect("the pattern takes the file");
    let second = first.with_items(&[folder.join("Four.cs")], &[]).expect("the pattern takes the file");

    // Assert
    let counts = [&project, &first, &second].map(|loaded| loaded.items.len());
    assert_eq!(counts, [2, 3, 4]);
    assert!(project.items.iter().zip(first.items.iter()).all(|(before, after)| ptr::eq(before, after)), "the evaluated items are shared");
    assert!(first.items.iter().zip(second.items.iter()).all(|(before, after)| ptr::eq(before, after)), "so is the one added before");
    assert!(Arc::ptr_eq(&project.evaluation, &second.evaluation), "and so is everything else that was evaluated");
}

/// Covers STARTBAR-014: a project that builds a program, a web project and a test project can be started, a library cannot.
#[test]
fn can_be_started_when_projects_are_of_each_kind_should_tell_programs_web_and_test_projects_from_libraries() {
    // Arrange
    let target = StartTarget {
        command: "dotnet".to_owned(),
        arguments: vec!["App.dll".to_owned()],
        working_directory: "/solutions/App".to_owned(),
        is_console_program: true,
    };
    let cases = [
        ("a library", EvaluatedProject { ..evaluation_of(&[]) }, false),
        ("a program", EvaluatedProject { start_target: Some(target), ..evaluation_of(&[]) }, true),
        ("a web project", EvaluatedProject { is_web_project: true, ..evaluation_of(&[]) }, true),
        ("a test project", EvaluatedProject { is_test_project: true, ..evaluation_of(&[]) }, true),
    ];

    for (case, evaluation, expected) in cases {
        let project = LoadedProject::new(project_path(), evaluation);

        // Act
        let can_be_started = project.can_be_started();

        // Assert
        assert_eq!(can_be_started, expected, "case: {case}");
    }
}

/// Covers FILEOP-012 and FILEOP-080: a folder without files that was renamed is there under its new name alone, as far as the patterns reach.
#[test]
fn following_when_an_empty_folder_was_renamed_should_show_the_new_one() {
    // Arrange
    let disk = tempfile::tempdir().expect("a folder can be made");
    let [old, new, left_out] = ["Old", "New", "obj"].map(|name| disk.path().join(name));
    for made in [&new, &left_out] {
        fs::create_dir_all(made).expect("the folder can be made");
    }
    let mut evaluation = evaluation_of(&[]);
    evaluation.item_patterns = vec![ItemPattern { item_type: "Compile".to_owned(), includes: vec!["**/*.cs".to_owned()], excludes: vec!["obj/**".to_owned()] }];
    let empty = LoadedProject::new(disk.path().join("App.csproj"), evaluation);
    let project = empty.with_items(&[], slice::from_ref(&old)).expect("the project takes the folder");
    let files = ChangedFiles::new([], []).with_folders_on_disk([&old, &new, &left_out].map(PathBuf::as_path));

    // Act
    let followed = project.following(&files);

    // Assert
    let (after, new_sources) = followed.expect("the project changes");
    let items: Vec<PathBuf> = after.items.iter().map(|item| PathBuf::from(&item.path)).collect();
    assert_eq!((items, new_sources), (vec![new], Vec::new()));
}

/// Covers FILEOP-091 and FILEOP-012: what a project names in entries stays in it under the new name, with the kind that its entry gets and with the ties to it;
/// what a pattern takes follows as any file that comes and goes.
#[test]
fn following_when_files_were_renamed_should_rename_the_items_of_entries() {
    // Arrange
    let folder = TempDir::new().expect("a folder can be made");
    let path = |name: &str| folder.path().join(name);
    let item = |item_type: &str, name: &str, tie: Option<&str>| ProjectItem {
        item_type: item_type.to_owned(),
        path: path(name).to_string_lossy().into_owned(),
        link: None,
        dependent_upon: tie.map(str::to_owned),
    };
    let names = [("Order.cs", "Order.txt"), ("Line.cs", "Row.cs"), ("Empty", "Void")];
    let renames = names.map(|(old, new)| (path(old), path(new)));
    for (_, new) in &renames {
        fs::write(new, "").expect("the file can be written");
    }
    let files = ChangedFiles::new([], []).with_renames_on_disk(&renames);
    let mut evaluation = evaluation_of(&[]);
    evaluation.items =
        vec![item("Compile", "Order.cs", None), item("Compile", "Line.cs", Some("Order.cs")), item("Folder", "Empty", None), item("None", "a.md", None)];
    let project = LoadedProject::new(path("App.csproj"), evaluation);

    // Act
    let followed = project.following(&files);
    let without_renames = project.following(&ChangedFiles::new([path("New.cs")], [path("Line.cs")]));

    // Assert
    let (changed, sources) = followed.expect("the project changes");
    let expected = [item("None", "Order.txt", None), item("Compile", "Row.cs", Some("Order.txt")), item("Folder", "Void", None), item("None", "a.md", None)];
    assert_eq!(changed.items.iter().cloned().collect::<Vec<_>>(), expected);
    assert_eq!(sources, [path("Row.cs")]);
    assert_eq!(without_renames, None, "a project that lists its files follows nothing else");
}

/// Covers SECTX-041 and FILEOP-224: a project with patterns leaves out the folders where these take nothing, and one that lists its files those that it has
/// nothing in, but never its own.
#[test]
fn leaves_folder_out_when_asked_should_go_by_the_patterns_or_by_the_items() {
    // Arrange
    let project_path = env::temp_dir().join("Shop").join("Shop.csproj");
    let folder = |name: &str| project_path.with_file_name(name);
    let file = folder("Models").join("Order.cs");
    let by_pattern = LoadedProject::new(project_path.clone(), project_of(&[]));
    let listing = LoadedProject::new(project_path.clone(), EvaluatedProject { item_patterns: Vec::new(), ..project_of(&[&file]) });
    let own = project_path.parent().expect("the project is in a folder");

    // Act
    let answers = [&by_pattern, &listing].map(|project| [own, &folder("Models"), &folder("Data"), &folder("bin")].map(|path| project.leaves_folder_out(path)));

    // Assert
    assert_eq!(answers, [[false, false, false, true], [false, false, true, true]]);
}

/// Covers SETREE-047: what a file that MSBuild includes everywhere gives a container project does not make it a project that is tested, started or restored.
#[test]
fn new_when_a_container_project_has_the_properties_of_others_should_leave_them_out() {
    // Arrange
    let file = Path::new("/solutions").join("Compose").join("compose.yml");
    let start_target =
        StartTarget { command: "dotnet".to_owned(), arguments: Vec::new(), working_directory: "/solutions".to_owned(), is_console_program: true };
    let evaluation = EvaluatedProject {
        is_web_project: true,
        is_test_project: true,
        package_references: vec![PackageReference { name: "Sample.Package".to_owned(), version: None }],
        start_target: Some(start_target),
        restore: Some(RestoreFiles { folder: "/solutions/obj".to_owned(), inputs: Vec::new(), central_versions_file: None }),
        ..evaluation_of(&[&file])
    };
    let cases = [("Compose.dcproj", false), ("Compose.csproj", true)];

    for (name, expected) in cases {
        // Act
        let project = LoadedProject::new(Path::new("/solutions").join("Compose").join(name), evaluation.clone());

        // Assert
        let found =
            [project.is_web_project, project.is_test_project, project.can_be_started(), !project.package_references.is_empty(), project.restore.is_some()];
        assert_eq!(found, [expected; 5], "case: {name}");
        assert_eq!(project.files().iter().collect::<Vec<_>>(), [&file], "case: {name}");
    }
}
