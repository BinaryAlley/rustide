//! Unit tests for [`TaskRows`].

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_user_interface::{ColumnArrangement, ColumnSorting, ListRows as _, SortDirection};
use rustide_workspace::{DocumentEdit, EditLog, SourcePosition};

use crate::{
    task_column::TaskColumn,
    task_file::{FileKey, TaskFile, TaskProject},
    task_grouping::TaskGrouping,
    task_list::{Task, TaskList, TaskPlace},
    task_rows::{Arrangement, TaskGroup, TaskRow, TaskRowKey, TaskRows, contains_ignoring_capitals},
    task_token::TaskPriority,
    task_view::{GroupColumn, ScopeFiles, TaskView},
    token_finder::FoundTask,
};

/// Returns the path of the file `name` in the folder `folder` of the shop.
fn path_of(folder: &str, name: &str) -> PathBuf {
    Path::new("shop").join(folder).join(name)
}

/// Returns the project file of the project `name`.
fn project_file(name: &str) -> PathBuf {
    Path::new("shop").join(format!("{name}.csproj"))
}

/// Returns the grouping by `columns`, from the outermost to the innermost.
fn by(columns: &[GroupColumn]) -> TaskGrouping {
    columns.iter().fold(TaskGrouping::NONE, |grouping, column| grouping.with_toggled(*column))
}

/// Returns the list of five tasks, in the order of the list:
///
/// ```text
/// 1  App   app/Cart.cs     line 1   Normal  HACK the total is rounded
/// 2  App   app/Cart.cs     line 3   Normal  todo: empty the cart
/// 3  Core  core/Orders.cs  line 2   High    UnresolvedMergeConflict in the totals
/// 4  Core  core/Orders.cs  line 10  Low     LATER: Ärger vermeiden
/// 5  -     docs/Sample.cs  line 1   Normal  TODO: write the sample
/// ```
fn list() -> TaskList {
    let file = |folder: &str, name: &str, project: Option<&str>| {
        Arc::new(TaskFile::new(&path_of(folder, name), project.map(|known| Arc::new(TaskProject::new(known, &project_file(known))))))
    };
    let (cart, orders, sample) = (file("app", "Cart.cs", Some("App")), file("core", "Orders.cs", Some("Core")), file("docs", "Sample.cs", None));
    let task = |id: u64, of_file: &Arc<TaskFile>, line: u32, priority: TaskPriority, description: &str| Task {
        id,
        file: Arc::clone(of_file),
        found: FoundTask { token: "TODO".into(), priority, description: description.into(), line, column: 4 },
    };
    let tasks = [
        task(1, &cart, 1, TaskPriority::Normal, "HACK the total is rounded"),
        task(2, &cart, 3, TaskPriority::Normal, "todo: empty the cart"),
        task(3, &orders, 2, TaskPriority::High, "UnresolvedMergeConflict in the totals"),
        task(4, &orders, 10, TaskPriority::Low, "LATER: Ärger vermeiden"),
        task(5, &sample, 1, TaskPriority::Normal, "TODO: write the sample"),
    ];
    TaskList::new(tasks.into_iter(), 0, 0)
}

/// Returns the view that shows every task in the order of the list, with the columns that are shown at first.
fn view() -> TaskView {
    TaskView {
        scope: ScopeFiles::All,
        search: String::new(),
        shown_columns: TaskColumn::shown(&ColumnArrangement::DEFAULT),
        sorting: None,
        grouping: TaskGrouping::NONE,
        collapsed: Arc::default(),
    }
}

/// Returns the rows that `shown` shows of [`list`].
fn rows(shown: &TaskView) -> TaskRows {
    let tasks = Arc::new(list());
    let arrangement = Arc::new(Arrangement::new(&tasks, shown));
    TaskRows::new(tasks, arrangement, Arc::default())
}

