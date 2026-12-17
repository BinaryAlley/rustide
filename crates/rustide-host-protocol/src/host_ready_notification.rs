//! The [`HostReadyNotification`] type.

/// Tells the frontend that the host has started and which protocol version it speaks. It is the host's first message.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HostReadyNotification {
    /// The protocol version the host speaks.
    pub protocol_version: u32,
}

#[cfg(test)]
#[path = "../tests/unit/host_ready_notification.rs"]
mod tests;
