//! Unit tests for [`ReferenceSizes`], [`generate_references`] and the generators of the reference files and repositories.

use std::{fs, path::Path};

use tempfile::TempDir;

use crate::reference_files::{ReferenceRandom, ReferenceSizes, generate_references, git_file_relative_path, run_git, write_csharp_file};

/// Returns small sizes that generate the same shapes as the production set quickly.
fn small_sizes() -> ReferenceSizes {
    ReferenceSizes { large_line_count: 80, typical_file_count: 2, typical_file_lines: 30, git_file_count: 12, solution_project_count: 3, seed: 42 }
}

#[test]
fn default_when_called_should_name_the_reference_sizes_the_specs_ask_for() {
    // Act
    let sizes = ReferenceSizes::default();

    // Assert
    assert!(sizes.large_line_count >= 100_000, "the large typing file has 100,000 lines: {}", sizes.large_line_count);
    assert!(sizes.git_file_count >= 100_000, "the reference repository has 100,000 files: {}", sizes.git_file_count);
    assert!(sizes.solution_project_count >= 1_000, "the reference solution has 1,000 projects: {}", sizes.solution_project_count);
    assert!(sizes.typical_file_count > 0 && sizes.typical_file_lines > 0);
}

#[test]
fn next_u64_when_seeded_should_repeat_the_same_sequence_and_differ_from_other_seeds() {
    // Arrange
    let mut first = ReferenceRandom::new(7);
    let mut second = ReferenceRandom::new(7);
    let mut other = ReferenceRandom::new(8);

    // Act
    let first_values: Vec<u64> = (0..5).map(|_| first.next_u64()).collect();
    let second_values: Vec<u64> = (0..5).map(|_| second.next_u64()).collect();
    let other_values: Vec<u64> = (0..5).map(|_| other.next_u64()).collect();

    // Assert
    assert_eq!(first_values, second_values);
    assert_ne!(first_values, other_values);
    assert!(first_values.windows(2).all(|pair| pair[0] != pair[1]), "the generator must not repeat itself: {first_values:?}");
}

#[test]
fn write_csharp_file_when_line_count_is_small_should_write_exactly_that_many_lines() {
    // Arrange
    let folder = TempDir::new().expect("the temporary folder exists");
    let cases = [0_usize, 1, 6, 7, 40, 80];

    for line_count in cases {
        let path = folder.path().join(format!("lines_{line_count}.cs"));

        // Act
        write_csharp_file(&path, line_count, 3, 0).expect("the file is written");
        let text = fs::read_to_string(&path).expect("the file is readable");

        // Assert
        assert_eq!(text.lines().count(), line_count, "case: {line_count}");
    }
}

#[test]
fn generate_references_when_called_should_write_the_editor_and_solution_files() {
    // Arrange
    let folder = TempDir::new().expect("the temporary folder exists");
    let sizes = small_sizes();

    // Act
    let references = generate_references(folder.path(), &sizes).expect("the reference set is generated");

    // Assert
    let large = fs::read_to_string(&references.large_file).expect("the large file exists");
    assert_eq!(large.lines().count(), sizes.large_line_count);
    let typical: Vec<_> = fs::read_dir(&references.typical_folder).expect("the typical folder exists").collect::<Result<Vec<_>, _>>().expect("it is readable");
    assert_eq!(typical.len(), sizes.typical_file_count);
    for entry in typical {
        let text = fs::read_to_string(entry.path()).expect("the typical file is readable");
        assert_eq!(text.lines().count(), sizes.typical_file_lines);
    }
    let solution = fs::read_to_string(&references.solution_file).expect("the solution file exists");
    assert_eq!(solution.matches("<Project ").count(), sizes.solution_project_count);
    let solution_folder = references.solution_file.parent().expect("the solution file has a folder");
    for index in 0..sizes.solution_project_count {
        let project = solution_folder.join(format!("Project{index:04}")).join(format!("Project{index:04}.csproj"));
        assert!(project.is_file(), "project {index} has its project file");
    }
}

#[test]
fn generate_references_when_called_twice_with_the_same_sizes_should_reuse_the_output() {
    // Arrange
    let folder = TempDir::new().expect("the temporary folder exists");
    let sizes = small_sizes();
    let references = generate_references(folder.path(), &sizes).expect("the reference set is generated");
    fs::write(&references.large_file, "changed by hand").expect("the file is writable");

    // Act
    let again = generate_references(folder.path(), &sizes).expect("the existing reference set is reused");

    // Assert
    assert_eq!(again, references);
    assert_eq!(fs::read_to_string(&references.large_file).expect("the file is readable"), "changed by hand");
}

