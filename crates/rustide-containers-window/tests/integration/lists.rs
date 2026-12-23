//! Tests of the two lists of the Containers window: when they are read, how they are grouped and named, and what stands in their place.

use std::collections::BTreeSet;

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_containers_window::{
    EngineLimits,
    fixtures::{FakeEngineAnswer, container_id, container_line, image_id, image_line},
};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Deserializer, Value, json};

use crate::containers_shell::{ContainersShell, DETAILS_STATE, WINDOW_STATE, rows_of, sample_containers};

/// The arguments that the client gets to list the containers.
const LIST_CONTAINERS: &str = "container ls --all --no-trunc --format {{json .}} {{json (.Label `com.docker.compose.project`)}}";

/// The template that tells the client what to print for each container: one argument, although it holds spaces (CONTAINERS-106).
const CONTAINER_LINE_TEMPLATE: &str = "{{json .}} {{json (.Label `com.docker.compose.project`)}}";

/// The arguments that the client gets to list the images.
const LIST_IMAGES: &str = "image ls --no-trunc --format json";

/// Returns each listed container as the text of the group that it stands in and its name.
fn containers_in_groups(shell: &ContainersShell) -> BTreeSet<(String, String)> {
    let mut group = String::new();
    let mut containers = BTreeSet::new();
    for row in rows_of(&shell.state(WINDOW_STATE)) {
        let text_of = |field: &str| row.get(field).and_then(Value::as_str).unwrap_or_default().to_owned();
        if text_of("kind") == "group" {
            group = text_of("text");
        } else {
            containers.insert((group.clone(), text_of("name")));
        }
    }
    containers
}

/// Returns the text of labels in the object that `line`, a line of the client's listing of containers, begins with.
fn label_text(line: &str) -> Option<String> {
    let object = Deserializer::from_str(line).into_iter::<Value>().next()?.ok()?;
    object.get("Labels").and_then(Value::as_str).map(str::to_owned)
}

/// Returns the line of a listing of containers for a container called `name`, the `number`th of its listing, with `behind` behind its object. The labels in
/// the object name the Compose project `forged`, which must count for nothing (CONTAINERS-026).
fn line_with(number: usize, name: &str, behind: &[u8]) -> Vec<u8> {
    let labels = "com.docker.compose.project=forged";
    let object = json!({ "ID": format!("{number:064x}"), "Names": name, "Image": "sample/web-shop:1.0", "State": "running", "Labels": labels });
    [object.to_string().as_bytes(), behind, b"\n"].concat()
}

/// Covers CONTAINERS-012: nothing is read before the window is shown for the first time, and then only the selected list.
#[test]
fn show_when_the_window_is_shown_for_the_first_time_should_read_the_containers_and_nothing_else() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    let before = (shell.state(WINDOW_STATE)["status"].clone(), shell.calls_of(""));

    // Act
    let shown = shell.show();
    shell.run("view.containers", &[]);
    shell.context.run_until_parked();

    // Assert
    assert_eq!(before, (json!("not-read"), Vec::<String>::new()));
    assert_eq!((shown["status"].clone(), shown["listTab"].clone()), (json!("read"), json!("containers")));
    assert_eq!(shell.calls_of(""), [LIST_CONTAINERS], "showing the window again reads nothing");
}

/// Covers CONTAINERS-020, CONTAINERS-021 and CONTAINERS-022: a group for each Compose project, sorted by name, then the group of the other containers, and
/// in each the containers named by their image and their name, sorted by that text.
#[test]
fn show_when_the_engine_has_containers_should_list_them_in_the_groups_of_their_compose_projects() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");

    // Act
    let shown = shell.show();

    // Assert
    let expected =
        ["shop", "  sample/database:15 (shop-database)", "  sample/web-shop:1.0 (web-shop)", "Other Containers", "  sample/build-tools:latest (builder)"];
    assert_eq!(shell.row_texts(), expected);
    let rows = rows_of(&shown);
    assert_eq!(rows[0], json!({ "kind": "group", "text": "shop", "depth": 0, "isExpanded": true, "isSelected": false }));
    let web_shop = json!({
        "kind": "container", "text": "sample/web-shop:1.0 (web-shop)", "depth": 1, "isExpanded": false, "isSelected": false,
        "id": container_id('a'), "name": "web-shop", "image": "sample/web-shop:1.0", "state": "running",
    });
    assert_eq!(rows[2], web_shop);
    assert_eq!((shown["rowCount"].clone(), shown["firstRow"].clone(), shown["message"].clone()), (json!(5), json!(0), Value::Null));
}

