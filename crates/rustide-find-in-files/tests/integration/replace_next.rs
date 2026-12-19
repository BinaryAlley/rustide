//! Integration tests for Replace Next (FINDFILES-050): one match at a time, always in an open document.

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::Value;

use crate::{
    find_shell::{FindShell, refusal, shop, value_at},
    replace_shell::{AFTER, BEFORE, REPLACE_NEXT, UNDO, UNDO_STEPS, has_run, moments, on_disk, three_files},
};

/// The arguments that set options, by their names.
type Options = &'static [(&'static str, &'static str)];

/// A document where the selection is no match: what that shows, its text, the selected bytes, the text to find and the options.
type WithoutMatch = (&'static str, &'static str, (usize, usize), &'static str, Options);

/// One replacement: the document's text, the selected bytes, the text to find with the new one, the options, and the text afterwards.
type OneReplacement = (&'static str, (usize, usize), (&'static str, &'static str), Options, &'static str);

/// Returns the shell with a solution whose first file, `Cart.txt`, holds `contents` and is open with the bytes from `selected.0` to `selected.1` selected,
/// and whose second file, `Last.txt`, holds the word `Total`.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened(contents: &str, (anchor, head): (usize, usize)) -> Result<(SolutionOnDisk, FindShell), String> {
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.txt", contents);
    files.write("Shop/App/Last.txt", "last Total\n");
    files.add_project("App", &["Shop/App/Cart.txt", "Shop/App/Last.txt"]);
    let shell = FindShell::new(&files)?;
    shell.open(&path);
    let (anchor, head) = (anchor.to_string(), head.to_string());
    shell.run("editor.set-selection", &[("path", &path.to_string_lossy()), ("anchor", &anchor), ("head", &head)]);
    Ok((files, shell))
}

/// Runs Replace Next for `texts` with `options`, to its end.
fn replace_next(shell: &FindShell, texts: (&str, &str), options: &[(&str, &str)]) -> CommandOutcome {
    let outcome = shell.start_replacing(REPLACE_NEXT, texts, options);
    shell.settle();
    outcome
}

/// Returns where the selection of the active document begins and ends, in bytes.
fn selection(shell: &FindShell) -> (u64, u64) {
    let document = shell.active_document();
    let [anchor, head] = ["/selection/anchor", "/selection/head"].map(|end| value_at(&document, end).as_u64().unwrap_or(u64::MAX));
    (anchor.min(head), anchor.max(head))
}

/// Covers FINDFILES-050 and FINDFILES-052: pressed again and again, it goes through the matches of every file, replaces each, and saves nothing.
#[test]
fn replace_next_when_repeated_should_replace_one_match_after_the_other_through_all_files() {
    // Arrange
    let (files, shell) = opened("Total, Total\n", (0, 0)).expect("the shell can be set up");
    let paths = ["Shop/App/Cart.txt", "Shop/App/Last.txt"].map(|name| files.path(name));
    let mut seen = Vec::new();

    // Act
    for _ in 0..4 {
        let outcome = replace_next(&shell, ("Total", "Sum"), &[]);
        assert!(has_run(&outcome), "{outcome:?}");
        seen.push((paths.each_ref().map(|path| shell.text_of(path)), shell.selected_text()));
    }

    // Assert
    let expected = [
        ("Total, Total\n", "last Total\n", "Total"),
        ("Sum, Total\n", "last Total\n", "Total"),
        ("Sum, Sum\n", "last Total\n", "Total"),
        ("Sum, Sum\n", "last Sum\n", ""),
    ];
    let shown: Vec<(&str, &str, &str)> = seen.iter().map(|([first, last], selected)| (first.as_str(), last.as_str(), selected.as_str())).collect();
    assert_eq!(shown[..3], expected[..3]);
    assert_eq!((shown[3].0, shown[3].1), (expected[3].0, expected[3].1));
    assert_eq!(paths.each_ref().map(|path| on_disk(path)), ["Total, Total\n", "last Total\n"], "a file was saved");
    assert!(paths.iter().all(|path| shell.is_unsaved(path)));
}

