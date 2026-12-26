//! Asking a language host which kinds of projects there are: [`request_kinds`] (NEWPROJ-081, NEWPROJ-082).

use std::path::Path;

use gpui::AsyncApp;
use rustide_host_protocol::{ListProjectKindsOutcome, ListProjectKindsRequest, MessageFromHost, MessageToHost, OfferedProjectKind};

use crate::{
    error::CreationProblem,
    host_sentence::{broken_off, no_sdk, sdk_brought_along, sdk_failed},
    project_creation_options::ProjectCreationOptions,
    project_host::{ProjectHost, REQUEST},
    stop_signal::StopSignal,
};

/// The kinds of projects that a .NET SDK offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListedKinds {
    /// The version of the SDK.
    pub sdk_version: String,
    /// The kinds, in the order of the host.
    pub kinds: Vec<OfferedProjectKind>,
    /// How many are missing, because they are past a limit or cannot be read.
    pub left_out_kind_count: u32,
}

/// Asks a new host for the kinds that the SDK of `folder` offers, without those that the user installed when the list `is_for_agent`. The host is ended behind
/// this, in the background.
///
/// # Errors
///
/// Returns why nobody knows the kinds, or that `stop` ended it.
pub(crate) async fn request_kinds(
    options: &ProjectCreationOptions,
    folder: &Path,
    is_for_agent: bool,
    stop: &StopSignal,
    app: &AsyncApp,
) -> Result<ListedKinds, CreationProblem> {
    let request = ListProjectKindsRequest {
        request_id: REQUEST,
        folder: folder.to_string_lossy().into_owned(),
        cache_folder: options.cache_folder.to_string_lossy().into_owned(),
        user_settings_folder: options.user_settings_folder_for(is_for_agent),
    };
    let host = ProjectHost::start(options);
    let answered = stop.or_stopped(answer_of(&host, request)).await;
    if answered.is_err() {
        host.cancel();
    }
    let executor = app.background_executor().clone();
    let ending = app.background_executor().spawn(async move {
        host.end(executor, drop).await;
    });
    ending.detach();
    match answered? {
        Ok(ListProjectKindsOutcome::Listed { sdk_version, kinds, left_out_kind_count }) => Ok(ListedKinds { sdk_version, kinds, left_out_kind_count }),
        Ok(ListProjectKindsOutcome::NoSdk { requested_version, global_json_path }) => {
            Err(CreationProblem::Failed(no_sdk(requested_version.as_deref(), global_json_path)))
        }
        Ok(ListProjectKindsOutcome::SdkBroughtAlong { global_json_path }) => Err(CreationProblem::Failed(sdk_brought_along(global_json_path))),
        Ok(ListProjectKindsOutcome::Cancelled) => {
            Err(CreationProblem::Failed(broken_off("The language host broke off listing the kinds of projects.".to_owned())))
        }
        Ok(ListProjectKindsOutcome::Failed { message }) => Err(CreationProblem::Failed(sdk_failed(&message))),
        Err(reason) => Err(CreationProblem::Failed(broken_off(reason))),
    }
}

/// Sends `request` to `host` once it is ready, and waits for its end.
///
/// # Errors
///
/// Returns why the host does not answer.
async fn answer_of(host: &ProjectHost, request: ListProjectKindsRequest) -> Result<ListProjectKindsOutcome, String> {
    host.ready().await?;
    host.send(MessageToHost::ListProjectKindsRequest(request));
    loop {
        if let MessageFromHost::ListProjectKindsResponse(response) = host.next().await?
            && response.request_id == REQUEST
        {
            return Ok(response.outcome);
        }
    }
}