/// Returns what the rows of `shown` say, top down: the id of a task, and the text of a group.
fn texts(shown: &TaskRows) -> Vec<String> {
    let text = |position: usize| match shown.row(position)? {
        TaskRow::Task { task, .. } => Some(task.id.to_string()),
        TaskRow::Group(group) => Some(group.text()),
    };
    (0..shown.row_count()).filter_map(text).collect()
}

/// Returns the ids of the tasks that `shown` shows of [`list`], top down.
fn ids(shown: &TaskView) -> Vec<String> {
    texts(&rows(shown))
}

/// Returns the edit that puts `count` new lines before the first line of a text.
fn lines_above(count: u32) -> DocumentEdit {
    let start = SourcePosition { line: 1, column: Some(1) };
    DocumentEdit { replaced: start..start, new_end: SourcePosition { line: count.saturating_add(1), column: Some(1) } }
}

#[test]
fn new_when_nothing_is_filtered_should_show_every_task_in_the_order_of_the_list() {
    // Arrange
    let shown = view();

    // Act
    let all = rows(&shown);

    // Assert
    assert_eq!(texts(&all), ["1", "2", "3", "4", "5"]);
    assert_eq!((all.row_count(), all.group_levels(), all.list().tasks().len()), (5, 0, 5));
    assert_eq!([all.key_at(0), all.key_at(4), all.key_at(5)], [Some(TaskRowKey::Task(1)), Some(TaskRowKey::Task(5)), None]);
    assert_eq!([all.position(TaskRowKey::Task(3)), all.position(TaskRowKey::Task(9)), all.position(TaskRowKey::Group(3))], [Some(2), None, None]);
    assert!(matches!(all.row(0), Some(TaskRow::Task { place: TaskPlace { line: 1, column: 4 }, .. })), "{:?}", all.row(0));
    assert!(all.row(5).is_none());
}

#[test]
fn default_when_created_should_have_no_rows() {
    // Arrange
    let empty = TaskRows::default();

    // Act
    let found = (empty.row_count(), empty.key_at(0), empty.row(0).is_some(), empty.tasks_beside(None, true).count());

    // Assert
    assert_eq!(found, (0, None, false, 0));
}

/// Covers TASKLIST-035: a scope shows the tasks of its files, or of its project, and none for a project that is not there.
#[test]
fn new_when_the_scope_is_narrow_should_show_the_tasks_of_its_files_only() {
    // Arrange
    let of_files = |files: &[PathBuf]| TaskView { scope: ScopeFiles::Files(files.iter().map(|path| FileKey::of(path)).collect()), ..view() };
    let of_project = |project: Option<&str>| TaskView { scope: ScopeFiles::Project(project.map(|name| FileKey::of(&project_file(name)))), ..view() };

    // Act
    let shown = [
        ids(&of_files(&[path_of("app", "Cart.cs")])),
        ids(&of_files(&[path_of("docs", "Sample.cs"), path_of("core", "Orders.cs"), path_of("core", "Other.cs")])),
        ids(&of_files(&[])),
        ids(&of_project(Some("Core"))),
        ids(&of_project(Some("Other"))),
        ids(&of_project(None)),
    ];

    // Assert
    let expected: [&[&str]; 6] = [&["1", "2"], &["3", "4", "5"], &[], &["3", "4"], &[], &[]];
    assert_eq!(shown, expected.map(|of_scope| of_scope.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>()));
}

/// Covers TASKLIST-036: the search looks at the columns shown, whatever the capitals, and not at the glyph of the priority.
#[test]
fn new_when_a_text_is_searched_for_should_show_the_tasks_with_it_in_a_column_shown() {
    // Arrange
    let searching = |text: &str| TaskView { search: text.to_owned(), ..view() };
    let with_path = TaskView { shown_columns: TaskColumn::ALL.to_vec(), ..searching("docs") };

    // Act
    let found = [ids(&searching("cart")), ids(&searching("ärger")), ids(&searching("vermeiden")), ids(&searching("high")), ids(&searching("10"))];
    let in_hidden_column = (ids(&searching("docs")), ids(&with_path));

    // Assert
    let expected: [&[&str]; 5] = [&["1", "2"], &["4"], &["4"], &[], &["4"]];
    assert_eq!(
        found,
        expected.map(|of_text| of_text.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>()),
        "the file, the description twice, nothing, the line"
    );
    assert_eq!(in_hidden_column, (Vec::new(), vec!["5".to_owned()]), "the folder counts once its column is shown");
}