/// Covers FINDFILES-050: what is selected is replaced only if it is a match of this search, as a whole and where it stands. Otherwise the selection just goes
/// to the next match, and no text changes.
#[test]
fn replace_next_when_the_selection_is_no_match_should_replace_nothing() {
    let cases: [WithoutMatch; 8] = [
        ("only a caret", "Total Total\n", (2, 2), "Total", &[]),
        ("another text", "Price Total\n", (0, 5), "Total", &[]),
        ("a part of a match", "Total Total\n", (0, 3), "Total", &[]),
        ("more than a match", "Total Total\n", (0, 6), "Total", &[]),
        ("other capitals", "total Total\n", (0, 5), "Total", &[("matchCase", "true")]),
        ("a part of a longer word", "Totals Total\n", (0, 5), "Total", &[("matchWholeWord", "true")]),
        ("a text that is a match only by itself", "xTotal Total\n", (1, 6), r"^Total|\bTotal", &[("useRegularExpressions", "true")]),
        ("two matches at once", "TotalTotal Total\n", (0, 10), "Total", &[]),
    ];

    for (case, contents, selected, text, options) in cases {
        // Arrange
        let (files, shell) = opened(contents, selected).expect("the shell can be set up");

        // Act
        let outcome = replace_next(&shell, (text, "Sum"), options);

        // Assert
        assert!(has_run(&outcome), "{case}: {outcome:?}");
        assert_eq!(shell.text_of(&files.path("Shop/App/Cart.txt")), contents, "{case}");
        assert!(!shell.is_unsaved(&files.path("Shop/App/Cart.txt")), "{case}");
        assert_eq!(shell.selected_text(), "Total", "{case}");
    }
}

/// Covers FINDFILES-050: whichever way a match was selected, it is replaced, and the next match is searched behind the new text, not in it.
#[test]
fn replace_next_when_the_new_text_holds_the_old_one_should_go_on_behind_it() {
    for selected in [(0, 5), (5, 0)] {
        // Arrange
        let (files, shell) = opened("Total Total\n", selected).expect("the shell can be set up");

        // Act
        replace_next(&shell, ("Total", "Total Total Total"), &[]);

        // Assert
        assert_eq!(shell.text_of(&files.path("Shop/App/Cart.txt")), "Total Total Total Total\n", "{selected:?}");
        assert_eq!(selection(&shell), (18, 23), "{selected:?}");
    }
}

/// Covers FINDFILES-056 and FINDFILES-058: the new text is made as by Replace All, from the match as it stands in the file.
#[test]
fn replace_next_when_the_new_text_names_groups_or_preserves_case_should_make_it_like_replace_all() {
    let cases: [OneReplacement; 4] = [
        ("a=1;\r\n", (0, 3), (r"(\w)=(\d)", r"$2\n$1"), &[("useRegularExpressions", "true")], "1\r\na;\r\n"),
        ("a b\n", (0, 1), (r"(\w) ?", "<$1>"), &[("useRegularExpressions", "true")], "a b\n"),
        ("TOTAL\n", (0, 5), ("total", "sum"), &[("preserveCase", "true")], "SUM\n"),
        ("Total\n", (0, 5), ("total", "$1"), &[], "$1\n"),
    ];

    for (contents, selected, texts, options, expected) in cases {
        // Arrange
        let (files, shell) = opened(contents, selected).expect("the shell can be set up");

        // Act
        replace_next(&shell, texts, options);

        // Assert
        assert_eq!(shell.text_of(&files.path("Shop/App/Cart.txt")), expected, "{texts:?} in {contents:?}");
    }
}

