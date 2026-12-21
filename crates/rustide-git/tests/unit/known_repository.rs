//! Unit tests for the repositories Rustide knows about (GITBAR-013).

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_platform::ignores_letter_case;
use tempfile::TempDir;

use crate::known_repository::{is_same_repository, repository_name, repository_top_folder, scan_known_repositories};

/// Creates the folder `name` under `root` as the top folder of a repository: it holds a `.git` folder with a file in it (GITBASE-098), and returns the folder.
fn repository_in(root: &Path, name: &str) -> PathBuf {
    let top = root.join(name);
    let data = top.join(".git");
    fs::create_dir_all(&data).expect("the repository folder can be made");
    fs::write(data.join("HEAD"), "ref: refs/heads/main\n").expect("the repository's HEAD can be written");
    top
}

/// Returns the path of the solution `name` in `folder`.
fn solution_in(folder: &Path, name: &str) -> PathBuf {
    folder.join(name)
}

#[test]
fn repository_top_folder_when_a_folder_lies_in_a_repository_should_return_its_top_folder() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let top = repository_in(root.path(), "Shop");
    let nested = top.join("src").join("deep");
    fs::create_dir_all(&nested).expect("the nested folder can be made");

    // Act
    let found = repository_top_folder(&nested);

    // Assert
    assert_eq!(found.as_deref(), Some(top.as_path()));
}

#[test]
fn repository_top_folder_when_git_is_an_empty_folder_should_return_none() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let folder = root.path().join("Fake");
    fs::create_dir_all(folder.join(".git")).expect("the empty Git folder can be made");

    // Act
    let found = repository_top_folder(&folder);

    // Assert
    assert_eq!(found, None, "a folder that only looks like Git's data folder is no repository (GITBASE-098)");
}

#[test]
fn repository_top_folder_when_git_is_a_file_should_return_the_top_folder() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let top = root.path().join("Worktree");
    fs::create_dir_all(&top).expect("the worktree folder can be made");
    fs::write(top.join(".git"), "gitdir: ../Shop/.git/worktrees/Worktree\n").expect("the file that names the data folder can be written");

    // Act
    let found = repository_top_folder(&top);

    // Assert
    assert_eq!(found.as_deref(), Some(top.as_path()));
}

#[test]
fn repository_top_folder_when_the_folder_is_gone_should_return_none() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let gone = root.path().join("Gone").join("nested");

    // Act
    let found = repository_top_folder(&gone);

    // Assert
    assert_eq!(found, None);
}

#[test]
fn repository_name_when_called_should_be_the_name_of_the_top_folder() {
    // Arrange
    let top = Path::new("/work/Shop");

    // Act
    let name = repository_name(top);

    // Assert
    assert_eq!(name, "Shop");
}

#[test]
fn is_same_repository_when_paths_differ_only_in_letter_case_should_follow_the_disk() {
    // Arrange
    let shop = Path::new("/work/Shop");
    let small = Path::new("/work/shop");
    let other = Path::new("/work/Other");

    // Act
    let same = is_same_repository(shop, Path::new("/work/Shop"));
    let case = is_same_repository(shop, small);
    let different = is_same_repository(shop, other);

    // Assert
    assert!(same, "the same path names the same repository");
    assert_eq!(case, ignores_letter_case(), "letter case counts only where disks usually ignore it");
    assert!(!different);
}

#[test]
fn scan_known_repositories_when_two_solutions_share_a_repository_should_list_it_once() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let top = repository_in(root.path(), "Shop");
    let source = top.join("src");
    fs::create_dir_all(&source).expect("the source folder can be made");
    let solutions = [solution_in(&top, "Shop.slnx"), solution_in(&source, "Other.slnx")];

    // Act
    let scanned = scan_known_repositories(None, &solutions, None);

    // Assert
    assert_eq!(scanned.solution_repository, None);
    let listed: Vec<&Path> = scanned.repositories.iter().map(|known| known.top_folder.as_path()).collect();
    assert_eq!(listed, [top.as_path()]);
    assert_eq!(scanned.repositories.first().map(|known| known.name.as_str()), Some("Shop"));
}

#[test]
fn scan_known_repositories_when_a_solution_is_open_should_list_its_repository_first_and_then_the_recent_ones() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let shop = repository_in(root.path(), "Shop");
    let boutique = repository_in(root.path(), "Boutique");
    let source = shop.join("src");
    fs::create_dir_all(&source).expect("the source folder can be made");
    let recent = [solution_in(&boutique, "Boutique.slnx"), solution_in(&shop, "Shop.slnx")];

    // Act
    let scanned = scan_known_repositories(Some(&source), &recent, None);

    // Assert
    assert_eq!(scanned.solution_repository.as_deref(), Some(shop.as_path()));
    let listed: Vec<&Path> = scanned.repositories.iter().map(|known| known.top_folder.as_path()).collect();
    assert_eq!(listed, [shop.as_path(), boutique.as_path()]);
}

#[test]
fn scan_known_repositories_when_a_solution_is_in_no_repository_should_list_only_the_recent_ones() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let plain = root.path().join("Plain");
    fs::create_dir_all(&plain).expect("the plain folder can be made");
    let shop = repository_in(root.path(), "Shop");

    // Act
    let scanned = scan_known_repositories(Some(&plain), &[solution_in(&shop, "Shop.slnx")], None);

    // Assert
    assert_eq!(scanned.solution_repository, None);
    let listed: Vec<&Path> = scanned.repositories.iter().map(|known| known.top_folder.as_path()).collect();
    assert_eq!(listed, [shop.as_path()]);
}

#[test]
fn scan_known_repositories_when_a_recent_solution_is_gone_or_has_no_repository_should_leave_it_out() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let shop = repository_in(root.path(), "Shop");
    let plain = root.path().join("Plain");
    fs::create_dir_all(&plain).expect("the plain folder can be made");
    let removed = root.path().join("Removed");
    fs::create_dir_all(&removed).expect("the removed folder can be made");
    let gone = root.path().join("Gone");
    let recent = [solution_in(&plain, "Plain.slnx"), solution_in(&removed, "Removed.slnx"), solution_in(&gone, "Gone.slnx"), solution_in(&shop, "Shop.slnx")];

    // Act
    let scanned = scan_known_repositories(None, &recent, None);

    // Assert
    let listed: Vec<&Path> = scanned.repositories.iter().map(|known| known.top_folder.as_path()).collect();
    assert_eq!(listed, [shop.as_path()]);
}

#[test]
fn scan_known_repositories_when_the_chosen_repository_is_not_recent_should_list_it_while_it_is_a_repository() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let shop = repository_in(root.path(), "Shop");
    let boutique = repository_in(root.path(), "Boutique");
    let gone = root.path().join("Gone");

    // Act
    let kept = scan_known_repositories(None, &[solution_in(&shop, "Shop.slnx")], Some(&boutique));
    let dropped = scan_known_repositories(None, &[solution_in(&shop, "Shop.slnx")], Some(&gone));

    // Assert
    let listed: Vec<&Path> = kept.repositories.iter().map(|known| known.top_folder.as_path()).collect();
    assert_eq!(listed, [shop.as_path(), boutique.as_path()]);
    let dropped_listed: Vec<&Path> = dropped.repositories.iter().map(|known| known.top_folder.as_path()).collect();
    assert_eq!(dropped_listed, [shop.as_path()]);
}