/// Covers TASKLIST-031: texts sort without regard to capitals, lines as numbers and the priority as High, Normal, Low; what is equal keeps its order.
#[test]
fn new_when_the_tasks_are_sorted_should_order_them_by_the_column() {
    // Arrange
    let sorted = |column: &'static str, direction: SortDirection| TaskView { sorting: Some(ColumnSorting { column, direction }), ..view() };

    // Act
    let orders = [
        ids(&sorted("description", SortDirection::Up)),
        ids(&sorted("line", SortDirection::Down)),
        ids(&sorted("priority", SortDirection::Up)),
        ids(&sorted("project", SortDirection::Down)),
        ids(&sorted("no-such-column", SortDirection::Down)),
    ];

    // Assert
    let expected = [["1", "4", "2", "5", "3"], ["4", "2", "3", "1", "5"], ["3", "1", "2", "5", "4"], ["3", "4", "1", "2", "5"], ["1", "2", "3", "4", "5"]];
    assert_eq!(orders, expected.map(|order| order.map(str::to_owned).to_vec()));
}

/// Covers TASKLIST-038: the groups stand in the order of their names, each with its row before its tasks, and the tasks without a project last.
#[test]
fn new_when_the_tasks_are_grouped_should_put_each_group_before_its_tasks() {
    // Arrange
    let grouped = |column: GroupColumn| TaskView { grouping: by(&[column]), ..view() };

    // Act
    let by_project = rows(&grouped(GroupColumn::Project));
    let by_priority = ids(&grouped(GroupColumn::Priority));
    let by_file = ids(&grouped(GroupColumn::File));
    let by_path = rows(&grouped(GroupColumn::Path));

    // Assert
    assert_eq!(texts(&by_project), ["App (2)", "1", "2", "Core (2)", "3", "4", "No project (1)", "5"]);
    assert_eq!(by_priority, ["High (1)", "3", "Normal (3)", "1", "2", "5", "Low (1)", "4"]);
    assert_eq!(by_file, ["Cart.cs (2)", "1", "2", "Orders.cs (2)", "3", "4", "Sample.cs (1)", "5"]);
    let folders = ["app", "core", "docs"].map(|folder| Path::new("shop").join(folder).display().to_string());
    let [app, core, docs] = folders;
    assert_eq!(
        texts(&by_path),
        [format!("{app} (2)"), "1".to_owned(), "2".to_owned(), format!("{core} (2)"), "3".to_owned(), "4".to_owned(), format!("{docs} (1)"), "5".to_owned()]
    );
    assert_eq!((by_project.group_levels(), by_project.row_count()), (1, 8));
}

/// Covers TASKLIST-038 and TASKLIST-061: what the commands call a group, and how its row is found again.
#[test]
fn group_when_asked_by_what_commands_call_it_should_return_the_group_with_its_key() {
    // Arrange
    let by_project = rows(&TaskView { grouping: by(&[GroupColumn::Project]), ..view() });
    let by_file = rows(&TaskView { grouping: by(&[GroupColumn::File]), ..view() });

    // Act
    let groups =
        [by_project.group("Core"), by_project.group(""), by_project.group("No project"), by_file.group(&path_of("docs", "Sample.cs").display().to_string())];

    // Assert
    let seen = groups.map(|found| found.map(|group| (group.name.clone(), group.count, group.is_expanded, group.text())));
    let expected = [
        Some(("Core".to_owned(), 2, true, "Core (2)".to_owned())),
        Some(("No project".to_owned(), 1, true, "No project (1)".to_owned())),
        None,
        Some(("Sample.cs".to_owned(), 1, true, "Sample.cs (1)".to_owned())),
    ];
    assert_eq!(seen, expected);
    let core = TaskRowKey::Group(TaskGroup::key_of(GroupColumn::Project, "Core"));
    assert_eq!((by_project.position(core), by_project.key_at(3)), (Some(3), Some(core)));
    assert_ne!(
        TaskGroup::key_of(GroupColumn::Project, "Core"),
        TaskGroup::key_of(GroupColumn::Path, "Core"),
        "the same name in another column is another group"
    );
}

