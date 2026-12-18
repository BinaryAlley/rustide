//! The messages between the frontend and the .NET language host, and how they are framed.
//!
//! Every message is one line of JSON. The frontend writes [`MessageToHost`] values to the host's standard input; the
//! host writes [`MessageFromHost`] values to its standard output, and diagnostics to its standard error. The first
//! message the host sends is a [`HostReadyNotification`], which names the [`PROTOCOL_VERSION`] it speaks.

mod cancel_request_notification;
mod classify_request;
mod classify_response;
mod completion_commit_request;
mod completion_commit_response;
mod completion_description_request;
mod completion_description_response;
mod completion_request;
mod completion_response;
mod document_change;
mod document_changed_notification;
mod document_closed_notification;
mod document_opened_notification;
mod error;
mod evaluate_projects_request;
mod evaluate_projects_response;
mod evaluated_project;
mod host_ready_notification;
mod message_codec;
mod message_from_host;
mod message_to_host;
mod open_workspace_request;
mod open_workspace_response;
mod package_reference;
mod project_evaluated_notification;
mod project_item;
mod protocol_version;
mod request_id;
mod utf16_offset;
mod workspace_closed_notification;

pub use cancel_request_notification::CancelRequestNotification;
pub use classify_request::ClassifyRequest;
pub use classify_response::{ClassifiedRange, ClassifyOutcome, ClassifyResponse};
pub use completion_commit_request::CompletionCommitRequest;
pub use completion_commit_response::{CompletionCommitOutcome, CompletionCommitResponse};
pub use completion_description_request::CompletionDescriptionRequest;
pub use completion_description_response::{CompletionDescriptionOutcome, CompletionDescriptionResponse, DescriptionPart};
pub use completion_request::{CompletionRequest, CompletionTrigger};
pub use completion_response::{CompletionEntry, CompletionEntryKind, CompletionOutcome, CompletionResponse, EntryAccessibility};
pub use document_change::DocumentChange;
pub use document_changed_notification::DocumentChangedNotification;
pub use document_closed_notification::DocumentClosedNotification;
pub use document_opened_notification::DocumentOpenedNotification;
pub use error::ProtocolError;
pub use evaluate_projects_request::EvaluateProjectsRequest;
pub use evaluate_projects_response::{EvaluateProjectsResponse, EvaluationCompletion};
pub use evaluated_project::EvaluatedProject;
pub use host_ready_notification::HostReadyNotification;
pub use message_codec::{decode_message_from_host, encode_message_line};
pub use message_from_host::MessageFromHost;
pub use message_to_host::MessageToHost;
pub use open_workspace_request::OpenWorkspaceRequest;
pub use open_workspace_response::OpenWorkspaceResponse;
pub use package_reference::PackageReference;
pub use project_evaluated_notification::{ProjectEvaluatedNotification, ProjectEvaluationOutcome};
pub use project_item::ProjectItem;
pub use protocol_version::PROTOCOL_VERSION;
pub use request_id::RequestId;
pub use utf16_offset::Utf16Offset;
pub use workspace_closed_notification::WorkspaceClosedNotification;
