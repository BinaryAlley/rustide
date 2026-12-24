//! Tests of the actions of the Containers window: starting, stopping, removing and pruning, with their questions, and copying the name of an image.

use std::time::Duration;

use rustide_commands::CommandOutcome;
use rustide_containers_window::{
    EngineLimits,
    fixtures::{FakeEngineAnswer, container_id, container_line, image_id, image_line},
};
use serde_json::{Value, json};

use crate::containers_shell::{ContainersShell, WINDOW_STATE, rows_of, sample_containers};

/// Returns whether the control of `command` in the toolbar that `state` shows is enabled.
fn is_enabled(state: &Value, command: &str) -> Value {
    let items = state["toolbar"].as_array().cloned().unwrap_or_default();
    items.iter().find(|item| item["command"] == command).map_or(Value::Null, |item| item["isEnabled"].clone())
}

/// Covers CONTAINERS-061, CONTAINERS-070 and CONTAINERS-012: Start starts the selected container without a question, as an action with a number whose end
/// the state and the status bar tell, and the list is read again.
#[test]
fn start_when_a_stopped_container_is_selected_should_start_it_and_read_the_list_again() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.select_container("builder");

    // Act
    let ended = shell.act("containers.start", &[]);

    // Assert
    let expected = json!({ "number": 1, "action": "containers.start", "target": "builder", "state": "done", "message": null });
    assert_eq!(ended, expected);
    assert_eq!(shell.calls_of("container start"), [format!("container start {}", container_id('c'))]);
    assert_eq!(shell.status_bar(), "Started builder.");
    assert_eq!(shell.calls_of("container ls").len(), 2);
}

/// Covers CONTAINERS-062 and CONTAINERS-120: Stop stops the container that its argument names, without a question.
#[test]
fn stop_when_a_container_is_named_should_stop_that_one() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();

    // Act
    let ended = shell.act("containers.stop", &[("container", "web-shop")]);

    // Assert
    assert_eq!((ended["state"].clone(), ended["target"].clone()), (json!("done"), json!("web-shop")));
    assert_eq!(shell.calls_of("container stop"), [format!("container stop {}", container_id('a'))]);
    assert_eq!(shell.status_bar(), "Stopped web-shop.");
}

/// Covers CONTAINERS-052: which commands the selected row enables, and that a disabled command says why and does nothing.
#[test]
fn toolbar_when_a_row_is_selected_should_enable_what_fits_its_state() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    let before_reading = shell.state(WINDOW_STATE);
    let nothing_selected = shell.show();
    let enabled = |state: &Value| ["containers.start", "containers.stop", "containers.remove"].map(|command| is_enabled(state, command));

    // Act
    shell.select_container("web-shop");
    let running = shell.state(WINDOW_STATE);
    shell.select_container("builder");
    let stopped = shell.state(WINDOW_STATE);
    let stop_of_stopped = shell.run("containers.stop", &[]);
    let start_of_running = shell.run("containers.start", &[("container", "web-shop")]);
    shell.run_and_wait("containers.show-images", &[], WINDOW_STATE);
    let no_image = shell.state(WINDOW_STATE);
    shell.select_image("sample/web-shop:1.0");
    let image = shell.state(WINDOW_STATE);

    // Assert
    let all_off = [json!(false), json!(false), json!(false)];
    assert_eq!((enabled(&before_reading), is_enabled(&before_reading, "containers.prune")), (all_off.clone(), json!(false)));
    assert_eq!((enabled(&nothing_selected), is_enabled(&nothing_selected, "containers.prune")), (all_off, json!(true)));
    assert_eq!(enabled(&running), [json!(false), json!(true), json!(true)]);
    assert_eq!(enabled(&stopped), [json!(true), json!(false), json!(true)]);
    assert!(matches!(stop_of_stopped, CommandOutcome::Failed { .. }), "{stop_of_stopped:?}");
    assert!(matches!(start_of_running, CommandOutcome::Failed { .. }), "{start_of_running:?}");
    assert_eq!(shell.calls_of("container st"), Vec::<String>::new(), "a refused command runs no client");
    assert_eq!((is_enabled(&no_image, "containers.remove-image"), is_enabled(&no_image, "containers.copy-full-tag")), (json!(false), json!(false)));
    assert_eq!((is_enabled(&image, "containers.remove-image"), is_enabled(&image, "containers.copy-full-tag")), (json!(true), json!(true)));
}