/// Covers TASKLIST-038: two files of one name in two folders are two groups.
#[test]
fn new_when_two_files_have_the_same_name_should_make_a_group_for_each() {
    // Arrange
    let task = |id: u64, folder: &str| Task {
        id,
        file: Arc::new(TaskFile::new(&path_of(folder, "Same.cs"), None)),
        found: FoundTask { token: "TODO".into(), priority: TaskPriority::Normal, description: "TODO".into(), line: 1, column: 1 },
    };
    let tasks = Arc::new(TaskList::new([task(1, "b"), task(2, "a")].into_iter(), 0, 0));

    // Act
    let arrangement = Arrangement::new(&tasks, &TaskView { grouping: by(&[GroupColumn::File]), ..view() });
    let grouped = TaskRows::new(tasks, Arc::new(arrangement), Arc::default());

    // Assert
    assert_eq!(texts(&grouped), ["Same.cs (1)", "2", "Same.cs (1)", "1"], "by the name and then by the path");
}

/// Covers TASKLIST-038: a collapsed group keeps its row and its number, and its tasks have no rows.
#[test]
fn new_when_a_group_is_collapsed_should_leave_out_its_tasks() {
    // Arrange
    let collapsed = Arc::new(HashSet::from([TaskGroup::key_of(GroupColumn::Project, "App"), TaskGroup::key_of(GroupColumn::Priority, "High")]));
    let grouped = TaskView { grouping: by(&[GroupColumn::Project]), collapsed, ..view() };

    // Act
    let shown = rows(&grouped);

    // Assert
    assert_eq!(texts(&shown), ["App (2)", "Core (2)", "3", "4", "No project (1)", "5"]);
    assert_eq!((shown.group("App").map(|group| group.is_expanded), shown.group("Core").map(|group| group.is_expanded)), (Some(false), Some(true)));
    assert_eq!([shown.position(TaskRowKey::Task(1)), shown.position(TaskRowKey::Task(3))], [None, Some(2)]);
}

/// Covers TASKLIST-038 and TASKLIST-061: the groups of a second column stand inside those of the first, each with its level, all its tasks and both
/// names, and with a key of its own.
#[test]
fn new_when_the_tasks_are_grouped_by_two_columns_should_put_the_groups_of_the_second_inside_those_of_the_first() {
    // Arrange
    let grouped = TaskView { grouping: by(&[GroupColumn::Project, GroupColumn::Priority]), ..view() };

    // Act
    let shown = rows(&grouped);

    // Assert
    let expected =
        ["App (2)", "Normal (2)", "1", "2", "Core (2)", "High (1)", "3", "Low (1)", "4", "No project (1)", "Normal (1)", "5"];
    assert_eq!((texts(&shown), shown.group_levels()), (expected.map(str::to_owned).to_vec(), 2));
    let names = ["App", "App > Normal", "Core > High", "", " > Normal"];
    let levels = names.map(|name| shown.group(name).map(|group| (group.level, group.count)));
    assert_eq!(levels, [Some((0, 2)), Some((1, 2)), Some((1, 1)), Some((0, 1)), Some((1, 1))]);
    assert_eq!(["Normal", "High", "Core > Normal"].map(|name| shown.group(name).is_some()), [false; 3], "each needs both of its names");
    let keys: HashSet<u64> = names.iter().filter_map(|name| shown.group(name)).map(|group| group.key).collect();
    assert_eq!(keys.len(), names.len(), "the groups Normal of two projects are two groups");
    assert!((0..shown.row_count()).all(|position| shown.key_at(position).and_then(|key| shown.position(key)) == Some(position)));
}

