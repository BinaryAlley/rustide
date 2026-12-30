//! Reading and writing the messages of a started host, for everything that talks to one.

use std::io::{BufRead, Write};

use rustide_host_protocol::{MessageFromHost, MessageToHost, PROTOCOL_VERSION, decode_message_from_host, encode_message_line};

use crate::HostMessageError;

/// Reads the first message of a host from `reader`, with which it says that it is ready.
///
/// # Errors
///
/// Returns a [`HostMessageError`] when the host says something else, speaks another version of the protocol, or ends.
pub fn read_host_ready(reader: &mut dyn BufRead) -> Result<(), HostMessageError> {
    match read_host_message(reader)? {
        MessageFromHost::HostReadyNotification(ready) if ready.protocol_version == PROTOCOL_VERSION => Ok(()),
        MessageFromHost::HostReadyNotification(ready) => Err(HostMessageError::OtherVersion { version: ready.protocol_version }),
        MessageFromHost::ProjectEvaluatedNotification(_)
        | MessageFromHost::EvaluateProjectsResponse(_)
        | MessageFromHost::ProjectPropertiesResponse(_)
        | MessageFromHost::OpenWorkspaceResponse(_)
        | MessageFromHost::LanguageKnowledgeChangedNotification(_)
        | MessageFromHost::ClassifyResponse(_)
        | MessageFromHost::CompletionResponse(_)
        | MessageFromHost::CompletionDescriptionResponse(_)
        | MessageFromHost::CompletionCommitResponse(_)
        | MessageFromHost::CountReferencesResponse(_)
        | MessageFromHost::FindCallersResponse(_)
        | MessageFromHost::HighlightSymbolResponse(_)
        | MessageFromHost::DescribeSymbolResponse(_)
        | MessageFromHost::ParameterInfoResponse(_)
        | MessageFromHost::InheritanceMarginResponse(_)
        | MessageFromHost::SymbolLocationResponse(_)
        | MessageFromHost::ReferencesFoundNotification(_)
        | MessageFromHost::FindReferencesResponse(_)
        | MessageFromHost::DeclarationsFoundNotification(_)
        | MessageFromHost::ListDeclarationsResponse(_)
        | MessageFromHost::UnnecessaryCodeResponse(_)
        | MessageFromHost::DiagnosticsResponse(_)
        | MessageFromHost::QuickActionsResponse(_)
        | MessageFromHost::QuickActionChangesResponse(_)
        | MessageFromHost::RenamePlacesResponse(_)
        | MessageFromHost::RenameResponse(_)
        | MessageFromHost::ReadExpressionResponse(_)
        | MessageFromHost::FormatResponse(_)
        | MessageFromHost::OrganizeUsingsResponse(_)
        | MessageFromHost::BuildStartedNotification(_)
        | MessageFromHost::ProjectBuildStartedNotification(_)
        | MessageFromHost::BuildOutputNotification(_)
        | MessageFromHost::ProjectBuildFinishedNotification(_)
        | MessageFromHost::BuildSolutionResponse(_)
        | MessageFromHost::TestsDiscoveredNotification(_)
        | MessageFromHost::TestRunStartedNotification(_)
        | MessageFromHost::TestResultsNotification(_)
        | MessageFromHost::TestOutputNotification(_)
        | MessageFromHost::TestsCollectedNotification(_)
        | MessageFromHost::DiscoverTestsResponse(_)
        | MessageFromHost::RunTestsResponse(_)
        | MessageFromHost::ListProjectKindsResponse(_)
        | MessageFromHost::ProjectCreationPlannedNotification(_)
        | MessageFromHost::ListPackageSourcesResponse(_)
        | MessageFromHost::ListPackageFilesResponse(_)
        | MessageFromHost::SearchPackagesResponse(_)
        | MessageFromHost::ListInstalledPackagesResponse(_)
        | MessageFromHost::CheckPackagesResponse(_)
        | MessageFromHost::ListPackageVersionsResponse(_)
        | MessageFromHost::DescribePackageResponse(_)
        | MessageFromHost::ReadPackageTextResponse(_)
        | MessageFromHost::ReadPackageIconResponse(_)
        | MessageFromHost::PreparePackageChangeResponse(_)
        | MessageFromHost::DumpReadProgressNotification(_)
        | MessageFromHost::ReadDumpResponse(_)
        | MessageFromHost::CreateProjectResponse(_) => Err(HostMessageError::NotReady),
    }
}

/// Reads the next message of a host from `reader`, waiting until there is one.
///
/// # Errors
///
/// Returns a [`HostMessageError`] when the host has ended, cannot be read, or writes something that is no message.
pub fn read_host_message(reader: &mut dyn BufRead) -> Result<MessageFromHost, HostMessageError> {
    let mut line = String::new();
    match reader.read_line(&mut line) {
        Ok(0) => Err(HostMessageError::Exited),
        Ok(_) => Ok(decode_message_from_host(&line)?),
        Err(error) => Err(HostMessageError::Unreadable { reason: error.to_string() }),
    }
}

/// Writes `message` to a host through `writer`, waiting until it is written.
///
/// # Errors
///
/// Returns a [`HostMessageError`] when the host no longer reads, or when the message cannot be written as JSON.
pub fn write_host_message(writer: &mut dyn Write, message: &MessageToHost) -> Result<(), HostMessageError> {
    let line = encode_message_line(message)?;
    writer.write_all(line.as_bytes()).and_then(|()| writer.flush()).map_err(|error| HostMessageError::Unwritable { reason: error.to_string() })
}

#[cfg(test)]
#[path = "../tests/unit/host_messages.rs"]
mod tests;
