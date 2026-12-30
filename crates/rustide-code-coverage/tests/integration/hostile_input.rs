//! Hostile-input tests for [`rustide_code_coverage::register_code_coverage`]: results, lists and files in the folders of the runs that no collector and no
//! Rustide has written.

use std::{collections::BTreeMap, fs};

use rustide_commands::CommandOutcome;
use rustide_user_interface::TestRunEnding;
use serde_json::{Value, json};

use crate::coverage_shell::CoverageShell;

/// The state of the results.
const RESULTS: &str = "code-coverage.results";

/// The state of the window.
const WINDOW: &str = "code-coverage.window";

/// The state of the hotspots.
const HOTSPOTS: &str = "code-coverage.risk-hotspots";

/// Plays the run `number`, whose collector leaves `text` and which ends as `ending` says.
fn run_that_leaves(shell: &CoverageShell, number: u64, ending: TestRunEnding, text: &str) {
    let collectors = shell.begin_run(number);
    assert!(!collectors.is_empty(), "the collector takes part");
    shell.end_run(number, ending, collectors.first().map(|collector| (collector, text)));
}

/// Returns results in which `classes`, each with its members, are written in the usual source file of `shell`.
fn results_of(shell: &CoverageShell, assembly: &str, classes: &Value) -> String {
    json!({ assembly: { shell.source().to_string_lossy(): classes } }).to_string()
}

/// Returns the number at `pointer` of `state`.
fn number(state: &Value, pointer: &str) -> Option<u64> {
    state.pointer(pointer)?.as_u64()
}

/// Returns the texts of the files with the results that are in the folders of the runs, by their paths.
fn written_files(shell: &CoverageShell) -> BTreeMap<String, String> {
    let files = shell.files.everything_below("runs").into_iter().filter(|(name, _)| name.to_ascii_lowercase().ends_with(".xml"));
    files.filter_map(|(name, content)| Some((name, String::from_utf8(content?).ok()?))).collect()
}