/// Covers TASKLIST-038: a collapsed group hides the groups inside it, and one of these that is collapsed hides only its own tasks.
#[test]
fn new_when_a_group_with_groups_inside_is_collapsed_should_leave_out_all_that_is_in_it() {
    // Arrange
    let core = TaskGroup::key_of(GroupColumn::Project, "Core");
    let inner = TaskGroup::key_inside(core, GroupColumn::Priority, "High");
    let grouped = |collapsed: &[u64]| {
        let keys = Arc::new(collapsed.iter().copied().collect());
        rows(&TaskView { grouping: by(&[GroupColumn::Project, GroupColumn::Priority]), collapsed: keys, ..view() })
    };

    // Act
    let (with_inner, with_both) = (grouped(&[inner]), grouped(&[inner, core]));

    // Assert
    assert_eq!(texts(&with_inner).get(4..8), Some(&["Core (2)", "High (1)", "Low (1)", "4"].map(str::to_owned)[..]));
    assert_eq!(texts(&with_both).get(4..6), Some(&["Core (2)", "No project (1)"].map(str::to_owned)[..]));
    assert_eq!([with_inner.group("Core > High").is_some(), with_both.group("Core > High").is_some()], [true, false]);
}

/// Covers TASKLIST-042: the tasks from the row selected last on, forwards and backwards, around the end and past the rows of groups.
#[test]
fn tasks_beside_when_asked_from_a_row_should_go_on_around_the_end_and_pass_over_the_groups() {
    // Arrange
    let collapsed = Arc::new(HashSet::from([TaskGroup::key_of(GroupColumn::Project, "Core")]));
    let shown = rows(&TaskView { grouping: by(&[GroupColumn::Project]), collapsed, ..view() });
    let beside = |from: Option<usize>, is_forward: bool| -> Vec<u64> { shown.tasks_beside(from, is_forward).map(|(task, _)| task.id).collect() };

    // Act
    let orders = [beside(None, true), beside(None, false), beside(Some(1), true), beside(Some(1), false), beside(Some(3), true), beside(Some(99), true)];

    // Assert
    assert_eq!(texts(&shown), ["App (2)", "1", "2", "Core (2)", "No project (1)", "5"]);
    assert_eq!(orders, [vec![1, 2, 5], vec![5, 2, 1], vec![2, 5, 1], vec![5, 2, 1], vec![5, 1, 2], vec![1, 2, 5]], "a row that is gone counts as the last one");
}

/// Covers TASKLIST-021: until a document is looked through again its tasks stay on their lines, moved with the edits.
#[test]
fn place_of_when_lines_were_typed_above_a_task_should_move_it_down() {
    // Arrange
    let cart = FileKey::of(&path_of("app", "Cart.cs"));
    let mut edits = EditLog::default();
    edits.record(cart.as_path(), &[lines_above(2), lines_above(1)]);
    let shown = rows(&view()).with_edits(Arc::new(edits));

    // Act
    let places = [1, 2, 3].map(|id| shown.list().task(id).map(|task| shown.place_of(task)));

    // Assert
    let at = |line: u32| Some(TaskPlace { line, column: 4 });
    assert_eq!(places, [at(4), at(6), at(2)], "the tasks of another file stay");
}

