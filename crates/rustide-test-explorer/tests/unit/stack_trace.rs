//! Unit tests for [`StackTraceLine`]: which lines of a stack trace the details show, which file and line each names, and which are links (TESTEXP-052).

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_workspace::fixtures::SampleSolutionLoad;
#[cfg(windows)]
use rustide_workspace::{SolutionFile, SolutionSession, SolutionTree};

use super::{ShownStackTrace, StackTraceLine};
use crate::result_text::{LONGEST_TEXT, ResultText, ResultTexts};

/// Returns the absolute path of the file `name` in a folder whose name has a blank and parentheses, as the system that the tests run on writes it.
fn file_named(name: &str) -> String {
    if cfg!(windows) { format!("C:\\Program Files (x86)\\shop\\{name}") } else { format!("/opt/shop (old)/{name}") }
}

/// Returns the lines that the details show of the stack trace `trace`, of which no file belongs to a solution.
fn shown(trace: &str) -> Vec<StackTraceLine> {
    StackTraceLine::shown(&ResultText::new(trace), None)
}

/// Returns the file and the line that the one line `line` names, or `None` when it names none or is not shown as one line.
fn place_of(line: &str) -> Option<(PathBuf, u32)> {
    let lines = shown(line);
    let [only] = lines.as_slice() else { return None };
    only.place.clone()
}

/// Returns the texts of `lines`.
fn texts(lines: &[StackTraceLine]) -> Vec<&str> {
    lines.iter().map(|line| line.text.as_ref()).collect()
}

/// Covers TESTEXP-052: an entry names its file and its line, whatever the words around them are, whatever is in the name of the method and of the file, and
/// its text stays as it was written.
#[test]
fn shown_when_a_line_names_a_method_a_file_and_a_line_should_keep_its_text_and_name_the_place() {
    // Arrange
    let file = file_named("Cart Tests.cs");
    let entries = [
        format!("   at Shop.Cart.Add(Int32 price) in {file}:line 14"),
        format!("   bei Shop.Cart.Add(Int32 price) in {file}:Zeile 14"),
        format!("at Shop.Box`1.<>c__DisplayClass2_0.<Add>b__0[T](T item, Func`2 choose) in {file}:line 14"),
        format!("\tat Shop.Cart.<Add>d__3.MoveNext() in {file}:line 14"),
        format!("   at Shop.Cart..ctor() in {file}:line 14  "),
    ];

    for entry in &entries {
        // Act
        let lines = shown(entry);

        // Assert
        assert_eq!(texts(&lines), [entry.as_str()], "the text is unchanged");
        assert_eq!(lines.first().and_then(|line| line.place.clone()), Some((PathBuf::from(&file), 14)), "{entry}");
        assert!(lines.iter().all(|line| !line.is_link), "nothing is a link without a solution");
    }
}

/// Covers TESTEXP-052: a line that is no entry, or an entry that names no file that can be opened or no line of it, is plain text and names no place.
#[test]
fn shown_when_a_line_names_no_place_should_show_it_as_plain_text() {
    // Arrange
    let file = file_named("Cart.cs");
    let file_without_parentheses = if cfg!(windows) { "C:\\shop\\Cart.cs" } else { "/shop/Cart.cs" };
    let plain = [
        "   at Shop.Cart.Add(Int32 price)".to_owned(),
        "--- End of stack trace from previous location ---".to_owned(),
        "   ".to_owned(),
        "   at Shop.Cart.Add(Int32 price) in Cart.cs:line 14".to_owned(),
        format!("   at Shop.Cart.Add(Int32 price) in {file}:line 0"),
        format!("   at Shop.Cart.Add(Int32 price) in {file}:line"),
        format!("   at Shop.Cart.Add(Int32 price) in {file}:line fourteen"),
        format!("   at Shop.Cart.Add(Int32 price) in {file}:line -14"),
        format!("   at Shop.Cart.Add(Int32 price) in {file}:line 99999999999999999999"),
        format!("   at Shop.Cart.Add(Int32 price) in {file}"),
        format!("   at Shop.Cart.Add(Int32 price in {file_without_parentheses}:line 14"),
        format!("Expected (1) but was (2) in {file}:line 14"),
        format!("   at  in {file}:line 14"),
        format!("{file}:line 14"),
    ];

    for line in &plain {
        // Act
        let lines = shown(line);

        // Assert
        assert_eq!(texts(&lines), [line.as_str()], "the line is shown as it was written");
        assert_eq!(place_of(line), None, "{line}");
    }
}

