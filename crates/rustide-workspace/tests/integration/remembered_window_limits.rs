//! Hostile-input tests for what Rustide remembers of the windows and of the `#region` blocks (specs/shell/solution-folder-state.md, SOLSTATE-016, SOLSTATE-019
//! and SOLSTATE-046): files that are damaged, too long, nested deeply, without the right mark, or links to somewhere else.

use std::fs;

use rustide_editor::{RegionName, RegionPlace};
use rustide_workspace::{RegionChoice, RememberedRegions, RememberedWindowPlace, SolutionStateError, SolutionStateFolder, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

/// The solution's own folder, for [`SolutionOnDisk`].
const FOLDER: &str = "Shop/.rt/Shop.slnx";

/// The file of the window of these tests.
const WINDOW_FILE: &str = "Shop/.rt/Shop.slnx/windows/tree.json";

/// The file with the regions.
const REGIONS_FILE: &str = "Shop/.rt/Shop.slnx/regions.json";

/// The most bytes that a file of a window may have.
const WINDOW_LIMIT: usize = 16 * 1_048_576;

/// The most bytes that the file with the regions may have.
const REGIONS_LIMIT: usize = 8 * 1_048_576;

/// Makes another content of the content of a file.
type Change = fn(&[u8]) -> Vec<u8>;

/// Returns the place with `value`.
fn place(value: Value) -> RememberedWindowPlace {
    RememberedWindowPlace { value: Some(value) }
}

/// Returns regions of which one block of `Order.cs` in `solution` is expanded.
fn regions(solution: &SolutionOnDisk) -> RememberedRegions {
    let mut regions = RememberedRegions::default();
    let block = RegionPlace::try_new(vec![RegionName::new("Fields", 1)]);
    assert!(regions.change(&solution.path("Shop/Order.cs"), |of_file| block.is_some_and(|expanded| of_file.insert(expanded, RegionChoice::Expanded))));
    regions
}

/// Writes both files of `solution` as a Rustide does, and returns what is on the disk then, the window first.
///
/// # Errors
///
/// Returns why a file could not be written or read.
fn write_both(solution: &SolutionOnDisk) -> Result<[Vec<u8>; 2], String> {
    let folder = solution.state_folder();
    place(json!({ "expanded": ["a"] })).write(&folder, "tree").map_err(|error| error.to_string())?;
    regions(solution).write(&folder).map_err(|error| error.to_string())?;
    let content = |file| fs::read(solution.path(file)).map_err(|error| error.to_string());
    Ok([content(WINDOW_FILE)?, content(REGIONS_FILE)?])
}

/// Returns whether anything is remembered of the window and of the regions in `folder`.
fn are_remembered(folder: &SolutionStateFolder) -> [bool; 2] {
    [RememberedWindowPlace::read(folder, "tree").value.is_some(), RememberedRegions::read(folder).is_some()]
}

/// Covers SOLSTATE-005 for SOLSTATE-016 and SOLSTATE-019: a file that was cut off or changed after it was marked counts as not there, and the next write makes
/// it anew.
#[test]
fn read_when_a_file_was_changed_after_its_mark_should_count_as_not_there() {
    // Arrange
    let changes: [(&str, Change); 8] = [
        ("empty", |_| Vec::new()),
        ("cut in half", |content| content.iter().take(content.len() / 2).copied().collect()),
        ("without its last byte", |content| content.iter().take(content.len().saturating_sub(1)).copied().collect()),
        ("with a byte more", |content| content.iter().chain(b" ").copied().collect()),
        ("with another letter", |content| String::from_utf8_lossy(content).replacen("expanded", "Expanded", 1).into_bytes()),
        ("without its mark", |content| content.iter().skip_while(|byte| **byte != b'{').copied().collect()),
        ("with a mark of zeros", |content| {
            let rest = content.iter().skip_while(|byte| **byte != b'\n').copied();
            [b'0'; 64].into_iter().chain(rest).collect()
        }),
        ("bytes that are no text", |content| content.iter().map(|byte| byte ^ 0xFF).collect()),
    ];

    for (case, change) in changes {
        let solution = SolutionOnDisk::new();
        let [window, of_regions] = write_both(&solution).expect("both files are written");
        solution.write(WINDOW_FILE, change(&window));
        solution.write(REGIONS_FILE, change(&of_regions));

        // Act
        let read = are_remembered(&solution.state_folder());

        // Assert
        assert_ne!(change(&window), window, "case: {case}: nothing was changed");
        assert_eq!(read, [false, false], "case: {case}");
        write_both(&solution).expect("both files are written");
        assert_eq!(are_remembered(&solution.state_folder()), [true, true], "case: {case}: it is written anew");
    }
}

/// Covers SOLSTATE-005: the mark of one file does not make another content believed, and files of another computer are not believed at all.
#[test]
fn read_when_the_mark_is_copied_from_elsewhere_should_count_as_not_there() {
    // Arrange
    let solution = SolutionOnDisk::new();
    let [window, of_regions] = write_both(&solution).expect("both files are written");
    let mark_of = |content: &[u8]| content.iter().take_while(|byte| **byte != b'\n').copied().collect::<Vec<_>>();
    let with_mark_of = |mark: &[u8], content: &[u8]| mark_of(mark).into_iter().chain(content.iter().skip_while(|byte| **byte != b'\n').copied()).collect();
    let exchanged: [Vec<u8>; 2] = [with_mark_of(&of_regions, &window), with_mark_of(&window, &of_regions)];
    let next_computer = SolutionOnDisk::new();
    next_computer.state_folder().write(&SolutionOnDisk::state_name("documents.json"), b"{}").expect("the folder is writable");

    // Act
    solution.write(WINDOW_FILE, &exchanged[0]);
    solution.write(REGIONS_FILE, &exchanged[1]);
    next_computer.write(WINDOW_FILE, &window);
    next_computer.write(REGIONS_FILE, &of_regions);

    // Assert
    assert_eq!(are_remembered(&solution.state_folder()), [false, false], "exchanged marks");
    assert_eq!(are_remembered(&next_computer.state_folder()), [false, false], "another computer");
}

/// Covers SOLSTATE-016 and SOLSTATE-019: a whole file of one kind, with its right mark, is none of the other kind.
#[test]
fn read_when_whole_files_are_exchanged_should_count_as_not_there() {
    // Arrange
    let solution = SolutionOnDisk::new();
    let [window, of_regions] = write_both(&solution).expect("both files are written");
    solution.write(WINDOW_FILE, &of_regions);
    solution.write(REGIONS_FILE, &window);

    // Act
    let read = are_remembered(&solution.state_folder());

    // Assert
    assert_eq!(read, [false, false]);
}

/// Covers SOLSTATE-019 and SOLSTATE-046: a file that is longer than its limit counts as not there, and one a little below it counts.
#[test]
fn read_when_a_file_is_longer_than_its_limit_should_count_as_not_there() {
    for (file, limit, content) in [
        ("windows/tree.json", WINDOW_LIMIT, json!({ "kind": "window", "format": 1, "place": { "expanded": ["a"] } })),
        ("regions.json", REGIONS_LIMIT, json!({ "kind": "regions", "format": 1, "files": [{ "path": "Order.cs", "expanded": [[["Fields", 1]]] }] })),
    ] {
        for (length, is_there) in [(limit - 1_024, true), (limit + 1_024, false)] {
            // Arrange
            let solution = SolutionOnDisk::new();
            let mut bytes = content.to_string().into_bytes();
            bytes.resize(length, b' ');
            solution.remember(file, &bytes);

            // Act
            let read = are_remembered(&solution.state_folder());

            // Assert
            assert_eq!(read.contains(&true), is_there, "file: {file}, length: {length}");
        }
    }
}

/// Covers SOLSTATE-016 and SOLSTATE-019: nesting that nobody writes, in the value and in place of the whole file, does no harm.
#[test]
fn read_when_a_file_is_nested_deeply_should_not_fail() {
    for depth in [1_000, 1_000_000] {
        // Arrange
        let nested = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        let contents = [
            nested.clone(),
            "[".repeat(depth),
            format!(r#"{{"kind":"window","format":1,"place":{nested}}}"#),
            format!(r#"{{"kind":"regions","format":1,"files":{nested}}}"#),
            format!(r#"{{"kind":"regions","format":1,"files":[{{"path":"Order.cs","expanded":{nested}}}]}}"#),
        ];

        for content in contents {
            let solution = SolutionOnDisk::new();
            solution.remember("windows/tree.json", content.as_bytes());
            solution.remember("regions.json", content.as_bytes());

            // Act
            let read = are_remembered(&solution.state_folder());

            // Assert
            assert!(!read[1], "depth: {depth}, content: {content:.60}");
            write_both(&solution).expect("both files are written");
            assert_eq!(are_remembered(&solution.state_folder()), [true, true], "depth: {depth}: it is written anew");
        }
    }
}

/// Covers SOLSTATE-009 for SOLSTATE-016 and SOLSTATE-019: where the folder or one on the way to it leads elsewhere, nothing is read from there, and nothing is
/// written or removed there.
#[test]
fn read_and_write_when_a_folder_is_a_link_should_leave_the_other_place_alone() {
    for (link, behind) in [("Shop/.rt", "Elsewhere/rt"), (FOLDER, "Elsewhere/own"), ("Shop/.rt/Shop.slnx/windows", "Elsewhere/windows")] {
        // Arrange
        let solution = SolutionOnDisk::new();
        write_both(&solution).expect("both files are written");
        fs::create_dir_all(solution.path("Elsewhere")).expect("the folder can be created");
        fs::rename(solution.path(link), solution.path(behind)).expect("the folder can be moved");
        solution.link_folder(link, behind);
        let before = solution.everything_below("Elsewhere");
        let folder = solution.state_folder();

        // Act
        let read = are_remembered(&folder);
        let written = place(json!(["new"])).write(&folder, "tree");
        let removed = RememberedWindowPlace::default().write(&folder, "tree");

        // Assert
        assert!(!read[0], "link: {link}");
        assert_eq!(read[1], link.ends_with("windows"), "link: {link}: only what is behind the link is left out");
        assert!(matches!(written, Err(SolutionStateError::Unwritable { .. })), "link: {link}, {written:?}");
        assert!(matches!(removed, Err(SolutionStateError::Unwritable { .. })), "link: {link}, {removed:?}");
        assert_eq!(solution.everything_below("Elsewhere"), before, "link: {link}");
    }
}

/// Covers SOLSTATE-009 for links to files. Windows lets only some accounts make them; where it does not, nobody could bring one in an archive either.
#[test]
fn read_and_write_when_a_file_is_a_link_should_leave_the_other_file_alone() {
    // Arrange
    let solution = SolutionOnDisk::new();
    let contents = write_both(&solution).expect("both files are written");
    for (file, content) in [WINDOW_FILE, REGIONS_FILE].into_iter().zip(&contents) {
        let target = format!("Elsewhere/{}", file.rsplit('/').next().unwrap_or(file));
        solution.write(&target, content);
        fs::remove_file(solution.path(file)).expect("the file can be deleted");
        if !solution.link_file(file, &target) {
            return;
        }
    }
    let before = solution.everything_below("Elsewhere");
    let folder = solution.state_folder();

    // Act
    let read = are_remembered(&folder);
    let written = [place(json!(["new"])).write(&folder, "tree"), regions(&solution).write(&folder)];

    // Assert
    assert_eq!(read, [false, false]);
    assert!(written.iter().all(|result| matches!(result, Err(SolutionStateError::Unwritable { .. }))), "{written:?}");
    assert_eq!(solution.everything_below("Elsewhere"), before);
}

/// Covers SOLSTATE-016: a window can neither be read nor written under a name that leads out of the folder `windows`.
#[test]
fn write_when_the_name_of_the_window_leads_elsewhere_should_be_refused() {
    // Arrange
    let solution = SolutionOnDisk::new();
    write_both(&solution).expect("both files are written");
    let before = solution.everything_below(".");
    let folder = solution.state_folder();

    for name in ["../regions", "..\\regions", "a/../../regions", "/regions", "C:/regions", "a:b", "a\0b", "tree.json/../../regions"] {
        // Act
        let written = place(json!(1)).write(&folder, name);
        let read = RememberedWindowPlace::read(&folder, name);

        // Assert
        assert!(written.is_err(), "name: {name:?}, {written:?}");
        assert_eq!(read, RememberedWindowPlace::default(), "name: {name:?}");
        assert_eq!(solution.everything_below("."), before, "name: {name:?}");
    }
}

/// Covers SOLSTATE-019: a path in the file that leads out of the solution's folder on a detour, or is none, names no file, and nothing is looked up for it. The
/// absolute path of a file outside is one that the user can have opened.
#[test]
fn read_when_regions_name_hostile_paths_should_take_only_plain_ones() {
    // Arrange
    let solution = SolutionOnDisk::new();
    let secret = solution.write("Elsewhere/Secret.cs", "#region Fields\n#endregion\n");
    let block = json!([[["Fields", 1]]]);
    let hostile = ["../Elsewhere/Secret.cs", "a/../../Elsewhere/Secret.cs", "..", ".", "a\0b.cs", "", "./../Elsewhere/Secret.cs"];
    let files: Vec<Value> = hostile.iter().map(|path| json!({ "path": path, "expanded": block })).chain([json!({ "path": 3, "expanded": block })]).collect();
    solution.remember("regions.json", json!({ "kind": "regions", "format": 1, "files": files }).to_string().as_bytes());
    let before = solution.everything_below("Elsewhere");

    // Act
    let read = RememberedRegions::read(&solution.state_folder());

    // Assert
    assert!(read.as_ref().is_none_or(|regions| regions.of_file(&secret).is_none()), "{read:?}");
    assert!(read.is_none_or(|regions| regions.is_empty()), "something was taken");
    assert_eq!(solution.everything_below("Elsewhere"), before);
}