/// Covers CONTAINERS-063: Remove asks first, does nothing when the answer is Cancel, and removes the container when it is Remove.
#[test]
fn remove_when_a_stopped_container_is_selected_should_ask_and_remove_it_only_after_the_answer() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.select_container("builder");

    // Act
    let first = shell.run("containers.remove", &[]);
    let question = shell.question();
    let cancelled = shell.answer_question(&first, "cancel");
    let calls_after_cancel = shell.calls_of("container rm");
    let second = shell.run("containers.remove", &[]);
    shell.answer_question(&second, "remove");
    assert!(shell.wait_until(|waiting| waiting.state(WINDOW_STATE)["operations"][0]["state"] == "done"), "the container is removed in time");

    // Assert
    assert!(matches!(first, CommandOutcome::Asked { .. }), "{first:?}");
    assert_eq!((question["kind"].clone(), question["title"].clone()), (json!("containers.remove-container"), json!("Remove Container")));
    assert_eq!(question["question"], json!("Remove the container builder? Its files and its log are deleted and cannot be brought back."));
    let answers: Vec<Value> = question["answers"].as_array().map_or_default(|answers| answers.iter().map(|answer| answer["label"].clone()).collect());
    assert_eq!(answers, [json!("Remove Container"), json!("Cancel")]);
    assert_eq!((cancelled, calls_after_cancel), (CommandOutcome::Completed, Vec::<String>::new()));
    assert_eq!(shell.calls_of("container rm"), [format!("container rm {}", container_id('c'))]);
    assert_eq!(shell.status_bar(), "Removed builder.");
}

/// Covers CONTAINERS-063: the question about a container that runs says so, and the engine is told to stop it by force.
#[test]
fn remove_when_the_container_runs_should_say_so_in_the_question_and_force_the_removal() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();

    // Act
    let asked = shell.run("containers.remove", &[("container", "web-shop")]);
    let text = shell.question()["question"].clone();
    shell.answer_question(&asked, "remove");
    assert!(shell.wait_until(|waiting| waiting.state(WINDOW_STATE)["operations"][0]["state"] == "done"), "the container is removed in time");

    // Assert
    let expected =
        "The container web-shop is running. Remove it anyway? It is stopped at once, and its files and its log are deleted and cannot be brought back.";
    assert_eq!(text, json!(expected));
    assert_eq!(shell.calls_of("container rm"), [format!("container rm --force {}", container_id('a'))]);
}

/// Covers CONTAINERS-090: each of the four settings switches its question off, so that the action starts at once.
#[test]
fn actions_when_their_questions_are_switched_off_should_start_at_once() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.run_and_wait("containers.show-images", &[], WINDOW_STATE);
    for setting in ["pruning-containers", "pruning-images", "removing-a-container", "removing-an-image"] {
        let name: &'static str = Box::leak(format!("containers.confirm-before-{setting}").into_boxed_str());
        shell.set_setting(name, json!(false));
    }

    // Act
    let removed = shell.act("containers.remove", &[("container", "builder")]);
    let image_removed = shell.act("containers.remove-image", &[("image", "sample/web-shop:1.0")]);
    let pruned = shell.act("containers.prune", &[]);
    let images_pruned = shell.act("containers.prune-images", &[]);

    // Assert
    let ended = [removed, image_removed, pruned, images_pruned].map(|action| (action["action"].clone(), action["state"].clone(), action["target"].clone()));
    let expected = [
        (json!("containers.remove"), json!("done"), json!("builder")),
        (json!("containers.remove-image"), json!("done"), json!("sample/web-shop:1.0")),
        (json!("containers.prune"), json!("done"), json!("")),
        (json!("containers.prune-images"), json!("done"), json!("")),
    ];
    assert_eq!(ended, expected);
    assert_eq!(shell.question()["id"], Value::Null, "no question is open");
    assert_eq!(shell.calls_of("image rm"), ["image rm sample/web-shop:1.0"]);
    assert_eq!(shell.status_bar(), "Removed the unused images.");
}