/// Returns the tree of the solution in `folder` whose solution file names `file`, which is written with its whole path.
///
/// # Panics
///
/// Panics when that is no solution, which makes the test fail.
#[cfg(windows)]
#[expect(clippy::expect_used, reason = "a solution that cannot be read must fail the test that needs it")]
fn tree_of(folder: &str, file: &str) -> SolutionTree {
    let text = format!("<Solution><Folder Name=\"/files/\"><File Path=\"{file}\" /></Folder></Solution>");
    let solution = SolutionFile::parse(&Path::new(folder).join("Shop.slnx"), &text).expect("the text is a solution");
    SolutionSession::new(solution).build_tree()
}

/// Covers TESTEXP-052 and TESTEXP-027: a line is no link when its file is on another computer or has a name that Windows keeps for a device, although the
/// solution names that file, unless the solution lies on that computer with the file in its folder.
#[cfg(windows)]
#[test]
fn shown_when_a_file_of_the_solution_may_not_be_opened_should_not_mark_its_line_as_a_link() {
    // Arrange
    let shared = r"\\server.invalid\work\Shop";
    let cases = [
        (r"C:\shop", r"C:\shop\Cart.cs", true),
        (r"C:\shop", r"C:\shop\NUL.cs", false),
        (r"C:\shop", r"\\server.invalid\work\Shop\Cart.cs", false),
        (shared, r"\\server.invalid\work\Shop\Cart.cs", true),
        (shared, r"\\server.invalid\work\Shop\NUL.cs", false),
        (shared, r"\\server.invalid\work\Other\Cart.cs", false),
        (shared, r"C:\shop\Cart.cs", true),
    ];

    for (folder, file, expected) in cases {
        let tree = tree_of(folder, file);
        let trace = ResultText::new(&format!("   at Shop.Cart.Add(Int32 price) in {file}:line 14"));

        // Act
        let lines = StackTraceLine::shown(&trace, Some(&tree));

        // Assert
        assert!(tree.contains_file(tree.root(), Path::new(file)), "{file} belongs to the solution in {folder}");
        assert_eq!(lines.iter().map(|line| line.is_link).collect::<Vec<_>>(), [expected], "{file} in the solution in {folder}");
    }
}

/// Covers TESTEXP-052: the entries whose method is in a namespace of a test framework or of the test platform are left out, with or without a file. A
/// namespace that only begins or ends like one of them is not one of them, and a line that is no entry stays whatever it says.
#[test]
fn shown_when_a_method_is_in_a_test_framework_should_leave_its_line_out() {
    // Arrange
    let file = file_named("Asserts.cs");
    let left_out = [
        format!("   at Xunit.Assert.Equal[T](T expected, T actual) in {file}:line 79"),
        "   at Xunit.Sdk.TestInvoker`1.CallTestMethod(Object testClassInstance)".to_owned(),
        "   at NUnit.Framework.Assert.That(Object actual, IResolveConstraint expression)".to_owned(),
        "   at Microsoft.VisualStudio.TestTools.UnitTesting.Assert.AreEqual[T](T expected, T actual)".to_owned(),
        "   at Microsoft.VisualStudio.TestPlatform.MSTestAdapter.PlatformServices.ThreadOperations.Execute()".to_owned(),
        "   at Microsoft.TestPlatform.CrossPlatEngine.Execution.Run()".to_owned(),
    ];
    let kept = [
        "   at XunitHelpers.Check.Equal(Int32 expected, Int32 actual)",
        "   at Shop.Xunit.Check.Equal(Int32 expected, Int32 actual)",
        "   at NUnitLike.Runner.Run()",
        "   at Microsoft.TestPlatformExtensions.Runner.Run()",
        "   at System.RuntimeMethodHandle.InvokeMethod(Object target, Void** arguments)",
        "Xunit.Sdk.EqualException: the values differ",
        "   at Xunit",
    ];
    let mut written: Vec<&str> = Vec::new();
    for (place, stays) in kept.into_iter().enumerate() {
        written.extend(left_out.get(place).map(String::as_str));
        written.push(stays);
    }

    // Act
    let lines = shown(&written.join("\n"));

    // Assert
    assert_eq!(texts(&lines), kept);
}

