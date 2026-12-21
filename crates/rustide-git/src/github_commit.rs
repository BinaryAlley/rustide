//! Finding the GitHub picture of a commit author through GitHub's public commit API (GITHISTORY-035).

use serde_json::Value;

use crate::{
    Remote,
    author_picture_url::{PICTURE_SIZE, normalized_email},
};

/// The start of every address of GitHub's public API, which the downloader asks for JSON at.
pub(crate) const GITHUB_API_PREFIX: &str = "https://api.github.com/";

/// The start of the addresses GitHub serves account pictures from.
const GITHUB_AVATAR_PREFIX: &str = "https://avatars.githubusercontent.com/";

/// The longest picture address that GitHub may return.
const LONGEST_AVATAR_ADDRESS: usize = 2_048;

/// The longest name a GitHub account can have.
const LONGEST_OWNER: usize = 39;

/// The longest name a GitHub repository can have.
const LONGEST_REPOSITORY: usize = 100;

/// A repository on github.com, by the account and repository name that its address holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GithubRepository {
    /// The account or organization that owns the repository.
    pub(crate) owner: String,
    /// The repository's name.
    pub(crate) repo: String,
}

/// Returns the GitHub repository of `remotes`: the remote `origin` first, when it is on github.com, and otherwise the first remote that is.
pub(crate) fn github_repository(remotes: &[Remote]) -> Option<GithubRepository> {
    let origin = remotes.iter().find(|remote| remote.name == "origin");
    let others = remotes.iter().filter(|remote| remote.name != "origin");
    origin.into_iter().chain(others).filter_map(|remote| remote.page_url.as_deref()).find_map(github_repository_from_page)
}

/// Returns the GitHub repository that `page` is, or `None` when `page` is not the address of a repository on github.com.
fn github_repository_from_page(page: &str) -> Option<GithubRepository> {
    let rest = page.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    if !host.eq_ignore_ascii_case("github.com") {
        return None;
    }
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path).trim_matches('/');
    let mut parts = path.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    if parts.next().is_some() || !is_owner(owner) || !is_repository(repo) {
        return None;
    }
    Some(GithubRepository { owner: owner.to_owned(), repo: repo.to_owned() })
}

/// Returns whether `owner` can be the account or organization of a GitHub repository.
fn is_owner(owner: &str) -> bool {
    !owner.is_empty() && owner.len() <= LONGEST_OWNER && owner.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// Returns whether `repo` can be the name of a GitHub repository.
fn is_repository(repo: &str) -> bool {
    !repo.is_empty()
        && repo.len() <= LONGEST_REPOSITORY
        && !matches!(repo, "." | "..")
        && repo.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// Returns the address of the public commit API for `sha` in `repository`, or `None` when `sha` is not a whole commit id.
pub(crate) fn github_commit_url(repository: &GithubRepository, sha: &str) -> Option<String> {
    let is_commit_id = matches!(sha.len(), 40 | 64) && sha.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_commit_id.then(|| {
        let sha = sha.to_ascii_lowercase();
        format!("{}repos/{}/{}/commits/{sha}", GITHUB_API_PREFIX, repository.owner, repository.repo)
    })
}

/// Returns up to three of `ids`: the oldest in the history read, then the newest and one in the middle. These are the commits that GitHub is asked about,
/// because the newest commits of a branch may not have been pushed yet while older ones usually have been.
pub(crate) fn candidate_commit_ids(ids: &[String]) -> Vec<String> {
    let length = ids.len();
    let mut picks: Vec<String> = Vec::with_capacity(3);
    for index in [length.saturating_sub(1), 0, length / 2] {
        if let Some(id) = ids.get(index)
            && !picks.contains(id)
        {
            picks.push(id.clone());
        }
    }
    picks
}

/// Returns the GitHub picture of the author with `email` from the commit API's answer `body`, or `None` when GitHub named no account for that e-mail
/// address or named no usable picture address.
pub(crate) fn avatar_url_from_commit(body: &[u8], email: &str) -> Option<String> {
    let normalized = normalized_email(email)?;
    let value: Value = serde_json::from_slice(body).ok()?;
    for side in ["author", "committer"] {
        let side_email = value.pointer(&format!("/commit/{side}/email")).and_then(Value::as_str).and_then(normalized_email);
        if side_email.as_deref() == Some(normalized.as_str())
            && let Some(url) = value.pointer(&format!("/{side}/avatar_url")).and_then(Value::as_str)
            && let Some(avatar) = checked_avatar_url(url)
        {
            return Some(avatar);
        }
    }
    None
}

/// Returns `url` with the side length that Rustide asks for added, or `None` when `url` is not an HTTPS picture address of GitHub.
fn checked_avatar_url(url: &str) -> Option<String> {
    if url.len() > LONGEST_AVATAR_ADDRESS || url.contains('#') {
        return None;
    }
    let remainder = url.strip_prefix(GITHUB_AVATAR_PREFIX)?;
    if remainder.is_empty() || url.chars().any(|character| character.is_whitespace() || character.is_control()) {
        return None;
    }
    let separator = if url.contains('?') { '&' } else { '?' };
    Some(format!("{url}{separator}s={PICTURE_SIZE}"))
}

#[cfg(test)]
#[path = "../tests/unit/github_commit.rs"]
mod tests;
