//! What the messages about creating projects must keep to besides their types: the limits of NEWPROJ-088 in specs/shell/new-project.md.

use crate::{
    CreateProjectOutcome, CreationRefusal, LeftOutStep, ListProjectKindsOutcome, MessageFromHost, OfferedProjectKind, ProjectCreationPlannedNotification,
    ProjectKindEdition, ProjectKindOption, ProjectKindOptionType, ProjectKindOptionUse, ProjectMessageLimits, ProtocolError,
};

/// Checks that `message`, if it is about creating projects, is within every limit and lacks nothing that there must be. Every other message passes.
///
/// # Errors
///
/// Returns [`ProtocolError::InvalidMessage`] that names the first field that is wrong.
pub(crate) fn check_project_message(message: &MessageFromHost) -> Result<(), ProtocolError> {
    if let MessageFromHost::ListProjectKindsResponse(response) = message {
        check_list_outcome(&response.outcome)
    } else if let MessageFromHost::ProjectCreationPlannedNotification(plan) = message {
        check_plan(plan)
    } else if let MessageFromHost::CreateProjectResponse(response) = message {
        check_creation_outcome(&response.outcome)
    } else {
        Ok(())
    }
}

/// Checks the answer to a request to list kinds.
fn check_list_outcome(outcome: &ListProjectKindsOutcome) -> Result<(), ProtocolError> {
    match outcome {
        ListProjectKindsOutcome::Listed { sdk_version, kinds, .. } => {
            check_name("sdkVersion", sdk_version)?;
            check_count("kinds", kinds, ProjectMessageLimits::KIND_COUNT)?;
            kinds.iter().try_for_each(check_kind)
        }
        ListProjectKindsOutcome::NoSdk { requested_version, global_json_path } => check_missing_sdk(requested_version.as_deref(), global_json_path.as_deref()),
        ListProjectKindsOutcome::SdkBroughtAlong { global_json_path } => check_path("globalJsonPath", global_json_path),
        ListProjectKindsOutcome::Cancelled => Ok(()),
        ListProjectKindsOutcome::Failed { message } => check_length("message", message, ProjectMessageLimits::TEXT_LENGTH),
    }
}

/// Checks one kind of a list.
fn check_kind(kind: &OfferedProjectKind) -> Result<(), ProtocolError> {
    check_name("group", &kind.group)?;
    check_optional("language", kind.language.as_deref(), ProjectMessageLimits::NAME_LENGTH)?;
    check_not_empty("shortNames", kind.short_names.is_empty())?;
    check_names("shortNames", &kind.short_names, ProjectMessageLimits::LABEL_COUNT)?;
    check_name("name", &kind.name)?;
    check_optional("description", kind.description.as_deref(), ProjectMessageLimits::DESCRIPTION_LENGTH)?;
    check_names("labels", &kind.labels, ProjectMessageLimits::LABEL_COUNT)?;
    check_optional("suggestedName", kind.suggested_name.as_deref(), ProjectMessageLimits::NAME_LENGTH)?;
    check_not_empty("editions", kind.editions.is_empty())?;
    check_count("editions", &kind.editions, ProjectMessageLimits::EDITION_COUNT)?;
    kind.editions.iter().try_for_each(check_edition)
}

/// Checks one edition of a kind.
fn check_edition(edition: &ProjectKindEdition) -> Result<(), ProtocolError> {
    check_count("frameworks", &edition.frameworks, ProjectMessageLimits::FRAMEWORK_COUNT)?;
    for framework in &edition.frameworks {
        check_name("value", &framework.value)?;
        check_name("name", &framework.name)?;
    }
    check_count("options", &edition.options, ProjectMessageLimits::OPTION_COUNT)?;
    edition.options.iter().try_for_each(check_option)
}

/// Checks one option of an edition.
fn check_option(option: &ProjectKindOption) -> Result<(), ProtocolError> {
    check_name("name", &option.name)?;
    check_display_name(&option.display_name)?;
    check_optional("description", option.description.as_deref(), ProjectMessageLimits::DESCRIPTION_LENGTH)?;
    if let ProjectKindOptionType::Choice { choices } = &option.option_type {
        check_count("choices", choices, ProjectMessageLimits::CHOICE_COUNT)?;
        for choice in choices {
            check_name("value", &choice.value)?;
            check_display_name(&choice.display_name)?;
            check_optional("description", choice.description.as_deref(), ProjectMessageLimits::DESCRIPTION_LENGTH)?;
        }
    }
    check_optional("defaultValue", option.default_value.as_deref(), ProjectMessageLimits::TEXT_LENGTH)?;
    option.usable_with.as_ref().map_or(Ok(()), check_use)
}

/// Checks with what an option can be used: with at least one other option, and each combination has one value for each of them.
fn check_use(option_use: &ProjectKindOptionUse) -> Result<(), ProtocolError> {
    check_not_empty("optionNames", option_use.option_names.is_empty())?;
    check_names("optionNames", &option_use.option_names, ProjectMessageLimits::OPTION_COUNT)?;
    check_count("valueCombinations", &option_use.value_combinations, ProjectMessageLimits::CHOICE_COUNT)?;
    for combination in &option_use.value_combinations {
        if combination.len() != option_use.option_names.len() {
            return Err(invalid(format!("a combination has {} values for {} options", combination.len(), option_use.option_names.len())));
        }
        combination.iter().try_for_each(|value| check_name("valueCombinations", value))?;
    }
    Ok(())
}

/// Checks a plan, whose files and folders share one limit.
fn check_plan(plan: &ProjectCreationPlannedNotification) -> Result<(), ProtocolError> {
    let count = plan.files.len().saturating_add(plan.folders.len());
    if count > ProjectMessageLimits::PLANNED_PATH_COUNT {
        return Err(invalid(format!("the plan names {count} files and folders, more than {}", ProjectMessageLimits::PLANNED_PATH_COUNT)));
    }
    plan.files.iter().try_for_each(|file| check_path("files", file))?;
    plan.folders.iter().try_for_each(|folder| check_path("folders", folder))
}