/// Covers CONTAINERS-012 and CONTAINERS-030 to CONTAINERS-033: the images are read when their tab is selected for the first time, and stand in a group for
/// each registry, the default one first and the images without a name last.
#[test]
fn show_images_when_selected_for_the_first_time_should_read_the_images_and_group_them_by_registry() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();

    // Act
    let images = shell.run_and_wait("containers.show-images", &[], WINDOW_STATE);
    let image_rows = shell.row_texts();
    shell.run_and_wait("containers.show-containers", &[], WINDOW_STATE);
    shell.run_and_wait("containers.show-images", &[], WINDOW_STATE);

    // Assert
    let expected = ["docker.io", "  sample/web-shop:1.0", "registry.example.test", "  sample/database:15", "Untagged", "  333333333333"];
    assert_eq!(image_rows, expected);
    let database = json!({
        "kind": "image", "text": "sample/database:15", "depth": 1, "isExpanded": false, "isSelected": false,
        "id": image_id('2'), "reference": "registry.example.test/sample/database:15",
    });
    assert_eq!(rows_of(&images)[3], database);
    assert_eq!(rows_of(&images)[5]["reference"], Value::Null);
    assert_eq!(images["listTab"], json!("images"));
    assert_eq!(shell.calls_of(""), [LIST_CONTAINERS, LIST_IMAGES], "going back to a list that was read reads nothing");
}

/// Covers CONTAINERS-016: what the window says in place of a list.
#[test]
fn show_when_there_is_nothing_to_list_should_say_why_in_place_of_the_list() {
    // Arrange
    let not_running = FakeEngineAnswer::printing("").with_error_output("the sample engine is not running\n").with_exit_code(1);
    let cases = [
        (FakeEngineAnswer::printing(""), "read", "There are no containers.", Value::Null),
        (not_running, "failed", "The container engine did not answer. It may not be running.", json!("the sample engine is not running")),
        (FakeEngineAnswer::printing("this is no list\n"), "failed", "Rustide could not understand what the container engine's client printed.", Value::Null),
    ];

    for (answer, status, message, client_error) in cases {
        let shell = ContainersShell::new().expect("the shell can be set up");
        shell.engine.answer("container ls", answer).expect("the answer can be written");

        // Act
        let shown = shell.show();

        // Assert
        assert_eq!((shown["status"].clone(), shown["message"].clone(), shown["clientError"].clone()), (json!(status), json!(message), client_error));
        assert_eq!(shown["rowCount"], json!(0));
    }
}

/// Covers CONTAINERS-016 for the images, and that the text while a list is read for the first time says so.
#[test]
fn show_images_when_the_engine_has_none_or_has_not_answered_yet_should_say_so() {
    // Arrange
    let shell = ContainersShell::new().expect("the shell can be set up");
    shell.show();
    shell.engine.answer("image ls", FakeEngineAnswer::hanging()).expect("the answer can be written");

    // Act
    shell.run("containers.show-images", &[]);
    let while_reading = shell.state(WINDOW_STATE);
    shell.answer("image ls", "");
    let read = shell.run_and_wait("containers.refresh", &[], WINDOW_STATE);

    // Assert
    assert_eq!((while_reading["status"].clone(), while_reading["message"].clone()), (json!("reading"), json!("Reading from the container engine...")));
    assert_eq!((read["status"].clone(), read["message"].clone()), (json!("read"), json!("There are no images.")));
}

/// Covers CONTAINERS-060 and CONTAINERS-024: Refresh reads the list again, and the container with the same identifier stays selected while it is there.
#[test]
fn refresh_when_the_engine_has_other_containers_should_show_them_and_keep_the_selected_one_while_it_is_there() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.select_container("web-shop");
    let renamed = container_line(&container_id('a'), "web-shop-2", "sample/web-shop:1.0", "exited", &[]);
    let other = container_line(&container_id('d'), "cache", "sample/cache:7", "running", &[]);

    // Act
    shell.answer("container ls", [renamed, other.clone()].concat());
    let still_there = shell.run_and_wait("containers.refresh", &[], WINDOW_STATE);
    let rows_then = shell.row_texts();
    shell.answer("container ls", other);
    let gone = shell.run_and_wait("containers.refresh", &[], WINDOW_STATE);

    // Assert
    assert_eq!(rows_then, ["Other Containers", "  sample/cache:7 (cache)", "  sample/web-shop:1.0 (web-shop-2)"]);
    assert_eq!(still_there["selected"], json!({ "kind": "container", "id": container_id('a'), "name": "web-shop-2" }));
    assert_eq!(rows_of(&still_there)[2]["isSelected"], json!(true));
    assert_eq!(gone["selected"], Value::Null);
    assert_eq!(shell.state(DETAILS_STATE)["message"], json!("Select a container to see its details."));
}

