//! Tests of the detail tabs of the Containers window: what each shows of the selected container or image, and when it is read.

use rustide_commands::CommandOutcome;
use rustide_containers_window::{
    EngineLimits,
    fixtures::{container_id, image_id, log_line},
};
use serde_json::{Value, json};

use crate::containers_shell::{ContainersShell, DETAILS_STATE, WINDOW_STATE, rows_of};

/// Returns the headings of the columns that `details` names.
fn headings(details: &Value) -> Vec<Value> {
    details["columns"].as_array().map_or_default(|columns| columns.iter().map(|column| column["heading"].clone()).collect())
}

/// Covers CONTAINERS-040 and CONTAINERS-013: the environment of the selected container, in the order of its description, which is read when the container
/// is selected.
#[test]
fn environment_when_a_container_is_selected_should_show_its_variables_in_their_order() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();

    // Act
    let details = shell.select_container("web-shop");

    // Assert
    let expected = json!([
        { "name": "SHOP_NAME", "value": "Sample Shop" },
        { "name": "SHOP_KEY", "value": "sample-secret" },
        { "name": "EMPTY", "value": "" },
    ]);
    assert_eq!(
        (details["detailTab"].clone(), details["status"].clone(), details["subject"].clone()),
        (json!("environment"), json!("read"), json!(container_id('a')))
    );
    assert_eq!(details["rows"], expected);
    assert_eq!(details["columns"], json!([{ "column": "name", "heading": "Name" }, { "column": "value", "heading": "Value" }]));
    assert_eq!((details["rowCount"].clone(), details["withheld"].clone(), details["message"].clone()), (json!(3), Value::Null, Value::Null));
    assert_eq!(shell.calls_of("container inspect"), [format!("container inspect {}", container_id('a'))]);
}

/// Covers CONTAINERS-041 to CONTAINERS-044 and CONTAINERS-013: the other tabs of a container show the same description, which is not read again for them.
#[test]
fn tabs_of_a_container_when_selected_should_show_the_parts_of_one_description() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.select_container("web-shop");

    // Act
    let labels = shell.show_tab("containers.show-labels");
    let ports = shell.show_tab("containers.show-ports");
    let volumes = shell.show_tab("containers.show-volumes");
    let description = shell.show_tab("containers.show-details");

    // Assert
    assert_eq!(labels["rows"], json!([{ "name": "com.docker.compose.project", "value": "shop" }, { "name": "maintainer", "value": "sample" }]));
    assert_eq!(headings(&ports), ["Container Port", "Host Port", "Host IP Address", "Port Type"].map(Value::from));
    let expected_ports = json!([
        { "containerPort": "80", "hostPort": "8080", "hostIpAddress": "0.0.0.0", "portType": "tcp" },
        { "containerPort": "443", "hostPort": "", "hostIpAddress": "", "portType": "tcp" },
    ]);
    assert_eq!(ports["rows"], expected_ports);
    assert_eq!(headings(&volumes), ["Type", "Source", "Destination", "Permissions", "Driver"].map(Value::from));
    let first_volume = json!({ "type": "Volume", "source": "shop-data", "destination": "/data", "permissions": "Read write", "driver": "local" });
    assert_eq!((volumes["rows"][0].clone(), volumes["rows"][1]["permissions"].clone()), (first_volume, json!("Read only")));
    let lines = rows_of(&description);
    assert_eq!((lines[0].clone(), description["columns"].clone()), (json!({ "text": "[" }), json!([])));
    assert!(lines.contains(&json!({ "text": format!("    \"Id\": \"{}\",", container_id('a')) })), "{lines:?}");
    assert_eq!(shell.calls_of("container inspect").len(), 1, "one description serves every tab");
}

