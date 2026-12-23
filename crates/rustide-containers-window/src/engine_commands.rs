//! The command lines that Rustide runs the client of a container engine with (CONTAINERS-106): the client is never run with anything else. Every identifier
//! and every name is checked here, right before the program that gets it (CONTAINERS-105, CONTAINERS-119).

use crate::{
    engine_names::{checked_container_id, checked_image_name},
    error::EngineError,
};

/// The template that the client prints each container with: the object that it prints for the format `json`, a space, and the value of the label of
/// the Compose project as a JSON text, which is empty for a container without that label (CONTAINERS-026, CONTAINERS-106). It is one argument of the
/// client, with its spaces. The value comes from the client's own reading of the labels, so no other label can pass for it.
const CONTAINER_LINE_TEMPLATE: &str = "{{json .}} {{json (.Label `com.docker.compose.project`)}}";

/// How many lines of a log the client is asked for (CONTAINERS-080).
const LOG_LINES: &str = "1000";

/// Returns the arguments that list all containers, also those that do not run, each with the project it belongs to (CONTAINERS-020, CONTAINERS-026).
pub(crate) fn list_containers() -> Vec<String> {
    arguments(&["container", "ls", "--all", "--no-trunc", "--format", CONTAINER_LINE_TEMPLATE])
}

/// Returns the arguments that list the images as the client lists them by default (CONTAINERS-033).
pub(crate) fn list_images() -> Vec<String> {
    arguments(&["image", "ls", "--no-trunc", "--format", "json"])
}

/// Returns the arguments that describe the container `id`.
///
/// # Errors
///
/// Returns [`EngineError::RefusedName`] when `id` is none that Rustide hands on.
pub(crate) fn describe_container(id: &str) -> Result<Vec<String>, EngineError> {
    Ok(arguments(&["container", "inspect", checked_container_id(id)?]))
}

/// Returns the arguments that describe the image `name`.
///
/// # Errors
///
/// Returns [`EngineError::RefusedName`] when `name` is none that Rustide hands on.
pub(crate) fn describe_image(name: &str) -> Result<Vec<String>, EngineError> {
    Ok(arguments(&["image", "inspect", checked_image_name(name)?]))
}

/// Returns the arguments that list the steps that made the image `name` (CONTAINERS-045).
///
/// # Errors
///
/// Returns [`EngineError::RefusedName`] when `name` is none that Rustide hands on.
pub(crate) fn image_history(name: &str) -> Result<Vec<String>, EngineError> {
    Ok(arguments(&["image", "history", "--no-trunc", "--format", "json", checked_image_name(name)?]))
}

/// Returns the arguments that print the last lines of the log of the container `id`, each with its time (CONTAINERS-080).
///
/// # Errors
///
/// Returns [`EngineError::RefusedName`] when `id` is none that Rustide hands on.
pub(crate) fn container_log(id: &str) -> Result<Vec<String>, EngineError> {
    Ok(arguments(&["container", "logs", "--timestamps", "--tail", LOG_LINES, checked_container_id(id)?]))
}

/// Returns the arguments that start the container `id` (CONTAINERS-061).
///
/// # Errors
///
/// Returns [`EngineError::RefusedName`] when `id` is none that Rustide hands on.
pub(crate) fn start_container(id: &str) -> Result<Vec<String>, EngineError> {
    Ok(arguments(&["container", "start", checked_container_id(id)?]))
}

/// Returns the arguments that stop the container `id` as the client does by default (CONTAINERS-062).
///
/// # Errors
///
/// Returns [`EngineError::RefusedName`] when `id` is none that Rustide hands on.
pub(crate) fn stop_container(id: &str) -> Result<Vec<String>, EngineError> {
    Ok(arguments(&["container", "stop", checked_container_id(id)?]))
}

/// Returns the arguments that remove the container `id`, by force when `is_forced`, which a container that runs needs (CONTAINERS-063).
///
/// # Errors
///
/// Returns [`EngineError::RefusedName`] when `id` is none that Rustide hands on.
pub(crate) fn remove_container(id: &str, is_forced: bool) -> Result<Vec<String>, EngineError> {
    let id = checked_container_id(id)?;
    Ok(if is_forced { arguments(&["container", "rm", "--force", id]) } else { arguments(&["container", "rm", id]) })
}

/// Returns the arguments that remove the name `name` of an image, or the image with that identifier. It is never forced (CONTAINERS-064).
///
/// # Errors
///
/// Returns [`EngineError::RefusedName`] when `name` is none that Rustide hands on.
pub(crate) fn remove_image(name: &str) -> Result<Vec<String>, EngineError> {
    Ok(arguments(&["image", "rm", checked_image_name(name)?]))
}

/// Returns the arguments that remove every stopped container, without the client's own question (CONTAINERS-065, CONTAINERS-067).
pub(crate) fn prune_containers() -> Vec<String> {
    arguments(&["container", "prune", "--force"])
}

/// Returns the arguments that remove every image without a name that no container uses, without the client's own question (CONTAINERS-066, CONTAINERS-067).
pub(crate) fn prune_images() -> Vec<String> {
    arguments(&["image", "prune", "--force"])
}

/// Returns `words` as the arguments of a program.
fn arguments(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

#[cfg(test)]
#[path = "../tests/unit/engine_commands.rs"]
mod tests;