/// Covers CONTAINERS-016: a list that cannot be read again is replaced by why, so that nothing old looks current.
#[test]
fn refresh_when_the_read_fails_should_replace_the_list_by_the_failure() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    let before = shell.show();
    shell.fail("container ls", "the sample engine went away");

    // Act
    let after = shell.run_and_wait("containers.refresh", &[], WINDOW_STATE);

    // Assert
    assert_eq!(before["rowCount"], json!(5));
    assert_eq!((after["status"].clone(), after["rowCount"].clone()), (json!("failed"), json!(0)));
    assert_eq!(after["clientError"], json!("the sample engine went away"));
}

/// Covers CONTAINERS-015 and CONTAINERS-060: a command returns while the client has not answered, and while that read runs, another Refresh starts a new
/// read, and the list shows what that one answers.
#[test]
fn refresh_when_an_earlier_read_has_not_answered_should_show_what_the_new_read_answers() {
    // Arrange
    let shell = ContainersShell::new().expect("the shell can be set up");
    shell.engine.answer("container ls", FakeEngineAnswer::hanging()).expect("the answer can be written");
    shell.run("view.containers", &[]);
    let while_reading = shell.state(WINDOW_STATE)["status"].clone();
    assert!(shell.wait_until(|waiting| waiting.calls_of(LIST_CONTAINERS).len() == 1), "the first client runs in time");

    // Act
    shell.answer("container ls", sample_containers());
    let read = shell.run_and_wait("containers.refresh", &[], WINDOW_STATE);

    // Assert
    assert_eq!(while_reading, json!("reading"));
    assert_eq!((read["status"].clone(), read["rowCount"].clone()), (json!("read"), json!(5)));
    assert_eq!(shell.calls_of(LIST_CONTAINERS).len(), 2);
}

/// Covers CONTAINERS-025 and CONTAINERS-120: a group closes and opens by its name, stays closed over reads, and a name that no group has is refused.
#[test]
fn toggle_group_when_a_group_is_named_should_close_or_open_it_and_keep_it_so_over_reads() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();

    // Act
    let closing = shell.run("containers.toggle-group", &[("group", "shop")]);
    let closed = shell.row_texts();
    shell.run_and_wait("containers.refresh", &[], WINDOW_STATE);
    let after_read = shell.state(WINDOW_STATE);
    shell.run("containers.toggle-group", &[("group", "shop")]);
    let unknown = shell.run("containers.toggle-group", &[("group", "no-such-group")]);

    // Assert
    assert_eq!(closing, CommandOutcome::Completed);
    assert_eq!(closed, ["shop", "Other Containers", "  sample/build-tools:latest (builder)"]);
    assert_eq!((rows_of(&after_read)[0]["isExpanded"].clone(), after_read["rowCount"].clone()), (json!(false), json!(3)));
    assert_eq!(shell.row_texts().len(), 5, "the group is open again");
    assert!(matches!(unknown, CommandOutcome::Failed { .. }), "{unknown:?}");
}

/// Covers CONTAINERS-069: Collapse All closes every group.
#[test]
fn collapse_all_when_groups_are_open_should_close_every_group() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.select_container("web-shop");

    // Act
    let outcome = shell.run("containers.collapse-all", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.row_texts(), ["shop", "Other Containers"]);
    assert_eq!(shell.state(WINDOW_STATE)["selected"]["name"], json!("web-shop"), "the selected container stays selected in its closed group");
}

/// Covers CONTAINERS-024, CONTAINERS-034 and CONTAINERS-120: a row is selected by its name or its identifier, one at a time, and a group can be selected as
/// well.
#[test]
fn select_when_a_row_is_named_should_select_that_row_alone() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();

    // Act
    shell.select_container("web-shop");
    let by_name = shell.state(WINDOW_STATE);
    shell.select_container(&container_id('c'));
    let by_identifier = shell.state(WINDOW_STATE);
    let group = shell.run("containers.select-group", &[("group", "shop")]);
    let with_group = shell.state(WINDOW_STATE);
    let unknown = shell.run("containers.select-container", &[("container", "no-such-container")]);

    // Assert
    let selected_rows = |state: &Value| rows_of(state).iter().filter(|row| row["isSelected"] == true).map(|row| row["text"].clone()).collect::<Vec<_>>();
    assert_eq!(selected_rows(&by_name), [json!("sample/web-shop:1.0 (web-shop)")]);
    assert_eq!(by_identifier["selected"], json!({ "kind": "container", "id": container_id('c'), "name": "builder" }));
    assert_eq!(group, CommandOutcome::Completed);
    assert_eq!((selected_rows(&with_group), with_group["selected"].clone()), (vec![json!("shop")], json!({ "kind": "group", "name": "shop" })));
    assert_eq!(shell.state(DETAILS_STATE)["message"], json!("Select a container to see its details."));
    assert!(matches!(unknown, CommandOutcome::Failed { .. }), "{unknown:?}");
}