/// Covers CONTAINERS-041, CONTAINERS-044 and CONTAINERS-045: the tabs of an image show its labels, its description and its layers, the oldest first.
#[test]
fn tabs_of_an_image_when_selected_should_show_its_labels_its_description_and_its_layers() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.run_and_wait("containers.show-images", &[], WINDOW_STATE);

    // Act
    let labels = shell.select_image("sample/web-shop:1.0");
    let description = shell.show_tab("containers.show-details");
    let layers = shell.show_tab("containers.show-layers");

    // Assert
    assert_eq!(labels["rows"], json!([{ "name": "maintainer", "value": "sample" }, { "name": "version", "value": "1.0" }]));
    assert_eq!(labels["subject"], json!(image_id('1')));
    assert!(rows_of(&description).contains(&json!({ "text": "      \"sample/web-shop:1.0\"" })), "{description:?}");
    assert_eq!(headings(&layers), ["#", "Created By", "Size"].map(Value::from));
    let expected_layers = json!([
        { "number": "0", "createdBy": "COPY . /app", "size": "87.7MB" },
        { "number": "1", "createdBy": "CMD [\"dotnet\" \"WebShop.dll\"]", "size": "0B" },
    ]);
    assert_eq!(layers["rows"], expected_layers);
    assert_eq!(shell.calls_of("image inspect"), ["image inspect sample/web-shop:1.0"]);
    assert_eq!(shell.calls_of("image history"), ["image history --no-trunc --format json sample/web-shop:1.0"]);
}

/// Covers CONTAINERS-040 to CONTAINERS-045: what each tab says when its table is empty.
#[test]
fn tabs_when_the_description_has_nothing_for_them_should_say_so() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.answer("container inspect", "[{}]");
    shell.answer("image inspect", "[{}]");
    shell.answer("image history", "");
    shell.show();
    let container_cases = [
        ("containers.show-environment", "No environment variables are set."),
        ("containers.show-labels", "There are no labels."),
        ("containers.show-ports", "This container maps no ports."),
        ("containers.show-volumes", "This container has no volumes."),
    ];

    // Act
    shell.select_container("builder");
    let of_container = container_cases.map(|(command, _)| shell.show_tab(command)["message"].clone());
    shell.run_and_wait("containers.show-images", &[], WINDOW_STATE);
    shell.select_image("sample/web-shop:1.0");
    let of_image = ["containers.show-labels", "containers.show-layers"].map(|command| shell.show_tab(command)["message"].clone());

    // Assert
    assert_eq!(of_container, container_cases.map(|(_, message)| json!(message)));
    assert_eq!(of_image, [json!("There are no labels."), json!("This image has no layers.")]);
}

/// Covers CONTAINERS-016 and CONTAINERS-013: details that cannot be read say why in place of the tab's content, and Refresh reads them again.
#[test]
fn details_when_the_description_cannot_be_read_should_say_why_until_refresh_reads_it() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.fail("container inspect", "no such sample container");

    // Act
    let failed = shell.select_container("web-shop");
    shell.answer("container inspect", "[{\"Config\":{\"Env\":[\"A=1\"]}}]");
    shell.run("containers.refresh", &[]);
    assert!(shell.wait_until(|waiting| waiting.state(DETAILS_STATE)["status"] == "read"), "the details are read again in time");
    let read = shell.details();

    // Assert
    assert_eq!((failed["status"].clone(), failed["clientError"].clone()), (json!("failed"), json!("no such sample container")));
    assert_eq!((failed["message"].clone(), failed["rowCount"].clone()), (json!("The container engine did not answer. It may not be running."), json!(0)));
    assert_eq!(read["rows"], json!([{ "name": "A", "value": "1" }]));
}

/// Covers CONTAINERS-080 and CONTAINERS-081: the log of the selected container with both outputs in the order of their times, without the times; Clear
/// empties what is shown, and Refresh reads the log again.
#[test]
fn logs_when_shown_should_merge_both_outputs_by_time_and_follow_clear_and_refresh() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.select_container("web-shop");

    // Act
    let log = shell.show_tab("containers.show-logs");
    let cleared_outcome = shell.run("containers.clear-logs", &[]);
    let cleared = shell.details();
    shell.answer("container logs", log_line(4, "one more line"));
    let again = shell.show_tab("containers.refresh-logs");
    shell.answer("container logs", "");
    let empty = shell.show_tab("containers.refresh-logs");

    // Assert
    let expected = json!([{ "text": "listening on port 80" }, { "text": "warning: sample settings in use" }, { "text": "request served" }]);
    assert_eq!((log["detailTab"].clone(), log["rows"].clone()), (json!("logs"), expected));
    assert_eq!(shell.calls_of("container logs")[0], format!("container logs --timestamps --tail 1000 {}", container_id('a')));
    assert_eq!((cleared_outcome, cleared["rowCount"].clone(), cleared["message"].clone()), (CommandOutcome::Completed, json!(0), Value::Null));
    assert_eq!(again["rows"], json!([{ "text": "one more line" }]));
    assert_eq!(empty["message"], json!("This container has written no log."));
    let toolbar: Vec<Value> = log["toolbar"].as_array().map_or_default(|items| items.iter().map(|item| item["command"].clone()).collect());
    assert_eq!(toolbar, ["containers.clear-logs", "containers.refresh-logs", "containers.toggle-log-stream"].map(Value::from));
    assert_eq!(log["toolbar"][2]["isImplemented"], json!(false));
}