/// Covers CONTAINERS-065 and CONTAINERS-067: Prune names the containers that are stopped in its question, and tells the client not to ask itself.
#[test]
fn prune_when_run_should_name_the_stopped_containers_and_prune_after_the_answer() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();

    // Act
    let asked = shell.run("containers.prune", &[]);
    let question = shell.question();
    shell.answer_question(&asked, "remove");
    assert!(shell.wait_until(|waiting| waiting.state(WINDOW_STATE)["operations"][0]["state"] == "done"), "the containers are pruned in time");

    // Assert
    assert_eq!((question["kind"].clone(), question["title"].clone()), (json!("containers.prune-containers"), json!("Remove Stopped Containers")));
    let items: Vec<Value> = question["items"].as_array().map_or_default(|items| items.iter().map(|item| item["text"].clone()).collect());
    assert_eq!(items, [json!("sample/build-tools:latest (builder)"), json!("sample/database:15 (shop-database)")]);
    assert!(question["note"].as_str().is_some_and(|note| note.contains("engine")), "{question:?}");
    assert_eq!(shell.calls_of("container prune"), ["container prune --force"]);
    assert_eq!(shell.status_bar(), "Removed the stopped containers.");
}

/// Covers CONTAINERS-064 and CONTAINERS-066: the questions before removing an image and before pruning the images, and what the client is told after them.
#[test]
fn remove_image_and_prune_images_when_run_should_ask_their_questions_first() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.run_and_wait("containers.show-images", &[], WINDOW_STATE);
    shell.select_image(&image_id('3'));

    // Act
    let remove = shell.run("containers.remove-image", &[]);
    let remove_question = shell.question();
    shell.answer_question(&remove, "remove");
    assert!(shell.wait_until(|waiting| waiting.state(WINDOW_STATE)["operations"][0]["state"] == "done"), "the image is removed in time");
    assert!(shell.wait_for(WINDOW_STATE), "the images are read again in time");
    let prune = shell.run("containers.prune-images", &[]);
    let prune_question = shell.question();
    shell.answer_question(&prune, "cancel");

    // Assert
    assert_eq!((remove_question["kind"].clone(), remove_question["title"].clone()), (json!("containers.remove-image"), json!("Remove Image")));
    assert_eq!(remove_question["question"], json!("Remove the image 333333333333 from this computer? It can be pulled or built again."));
    assert_eq!(shell.calls_of("image rm"), [format!("image rm {}", image_id('3'))]);
    assert_eq!((prune_question["kind"].clone(), prune_question["title"].clone()), (json!("containers.prune-images"), json!("Remove Unused Images")));
    let expected = "Remove all images without a name that no container uses? This frees space on the disk. They cannot be brought back, only built again.";
    assert_eq!(prune_question["question"], json!(expected));
    assert_eq!(shell.calls_of("image prune"), Vec::<String>::new());
}

/// Covers CONTAINERS-068: Copy Full Tag puts the whole name of the image on the clipboard, and the identifier of one without a name.
#[test]
fn copy_full_tag_when_an_image_is_named_or_selected_should_put_its_whole_name_on_the_clipboard() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.run_and_wait("containers.show-images", &[], WINDOW_STATE);
    let clipboard = |reading: &ContainersShell| reading.context.read_from_clipboard().and_then(|item| item.text());

    // Act
    let named = shell.run("containers.copy-full-tag", &[("image", "registry.example.test/sample/database:15")]);
    let name = clipboard(&shell);
    shell.select_image(&image_id('3'));
    shell.run("containers.copy-full-tag", &[]);
    let identifier = clipboard(&shell);

    // Assert
    assert_eq!(named, CommandOutcome::Completed);
    assert_eq!(name.as_deref(), Some("registry.example.test/sample/database:15"));
    assert_eq!(identifier, Some(image_id('3')));
}