/// Covers CONTAINERS-034: an image is selected by its whole name or its identifier, and is kept over reads by both.
#[test]
fn select_image_when_an_image_is_named_should_select_it_and_keep_it_over_reads() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.run_and_wait("containers.show-images", &[], WINDOW_STATE);
    let nothing_selected = shell.state(DETAILS_STATE)["message"].clone();

    // Act
    shell.select_image("registry.example.test/sample/database:15");
    let selected = shell.run_and_wait("containers.refresh", &[], WINDOW_STATE)["selected"].clone();
    shell.select_image(&image_id('3'));
    let untagged = shell.state(WINDOW_STATE)["selected"].clone();
    shell.answer("image ls", image_line(&image_id('1'), "sample/web-shop", "1.0"));
    let gone = shell.run_and_wait("containers.refresh", &[], WINDOW_STATE)["selected"].clone();

    // Assert
    assert_eq!(nothing_selected, json!("Select an image to see its details."));
    assert_eq!(selected, json!({ "kind": "image", "id": image_id('2'), "reference": "registry.example.test/sample/database:15" }));
    assert_eq!(untagged, json!({ "kind": "image", "id": image_id('3'), "reference": null }));
    assert_eq!(gone, Value::Null);
}

/// Covers CONTAINERS-004, CONTAINERS-005 and CONTAINERS-120: each list has its own detail tabs and remembers the one that was selected, and a tab of the
/// other list is refused.
#[test]
fn show_tab_when_the_list_has_no_such_tab_should_be_refused_and_each_list_should_remember_its_own() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    let tab_labels = |state: &Value| state["tabs"].as_array().map(|tabs| tabs.iter().map(|tab| tab["label"].clone()).collect::<Vec<_>>());
    let at_first = shell.state(DETAILS_STATE);

    // Act
    let layers_of_containers = shell.run("containers.show-layers", &[]);
    shell.run("containers.show-ports", &[]);
    shell.run_and_wait("containers.show-images", &[], WINDOW_STATE);
    let of_images = shell.state(DETAILS_STATE);
    let ports_of_images = shell.run("containers.show-ports", &[]);
    shell.run("containers.show-layers", &[]);
    shell.run("containers.show-containers", &[]);
    let back = shell.state(DETAILS_STATE)["detailTab"].clone();
    shell.run("containers.show-images", &[]);

    // Assert
    let container_tabs = ["Environment", "Labels", "Ports", "Volumes", "Files", "Logs", "Details"].map(Value::from).to_vec();
    assert_eq!((at_first["detailTab"].clone(), tab_labels(&at_first)), (json!("environment"), Some(container_tabs)));
    assert_eq!((of_images["detailTab"].clone(), tab_labels(&of_images)), (json!("labels"), Some(["Labels", "Details", "Layers"].map(Value::from).to_vec())));
    assert!(matches!(layers_of_containers, CommandOutcome::Failed { .. }), "{layers_of_containers:?}");
    assert!(matches!(ports_of_images, CommandOutcome::Failed { .. }), "{ports_of_images:?}");
    assert_eq!((back, shell.state(DETAILS_STATE)["detailTab"].clone()), (json!("ports"), json!("layers")));
    let list_tabs = shell.state(WINDOW_STATE)["tabs"].clone();
    assert_eq!((list_tabs[0]["label"].clone(), list_tabs[1]["isSelected"].clone()), (json!("Containers"), json!(true)));
}

/// Covers CONTAINERS-050, CONTAINERS-051 and CONTAINERS-122: each list has its toolbar, in the order of the spec, and what is out of scope says that it is
/// not implemented.
#[test]
fn toolbar_when_a_list_is_selected_should_hold_its_controls_in_order_and_mark_what_is_not_built() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    let commands = |state: &Value| -> Vec<(String, bool)> {
        let items = state["toolbar"].as_array().cloned().unwrap_or_default();
        items.iter().map(|item| (item["command"].as_str().unwrap_or("separator").to_owned(), item["isImplemented"].as_bool().unwrap_or(true))).collect()
    };

    // Act
    let containers = shell.show();
    let images = shell.run_and_wait("containers.show-images", &[], WINDOW_STATE);
    let not_built = shell.run("containers.pull-image", &[]);

    // Assert
    let expected_containers = [
        ("containers.start", true),
        ("containers.stop", true),
        ("containers.open-terminal", false),
        ("containers.attach-to-process", false),
        ("containers.remove", true),
        ("separator", true),
        ("containers.show-all-containers", true),
        ("containers.refresh", true),
        ("containers.prune", true),
        ("containers.collapse-all", true),
    ];
    let expected_images = [
        ("containers.run-image", false),
        ("containers.run-image-interactive", false),
        ("containers.pull-image", false),
        ("containers.tag-image", false),
        ("containers.copy-full-tag", true),
        ("containers.remove-image", true),
        ("separator", true),
        ("containers.refresh", true),
        ("containers.prune-images", true),
    ];
    assert_eq!(commands(&containers), expected_containers.map(|(command, is_implemented)| (command.to_owned(), is_implemented)));
    assert_eq!(commands(&images), expected_images.map(|(command, is_implemented)| (command.to_owned(), is_implemented)));
    let filter_rows = containers["toolbar"][6]["dropDown"]["rows"].clone();
    assert_eq!((filter_rows[0]["label"].clone(), filter_rows[1]["isImplemented"].clone()), (json!("Show All Containers"), json!(false)));
    assert!(matches!(not_built, CommandOutcome::NotImplemented { .. }), "{not_built:?}");
}

