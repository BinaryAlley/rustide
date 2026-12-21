//! The web addresses from which the pictures of commit authors are downloaded (GITHISTORY-035).

use md5::{Digest as _, Md5};

/// The side length, in pixels, of the pictures asked for. Four times the size the history shows covers 300% display scaling.
pub(crate) const PICTURE_SIZE: u32 = 64;

/// The domain of the addresses GitHub gives commits whose author keeps their e-mail address private.
const GITHUB_NOREPLY_DOMAIN: &str = "users.noreply.github.com";

/// The longest name a GitHub account can have.
const GITHUB_LOGIN_LONGEST: usize = 39;

/// Returns `email` trimmed, in lowercase ASCII letters, or `None` when it is not an address.
pub(crate) fn normalized_email(email: &str) -> Option<String> {
    let trimmed = email.trim();
    if trimmed.chars().any(|character| character.is_whitespace() || character.is_control()) {
        return None;
    }
    let (local, domain) = trimmed.split_once('@')?;
    if local.is_empty() || domain.is_empty() || local.contains('@') || domain.contains('@') {
        return None;
    }
    Some(trimmed.to_ascii_lowercase())
}

/// Where an author's picture is downloaded from, before GitHub's commit lookup is tried (GITHISTORY-035).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PictureAddress {
    /// An address that leads straight to the author's GitHub picture.
    Direct(String),
    /// The Gravatar address, which looks the picture up by the MD5 hash of the address and is used when no GitHub picture is found.
    Gravatar(String),
}

/// Returns the address of the picture of the author with `email`, or `None` when `email` is not an address (GITHISTORY-035).
///
/// GitHub noreply addresses lead straight to the author's GitHub picture, which needs no account and sends no e-mail address to any server. Other addresses
/// lead to Gravatar, which looks pictures up by the MD5 hash of the address.
pub(crate) fn author_picture_address(email: &str) -> Option<PictureAddress> {
    let normalized = normalized_email(email)?;
    let (local, domain) = normalized.split_once('@')?;
    if domain == GITHUB_NOREPLY_DOMAIN
        && let Some(url) = github_avatar_url(local)
    {
        return Some(PictureAddress::Direct(url));
    }
    Some(PictureAddress::Gravatar(gravatar_url(&normalized)))
}

/// Returns the GitHub picture of a noreply address's local part: a number and a login together, or a login alone. Returns `None` when the local part is
/// neither.
fn github_avatar_url(local: &str) -> Option<String> {
    match local.split_once('+') {
        Some((id, login)) => {
            let user_id = id.parse::<u64>().ok()?;
            is_github_login(login).then(|| format!("https://avatars.githubusercontent.com/u/{user_id}?s={PICTURE_SIZE}"))
        }
        None => is_github_login(local).then(|| format!("https://github.com/{local}.png?size={PICTURE_SIZE}")),
    }
}

/// Returns whether `login` can be a GitHub account name.
fn is_github_login(login: &str) -> bool {
    !login.is_empty() && login.len() <= GITHUB_LOGIN_LONGEST && login.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// Returns the Gravatar address of `normalized_email`, which asks for no picture unless the author has one there.
fn gravatar_url(normalized_email: &str) -> String {
    let hash = hex_digest(&Md5::digest(normalized_email.as_bytes()));
    format!("https://www.gravatar.com/avatar/{hash}?s={PICTURE_SIZE}&d=404")
}

/// Returns the bytes of `digest` in hexadecimal, in small letters.
fn hex_digest(digest: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut hash = String::with_capacity(digest.len().saturating_mul(2));
    for byte in digest {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0F);
        hash.push(char::from(DIGITS.get(high).copied().unwrap_or(b'0')));
        hash.push(char::from(DIGITS.get(low).copied().unwrap_or(b'0')));
    }
    hash
}

#[cfg(test)]
#[path = "../tests/unit/author_picture_url.rs"]
mod tests;