/// Checks the answer to a request to create a project.
fn check_creation_outcome(outcome: &CreateProjectOutcome) -> Result<(), ProtocolError> {
    match outcome {
        CreateProjectOutcome::Created { project_paths, solution_path, file_to_open, left_out_steps } => {
            check_not_empty("projectPaths", project_paths.is_empty())?;
            check_count("projectPaths", project_paths, ProjectMessageLimits::PROJECT_COUNT)?;
            project_paths.iter().try_for_each(|path| check_path("projectPaths", path))?;
            check_optional("solutionPath", solution_path.as_deref(), ProjectMessageLimits::PATH_LENGTH)?;
            check_optional("fileToOpen", file_to_open.as_deref(), ProjectMessageLimits::PATH_LENGTH)?;
            check_count("leftOutSteps", left_out_steps, ProjectMessageLimits::LEFT_OUT_STEP_COUNT)?;
            left_out_steps.iter().try_for_each(check_step)
        }
        CreateProjectOutcome::Refused { reason } => check_refusal(reason),
        CreateProjectOutcome::Cancelled => Ok(()),
        CreateProjectOutcome::Failed { message } => check_length("message", message, ProjectMessageLimits::TEXT_LENGTH),
    }
}

/// Checks a step that was left out.
fn check_step(step: &LeftOutStep) -> Result<(), ProtocolError> {
    check_optional("description", step.description.as_deref(), ProjectMessageLimits::DESCRIPTION_LENGTH)?;
    check_optional("instructions", step.instructions.as_deref(), ProjectMessageLimits::DESCRIPTION_LENGTH)
}

/// Checks why a creation was refused.
fn check_refusal(reason: &CreationRefusal) -> Result<(), ProtocolError> {
    match reason {
        CreationRefusal::NoSdk { requested_version, global_json_path } => check_missing_sdk(requested_version.as_deref(), global_json_path.as_deref()),
        CreationRefusal::SdkBroughtAlong { global_json_path } => check_path("globalJsonPath", global_json_path),
        CreationRefusal::NotOffered { name, sdk_version, global_json_path, .. } => {
            check_name("name", name)?;
            check_name("sdkVersion", sdk_version)?;
            check_optional("globalJsonPath", global_json_path.as_deref(), ProjectMessageLimits::PATH_LENGTH)
        }
        CreationRefusal::InvalidOptionValue { name } | CreationRefusal::MissingOption { name } | CreationRefusal::InvalidName { name } => {
            check_name("name", name)
        }
        CreationRefusal::InvalidFolder { path } | CreationRefusal::OutsideFolder { path } | CreationRefusal::AlreadyExists { path } => check_path("path", path),
        CreationRefusal::TooManyFiles | CreationRefusal::NoProject => Ok(()),
    }
}

/// Checks which .NET SDK is missing.
fn check_missing_sdk(requested_version: Option<&str>, global_json_path: Option<&str>) -> Result<(), ProtocolError> {
    check_optional("requestedVersion", requested_version, ProjectMessageLimits::NAME_LENGTH)?;
    check_optional("globalJsonPath", global_json_path, ProjectMessageLimits::PATH_LENGTH)
}

/// Checks what the dialog shows for an option or a choice, which is never empty.
fn check_display_name(display_name: &str) -> Result<(), ProtocolError> {
    check_not_empty("displayName", display_name.is_empty())?;
    check_name("displayName", display_name)
}

/// Checks a list of at most `limit` names.
fn check_names(field: &str, names: &[String], limit: usize) -> Result<(), ProtocolError> {
    check_count(field, names, limit)?;
    names.iter().try_for_each(|name| check_name(field, name))
}

/// Checks the length of something that names something.
fn check_name(field: &str, name: &str) -> Result<(), ProtocolError> {
    check_length(field, name, ProjectMessageLimits::NAME_LENGTH)
}

/// Checks the length of a path. What it leads to is not the matter of the protocol.
fn check_path(field: &str, path: &str) -> Result<(), ProtocolError> {
    check_length(field, path, ProjectMessageLimits::PATH_LENGTH)
}

/// Checks the length of `text` if there is one.
fn check_optional(field: &str, text: Option<&str>, limit: usize) -> Result<(), ProtocolError> {
    text.map_or(Ok(()), |text| check_length(field, text, limit))
}

/// Checks that `text` has at most `limit` characters.
fn check_length(field: &str, text: &str, limit: usize) -> Result<(), ProtocolError> {
    // No text has more characters than bytes, so most texts need no counting.
    if text.len() > limit && text.chars().count() > limit {
        return Err(invalid(format!("the field `{field}` is longer than {limit} characters")));
    }
    Ok(())
}

/// Checks that `items` has at most `limit` entries.
fn check_count<Item>(field: &str, items: &[Item], limit: usize) -> Result<(), ProtocolError> {
    if items.len() > limit {
        return Err(invalid(format!("the field `{field}` holds {} entries, more than {limit}", items.len())));
    }
    Ok(())
}

/// Checks that something that must not be empty is not.
fn check_not_empty(field: &str, is_empty: bool) -> Result<(), ProtocolError> {
    if is_empty { Err(invalid(format!("the field `{field}` is empty"))) } else { Ok(()) }
}

/// Returns the error that says `reason`.
const fn invalid(reason: String) -> ProtocolError {
    ProtocolError::InvalidMessage { reason }
}

#[cfg(test)]
#[path = "../tests/unit/project_message_check.rs"]
mod tests;
