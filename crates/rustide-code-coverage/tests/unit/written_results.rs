//! Unit tests for the files with the results.

use std::{
    fs,
    time::{Duration, SystemTime},
};

use tempfile::tempdir;

use crate::{
    coverage_rows::FileMarks,
    risk_hotspots::{HotspotChoices, HotspotLimits, HotspotRows},
    sample_results::sample_results,
    written_results::{write_hotspots, write_results},
};

/// Covers COVERAGE-080: the file has the assemblies, classes, methods and lines in the Cobertura format, with what XML reserves written so that it can be read.
#[test]
fn write_results_when_there_are_classes_should_write_them_in_the_cobertura_format() {
    // Arrange
    let folder = tempdir().expect("there is a folder");
    let path = folder.path().join("new").join("coverage.xml");
    let results = sample_results(&[(("Shop.Core", "Shop.Core.List<\"T\">", "/Shop & Co/Cart.cs"), &[2, 0], Some((3, 4)))]);

    // Act
    write_results(&path, &results, SystemTime::UNIX_EPOCH + Duration::from_secs(90)).expect("the file is written");

    // Assert
    let text = fs::read_to_string(&path).expect("the file is there");
    let parts = [
        "<coverage line-rate=\"0.5000\" branch-rate=\"1.0000\" lines-covered=\"1\" lines-valid=\"2\"",
        "timestamp=\"90\"",
        "<package name=\"Shop.Core\" line-rate=\"0.5000\"",
        "<class name=\"Shop.Core.List&lt;&quot;T&quot;&gt;\" filename=\"/Shop &amp; Co/Cart.cs\"",
        "<method name=\"Run0\" signature=\"()\" line-rate=\"0.5000\" branch-rate=\"1.0000\" complexity=\"3\">",
        "<line number=\"1\" hits=\"2\" branch=\"false\" />",
        "<line number=\"2\" hits=\"0\" branch=\"false\" />",
    ];
    assert!(parts.iter().all(|part| text.contains(part)), "{text}");
    assert_eq!((text.matches("<class ").count(), text.matches("</class>").count(), text.ends_with("</coverage>\n")), (1, 1, true));
}

/// Covers COVERAGE-080: the methods are written with their measures and the limits.
#[test]
fn write_hotspots_when_methods_are_over_a_limit_should_write_them() {
    // Arrange
    let folder = tempdir().expect("there is a folder");
    let path = folder.path().join("hotspots.xml");
    let results = sample_results(&[(("Shop.Core", "Shop.Core.Cart", "/Shop/Cart.cs"), &[1], Some((31, 7)))]);
    let limits = HotspotLimits { cyclomatic: 30, crap: 15, npath: 200 };
    let hotspots = HotspotRows::new(&results, &HotspotChoices { limits, ..HotspotChoices::default() }, &FileMarks::default());

    // Act
    write_hotspots(&path, &hotspots).expect("the file is written");

    // Assert
    let text = fs::read_to_string(&path).expect("the file is there");
    let method = "assembly=\"Shop.Core\" class=\"Shop.Core.Cart\" name=\"System.Void Shop.Core.Cart::Run0()\" cyclomatic-complexity=\"31\" crap-score=\"31.0\" npath-complexity=\"7\"";
    assert!(text.contains("cyclomatic-complexity-limit=\"30\"") && text.contains(method), "{text}");
}

/// Covers COVERAGE-080: a file that cannot be written is an error, and nothing else happens.
#[test]
fn write_results_when_the_folder_is_a_file_should_say_so() {
    // Arrange
    let folder = tempdir().expect("there is a folder");
    let taken = folder.path().join("taken");
    fs::write(&taken, "").expect("the file is written");

    // Act
    let written = write_results(&taken.join("coverage.xml"), &sample_results(&[]), SystemTime::UNIX_EPOCH);

    // Assert
    assert!(written.is_err());
}