/// Covers TASKLIST-021: a document that is closed without saving has the text of its file again, so its tasks go back to where they were found in it.
#[test]
fn place_of_when_the_edits_of_a_file_were_taken_back_should_be_where_the_task_was_found() {
    // Arrange
    let cart = FileKey::of(&path_of("app", "Cart.cs"));
    let mut edits = EditLog::default();
    edits.record(cart.as_path(), &[lines_above(5)]);
    let moved = rows(&view()).with_edits(Arc::new(edits.clone()));
    edits.take_back_unsaved(cart.as_path());
    let put_back = moved.with_edits(Arc::new(edits));

    // Act
    let places = [&moved, &put_back].map(|shown| shown.list().task(1).map(|task| shown.place_of(task)));

    // Assert
    assert_eq!(places, [Some(TaskPlace { line: 6, column: 4 }), Some(TaskPlace { line: 1, column: 4 })]);
}
/// Covers TASKLIST-021: the rows show the tasks where the edits have moved them to, without being worked out again.
#[test]
fn with_edits_when_given_edits_should_show_the_tasks_where_they_are_now() {
    // Arrange
    let before = rows(&view());
    let mut edits = EditLog::default();
    edits.record(FileKey::of(&path_of("docs", "Sample.cs")).as_path(), &[lines_above(3)]);

    // Act
    let after = before.with_edits(Arc::new(edits));

    // Assert
    let line_of = |shown: &TaskRows| match shown.row(4) {
        Some(TaskRow::Task { place, .. }) => Some(place.line),
        Some(TaskRow::Group(_)) | None => None,
    };
    assert_eq!((line_of(&before), line_of(&after)), (Some(1), Some(4)));
    assert_eq!(after.list().task(5).map(|task| after.place_of(task)), Some(TaskPlace { line: 4, column: 4 }));
    assert_eq!(texts(&after), texts(&before));
}

#[test]
fn contains_ignoring_capitals_when_texts_differ_in_capitals_should_find_the_text() {
    // Arrange
    let cases = [
        ("TODO: Weigh", "weigh", true),
        ("TODO: Weigh", "", true),
        ("TODO", "todos", false),
        ("", "a", false),
        ("Ärger vermeiden", "ärger", true),
        ("Ärger vermeiden", "vermeiden", true),
        ("Arger", "ärger", false),
        ("ÄRGER", "ärger", true),
    ];

    // Act
    let found = cases.map(|(text, needle, _)| contains_ignoring_capitals(text, needle));

    // Assert
    assert_eq!(found, cases.map(|(_, _, expected)| expected));
}

/// Returns the rows of `count` tasks of one file, each on a line of its own, in the order of the list.
fn many_rows(count: u32) -> TaskRows {
    let file = Arc::new(TaskFile::new(&path_of("app", "Cart.cs"), None));
    let task = |line: u32| Task {
        id: u64::from(line),
        file: Arc::clone(&file),
        found: FoundTask { token: "TODO".into(), priority: TaskPriority::Normal, description: format!("TODO: {line}").into(), line, column: 4 },
    };
    let tasks = Arc::new(TaskList::new((1..=count).map(task), 0, 0));
    let arrangement = Arc::new(Arrangement::new(&tasks, &view()));
    TaskRows::new(tasks, arrangement, Arc::default())
}

/// Covers TASKLIST-072: of a list with no more rows than a state gives, the state gives them all, whichever was selected last.
#[test]
fn rows_in_state_when_the_list_has_no_more_rows_than_a_state_gives_should_be_all_of_them() {
    // Arrange
    let (none, few, full) = (many_rows(0), many_rows(5), many_rows(200));

    // Act
    let parts = [none.rows_in_state(None), few.rows_in_state(None), few.rows_in_state(Some(4)), full.rows_in_state(None), full.rows_in_state(Some(199))];

    // Assert
    assert_eq!(parts, [0..0, 0..5, 0..5, 0..200, 0..200]);
}

/// Covers TASKLIST-072: of a longer list the state gives the first 200 rows, or, when the row selected last stands further down, the 200 that end with it.
#[test]
fn rows_in_state_when_the_list_is_longer_should_be_the_first_rows_or_those_that_end_with_the_row_selected_last() {
    // Arrange
    let long = many_rows(450);
    let selected_last = [None, Some(0), Some(199), Some(200), Some(320), Some(449), Some(9_999)];

    // Act
    let parts = selected_last.map(|position| long.rows_in_state(position));

    // Assert
    assert_eq!(parts, [0..200, 0..200, 0..200, 1..201, 121..321, 250..450, 250..450]);
}
