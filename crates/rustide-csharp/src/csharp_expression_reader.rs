//! The [`CSharpExpressionReader`] type.

use std::path::Path;

use rustide_host_protocol::{MessageFromHost, MessageToHost, ReadExpressionRequest};
use rustide_user_interface::{ExpressionReader, ExpressionToRead, PendingExpressionReading, PlainSyntax};
use rustide_workspace::LanguageHostClient;

use crate::{
    csharp_language::is_csharp_file,
    csharp_language_service::answer,
    csharp_plain_expression::{assigned_target, looks_settable, plain_syntax},
};

/// Has the language host read what a user typed for the debugger in a C# program (specs/debugger/reading-expressions.md).
#[derive(Debug, Clone)]
pub(crate) struct CSharpExpressionReader {
    /// The language host.
    host: LanguageHostClient,
}

impl CSharpExpressionReader {
    /// Creates a reader that asks `host`.
    pub(crate) const fn new(host: LanguageHostClient) -> Self {
        Self { host }
    }
}

impl ExpressionReader for CSharpExpressionReader {
    fn can_read(&self, path: &Path) -> bool {
        is_csharp_file(path)
    }

    fn document_version(&self, path: &Path) -> Option<u64> {
        self.host.document_version(path)
    }

    fn read(&self, asked: ExpressionToRead) -> PendingExpressionReading {
        let ExpressionToRead { path, version, line, column, expression, value } = asked;
        let path = path.to_string_lossy().into_owned();
        let pending = self
            .host
            .request(|request_id| MessageToHost::ReadExpressionRequest(ReadExpressionRequest { request_id, path, version, line, column, expression, value }));
        answer(pending, |message| if let MessageFromHost::ReadExpressionResponse(response) = message { Some(Ok(response.outcome)) } else { None })
    }

    fn plain_syntax(&self, expression: &str) -> PlainSyntax {
        plain_syntax(expression)
    }

    fn looks_settable(&self, expression: &str) -> bool {
        looks_settable(expression)
    }

    fn assigned_target(&self, expression: &str) -> Option<String> {
        assigned_target(expression)
    }
}

#[cfg(test)]
#[path = "../tests/unit/csharp_expression_reader.rs"]
mod tests;