/// Covers TESTEXP-052 and TESTEXP-051: the lines are those of the text, whichever way it ends its lines, and one line more or less at its end changes
/// nothing.
#[test]
fn shown_when_the_lines_end_in_different_ways_should_show_each_line_once() {
    // Arrange
    let file = file_named("Cart.cs");
    let entry = format!("   at Shop.Cart.Add(Int32 price) in {file}:line 14");
    let trace = format!("{entry}\r\n   at Shop.Cart.Fill()\n{entry}\n");

    // Act
    let lines = shown(&trace);

    // Assert
    assert_eq!(texts(&lines), [entry.as_str(), "   at Shop.Cart.Fill()", entry.as_str()]);
    let places: Vec<Option<u32>> = lines.iter().map(|line| line.place.as_ref().map(|(_, number)| *number)).collect();
    assert_eq!(places, [Some(14), None, Some(14)]);
    assert_eq!(shown(""), Vec::new());
}

/// Covers TESTEXP-052 and TESTEXP-130: when the text was cut, its last line may lack its end, so it names no place: half a number would be another line.
#[test]
fn shown_when_the_text_was_cut_should_name_no_place_in_its_last_line() {
    // Arrange
    let file = file_named("Cart.cs");
    let entry = format!("   at Shop.Cart.Add(Int32 price) in {file}:line 1234");
    // What is kept ends two characters before the end of the second entry.
    let filler = "x".repeat(LONGEST_TEXT.saturating_sub(entry.len().saturating_mul(2)));
    let cut = format!("{entry}\n{filler}\n{entry}\n   at Shop.Cart.Fill()");

    // Act
    let lines = shown(&cut);

    // Assert
    assert!(ResultText::new(&cut).is_cut);
    let places: Vec<Option<u32>> = lines.iter().map(|line| line.place.as_ref().map(|(_, number)| *number)).collect();
    assert_eq!(places, [Some(1234), None, None], "the first line is whole, and the last one is not");
    assert!(lines.last().is_some_and(|last| last.text.ends_with(":line 12")), "{:?}", lines.last());
}

/// Covers TESTEXP-052: a line is a link when its file belongs to the solution: to one of its projects. A file that only lies in a project's folder makes no
/// link, and nothing is a link while no solution is open.
#[test]
fn shown_when_a_file_belongs_to_the_solution_should_mark_its_lines_as_links() {
    // Arrange
    let load = SampleSolutionLoad::new();
    let tree = load.tree();
    let entry = |file: &Path, line: u32| format!("   at Sample.Library.Services.OrderService.Total() in {}:line {line}", file.display());
    let (of_a_project, beside) = (load.project_file("Sample.Library", "Services/OrderService.cs"), load.project_file("Sample.Library", "obj/Generated.cs"));
    let trace = ResultText::new(&[entry(&of_a_project, 14), entry(&beside, 7), entry(&of_a_project, 20), "   at Sample.Run()".to_owned()].join("\n"));

    // Act
    let with_the_solution = StackTraceLine::shown(&trace, Some(&tree));
    let without_a_solution = StackTraceLine::shown(&trace, None);

    // Assert
    let links: Vec<bool> = with_the_solution.iter().map(|line| line.is_link).collect();
    assert_eq!(links, [true, false, true, false]);
    assert_eq!(with_the_solution.first().and_then(|line| line.place.clone()), Some((of_a_project.clone(), 14)));
    assert!(without_a_solution.iter().all(|line| !line.is_link));
    assert_eq!(texts(&without_a_solution), texts(&with_the_solution));
    let leads_to: Vec<Option<(&Path, u32)>> = with_the_solution.iter().map(StackTraceLine::link).collect();
    assert_eq!(leads_to, [Some((of_a_project.as_path(), 14)), None, Some((of_a_project.as_path(), 20)), None], "only a link leads somewhere");
}

