//! Unit tests for the command lines that the client is run with (CONTAINERS-106).

use crate::{
    engine_commands::{
        container_log, describe_container, describe_image, image_history, list_containers, list_images, prune_containers, prune_images, remove_container,
        remove_image, start_container, stop_container,
    },
    error::EngineError,
    fixtures::container_id,
};

/// Covers CONTAINERS-106, CONTAINERS-020, CONTAINERS-033, CONTAINERS-065 and CONTAINERS-066.
#[test]
fn list_and_prune_commands_when_made_should_be_the_fixed_command_lines() {
    // Arrange
    let expected = ["image ls --no-trunc --format json", "container prune --force", "image prune --force"];

    // Act
    let made = [list_images(), prune_containers(), prune_images()].map(|arguments| arguments.join(" "));

    // Assert
    assert_eq!(made, expected);
}

/// Covers CONTAINERS-106, CONTAINERS-045, CONTAINERS-061 to CONTAINERS-064 and CONTAINERS-080.
#[test]
fn commands_that_name_something_when_the_name_passes_should_end_with_it() {
    // Arrange
    let id = container_id('a');
    let image = "sample/web-shop:1.0";

    // Act
    let made = [
        describe_container(&id),
        container_log(&id),
        start_container(&id),
        stop_container(&id),
        remove_container(&id, false),
        remove_container(&id, true),
        describe_image(image),
        image_history(image),
        remove_image(image),
    ]
    .map(|arguments| arguments.map(|words| words.join(" ")));

    // Assert
    let expected = [
        format!("container inspect {id}"),
        format!("container logs --timestamps --tail 1000 {id}"),
        format!("container start {id}"),
        format!("container stop {id}"),
        format!("container rm {id}"),
        format!("container rm --force {id}"),
        format!("image inspect {image}"),
        format!("image history --no-trunc --format json {image}"),
        format!("image rm {image}"),
    ];
    assert_eq!(made, expected.map(Ok));
}

/// Covers CONTAINERS-105 and CONTAINERS-119: what could be read as an option of the client is handed to no program.
#[test]
fn commands_that_name_something_when_the_name_could_be_an_option_should_refuse_it() {
    // Arrange
    let option = "--all";

    // Act
    let made = [
        describe_container(option),
        container_log(option),
        start_container(option),
        stop_container(option),
        remove_container(option, false),
        remove_container(option, true),
        describe_image(option),
        image_history(option),
        remove_image(option),
    ];

    // Assert
    for arguments in made {
        assert_eq!(arguments, Err(EngineError::RefusedName));
    }
}

/// Covers CONTAINERS-106 and CONTAINERS-026: the containers are listed with the template as one argument, the sixth, although it holds spaces, braces,
/// round brackets and backquotes.
#[test]
fn list_containers_when_made_should_give_the_template_as_its_sixth_argument() {
    // Act
    let made = list_containers();

    // Assert
    assert_eq!(made, ["container", "ls", "--all", "--no-trunc", "--format", "{{json .}} {{json (.Label `com.docker.compose.project`)}}"]);
}