/// Covers CONTAINERS-081: the commands of the log say why they cannot run while no log is shown.
#[test]
fn refresh_logs_when_no_log_is_shown_should_be_refused() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();

    // Act
    let nothing_selected = shell.run("containers.refresh-logs", &[]);
    shell.select_container("web-shop");
    let other_tab = shell.run("containers.clear-logs", &[]);

    // Assert
    assert!(matches!(nothing_selected, CommandOutcome::Failed { .. }), "{nothing_selected:?}");
    assert!(matches!(other_tab, CommandOutcome::Failed { .. }), "{other_tab:?}");
}

/// Covers CONTAINERS-013: the details follow the selection, and those of a container that is selected again are read again.
#[test]
fn details_when_another_container_is_selected_should_be_read_for_that_one() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.select_container("web-shop");

    // Act
    let other = shell.select_container("builder");

    // Assert
    assert_eq!(other["subject"], json!(container_id('c')));
    assert_eq!(shell.calls_of("container inspect"), [container_id('a'), container_id('c')].map(|id| format!("container inspect {id}")));
}

/// Covers CONTAINERS-103: a state is the same whoever reads it. A read that names no agent gets no more than an agent for which no permission is on, and
/// both get less than an agent that may read what is inside containers.
#[test]
fn environment_when_read_without_the_name_of_an_agent_should_give_what_an_agent_without_the_permission_gets() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    let allowed = shell.select_container("web-shop");

    // Act
    let (without_agent, for_agent) = (shell.state_as_user(DETAILS_STATE), shell.state(DETAILS_STATE));

    // Assert
    assert_eq!(without_agent, for_agent);
    assert_eq!(without_agent["rows"][0], json!({ "name": "SHOP_NAME" }));
    assert!(without_agent["withheld"].is_string(), "{without_agent}");
    assert_eq!((allowed["rows"][0].clone(), allowed["withheld"].clone()), (json!({ "name": "SHOP_NAME", "value": "Sample Shop" }), Value::Null));
}

/// Covers CONTAINERS-114, CONTAINERS-111 and CONTAINERS-103: of a log with more lines than Rustide shows the last ones are kept, and the state says so, also
/// while the lines are withheld; a log that was cut because it is too long says so in its last row alone.
#[test]
fn logs_when_not_every_line_is_shown_should_say_which_ones_are() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    let lines = |count: usize| -> String { (0..count).map(|index| log_line(1, &format!("line {index}"))).collect() };
    shell.show();
    shell.select_container("web-shop");
    let whole = shell.show_tab("containers.show-logs")["notice"].clone();

    // Act
    shell.answer("container logs", lines(10_001));
    let long = shell.show_tab("containers.refresh-logs");
    let withheld = shell.state(DETAILS_STATE);
    shell.use_limits(EngineLimits { output_bytes: 4_096, ..EngineLimits::default() });
    let cut = shell.show_tab("containers.refresh-logs");

    // Assert
    assert_eq!(whole, Value::Null);
    assert_eq!((long["notice"].clone(), long["rows"][0]["text"].clone()), (json!("Rustide shows only the last 10,000 lines."), json!("line 1")));
    assert_eq!((withheld["notice"].clone(), withheld["rowCount"].clone()), (json!("Rustide shows only the last 10,000 lines."), json!(0)));
    assert_eq!(cut["notice"], Value::Null);
    assert_eq!(rows_of(&cut).last().map(|row| row["text"].clone()), Some(json!("The log is longer than Rustide reads.")));
}