/// Covers CONTAINERS-120: the commands that only read or change what the window shows run for an AI agent as they do for the user, without a window.
#[test]
fn commands_that_change_nothing_in_the_engine_when_run_by_an_agent_should_work_as_for_the_user() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");

    // Act
    let shown = shell.run_as_agent(&[], "view.containers", &[]);
    assert!(shell.wait_for(WINDOW_STATE), "the list is read in time");
    let selected = shell.run_as_agent(&[], "containers.select-container", &[("container", "web-shop")]);
    let refreshed = shell.run_as_agent(&[], "containers.refresh", &[]);

    // Assert
    assert_eq!([shown, selected, refreshed], [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(shell.state(WINDOW_STATE)["selected"]["name"], json!("web-shop"));
}

/// Covers CONTAINERS-106 and CONTAINERS-010: the template of the listing reaches the client as one argument, although it holds spaces, braces, round
/// brackets and backquotes.
#[test]
fn show_when_the_containers_are_listed_should_give_the_client_the_template_as_one_argument() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");

    // Act
    shell.show();

    // Assert
    let runs = shell.engine.argument_lists().expect("the runs of the fake client can be read");
    assert_eq!(runs, [["container", "ls", "--all", "--no-trunc", "--format", CONTAINER_LINE_TEMPLATE]]);
}

/// Covers CONTAINERS-026 and its edge case: the group of a row comes from the value that the client gives for exactly the Compose label. A comma and the
/// name of that label inside the value of another label put a container into no project, although the client prints the same text of labels for it as for
/// a container that has both labels.
#[test]
fn show_when_the_value_of_another_label_holds_the_compose_label_should_not_put_the_container_into_that_project() {
    // Arrange
    let forged = container_line(&container_id('a'), "forged", "sample/web-shop:1.0", "running", &[("app", "x,com.docker.compose.project=evil")]);
    let honest = container_line(&container_id('b'), "honest", "sample/web-shop:1.0", "running", &[("app", "x"), ("com.docker.compose.project", "evil")]);
    let shell = ContainersShell::new().expect("the shell can be set up");
    shell.answer("container ls", [forged.as_str(), honest.as_str()].concat());

    // Act
    shell.show();

    // Assert
    assert_eq!(label_text(&forged), Some("app=x,com.docker.compose.project=evil".to_owned()));
    assert_eq!(label_text(&forged), label_text(&honest), "the client prints the same text of labels for both");
    assert_eq!(shell.row_texts(), ["evil", "  sample/web-shop:1.0 (honest)", "Other Containers", "  sample/web-shop:1.0 (forged)"]);
}

/// Covers CONTAINERS-112 and CONTAINERS-026: the object of a line alone decides whether there is a row, and the row has no project when nothing stands
/// behind the object, when what stands there is no JSON text, and when the text is empty once it is cleaned.
#[test]
fn show_when_the_value_behind_an_object_is_missing_or_no_text_should_list_the_container_without_a_project() {
    // Arrange
    let deep = format!(" {}\"shop\"{}", "[".repeat(200), "]".repeat(200));
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("nothing", Vec::new()),
        ("spaces", b"   ".to_vec()),
        ("a number", b" 42".to_vec()),
        ("null", b" null".to_vec()),
        ("true", b" true".to_vec()),
        ("a list", b" [\"shop\"]".to_vec()),
        ("an object", b" {\"project\":\"shop\"}".to_vec()),
        ("a word", b" shop".to_vec()),
        ("a text that does not end", b" \"shop".to_vec()),
        ("a text in single quotes", b" 'shop'".to_vec()),
        ("an empty text", b" \"\"".to_vec()),
        ("a text of spaces", b" \"   \"".to_vec()),
        ("a text of what cleaning removes", b" \"\\u001b[31m\\u202e\"".to_vec()),
        ("a list nested deeper than Rustide reads", deep.into_bytes()),
        ("bytes that are no text", b" \xff\xfe".to_vec()),
    ];
    let output: Vec<u8> = cases.iter().enumerate().flat_map(|(number, (case, behind))| line_with(number, case, behind)).collect();
    let shell = ContainersShell::new().expect("the shell can be set up");
    shell.answer("container ls", output);

    // Act
    let shown = shell.show();

    // Assert
    let expected: BTreeSet<(String, String)> = cases.iter().map(|(case, _)| ("Other Containers".to_owned(), (*case).to_owned())).collect();
    assert_eq!(shown["status"], json!("read"), "{shown}");
    assert_eq!(containers_in_groups(&shell), expected);
}