/// Covers UNDOREDO-045: the same command used several times is no global action. Each replacement is a step of its own in its file.
#[test]
fn replace_next_when_used_several_times_should_make_ordinary_steps() {
    // Arrange
    let (files, shell) = opened("Total, Total\n", (0, 5)).expect("the shell can be set up");
    let [cart, last] = ["Shop/App/Cart.txt", "Shop/App/Last.txt"].map(|name| files.path(name));
    for _ in 0..3 {
        replace_next(&shell, ("Total", "Sum"), &[]);
    }
    let replaced = [&cart, &last].map(|path| shell.text_of(path));
    let steps = [&last, &cart].map(|path| shell.steps(UNDO_STEPS, path).len());

    // Act
    shell.run(UNDO, &[]);

    // Assert
    assert_eq!(replaced, ["Sum, Sum\n", "last Sum\n"]);
    assert_eq!(steps, [1, 2]);
    assert_eq!(shell.global_enabled(), (false, false));
    assert_eq!([&cart, &last].map(|path| shell.text_of(path)), ["Sum, Total\n", "last Sum\n"]);
}

/// Covers FINDFILES-010 and FINDFILES-050: a match selected in a document that is not searched is not replaced.
#[test]
fn replace_next_when_the_active_document_is_not_searched_should_leave_it_alone() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let loose = files.path("Outside/Loose.txt");
    shell.open(&loose);
    shell.run("editor.set-selection", &[("path", &loose.to_string_lossy()), ("anchor", "4"), ("head", "9")]);
    let selected = shell.selected_text();

    // Act
    // An open document that belongs to no project is searched too unless one says otherwise (FINDFILES-071).
    let outcome = replace_next(&shell, ("Total", "Sum"), &[("includeMiscellaneousFiles", "false")]);

    // Assert
    assert!(has_run(&outcome), "{outcome:?}");
    assert_eq!(selected, "Total");
    assert_eq!((shell.text_of(&loose).as_str(), shell.is_unsaved(&loose)), (BEFORE, false));
    assert_eq!(shell.selected_text(), "Total");
    assert_ne!(shell.active_document()["path"], loose.to_string_lossy().as_ref(), "the next match is in a file of the solution");
}

/// Covers FINDFILES-004, FINDFILES-017 and FINDFILES-058: what makes no sense is refused with a reason, also when a match is selected.
#[test]
fn replace_next_when_an_argument_makes_no_sense_should_refuse_and_change_nothing() {
    // Arrange
    let (files, shell) = opened("Total\n", (0, 5)).expect("the shell can be set up");
    let long = "x".repeat(10_001);
    let cases: [(&str, &[(&str, &str)]); 4] = [
        ("no new text", &[("text", "Total")]),
        ("a new text that is too long", &[("text", "Total"), ("newText", &long)]),
        ("no text", &[("text", ""), ("newText", "Sum")]),
        ("an expression that is not valid", &[("text", "(Total"), ("newText", "Sum"), ("useRegularExpressions", "true")]),
    ];

    for (case, arguments) in cases {
        // Act
        let outcome = shell.run(REPLACE_NEXT, arguments);

        // Assert
        assert!(refusal(&outcome).is_some_and(|message| !message.is_empty()), "{case}: {outcome:?}");
        assert_eq!(shell.text_of(&files.path("Shop/App/Cart.txt")), "Total\n", "{case}");
        assert_eq!(shell.state("find-in-files.search")["step"], Value::Null, "{case}");
    }
}

/// Covers FINDFILES-050 and AGENTS.md rule 25: what the user types while the next match is searched stays, and nothing is replaced at a place that has moved.
#[test]
fn replace_next_when_the_document_is_edited_meanwhile_should_keep_what_was_typed() {
    for moment in moments() {
        // Arrange
        let (files, [path, _, _]) = three_files();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&path);
        shell.run("editor.set-selection", &[("path", &path.to_string_lossy()), ("anchor", "4"), ("head", "9")]);
        let started = shell.start_replacing(REPLACE_NEXT, ("Total", "Sum"), &[]);
        assert!(has_run(&started), "{started:?}");
        let is_running = shell.go_on(moment);

        // Act
        shell.type_at_start(&path, "new ");
        shell.settle();

        // Assert
        let text = shell.text_of(&path);
        assert!([AFTER, BEFORE].iter().any(|end| text == format!("new {end}")), "moment {moment}: {text:?}");
        if !is_running {
            break;
        }
    }
}