/// Covers CONTAINERS-071: an action that fails says so in the status bar, keeps what the client wrote, and the list is read again all the same.
#[test]
fn stop_when_the_client_fails_should_keep_its_message_and_read_the_list_again() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.fail("container stop", "the sample container is gone\n");

    // Act
    let ended = shell.act("containers.stop", &[("container", "web-shop")]);

    // Assert
    assert_eq!((ended["state"].clone(), ended["message"].clone()), (json!("failed"), json!("the sample container is gone")));
    assert_eq!(shell.status_bar(), "Could not stop web-shop.");
    assert_eq!(shell.calls_of("container ls").len(), 2);
}

/// Covers CONTAINERS-070: while an action runs, the commands that change the engine are disabled and say so, and the status bar names the action.
#[test]
fn actions_when_one_runs_should_be_refused_until_it_has_ended() {
    // Arrange
    let unhurried = EngineLimits { action_time: Duration::from_secs(3_600), ..EngineLimits::default() };
    let shell = ContainersShell::with_limits(unhurried).expect("the shell can be set up");
    shell.answer("container ls", sample_containers());
    shell.engine.answer("container stop", FakeEngineAnswer::printing("").held()).expect("the answer can be written");
    shell.show();
    shell.select_container("builder");

    // Act
    let stopping = shell.run("containers.stop", &[("container", "web-shop")]);
    let while_running = shell.state(WINDOW_STATE);
    let status_while_running = shell.status_bar();
    let second = shell.run("containers.start", &[]);
    assert!(shell.wait_until(|waiting| waiting.engine.held_runs().is_ok_and(|held| held == 1)), "the client runs");
    shell.engine.release().expect("the client can be let go");
    let ended = shell.wait_for_operation(1);
    let enabled_after_the_end = is_enabled(&shell.state(WINDOW_STATE), "containers.start");
    // The next one never ends, so that it is given up for its time.
    shell.engine.answer("container stop", FakeEngineAnswer::hanging()).expect("the answer can be written");
    shell.use_limits(EngineLimits { action_time: Duration::from_millis(300), ..EngineLimits::default() });
    let next = shell.run("containers.stop", &[("container", "web-shop")]);
    let given_up = shell.wait_for_operation(2);

    // Assert
    assert_eq!(stopping, CommandOutcome::Started { operation: 1 });
    assert_eq!((while_running["operations"][0]["state"].clone(), is_enabled(&while_running, "containers.start")), (json!("running"), json!(false)));
    assert_eq!(status_while_running, "Stopping web-shop...");
    assert!(matches!(second, CommandOutcome::Failed { .. }), "{second:?}");
    assert_eq!((ended["state"].clone(), enabled_after_the_end), (json!("done"), json!(true)));
    assert_eq!(next, CommandOutcome::Started { operation: 2 });
    assert_eq!(given_up["message"], json!("The container engine's client did not answer in time, so Rustide ended it."));
    assert_eq!(is_enabled(&shell.state(WINDOW_STATE), "containers.start"), json!(true));
}

/// Covers CONTAINERS-105: Remove of a row whose identifier or name Rustide does not pass on fails with the sentence of the spec, and nobody is asked about
/// it first.
#[test]
fn remove_when_the_row_is_named_in_a_way_that_is_not_passed_on_should_fail_before_its_question() {
    // Arrange
    let refusal = "The container engine named something in a way that Rustide does not pass on.";
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.answer("container ls", container_line("--not-an-identifier", "builder", "sample/builder:3.1", "exited", &[]));
    shell.answer("image ls", image_line(&image_id('a'), "sample/web shop", "1.0"));
    shell.show();

    // Act
    let container = shell.run("containers.remove", &[("container", "builder")]);
    let question_about_the_container = shell.question();
    shell.run_and_wait("containers.show-images", &[], WINDOW_STATE);
    let image = shell.run("containers.remove-image", &[("image", &image_id('a'))]);
    let question_about_the_image = shell.question();

    // Assert
    assert_eq!(container, CommandOutcome::Failed { message: refusal.to_owned() });
    assert_eq!(image, CommandOutcome::Failed { message: refusal.to_owned() });
    assert_eq!((question_about_the_container["id"].clone(), question_about_the_image["id"].clone()), (Value::Null, Value::Null));
    assert_eq!((shell.calls_of("container rm"), shell.calls_of("image rm")), (Vec::<String>::new(), Vec::<String>::new()));
}