/// Covers COVERAGE-003, COVERAGE-015: results that are damaged give nothing, and the state says why there is no coverage.
#[test]
fn run_when_the_results_are_damaged_should_have_no_classes_and_say_why() {
    // Arrange
    let shell = CoverageShell::new();
    let whole = shell.results();
    let usual = |member: &str| results_of(&shell, "Shop.Tests.dll", &json!({ "Shop.Tests.Cart": { "Add()": "here" } })).replace("\"here\"", member);
    let cases = [
        ("empty", String::new()),
        ("no JSON", "<coverage />".to_owned()),
        ("cut off in the middle", whole.split_at(whole.len() / 2).0.to_owned()),
        ("without the last character", whole.split_at(whole.len() - 1).0.to_owned()),
        ("NUL characters", "\0".repeat(whole.len())),
        ("null", "null".to_owned()),
        ("lists nested 100,000 levels deep", "[".repeat(100_000)),
        ("objects nested 100,000 levels deep", "{\"a\":".repeat(100_000)),
        ("a member nested 100,000 levels deep", usual(&"{\"Lines\":".repeat(100_000))),
        ("a member that is a text of a megabyte", usual(&format!("\"{}\"", "a".repeat(1_048_576)))),
        ("lines that are a list", usual(r#"{"Lines":[5,6],"Branches":[]}"#)),
        ("hits that are a text", usual(r#"{"Lines":{"5":"many"},"Branches":[]}"#)),
        ("a branch without its line", usual(r#"{"Lines":{"5":1},"Branches":[{"Hits":1}]}"#)),
        ("a branch that is null", usual(r#"{"Lines":{"5":1},"Branches":[null]}"#)),
        ("hits that are no finite number", usual(r#"{"Lines":{"5":1e999},"Branches":[]}"#)),
        ("something behind the results", format!("{whole}{whole}")),
    ];

    for (number, (case, text)) in (1..).zip(cases) {
        // Act
        run_that_leaves(&shell, number, TestRunEnding::Completed, &text);

        // Assert
        let state = shell.state(RESULTS);
        assert_eq!((&state["classCount"], &state["isRunning"]), (&json!(0), &json!(false)), "case: {case}: {state}");
        assert!(state["noCoverageReason"].as_str().is_some_and(|reason| !reason.is_empty()), "case: {case}: {state}");
        assert!(shell.lines().is_empty(), "case: {case}");
    }
}

/// Covers COVERAGE-006: what a collector left of a run that did not end by itself changes nothing, however whole it looks.
#[test]
fn run_when_it_did_not_complete_but_left_results_should_keep_those_of_the_run_before() {
    for ending in [TestRunEnding::Cancelled, TestRunEnding::BrokenOff] {
        // Arrange
        let shell = CoverageShell::new();
        shell.run_tests(1);
        let before = shell.state(RESULTS)["classes"].clone();
        let other = results_of(&shell, "Shop.Tests.dll", &json!({ "Shop.Tests.Other": { "Add()": { "Lines": { "5": 1 }, "Branches": [] } } }));

        // Act
        run_that_leaves(&shell, 2, ending, &other);

        // Assert
        let state = shell.state(RESULTS);
        assert_eq!(state["classes"], before, "{ending:?}");
        assert!(state["noCoverageReason"].is_string(), "{ending:?}: {state}");
    }
}

/// Covers COVERAGE-015, COVERAGE-053: numbers that no run gives lead to no number that contradicts another one.
#[test]
fn run_when_the_numbers_are_out_of_range_should_keep_the_numbers_consistent() {
    // Arrange
    let branch = |line: i64, offset: i64, hits: i64| json!({ "Line": line, "Offset": offset, "Hits": hits });
    let lines = [
        json!({ "5": i64::MAX, "6": i64::MIN }),
        json!({ "-1": 1, "0": 1, "5": 1, "9": 1, "16000000": 1, "4294967296": 1, "9223372036854775807": 1 }),
        json!({ "5": -1, "6": -9 }),
    ];

    for (case, hits_of_lines) in lines.into_iter().enumerate() {
        let shell = CoverageShell::new();
        let branches = [branch(5, i64::MIN, i64::MAX), branch(5, i64::MIN, i64::MIN), branch(i64::MAX, 0, 1), branch(-3, i64::MAX, 1), branch(6, -1, -1)];
        let member = json!({ "Lines": hits_of_lines, "Branches": branches });
        let classes = json!({ "Shop.Tests.Cart": { "First()": member, "Second()": member }, "Shop.Tests.Other": { "Third()": member } });

        // Act
        run_that_leaves(&shell, 1, TestRunEnding::Completed, &results_of(&shell, "Shop.Tests.dll", &classes));

        // Assert
        let state = shell.state(RESULTS);
        for place in ["/summary/numbers", "/classes/0/numbers", "/classes/1/numbers"] {
            let of = |name: &str| number(&state, &format!("{place}/{name}")).unwrap_or(u64::MAX);
            assert_eq!(of("coveredLines").checked_add(of("uncoveredLines")), Some(of("coverableLines")), "case {case}, {place}: {state}");
            assert!(of("coverableLines") <= of("totalLines") && of("coveredBranches") <= of("branches"), "case {case}, {place}: {state}");
        }
        shell.run("code-coverage.choose-file", &[("path", &shell.source().to_string_lossy())]);
        assert!(shell.lines().iter().all(|(line, _)| (1..=8).contains(line)), "case {case}: {:?}", shell.lines());
    }
}

/// Covers COVERAGE-015, COVERAGE-071: a line that ran as often as can be counted, in several members, is one that ran.
#[test]
fn run_when_the_hits_are_the_largest_should_count_the_line_as_covered() {
    // Arrange
    let shell = CoverageShell::new();
    let member = json!({ "Lines": { "5": i64::MAX }, "Branches": [] });
    let classes = json!({ "Shop.Tests.Cart": { "First()": member, "Second()": member }, "Shop.Tests.Other": { "Third()": member } });

    // Act
    run_that_leaves(&shell, 1, TestRunEnding::Completed, &results_of(&shell, "Shop.Tests.dll", &classes));

    // Assert
    shell.run("code-coverage.choose-file", &[("path", &shell.source().to_string_lossy())]);
    assert_eq!(shell.lines(), [(5, "covered".to_owned())]);
}

/// Covers COVERAGE-070, COVERAGE-071: a method with more ways through it than can be counted is over the limits, and nothing overflows.
#[test]
fn hotspots_when_a_method_has_countless_ways_should_list_it() {
    // Arrange
    let shell = CoverageShell::new();
    let branches: Vec<Value> = (0..20_000).map(|place| json!({ "Line": 5, "Offset": place / 2, "Hits": 0 })).collect();
    let classes = json!({ "Shop.Tests.Cart": { "System.Void Shop.Tests.Cart::Add()": { "Lines": { "5": 0 }, "Branches": branches } } });

    // Act
    run_that_leaves(&shell, 1, TestRunEnding::Completed, &results_of(&shell, "Shop.Tests.dll", &classes));

    // Assert
    let method = shell.state(HOTSPOTS)["methods"][0].clone();
    assert_eq!((&method["isOverNpathComplexity"], &method["isOverCyclomaticComplexity"]), (&json!(true), &json!(true)), "{method}");
}

/// Covers COVERAGE-015, COVERAGE-053, COVERAGE-120: thousands of classes with names that nobody gives are listed, each once, and every view can be read.
#[test]
fn run_when_there_are_thousands_of_odd_names_should_list_each_class_once() {
    // Arrange
    let shell = CoverageShell::new();
    let long = "a".repeat(10_000);
    let odd = ["", " ", "\0", "\n", "\u{202E}", "\u{FEFF}", "..", ".", "'\"&;", "`1", "𝄞", &long];
    let mut classes = json!({});
    for number in 0..3_000 {
        let ending = odd[number % odd.len()];
        classes[format!("Shop.Odd{number}{ending}")] = json!({ "Add()": { "Lines": { "5": 1 }, "Branches": [] } });
    }

    // Act
    run_that_leaves(&shell, 1, TestRunEnding::Completed, &results_of(&shell, "Shop.Tests.dll", &classes));

    // Assert
    let state = shell.state(RESULTS);
    assert_eq!((&state["classCount"], &state["summary"]["classes"]), (&json!(3_000), &json!(3_000)));
    // They all stand in one file, whose line counts once.
    assert_eq!(state["summary"]["numbers"]["coverableLines"], json!(1));
    for view in ["coverage", "summary", "risk-hotspots", "log"] {
        assert_eq!(shell.run("code-coverage.set-view", &[("view", view)]), CommandOutcome::Completed);
        assert_eq!(shell.state(WINDOW)["view"], json!(view));
    }
    for grouping in ["none", "assembly"] {
        shell.run("code-coverage.group-by", &[("grouping", grouping)]);
    }
    shell.run("code-coverage.filter", &[("text", "ODD2999")]);
    assert_eq!(shell.state(RESULTS)["classCount"], json!(3_000));
}

/// Covers COVERAGE-015: files outside of the solution's folder are left out with their classes, however their paths are written, and the others count.
#[test]
fn run_when_files_are_outside_of_the_solution_should_leave_them_out() {
    // Arrange
    let shell = CoverageShell::new();
    let outside = shell.files.write("Outside/Secret.cs", "class Secret\n{\n}\n");
    shell.files.write("ShopOther/Secret.cs", "class Secret\n{\n}\n");
    let mut results: Value = serde_json::from_str(&shell.results()).expect("the usual results are whole");
    let places = [
        outside.to_string_lossy().into_owned(),
        shell.files.path("ShopOther/Secret.cs").to_string_lossy().into_owned(),
        shell.files.path("Shop/../Outside/Secret.cs").to_string_lossy().into_owned(),
        shell.files.path("Shop/Shop.Tests/../../Outside/Secret.cs").to_string_lossy().into_owned(),
        "Shop/Shop.Tests/Secret.cs".to_owned(),
        "../Outside/Secret.cs".to_owned(),
        String::new(),
        "\0".to_owned(),
    ];
    for (number, place) in places.iter().enumerate() {
        results["Shop.Secret.dll"][place][format!("Shop.Secret{number}")]["Add()"] = json!({ "Lines": { "1": 1 }, "Branches": [] });
    }

    // Act
    run_that_leaves(&shell, 1, TestRunEnding::Completed, &results.to_string());

    // Assert
    let state = shell.state(RESULTS);
    assert_eq!((&state["classCount"], &state["summary"]["files"], &state["summary"]["assemblies"]), (&json!(1), &json!(1), &json!(1)), "{state}");
    assert!(!state["classes"].to_string().contains("Secret"), "{state}");
    shell.run("code-coverage.choose-file", &[("path", &outside.to_string_lossy())]);
    let of_file = shell.state("code-coverage.file");
    assert_eq!((&of_file["hasResults"], &of_file["lines"]), (&json!(false), &json!([])), "{of_file}");
}

/// Covers COVERAGE-080: names with markup and characters that XML cannot have stay names in the written files, and add no elements to them.
#[test]
fn open_files_when_names_have_markup_should_write_them_as_names() {
    // Arrange
    let shell = CoverageShell::new();
    let markup = "\"/><package name=\"added\"><!-- ]]> &amp; & ' \u{1}\0\u{B}\u{FFFE}\u{FFFF}\r\n\t";
    let source = shell.files.write("Shop/Shop.Tests/It's & Co.cs", "class A\n{\n}\n");
    let branches: Vec<Value> = (0..100).map(|place| json!({ "Line": 1, "Offset": place / 2, "Hits": 0 })).collect();
    let member = json!({ "Lines": { "1": 0 }, "Branches": branches });
    let results = json!({ format!("Shop{markup}.dll"): { source.to_string_lossy(): { format!("Shop.A{markup}"): { format!("System.Void A::Run{markup}()"): member } } } });
    run_that_leaves(&shell, 1, TestRunEnding::Completed, &results.to_string());

    // Act
    let outcomes = ["code-coverage.open-results-file", "code-coverage.open-risk-hotspots-file"].map(|id| shell.run(id, &[]));

    // Assert
    let files = written_files(&shell);
    assert_eq!((outcomes, files.len()), ([CommandOutcome::Completed, CommandOutcome::Completed], 2), "{:?}", files.keys());
    for (name, text) in &files {
        let is_allowed = |character: char| !matches!(character, '\0'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}');
        assert!(text.chars().all(is_allowed), "{name} has a character that XML cannot have");
        let references = text.match_indices('&').map(|(place, _)| text.split_at(place + 1).1);
        assert!(references.into_iter().all(|rest| ["amp;", "lt;", "gt;", "quot;", "apos;", "#"].iter().any(|known| rest.starts_with(known))), "{name}: {text}");
        assert!(!text.contains("name=\"added\"") && !text.contains("<!--"), "{name}: {text}");
        assert!(text.matches("<package ").count() <= 1, "{name}: {text}");
    }
    assert!(files.values().any(|text| text.contains("<package ")), "{files:?}");
}

/// Covers COVERAGE-081, COVERAGE-082: only the files that Rustide wrote go with the results, and what somebody else has put beside them stays.
#[test]
fn clear_when_something_else_is_beside_the_files_should_delete_only_its_own() {
    // Arrange
    let shell = CoverageShell::new();
    shell.run_tests(1);
    shell.run("code-coverage.open-results-file", &[]);
    let mine = [shell.files.write("runs/photo.txt", "my photo"), shell.files.write("runs/album/coverage.xml", "my own file")];
    let before = written_files(&shell).len();

    // Act
    let outcome = shell.run("code-coverage.clear", &[]);

    // Assert
    assert_eq!((outcome, before), (CommandOutcome::Completed, 2));
    assert_eq!(written_files(&shell).into_values().collect::<Vec<_>>(), ["my own file"]);
    assert!(mine.iter().all(|path| path.exists()));
}

/// Covers COVERAGE-080, COVERAGE-081: a second file of the same results takes the place of the first one and nothing piles up.
#[test]
fn open_results_file_when_it_runs_twice_should_have_one_file() {
    // Arrange
    let shell = CoverageShell::new();
    shell.run_tests(1);
    shell.run("code-coverage.open-results-file", &[]);
    let first = written_files(&shell);

    // Act
    let outcome = shell.run("code-coverage.open-results-file", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((first.len(), written_files(&shell).into_keys().collect::<Vec<_>>()), (1, first.into_keys().collect::<Vec<_>>()));
}

/// Covers COVERAGE-011, COVERAGE-092: what an earlier run left and cannot be put back is said in the output, and the next run goes on.
#[test]
fn run_when_an_earlier_list_is_damaged_should_say_so_in_the_output() {
    // Arrange
    let shell = CoverageShell::new();
    let assembly = shell.files.write("Shop/bin/Shop.dll", "MZ the user's own");
    let list = shell.files.write("runs/earlier/kept/0/kept.json", "{\"files\":[{\"path\":");
    let line_count = || {
        shell.run("code-coverage.set-view", &[("view", "log")]);
        number(&shell.state(WINDOW), "/content/lineCount").unwrap_or_default()
    };
    let before = line_count();

    // Act
    let collectors = shell.begin_run(1);

    // Assert
    assert_eq!(collectors.len(), 1);
    assert!(line_count() > before, "the output says nothing: {}", shell.state(WINDOW));
    assert!(list.exists());
    assert!(fs::read_to_string(assembly).is_ok_and(|text| text.ends_with("the user's own")));
}