#[test]
fn generate_references_when_the_sizes_change_should_generate_again() {
    // Arrange
    let folder = TempDir::new().expect("the temporary folder exists");
    let sizes = small_sizes();
    let references = generate_references(folder.path(), &sizes).expect("the reference set is generated");
    let before = fs::read_to_string(&references.large_file).expect("the large file exists");
    let mut other = sizes.clone();
    other.seed = sizes.seed.saturating_add(1);
    let fresh = TempDir::new().expect("the second temporary folder exists");

    // Act
    let regenerated = generate_references(folder.path(), &other).expect("the changed reference set is generated");
    let fresh_references = generate_references(fresh.path(), &other).expect("the fresh reference set is generated");

    // Assert
    assert_eq!(regenerated, references, "the paths stay the same");
    let after = fs::read_to_string(&regenerated.large_file).expect("the large file exists");
    assert_ne!(before, after, "another seed generates other content");
    assert_eq!(
        after,
        fs::read_to_string(&fresh_references.large_file).expect("the fresh large file exists"),
        "a regenerated set is the same as a fresh one with the same seed"
    );
}

#[test]
fn generate_references_when_called_should_build_a_clean_git_repository_with_the_excluded_solution() {
    // Arrange
    let folder = TempDir::new().expect("the temporary folder exists");
    let sizes = small_sizes();

    // Act
    let references = generate_references(folder.path(), &sizes).expect("the reference set is generated");

    // Assert
    assert!(references.git_repository.join(".git").is_dir());
    assert!(references.git_solution_file.is_file());
    assert_eq!(references.git_saved_path, "src/s00/file_00000.cs");
    assert!(references.git_repository.join(&references.git_saved_path).is_file());
    let status = run_git(&references.git_repository, &["status", "--porcelain"]).expect("git status works");
    assert_eq!(status.trim(), "", "the reference repository starts clean");
    let tracked = run_git(&references.git_repository, &["ls-files"]).expect("git ls-files works");
    let tracked: Vec<&str> = tracked.lines().collect();
    assert_eq!(tracked.len(), sizes.git_file_count);
    assert!(!tracked.contains(&"Solution.slnx"), "the solution is excluded: {tracked:?}");
    let log = run_git(&references.git_repository, &["log", "--oneline"]).expect("git log works");
    assert_eq!(log.lines().count(), 1);
}

#[test]
fn generate_references_when_the_root_is_a_file_should_fail() {
    // Arrange
    let folder = TempDir::new().expect("the temporary folder exists");
    let root = folder.path().join("references");
    fs::write(&root, "not a folder").expect("the file is written");

    // Act
    let result = generate_references(&root, &small_sizes());

    // Assert
    let error = result.expect_err("a file cannot hold the reference set");
    assert!(error.to_string().contains("reference"), "unexpected error: {error}");
}

#[test]
fn git_file_relative_path_when_given_boundaries_should_spread_files_in_sorted_folders() {
    // Arrange
    let cases: [(usize, Vec<String>); 3] = [
        (1, vec!["src/s00/file_00000.cs".to_owned()]),
        (12, (0..12).map(|index| git_file_relative_path(index, 12)).collect()),
        (
            100_000,
            vec![
                git_file_relative_path(0, 100_000),
                git_file_relative_path(9_999, 100_000),
                git_file_relative_path(10_000, 100_000),
                git_file_relative_path(99_999, 100_000),
            ],
        ),
    ];

    // Assert
    assert_eq!(cases[0].1, ["src/s00/file_00000.cs"]);
    assert_eq!(
        cases[1].1,
        [
            "src/s00/file_00000.cs",
            "src/s00/file_00001.cs",
            "src/s01/file_00000.cs",
            "src/s01/file_00001.cs",
            "src/s02/file_00000.cs",
            "src/s02/file_00001.cs",
            "src/s03/file_00000.cs",
            "src/s03/file_00001.cs",
            "src/s04/file_00000.cs",
            "src/s04/file_00001.cs",
            "src/s05/file_00000.cs",
            "src/s05/file_00001.cs"
        ]
    );
    assert_eq!(cases[2].1, ["src/s00/file_00000.cs", "src/s00/file_09999.cs", "src/s01/file_00000.cs", "src/s09/file_09999.cs"]);
    for (count, paths) in &cases {
        assert!(paths.windows(2).all(|pair| pair[0] < pair[1]), "case: {count}: {paths:?}");
    }
    let many: Vec<String> = (0..100_000).map(|index| git_file_relative_path(index, 100_000)).collect();
    assert!(many.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(many.iter().all(|path| path.starts_with("src/")));
}

#[test]
fn manifest_when_written_should_mark_the_generated_set() {
    // Arrange
    let folder = TempDir::new().expect("the temporary folder exists");
    let sizes = small_sizes();

    // Act
    generate_references(folder.path(), &sizes).expect("the reference set is generated");
    let manifest = fs::read_to_string(folder.path().join("manifest.txt")).expect("the manifest exists");

    // Assert
    assert!(manifest.contains("format=1") && manifest.contains("git_file_count=12") && manifest.contains("seed=42"), "{manifest}");
    assert!(Path::new(&folder.path().join("files").join("large.cs")).is_file());
}
