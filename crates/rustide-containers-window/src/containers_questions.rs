//! The questions that the Containers window asks before it removes something (CONTAINERS-063 to CONTAINERS-066, CONTAINERS-102).

use gpui::App;
use rustide_commands::CommandOrigin;
use rustide_user_interface::{Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService, RegistrationError};

use crate::{containers_permissions::REMOVE_CONTAINERS_AND_IMAGES, engine_action::EngineAction};

/// The answer that removes what was asked about. An agent needs the permission for it, whoever caused the question.
pub(crate) const REMOVE_ANSWER: QuestionAnswer =
    QuestionAnswer { id: "remove", permissions: &[&REMOVE_CONTAINERS_AND_IMAGES], is_default: false, is_way_out: false };

/// The default answer and the way out, which changes nothing.
const CANCEL_ANSWER: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: true, is_way_out: true };

/// The answers of every question of the window.
const ANSWERS: &[QuestionAnswer] = &[REMOVE_ANSWER, CANCEL_ANSWER];

/// The question before a container is removed.
const REMOVE_CONTAINER: QuestionKind = QuestionKind {
    id: "containers.remove-container",
    description: "Whether a container is removed, which deletes its files and its log for good and stops it by force when it runs.",
    answers: ANSWERS,
    user_only: None,
};

/// The question before an image is removed.
const REMOVE_IMAGE: QuestionKind = QuestionKind {
    id: "containers.remove-image",
    description: "Whether a name of an image is removed from this computer, and the image with it when that was its last name.",
    answers: ANSWERS,
    user_only: None,
};

/// The question before the stopped containers are removed.
const PRUNE_CONTAINERS: QuestionKind = QuestionKind {
    id: "containers.prune-containers",
    description: "Whether every container that does not run is removed, which deletes their files and their logs for good.",
    answers: ANSWERS,
    user_only: None,
};

/// The question before the unused images are removed.
const PRUNE_IMAGES: QuestionKind = QuestionKind {
    id: "containers.prune-images",
    description: "Whether every image without a name that no container uses is removed from this computer.",
    answers: ANSWERS,
    user_only: None,
};

/// What the question before pruning containers says below its list.
const PRUNE_NOTE: &str = "The container engine decides what it removes. That can differ from this list when something has changed since the list was read.";

/// Registers the kinds of questions of the window.
///
/// # Errors
///
/// Returns the error of [`QuestionService::register`] when a kind is registered already.
pub(crate) fn register_containers_questions(app: &mut App) -> Result<(), RegistrationError> {
    for kind in [REMOVE_CONTAINER, REMOVE_IMAGE, PRUNE_CONTAINERS, PRUNE_IMAGES] {
        QuestionService::register(app, kind)?;
    }
    Ok(())
}

/// Returns the question that `origin` has to answer before `action` runs, or `None` for an action that asks nothing. `stopped` names the containers that
/// pruning would remove, as the list has them.
pub(crate) fn question_before(action: &EngineAction, stopped: &[String], origin: CommandOrigin) -> Option<Question> {
    let (kind, title, text, items, note) = match action {
        EngineAction::Start { .. } | EngineAction::Stop { .. } => return None,
        EngineAction::Remove { name, is_running: false, .. } => (
            REMOVE_CONTAINER,
            "Remove Container",
            format!("Remove the container {name}? Its files and its log are deleted and cannot be brought back."),
            Vec::new(),
            None,
        ),
        EngineAction::Remove { name, is_running: true, .. } => (
            REMOVE_CONTAINER,
            "Remove Container",
            format!(
                "The container {name} is running. Remove it anyway? It is stopped at once, and its files and its log are deleted and cannot be brought back."
            ),
            Vec::new(),
            None,
        ),
        EngineAction::RemoveImage { name, .. } => {
            (REMOVE_IMAGE, "Remove Image", format!("Remove the image {name} from this computer? It can be pulled or built again."), Vec::new(), None)
        }
        EngineAction::PruneContainers => (
            PRUNE_CONTAINERS,
            "Remove Stopped Containers",
            "Remove all containers that are not running? Their files and logs are deleted and cannot be brought back.".to_owned(),
            stopped.iter().map(|text| QuestionItem::new(text.clone())).collect(),
            Some(PRUNE_NOTE),
        ),
        EngineAction::PruneImages => (
            PRUNE_IMAGES,
            "Remove Unused Images",
            "Remove all images without a name that no container uses? This frees space on the disk. They cannot be brought back, only built again.".to_owned(),
            Vec::new(),
            None,
        ),
    };
    Some(Question {
        kind: kind.id,
        origin,
        title: title.into(),
        text: text.into(),
        items,
        note: note.map(Into::into),
        labels: vec![(REMOVE_ANSWER.id, title.into()), (CANCEL_ANSWER.id, "Cancel".into())],
    })
}
