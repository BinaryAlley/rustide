//! The messages between the frontend and the .NET language host, and how they are framed.
//!
//! Every message is one line of JSON. The frontend writes [`MessageToHost`] values to the host's standard input; the
//! host writes [`MessageFromHost`] values to its standard output, and diagnostics to its standard error. The first
//! message the host sends is a [`HostReadyNotification`], which names the [`PROTOCOL_VERSION`] it speaks.

mod cancel_request_notification;
mod error;
mod evaluate_projects_request;
mod evaluate_projects_response;
mod evaluated_project;
mod host_ready_notification;
mod message_codec;
mod message_from_host;
mod message_to_host;
mod package_reference;
mod project_evaluated_notification;
mod project_item;
mod protocol_version;
mod request_id;

pub use cancel_request_notification::CancelRequestNotification;
pub use error::ProtocolError;
pub use evaluate_projects_request::EvaluateProjectsRequest;
pub use evaluate_projects_response::{EvaluateProjectsResponse, EvaluationCompletion};
pub use evaluated_project::EvaluatedProject;
pub use host_ready_notification::HostReadyNotification;
pub use message_codec::{decode_message_from_host, encode_message_line};
pub use message_from_host::MessageFromHost;
pub use message_to_host::MessageToHost;
pub use package_reference::PackageReference;
pub use project_evaluated_notification::{ProjectEvaluatedNotification, ProjectEvaluationOutcome};
pub use project_item::ProjectItem;
pub use protocol_version::PROTOCOL_VERSION;
pub use request_id::RequestId;
