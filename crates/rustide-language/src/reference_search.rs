//! The [`ReferenceSearch`] type.

use std::{
    future::{Future, ready},
    pin::Pin,
};

use crate::{FoundReferences, LanguageServiceError};

/// What a [`ReferenceSearch`] tells next. It borrows the search; dropping it before it is ready loses nothing.
pub type PendingReferenceSearchStep<'search> = Pin<Box<dyn Future<Output = Result<ReferenceSearchStep, LanguageServiceError>> + Send + 'search>>;

/// A search for everything that uses a symbol, which tells what it has found while it goes on (specs/editor/find-all-references.md). Dropping it cancels the
/// search.
///
/// Whoever searches asks for one step after the other, until the end or a failure. Asking for the next one says that the one before was dealt with, and a
/// language service may hold the search back until then (FINDREF-026).
pub trait ReferenceSearch: Send {
    /// Waits for the next step: a part of what was found, or the end.
    ///
    /// The places are those in the texts of the open documents as they are when the step is ready (FINDREF-029), so it is waited for on the thread that changes
    /// the texts, and from then on whoever keeps the places maps them through later changes. After a failure, what was found until then stays right, but is
    /// not all there is (FINDREF-028). After the end and after a failure every further step fails as outdated.
    fn next(&mut self) -> PendingReferenceSearchStep<'_>;
}

/// What a [`ReferenceSearch`] tells at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReferenceSearchStep {
    /// More was found, and the search goes on.
    Found(FoundReferences),
    /// The search is over.
    Finished {
        /// The short name of the symbol, empty where there is none at the position.
        symbol: String,
        /// Whether the search stopped at its limit, so that there are more places than it told.
        has_more: bool,
    },
}

/// A [`ReferenceSearch`] that was over before it began, for a language that finds no references and for a question that cannot be asked.
#[derive(Debug)]
pub struct EndedReferenceSearch {
    /// How the search ended, until that is told.
    end: Option<Result<ReferenceSearchStep, LanguageServiceError>>,
}

impl EndedReferenceSearch {
    /// Creates a search that found no symbol.
    pub const fn without_symbol() -> Self {
        Self { end: Some(Ok(ReferenceSearchStep::Finished { symbol: String::new(), has_more: false })) }
    }

    /// Creates a search that failed with `error`.
    pub const fn failed(error: LanguageServiceError) -> Self {
        Self { end: Some(Err(error)) }
    }
}

impl ReferenceSearch for EndedReferenceSearch {
    fn next(&mut self) -> PendingReferenceSearchStep<'_> {
        Box::pin(ready(self.end.take().unwrap_or(Err(LanguageServiceError::Outdated))))
    }
}

#[cfg(test)]
#[path = "../tests/unit/reference_search.rs"]
mod tests;
