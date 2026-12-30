//! The [`Remote`] type and the web page that an address of a repository stands for (GITREMOTE-021, GITREMOTE-060).

use crate::git_message::redact_address;

/// A remote of the repository: a name and the addresses that Git fetches from and pushes to, without secrets in them (GITBASE-036, GITREMOTE-071).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    /// The remote's name, such as `origin`.
    pub name: String,
    /// The address Git fetches from, without secrets (GITBASE-036).
    pub fetch_address: String,
    /// The address Git pushes to, without secrets (GITBASE-036).
    pub push_address: String,
    /// The repository's page at the hosting service that the fetching address stands for, without query, fragment or credentials (GITREMOTE-021).
    pub page_url: Option<String>,
}

impl Remote {
    /// Creates the remote `name`, with the addresses for fetching and for pushing, from which secrets are removed (GITBASE-036).
    pub fn new(name: impl Into<String>, fetch_address: &str, push_address: Option<&str>) -> Self {
        let page_url = browser_url(fetch_address);
        let fetch_address = redact_address(fetch_address);
        let push_address = push_address.map_or_else(|| fetch_address.clone(), redact_address);
        Self { name: name.into(), fetch_address, push_address, page_url }
    }

    /// Returns the repository's page at the hosting service that its address stands for, or `None` when it is no web or SSH address of a host
    /// (GITREMOTE-021).
    pub fn web_page_url(&self) -> Option<String> {
        self.page_url.clone()
    }
}

/// Returns the page over HTTPS that `address` stands for: the same host and path without a user name and password, or `None` when it is no web or SSH
/// address of a host (GITREMOTE-021).
pub(crate) fn browser_url(address: &str) -> Option<String> {
    let text = address.trim();
    if text.is_empty() || text.chars().any(|character| character.is_control() || character.is_whitespace()) {
        return None;
    }
    if let Some((scheme, rest)) = text.split_once("://") {
        let scheme = scheme.to_ascii_lowercase();
        if !matches!(scheme.as_str(), "http" | "https" | "ssh" | "git+ssh" | "ssh+git") {
            return None;
        }
        let (authority, path) = split_authority(rest)?;
        let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
        if host.is_empty() {
            return None;
        }
        let host = if scheme == "ssh" || scheme == "git+ssh" || scheme == "ssh+git" { without_port(host) } else { host };
        if host.is_empty() {
            return None;
        }
        let path = without_query(path);
        return Some(format!("https://{host}{path}"));
    }
    // The short form of SSH, such as `git@server:path`. A drive letter such as `C:/` is a path of this computer, not a host.
    let (before_colon, path) = text.split_once(':')?;
    let host = before_colon.rsplit_once('@').map_or(before_colon, |(_, host)| host);
    if host.is_empty() || host.contains(['/', '\\']) {
        return None;
    }
    let is_drive_letter = host.len() == 1 && host.bytes().all(|byte| byte.is_ascii_alphabetic()) && path.starts_with(['/', '\\']);
    if is_drive_letter || path.starts_with("//") {
        return None;
    }
    let path = without_query(path);
    let path = if path.starts_with('/') { path.to_owned() } else { format!("/{path}") };
    Some(format!("https://{host}{path}"))
}

/// Returns the authority and the path of `rest`, which follows `scheme://`, or `None` when there is no host.
fn split_authority(rest: &str) -> Option<(&str, &str)> {
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(end) => rest.split_at(end),
        None => (rest, ""),
    };
    (!authority.is_empty()).then_some((authority, path))
}

/// Returns `host` without a port that follows a colon, which SSH addresses have.
fn without_port(host: &str) -> &str {
    if let Some(rest) = host.strip_prefix('[') {
        return rest.find(']').and_then(|end| host.get(..end.saturating_add(2))).unwrap_or(host);
    }
    match host.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()) => name,
        Some(_) | None => host,
    }
}

/// Returns `path` without a query or a fragment that follows it.
fn without_query(path: &str) -> &str {
    let end = path.find(['?', '#']).unwrap_or(path.len());
    path.get(..end).unwrap_or(path)
}

#[cfg(test)]
#[path = "../tests/unit/remote.rs"]
mod tests;
