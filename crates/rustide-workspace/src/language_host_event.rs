//! The [`LanguageHostEvent`] type.

/// What happened to the language host behind a [`crate::LanguageHostClient`], for the shell to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LanguageHostEvent {
    /// The host started and announced the protocol version this build speaks.
    Started,
    /// The host said that its language services know more or something else than before: what is asked from now on may be answered differently.
    KnowledgeChanged,
    /// A new host is told to load the solution that the one before had, without anybody asking for it. Until [`Self::WorkspaceRepeated`] it knows each document
    /// only by itself. This comes before the answer to anything that the new host is asked.
    WorkspaceRepeating,
    /// The load of [`Self::WorkspaceRepeating`] has ended, whatever it led to.
    WorkspaceRepeated,
    /// The host does not load the solution for its language services, because an agent has changed what the projects are built from and no person has asked
    /// for it (MCPOPTIONS-065). It goes without until [`crate::LanguageHostClient::open_workspace`] is called again.
    WorkspaceWaits,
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
