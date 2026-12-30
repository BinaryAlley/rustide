//! Unit tests for [`read_results_file`].

use std::path::Path;

use crate::{
    collected_coverage::CollectedCoverage,
    results_file::{read_results, read_results_file},
};

/// Results as the collector writes them.
const RESULTS: &str = r#"{
  "Shop.Core.dll": {
    "/Shop/Core/Cart.cs": {
      "Shop.Core.Cart": {
        "System.Void Shop.Core.Cart::Add()": {
          "Lines": { "8": 1, "9": 0 },
          "Branches": [
            { "Line": 8, "Offset": 22, "EndOffset": 24, "Path": 0, "Ordinal": 0, "Hits": 1, "IsReachable": true },
            { "Line": 8, "Offset": 22, "EndOffset": 48, "Path": 1, "Ordinal": 1, "Hits": 0, "IsReachable": true },
            { "Line": 8, "Offset": 22, "EndOffset": 50, "Path": 2, "Ordinal": 2, "Hits": 0, "IsReachable": false }
          ]
        }
      },
      "Shop.Core.Cart/<>c": { "System.Int32 Shop.Core.Cart/<>c::<Add>b__0()": { "Lines": { "10": 2 }, "Branches": [] } }
    },
    "/elsewhere/Library.cs": { "Library": { "Load()": { "Lines": { "1": 1 }, "Branches": [] } } }
  }
}"#;

/// Reads `text`, without the files elsewhere.
fn read(text: &str) -> Result<CollectedCoverage, String> {
    read_results(text.as_bytes(), &|path| path.starts_with("/Shop"))
}

/// Covers COVERAGE-005, COVERAGE-015: the members are read by assembly and class, and files that do not count are left out.
#[test]
fn read_results_when_the_results_are_whole_should_have_each_member_of_the_files_that_count() {
    // Act
    let collected = read(RESULTS).expect("the results are whole");

    // Assert
    assert_eq!(collected.files(), [Path::new("/Shop/Core/Cart.cs")]);
    let classes = collected.assemblies.get("Shop.Core").expect("the assembly is named without its extension");
    // What the compiler made for the lambda expression belongs to the class that somebody wrote.
    assert_eq!(classes.keys().collect::<Vec<_>>(), ["Shop.Core.Cart"]);
    let member = classes["Shop.Core.Cart"].get(&(0, "System.Void Shop.Core.Cart::Add()".to_owned())).expect("the member was read");
    assert_eq!(member.lines.iter().collect::<Vec<_>>(), [(&8, &1), (&9, &0)]);
    assert_eq!(member.branches.get(&8), Some(&vec![true, false]));
}

/// Covers COVERAGE-015: results that are cut off, are no JSON, have another form or something behind them give nothing.
#[test]
fn read_results_when_the_results_are_damaged_should_say_so() {
    // Arrange
    let cut_off = RESULTS.split_at(RESULTS.len() / 2).0;
    let deep = "[".repeat(100_000);
    let nested = format!("{{\"a.dll\":{{\"/elsewhere/a.cs\":{deep}");
    let damaged = ["", "null", "[]", "{\"a.dll\": 1}", "{\"a.dll\":{\"/Shop/a.cs\":{\"A\":{\"M\":{\"Lines\":{\"x\":1}}}}}}", "{} {}", cut_off, &deep, &nested];

    // Act
    let outcomes = damaged.map(|text| read(text).map(|_| ()));

    // Assert
    for (outcome, text) in outcomes.iter().zip(damaged) {
        assert!(outcome.is_err(), "{:.80}", text);
    }
}

/// Covers COVERAGE-015: a file that is not there gives nothing, and says so.
#[test]
fn read_results_file_when_there_is_none_should_say_so() {
    // Arrange
    let folder = tempfile::tempdir().expect("there is a temporary folder");

    // Act
    let outcomes = [read_results_file(&folder.path().join("missing.json"), &|_| true), read_results_file(folder.path(), &|_| true)];

    // Assert
    assert!(outcomes.iter().all(Result::is_err));
}