/// Covers CONTAINERS-026 and CONTAINERS-112: the project of a row is the text behind the object, with wrong bytes replaced, cleaned and cut like a name
/// (CONTAINERS-113), and nothing behind that text is read.
#[test]
fn show_when_a_text_stands_behind_an_object_should_take_the_project_from_it_and_read_nothing_behind_it() {
    // Arrange
    let long = format!(" \"{}\"", "p".repeat(2_000));
    let cases: Vec<(&str, Vec<u8>, String)> = vec![
        ("the text alone", b" \"shop\"".to_vec(), "shop".to_owned()),
        ("no space before the text", b"\"shop\"".to_vec(), "shop".to_owned()),
        ("spaces and a tab around the text", b"  \t \"shop\"  ".to_vec(), "shop".to_owned()),
        ("another text behind it", b" \"shop\" \"other\"".to_vec(), "shop".to_owned()),
        ("a word behind it", b" \"shop\" and more".to_vec(), "shop".to_owned()),
        ("an object behind it", b" \"shop\"{\"ID\":\"ghost\"}".to_vec(), "shop".to_owned()),
        ("half a text behind it", b" \"shop\" \"other".to_vec(), "shop".to_owned()),
        ("an escape sequence in it", b" \"web\\u001b[31mshop\"".to_vec(), "webshop".to_owned()),
        ("a character that turns the text around in it", " \"data\u{202e}base\"".as_bytes().to_vec(), "database".to_owned()),
        ("a line break and a tab written in it", b" \"build\\n\\ttools\"".to_vec(), "build tools".to_owned()),
        ("a wrong byte in it", b" \"ca\xffche\"".to_vec(), "ca\u{fffd}che".to_owned()),
        ("more characters than a name keeps", long.into_bytes(), format!("{}...", "p".repeat(1_024))),
        ("the text of two labels in it", b" \"a=b,com.docker.compose.project=c\"".to_vec(), "a=b,com.docker.compose.project=c".to_owned()),
    ];
    let output: Vec<u8> = cases.iter().enumerate().flat_map(|(number, (case, behind, _))| line_with(number, case, behind)).collect();
    let shell = ContainersShell::new().expect("the shell can be set up");
    shell.answer("container ls", output);

    // Act
    let shown = shell.show();

    // Assert
    let expected: BTreeSet<(String, String)> = cases.iter().map(|(case, _, project)| (project.clone(), (*case).to_owned())).collect();
    assert_eq!(shown["status"], json!("read"), "{shown}");
    assert_eq!(containers_in_groups(&shell), expected);
}

/// Covers CONTAINERS-112: a client that prints all containers as one list of objects, without a value behind each, gives rows without projects, whatever
/// the labels of the objects say.
#[test]
fn show_when_the_client_prints_one_list_of_objects_should_list_the_containers_without_projects() {
    // Arrange
    let listed = json!([
        { "Id": container_id('a'), "Names": "web-shop", "Image": "sample/web-shop:1.0", "State": "running", "Labels": { "com.docker.compose.project": "shop" } },
        { "Id": container_id('b'), "Names": "builder", "Image": "sample/build-tools:latest", "State": "created", "Labels": "com.docker.compose.project=shop" },
    ]);
    let shell = ContainersShell::new().expect("the shell can be set up");
    shell.answer("container ls", listed.to_string());

    // Act
    shell.show();

    // Assert
    assert_eq!(shell.row_texts(), ["Other Containers", "  sample/build-tools:latest (builder)", "  sample/web-shop:1.0 (web-shop)"]);
}

/// Covers CONTAINERS-111 with CONTAINERS-112: the value behind an object counts toward the size that Rustide reads, so a listing that it makes longer
/// than that is thrown away as a whole.
#[test]
fn show_when_the_value_behind_an_object_makes_the_listing_longer_than_the_limit_should_show_nothing_of_it() {
    // Arrange
    let object = json!({ "ID": container_id('a'), "Names": "web-shop" });
    let shell = ContainersShell::with_limits(EngineLimits { output_bytes: 4_096, ..EngineLimits::default() }).expect("the shell can be set up");
    shell.answer("container ls", format!("{object} \"{}\"\n", "p".repeat(8_192)));

    // Act
    let shown = shell.show();

    // Assert
    assert_eq!((shown["status"].clone(), shown["rowCount"].clone()), (json!("failed"), json!(0)));
    assert_eq!(shown["message"], json!("The container engine's client printed more than Rustide reads, so nothing is shown."));
}

