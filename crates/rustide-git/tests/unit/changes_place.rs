//! Unit tests for [`ChangesPlace`].

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_user_interface::RememberedPlace as _;
use serde_json::{Value, json};

use crate::{
    RepositoryPath,
    changes_place::{ChangesPlace, ChangesScrolling},
    changes_view::{ChangesArrangement, SelectedRow},
};

/// Returns the folder `names` below the root of a drive.
fn folder(names: &str) -> PathBuf {
    Path::new(if cfg!(windows) { "C:/" } else { "/" }).join(names)
}

/// Returns the path of a solution file in the folder `names`.
fn solution_in(names: &str) -> PathBuf {
    folder(names).join("Shop.slnx")
}

/// Returns `text` as a path in the repository.
fn path(text: &str) -> RepositoryPath {
    RepositoryPath::from_bytes(text.as_bytes().to_vec())
}

/// Returns a place that differs in everything from what the window shows at first, for the repository at `top_folder`.
fn changed_place(top_folder: PathBuf) -> ChangesPlace {
    let folders = |names: &[&str]| Arc::new(names.iter().map(|name| path(name)).collect::<BTreeSet<_>>());
    let not_text = RepositoryPath::from_bytes(b"src/\xff.cs".to_vec());
    ChangesPlace {
        top_folder: Some(top_folder),
        arrangement: ChangesArrangement {
            collapsed: [folders(&[]), folders(&["src/app"]), folders(&["\"quoted\"", "docs"])],
            are_roots_collapsed: [true, false, false],
            expanded_sections: [true, false, true],
            selected: [Some(SelectedRow::Repository), Some(SelectedRow::Folder(path("src/app"))), Some(SelectedRow::File(not_text))],
            is_stashes_expanded: true,
        },
        selected_stash: Some("5f3a".to_owned()),
        scrolling: ChangesScrolling { first_rows: [0, 4, 70], window: 250 },
    }
}

/// Covers SOLSTATE-042: what is written is read again, and a repository that was moved together with the solution is found.
#[test]
fn from_value_when_a_place_was_written_should_return_it() {
    for (case, top_folder, moved) in [
        ("the repository holds the solution", folder("work/shop"), folder("moved/shop")),
        ("the solution is in its top folder", folder("work/shop/src"), folder("moved/shop/src")),
        ("the repository is elsewhere", folder("elsewhere"), folder("elsewhere")),
    ] {
        // Act
        let written = changed_place(top_folder.clone()).to_value(&solution_in("work/shop/src")).expect("something is collapsed");
        let read = ChangesPlace::from_value(&written, &solution_in("work/shop/src"));
        let read_after_moving = ChangesPlace::from_value(&written, &solution_in("moved/shop/src"));

        // Assert
        assert_eq!(read, changed_place(top_folder), "case: {case}, written: {written}");
        assert_eq!(read_after_moving, changed_place(moved), "case: {case}, written: {written}");
    }
}

/// Covers SOLSTATE-004: nothing is written for a window that shows what it shows at first, nor for one without a repository.
#[test]
fn to_value_when_nothing_was_changed_should_return_none() {
    // Arrange
    let untouched = ChangesPlace { top_folder: Some(folder("work")), ..ChangesPlace::default() };
    let without_repository = ChangesPlace { top_folder: None, ..changed_place(folder("work")) };

    // Act
    let written = [untouched, without_repository].map(|place| place.to_value(&solution_in("work")));

    // Assert
    assert_eq!(written, [None, None]);
}

/// Covers SOLSTATE-046 for what somebody has written into the file: what makes no sense is left out, and the limits hold.
#[test]
fn from_value_when_it_makes_no_sense_should_leave_that_out() {
    // Arrange
    let many: Vec<String> = (0..30_000).map(|index| format!("folder{index}")).collect();
    let nonsense = [json!(null), json!([]), json!({ "repository": "" }), json!({ "repository": 99 }), json!({ "repository": -1 })];
    let mixed = json!({
        "repository": 0,
        "sections": {
            "unmerged": 3,
            "staged": { "isExpanded": "no", "collapsed": { "a": 1 }, "selected": { "file": "" }, "firstRow": -4 },
            "changes": { "isExpanded": false, "collapsed": [null, "\"open", "a\u{0}b", "docs"], "selected": ["docs"], "firstRow": u64::MAX },
            "others": { "isExpanded": false },
        },
        "isStashesExpanded": 1,
        "selectedStash": [],
        "scroll": "far",
    });

    // Act
    let of_nonsense = nonsense.map(|value| ChangesPlace::from_value(&value, &solution_in("work")));
    let of_mixed = ChangesPlace::from_value(&mixed, &solution_in("work"));
    let of_many = ChangesPlace::from_value(&json!({ "repository": 0, "sections": { "changes": { "collapsed": many } } }), &solution_in("work"));

    // Assert
    assert_eq!(of_nonsense, [(); 5].map(|()| ChangesPlace::default()));
    let [_, _, changes] = &of_mixed.arrangement.collapsed;
    assert_eq!(**changes, BTreeSet::from([path("docs")]));
    assert_eq!(of_mixed.arrangement.expanded_sections, [true, true, false]);
    assert_eq!(of_mixed.arrangement.selected, [None, None, None]);
    assert_eq!((of_mixed.arrangement.is_stashes_expanded, of_mixed.selected_stash, of_mixed.scrolling.window), (false, None, 0));
    assert!(of_mixed.scrolling.first_rows.iter().all(|row| *row <= 10_000_000));
    assert_eq!(of_many.arrangement.collapsed.map(|folders| folders.len()), [0, 0, 20_000]);
}

/// Covers SOLSTATE-046: no more folders are written than are read.
#[test]
fn to_value_when_very_many_folders_are_collapsed_should_write_a_part() {
    // Arrange
    let mut place = changed_place(folder("work"));
    let [_, _, changes] = &mut place.arrangement.collapsed;
    *changes = Arc::new((0..30_000).map(|index| path(&format!("folder{index}"))).collect());

    // Act
    let written = place.to_value(&solution_in("work")).expect("something is collapsed");

    // Assert
    let folders = written.pointer("/sections/changes/collapsed").and_then(Value::as_array).map(Vec::len);
    assert_eq!(folders, Some(20_000));
}