/// Covers TESTEXP-052 and AGENTS.md rule 24: the lines are looked for once for a result and a solution, and again when one of the two is another: the
/// solution is not asked about every file each time the window is drawn.
#[test]
fn lines_when_asked_again_should_look_again_only_for_another_result_or_another_solution() {
    // Arrange
    let load = SampleSolutionLoad::new();
    let file = load.project_file("Sample.Library", "Services/OrderService.cs");
    let trace = format!("   at Sample.Library.Services.OrderService.Total() in {}:line 14", file.display());
    let (texts, same_texts_again) = (Arc::new(ResultTexts::new(None, Some(&trace), None)), Arc::new(ResultTexts::new(None, Some(&trace), None)));
    let without_a_trace = Arc::new(ResultTexts::new(Some("Expected 2 but was 1."), None, None));
    let (tree, tree_without_the_file) = (Arc::new(load.tree()), Arc::new(load.tree_with_files("Sample.Library", &["customer.json"])));
    let shown = ShownStackTrace::default();
    let is_link = |lines: &Arc<[StackTraceLine]>| lines.first().map(|line| line.is_link);

    // Act
    let first = shown.lines(Some(&texts), Some(&tree));
    let again = shown.lines(Some(&texts), Some(&tree));
    let for_another_solution = shown.lines(Some(&texts), Some(&tree_without_the_file));
    let without_a_solution = shown.lines(Some(&texts), None);
    let for_another_result = shown.lines(Some(&same_texts_again), None);
    let nothing = (shown.lines(Some(&without_a_trace), Some(&tree)), shown.lines(None, Some(&tree)));

    // Assert
    assert!(Arc::ptr_eq(&first, &again), "the same lines are given again");
    assert_eq!((is_link(&first), is_link(&for_another_solution), is_link(&without_a_solution)), (Some(true), Some(false), Some(false)));
    assert!(!Arc::ptr_eq(&without_a_solution, &for_another_result) && without_a_solution == for_another_result, "another result is looked at anew");
    assert!(nothing.0.is_empty() && nothing.1.is_empty());
}

/// Covers TESTEXP-052 and AGENTS.md rule 24: what is shown right now never asks the solution: the lines without a link until somebody has looked for the
/// links, and those found last for the same result while the solution is another one.
#[test]
fn shown_when_the_links_were_not_looked_for_should_give_the_lines_without_them() {
    // Arrange
    let load = SampleSolutionLoad::new();
    let file = load.project_file("Sample.Library", "Services/OrderService.cs");
    let trace = format!("   at Sample.Library.Services.OrderService.Total() in {}:line 14", file.display());
    let (texts, other_texts) = (Arc::new(ResultTexts::new(None, Some(&trace), None)), Arc::new(ResultTexts::new(None, Some(&trace), None)));
    let without_a_trace = Arc::new(ResultTexts::new(Some("Expected 2 but was 1."), None, None));
    let (tree, other_tree) = (Arc::new(load.tree()), Arc::new(load.tree_with_files("Sample.Library", &["customer.json"])));
    let shown = ShownStackTrace::default();
    let is_link = |lines: &Arc<[StackTraceLine]>| lines.first().map(|line| line.is_link);

    // Act
    let before = (is_link(&shown.shown(Some(&texts))), shown.is_found(&texts, Some(&tree)));
    let found = shown.lines(Some(&texts), Some(&tree));
    let after = (Arc::ptr_eq(&found, &shown.shown(Some(&texts))), shown.is_found(&texts, Some(&tree)));
    let is_found_for_others = (shown.is_found(&texts, Some(&other_tree)), shown.is_found(&texts, None), shown.is_found(&other_texts, Some(&tree)));

    // Assert
    assert_eq!(before, (Some(false), false));
    assert_eq!((is_link(&found), after), (Some(true), (true, true)));
    assert_eq!(is_found_for_others, (false, false, false), "another solution or another result has to be looked at");
    assert_eq!(is_link(&shown.shown(Some(&other_texts))), Some(false));
    assert!(shown.shown(None).is_empty() && shown.shown(Some(&without_a_trace)).is_empty() && shown.is_found(&without_a_trace, Some(&tree)));
}