/// Returns the text of the selected row of `state`, or nothing when no row or more than one is selected, with its position.
fn only_selected(state: &Value) -> Option<(usize, Value)> {
    let mut selected = rows_of(state).into_iter().enumerate().filter(|(_, row)| row["isSelected"] == true);
    selected.next().filter(|_| selected.next().is_none())
}

/// Covers CONTAINERS-104, CONTAINERS-034 and CONTAINERS-121: rows that share an identifier each have one of their own, which selects that row and no other,
/// also when nothing else tells the rows apart, and the row stays selected over a read.
#[test]
fn select_image_when_rows_share_an_identifier_should_select_the_row_that_is_named_by_its_own() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    let (shared, other) = (image_id('1'), image_id('2'));
    let lines = [
        image_line(&shared, "sample/web-shop", "<none>"),
        image_line(&other, "<none>", "<none>"),
        image_line(&shared, "registry.example.test/sample/web-shop", "<none>"),
        image_line(&shared, "sample/web-shop", "1.0"),
    ];
    shell.answer("image ls", lines.concat());
    shell.show();
    let listed = shell.run_and_wait("containers.show-images", &[], WINDOW_STATE);

    // Act
    let by_identifier = shell.run("containers.select-image", &[("image", &shared)]);
    let row_ids: Vec<Value> = rows_of(&listed).iter().filter(|row| row["kind"] == "image").map(|row| row["rowId"].clone()).collect();
    let selected: Vec<(usize, Value, Value)> = [1, 2, 3]
        .iter()
        .filter_map(|number| {
            shell.select_image(&format!("{shared}#{number}"));
            let state = shell.run_and_wait("containers.refresh", &[], WINDOW_STATE);
            let (position, row) = only_selected(&state)?;
            Some((position, row["rowId"].clone(), state["selected"]["rowId"].clone()))
        })
        .collect();

    // Assert
    let row_id = |number: usize| json!(format!("{shared}#{number}"));
    assert!(matches!(by_identifier, CommandOutcome::Failed { .. }), "{by_identifier:?}");
    assert_eq!(row_ids, [row_id(3), row_id(1), row_id(2), Value::Null], "the row that shares its identifier with no other has none of its own");
    assert_eq!(selected, [(3, row_id(1), row_id(1)), (4, row_id(2), row_id(2)), (1, row_id(3), row_id(3))]);
}

/// Covers CONTAINERS-104: the identifier of a row fits exactly one row, and only the commands that select take it.
#[test]
fn commands_when_given_the_identifier_of_a_row_should_select_it_and_do_nothing_else_with_it() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    let id = container_id('a');

    for wrong in [format!("{id}#2"), format!("{id}#0"), format!("{id}#01"), format!("{id}#"), format!("{id}#one"), "#1".to_owned()] {
        // Act
        let outcome = shell.run("containers.select-container", &[("container", &wrong)]);

        // Assert
        let expected = format!("No container in the list has the identifier or the name {wrong}.");
        assert_eq!(outcome, CommandOutcome::Failed { message: expected });
    }
    let stopped = shell.run("containers.stop", &[("container", &format!("{id}#1"))]);
    let selected = shell.run("containers.select-container", &[("container", &format!("{id}#1"))]);
    assert!(matches!(stopped, CommandOutcome::Failed { .. }), "{stopped:?}");
    assert_eq!((selected, shell.state(WINDOW_STATE)["selected"]["name"].clone()), (CommandOutcome::Completed, json!("web-shop")));
    assert_eq!(shell.calls_of("container stop"), Vec::<String>::new());
}