/// Covers CONTAINERS-104 (edge case "A question is open and the list is read again") with CONTAINERS-119: the answer `remove` acts on the container
/// that the question was asked about, also when another container has its name by then.
#[test]
fn remove_when_the_list_was_read_again_before_the_answer_should_remove_what_was_asked_about() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    let asked = shell.run("containers.remove", &[("container", "builder")]);
    shell.answer("container ls", container_line(&container_id('e'), "builder", "sample/build-tools:latest", "exited", &[]));
    shell.run_and_wait("containers.refresh", &[], WINDOW_STATE);
    let listed_by_then: Vec<Value> = rows_of(&shell.state(WINDOW_STATE)).iter().filter(|row| row["kind"] == "container").map(|row| row["id"].clone()).collect();

    // Act
    let answered = shell.answer_question(&asked, "remove");
    assert!(shell.wait_until(|waiting| waiting.state(WINDOW_STATE)["operations"][0]["state"] == "done"), "the container is removed in time");

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(listed_by_then, [json!(container_id('e'))]);
    assert_eq!(answered, CommandOutcome::Completed);
    assert_eq!(shell.calls_of("container rm"), [format!("container rm {}", container_id('c'))]);
    assert_eq!(shell.state(WINDOW_STATE)["operations"][0]["target"], json!("builder"));
}

/// Covers CONTAINERS-070 and QUESTION-070: the answer `remove` that is given while another action runs fails with the reason and removes nothing, the way out
/// still works then, and the question stays open under its number, so that the same answer removes the container once the other action has ended.
#[test]
fn remove_when_another_action_runs_at_the_answer_should_fail_and_leave_the_question_open() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.engine.answer("container stop", FakeEngineAnswer::printing("").held()).expect("the answer can be written");
    shell.show();
    let asked = shell.run("containers.remove", &[("container", "builder")]);
    let before = shell.question();
    let stopping = shell.run("containers.stop", &[("container", "web-shop")]);
    assert!(shell.wait_until(|waiting| waiting.engine.held_runs().is_ok_and(|runs| runs == 1)), "the other action runs");

    // Act
    let refused = shell.answer_question(&asked, "remove");
    let after = shell.question();
    let removed_meanwhile = shell.calls_of("container rm");
    shell.engine.release().expect("the other action can be let go on");
    shell.wait_for_operation(1);
    let accepted = shell.answer_question(&asked, "remove");
    shell.wait_for_operation(2);

    // Assert
    assert_eq!(stopping, CommandOutcome::Started { operation: 1 });
    assert_eq!(refused, CommandOutcome::Failed { message: "Another action on the container engine is still running.".to_owned() });
    assert_eq!((after, removed_meanwhile), (before, Vec::<String>::new()));
    assert_eq!(accepted, CommandOutcome::Completed);
    assert_eq!(shell.calls_of("container rm"), [format!("container rm {}", container_id('c'))]);
}

/// Covers QUESTION-070 with CONTAINERS-070: the way out of a question is taken also while another action runs.
#[test]
fn remove_when_another_action_runs_should_still_be_cancelled() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.engine.answer("container stop", FakeEngineAnswer::printing("").held()).expect("the answer can be written");
    shell.show();
    let asked = shell.run("containers.remove", &[("container", "builder")]);
    shell.run("containers.stop", &[("container", "web-shop")]);
    assert!(shell.wait_until(|waiting| waiting.engine.held_runs().is_ok_and(|runs| runs == 1)), "the other action runs");

    // Act
    let cancelled = shell.answer_question(&asked, "cancel");

    // Assert
    let question = shell.question();
    shell.engine.release().expect("the other action can be let go on");
    shell.wait_for_operation(1);
    assert_eq!((cancelled, question["id"].clone()), (CommandOutcome::Completed, Value::Null));
    assert_eq!(shell.calls_of("container rm"), Vec::<String>::new());
}
