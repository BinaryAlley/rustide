//! Integration tests for [`RememberedRegions`] (specs/shell/solution-folder-state.md, SOLSTATE-019).

use std::{env, path::Path};

use rustide_editor::{RegionName, RegionPlace};
use rustide_workspace::{MOST_FILES_WITH_REGIONS, MOST_REGIONS_IN_FILE, RegionChoice, RememberedRegions, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

/// Returns the place of the block `name`, the first one with that name in the file.
fn place(name: &str) -> RegionPlace {
    RegionPlace::try_new(vec![RegionName::new(name, 1)]).expect("a place with one name makes sense")
}

/// Remembers in `regions` that the user has expanded the block `name` of the file at `path`.
fn expand(regions: &mut RememberedRegions, path: &Path, name: &str) {
    assert!(regions.change(path, |of_file| of_file.insert(place(name), RegionChoice::Expanded)), "{name} is new");
}

/// Returns whether `regions` has the block `name` of the file at `path` as expanded.
fn is_expanded(regions: &RememberedRegions, path: &Path, name: &str) -> bool {
    regions.of_file(path).is_some_and(|of_file| of_file.has(&place(name), RegionChoice::Expanded))
}

/// Puts `files` as the list of files into `regions.json` of `solution`.
fn put_list(solution: &SolutionOnDisk, files: &Value) {
    let content = json!({ "kind": "regions", "format": 1, "files": files });
    solution.state_folder().write(&SolutionOnDisk::state_name("regions.json"), content.to_string().as_bytes()).expect("the folder is writable");
}

/// Covers SOLSTATE-019: both choices in files inside the solution's folder and outside of it are read again as they were.
#[test]
fn read_when_regions_were_written_should_return_them() {
    // Arrange
    let solution = SolutionOnDisk::new();
    let mut written = RememberedRegions::default();
    expand(&mut written, &solution.path("Core/Order.cs"), "Fields");
    expand(&mut written, &env::temp_dir().join("Elsewhere").join("Tools.cs"), "");
    let inner = RegionPlace::try_new(vec![RegionName::new("Outer", 2), RegionName::new("Inner \"ä\"", 3)]).expect("two names make sense");
    assert!(written.change(&solution.path("Core/Order.cs"), |of_file| of_file.insert(inner, RegionChoice::Collapsed)));

    // Act
    written.write(&solution.state_folder()).expect("the folder is writable");
    let read = RememberedRegions::read(&solution.state_folder());

    // Assert
    assert_eq!(read, Some(written));
}

/// Covers SOLSTATE-004 and SOLSTATE-019: once nothing is remembered any more the file goes.
#[test]
fn write_when_the_last_choice_is_gone_should_forget_the_earlier_ones() {
    // Arrange
    let solution = SolutionOnDisk::new();
    let (folder, path) = (solution.state_folder(), solution.path("Order.cs"));
    let mut regions = RememberedRegions::default();
    expand(&mut regions, &path, "Fields");
    regions.write(&folder).expect("the folder is writable");

    // Act
    let has_changed = regions.change(&path, |of_file| of_file.remove(&place("Fields"), RegionChoice::Expanded));
    let written = regions.write(&folder);

    // Assert
    assert_eq!((has_changed, regions.is_empty(), written, RememberedRegions::read(&folder)), (true, true, Ok(()), None));
}

/// Covers SOLSTATE-019: what makes no sense is left out, and the rest counts.
#[test]
fn read_when_entries_make_no_sense_should_leave_them_out() {
    // Arrange
    let solution = SolutionOnDisk::new();
    let deep = vec![json!(["A", 1]); 40];
    let blocks =
        json!([5, null, [], ["Fields"], [["Fields"]], [["Fields", 0]], [["Fields", -1]], [["Fields", 4_294_967_296_u64]], [[1, 1]], deep, [["Good", 1]]]);
    let files = json!([
        5,
        { "expanded": [[["Good", 1]]] },
        { "path": "", "expanded": [[["Good", 1]]] },
        { "path": "../Up.cs", "expanded": [[["Good", 1]]] },
        { "path": "Empty.cs", "expanded": 7 },
        { "path": "Order.cs", "expanded": blocks },
        { "path": "Order.cs", "expanded": [[["Second", 1]]] },
    ]);
    put_list(&solution, &files);

    // Act
    let read = RememberedRegions::read(&solution.state_folder());

    // Assert
    let mut expected = RememberedRegions::default();
    expand(&mut expected, &solution.solution_folder().join("Order.cs"), "Good");
    assert_eq!(read, Some(expected));
}

/// Covers SOLSTATE-019: a file has no more than so many blocks, and there are no more than so many files, of which the oldest go.
#[test]
fn change_when_there_is_too_much_should_keep_to_the_limits() {
    // Arrange
    let solution = SolutionOnDisk::new();
    let mut regions = RememberedRegions::default();
    let first = solution.path("First.cs");

    // Act
    regions.change(&first, |of_file| {
        (0..=MOST_REGIONS_IN_FILE).fold(false, |has, index| of_file.insert(place(&index.to_string()), RegionChoice::Expanded) || has)
    });
    let last_two = [MOST_REGIONS_IN_FILE - 1, MOST_REGIONS_IN_FILE].map(|index| is_expanded(&regions, &first, &index.to_string()));
    for index in 0..MOST_FILES_WITH_REGIONS {
        expand(&mut regions, &solution.path(&format!("File{index}.cs")), "A");
    }

    // Assert
    assert_eq!((last_two, regions.of_file(&first).is_some()), ([true, false], false));
    assert!(is_expanded(&regions, &solution.path("File0.cs"), "A"));
}

/// Covers SOLSTATE-019: what is written stays short enough to be read again, and what changed last is in it.
#[test]
fn write_when_it_would_be_too_long_should_leave_out_what_changed_the_longest_ago() {
    // Arrange
    let solution = SolutionOnDisk::new();
    let mut regions = RememberedRegions::default();
    let long = "x".repeat(190);
    for file in 0..8 {
        regions.change(&solution.path(&format!("File{file}.cs")), |of_file| {
            (0..MOST_REGIONS_IN_FILE).fold(false, |has, index| of_file.insert(place(&format!("{index}{long}")), RegionChoice::Expanded) || has)
        });
    }

    // Act
    regions.write(&solution.state_folder()).expect("the folder is writable");
    let read = RememberedRegions::read(&solution.state_folder()).expect("it can be read again");

    // Assert
    let kept = [7, 0].map(|file| read.of_file(&solution.path(&format!("File{file}.cs"))).is_some());
    assert_eq!(kept, [true, false]);
}

/// Covers SOLSTATE-019: a file that is renamed, alone or with its folder, takes its blocks along, in place of those of a file that had the name before.
#[test]
fn follow_rename_when_a_file_or_folder_is_renamed_should_take_the_blocks_along() {
    // Arrange
    let solution = SolutionOnDisk::new();
    let mut regions = RememberedRegions::default();
    expand(&mut regions, &solution.path("Old/Order.cs"), "A");
    expand(&mut regions, &solution.path("New/Order.cs"), "B");

    // Act
    let has_moved = [("Other", "Else"), ("Old", "New")].map(|(old, new)| regions.follow_rename(&solution.path(old), &solution.path(new)));

    // Assert
    let new = solution.path("New/Order.cs");
    assert_eq!(has_moved, [false, true]);
    assert_eq!((is_expanded(&regions, &new, "A"), is_expanded(&regions, &new, "B")), (true, false));
    assert!(regions.of_file(&solution.path("Old/Order.cs")).is_none());
}

/// Covers EDITOR-151: what the user has done while the file was read counts more than what was in it.
#[test]
fn add_older_when_a_file_is_in_both_should_keep_the_newer() {
    // Arrange
    let solution = SolutionOnDisk::new();
    let (both, only_older) = (solution.path("Both.cs"), solution.path("Older.cs"));
    let (mut newer, mut older) = (RememberedRegions::default(), RememberedRegions::default());
    expand(&mut newer, &both, "New");
    expand(&mut older, &both, "Old");
    expand(&mut older, &only_older, "Old");

    // Act
    newer.add_older(older);

    // Assert
    let found = [(&both, "New"), (&both, "Old"), (&only_older, "Old")].map(|(path, name)| is_expanded(&newer, path, name));
    assert_eq!(found, [true, false, true]);
}
