//! The [`LanguageHostEvent`] type.

/// What happened to the language host behind a [`crate::LanguageHostClient`], for the shell to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LanguageHostEvent {
    /// The host started and announced the protocol version this build speaks.
    Started,
    /// The host said that its language services know more or something else than before: what is asked from now on may be answered differently.
    KnowledgeChanged,
    /// The host stopped, failed to start, or broke the protocol. The client starts it again when it is next needed,
    /// unless `is_given_up` says it stopped trying.
    Stopped {
        /// What went wrong.
        reason: String,
        /// Whether the client gave up starting the host, after it stopped three times in a row without answering a
        /// request.
        is_given_up: bool,
    },
}
