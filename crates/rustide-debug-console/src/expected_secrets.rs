//! The [`ExpectedSecrets`] type.

use crate::ConsoleSecret;

/// The secrets of one window that still let somebody in. Each does so once (DEBUGRUN-146).
#[derive(Debug)]
pub(crate) struct ExpectedSecrets {
    /// What the host shows, until it has.
    pub(crate) host: Option<ConsoleSecret>,
    /// What the startup hook shows, until it has or was given up.
    pub(crate) hook: Option<ConsoleSecret>,
}

/// Who has shown a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Speaker {
    /// The console host.
    Host,
    /// The startup hook.
    Hook,
}

impl ExpectedSecrets {
    /// Uses up the secret that is the same as `shown` and returns whose it is, or returns `None` when there is none. The one of the host stays when whoever
    /// shows it is not the host's process, so that it can still come.
    pub(crate) fn take(&mut self, shown: &ConsoleSecret, can_be_host: bool) -> Option<Speaker> {
        if can_be_host && self.host.take_if(|secret| secret == shown).is_some() {
            return Some(Speaker::Host);
        }
        self.hook.take_if(|secret| secret == shown).map(|_| Speaker::Hook)
    }
}