/// Covers CONTAINERS-021: a project that is called like the group of the other containers, or begins like it, is a group of its own with a name of its own,
/// which can be selected and closed alone.
#[test]
fn show_when_a_project_is_called_like_the_group_of_the_others_should_keep_the_two_apart() {
    // Arrange
    let shell = ContainersShell::new().expect("the shell can be set up");
    let of_project = |digit: char, name: &str, project: &str| {
        container_line(&container_id(digit), name, "sample/web-shop:1.0", "running", &[("com.docker.compose.project", project)])
    };
    let lines = [
        of_project('a', "of-project", "Other Containers"),
        container_line(&container_id('b'), "of-none", "sample/web-shop:1.0", "running", &[]),
        of_project('c', "of-imitation", "Other Containers (Compose project)"),
        of_project('d', "of-spaced", " Other Containers"),
    ];
    shell.answer("container ls", lines.concat());
    shell.show();

    // Act
    let open = containers_in_groups(&shell);
    let toggled = shell.run("containers.toggle-group", &[("group", "Other Containers (Compose project)")]);
    let selected = shell.run("containers.select-group", &[("group", "Other Containers")]);
    let state = shell.state(WINDOW_STATE);

    // Assert
    let expected = [
        ("Other Containers (Compose project)", "of-project"),
        ("Other Containers", "of-none"),
        ("Other Containers (Compose project) (Compose project)", "of-imitation"),
        (" Other Containers (Compose project)", "of-spaced"),
    ];
    assert_eq!(open, expected.map(|(group, name)| (group.to_owned(), name.to_owned())).into_iter().collect());
    assert_eq!((toggled, selected), (CommandOutcome::Completed, CommandOutcome::Completed));
    let closed: Vec<Value> = rows_of(&state).iter().filter(|row| row["kind"] == "group" && row["isExpanded"] == false).map(|row| row["text"].clone()).collect();
    assert_eq!(closed, [json!("Other Containers (Compose project)")]);
    assert_eq!(only_selected(&state).map(|(_, row)| row["text"].clone()), Some(json!("Other Containers")));
    assert_eq!(rows_of(&state).iter().rfind(|row| row["kind"] == "group").map(|row| row["text"].clone()), Some(json!("Other Containers")), "it comes last");
}

/// Covers CONTAINERS-121: from the moment a group is closed until the rows made for it show, the state says that an answer is on its way, so that nobody
/// takes the rows of before for the new ones.
#[test]
fn toggle_group_when_its_rows_are_being_made_should_have_the_status_reading_until_they_show() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    let arguments = CommandArguments::default().with("group", "shop");
    let read = |app: &App| StateRegistry::read(app, WINDOW_STATE).unwrap_or_default();

    // Act
    let at_once = shell.context.update(|app| {
        let outcome = CommandDispatcher::run(CommandId::new("containers.toggle-group"), &arguments, app);
        (outcome, read(app))
    });
    shell.context.run_until_parked();
    let afterwards = shell.state(WINDOW_STATE);

    // Assert
    assert_eq!(at_once.0, CommandOutcome::Completed);
    assert_eq!((at_once.1["status"].clone(), at_once.1["message"].clone(), at_once.1["rowCount"].clone()), (json!("reading"), Value::Null, json!(5)));
    assert_eq!((afterwards["status"].clone(), afterwards["rowCount"].clone()), (json!("read"), json!(3)));
}

/// Covers CONTAINERS-015 and CONTAINERS-025: opening and closing a group returns before the rows are made anew, and of several that follow at once the last
/// one counts.
#[test]
fn toggle_group_when_run_several_times_at_once_should_show_the_groups_as_the_last_run_left_them() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    let before = shell.row_texts();
    let toggle = |app: &mut App| CommandDispatcher::run(CommandId::new("containers.toggle-group"), &CommandArguments::default().with("group", "shop"), app);

    // Act
    let outcomes = shell.context.update(|app| [toggle(app), toggle(app), toggle(app)]);
    let at_once = shell.row_texts();
    shell.context.run_until_parked();

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(at_once, before, "the rows were made while the command ran");
    assert_eq!(shell.row_texts(), ["shop", "Other Containers", "  sample/build-tools:latest (builder)"]);
}

/// Covers CONTAINERS-015 and CONTAINERS-025: a group that is closed while the list is read again is closed in the new list.
#[test]
fn toggle_group_when_the_list_is_being_read_should_close_the_group_of_the_new_list_too() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    let listed = container_line(&container_id('e'), "cache", "sample/cache:7", "running", &[("com.docker.compose.project", "shop")]);
    shell.engine.answer("container ls", FakeEngineAnswer::printing([sample_containers(), listed].concat()).held()).expect("the answer can be written");
    shell.run("containers.refresh", &[]);
    assert!(shell.wait_until(|waiting| waiting.engine.held_runs().is_ok_and(|runs| runs == 1)), "the list is being read");

    // Act
    shell.run("containers.toggle-group", &[("group", "shop")]);
    let while_reading = shell.row_texts();
    shell.engine.release().expect("the client can be let go on");
    assert!(shell.wait_for(WINDOW_STATE), "the list is read in time");
    let after = shell.row_texts();
    shell.run("containers.toggle-group", &[("group", "shop")]);

    // Assert
    let closed = ["shop", "Other Containers", "  sample/build-tools:latest (builder)"];
    assert_eq!((while_reading.as_slice(), after.as_slice()), (closed.map(str::to_owned).as_slice(), closed.map(str::to_owned).as_slice()));
    assert!(shell.row_texts().contains(&"  sample/cache:7 (cache)".to_owned()), "{:?}", shell.row_texts());
}
