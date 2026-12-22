//! Tests of the two lists of the Containers window: when they are read, how they are grouped and named, and what stands in their place.

use rustide_commands::CommandOutcome;
use rustide_containers_window::fixtures::{FakeEngineAnswer, container_id, container_line, image_id, image_line};
use serde_json::{Value, json};

use crate::containers_shell::{ContainersShell, DETAILS_STATE, WINDOW_STATE, rows_of, sample_containers};

/// The arguments that the client gets to list the containers.
const LIST_CONTAINERS: &str = "container ls --all --no-trunc --format json";

/// The arguments that the client gets to list the images.
const LIST_IMAGES: &str = "image ls --no-trunc --format json";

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
    let renamed = container_line(&container_id('a'), "web-shop-2", "sample/web-shop:1.0", "exited", "");
    let other = container_line(&container_id('d'), "cache", "sample/cache:7", "running", "");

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
