//! What the address of a source of packages holds: a server or a folder, and sometimes an account and a password (OPTNUGET-020).

use std::ops::Range;

/// What stands between the scheme and the server of an address.
const SCHEME_END: &str = "://";

/// The most characters of an address.
const ADDRESS_LENGTH: usize = 2_048;

/// Returns `address` without an account and a password.
pub(crate) fn shown_address(address: &str) -> String {
    match account_place(address) {
        Some(place) => format!("{}{}", address.get(..place.start).unwrap_or_default(), address.get(place.end..).unwrap_or_default()),
        None => address.to_owned(),
    }
}

/// Returns what agents may be told of `address`: only the server of one that leads to one, because the rest can be a key, and a folder as it is (NUGET-061).
pub fn told_address(address: &str) -> String {
    let shown = shown_address(address);
    match shown.split_once(SCHEME_END) {
        Some((scheme, rest)) if !scheme.eq_ignore_ascii_case("file") => {
            format!("{scheme}{SCHEME_END}{}", rest.split(['/', '\\', '?', '#']).next().unwrap_or_default())
        }
        Some(_) | None => shown,
    }
}

/// Returns whether `address` holds an account.
pub(crate) fn has_account_in(address: &str) -> bool {
    account_place(address).is_some()
}

/// Returns `address` with the account that `earlier` holds, when both lead to the same server and `address` has none.
pub(crate) fn with_account_of(earlier: &str, address: &str) -> String {
    let account = account_place(earlier).and_then(|place| earlier.get(place)).filter(|_| !has_account_in(address) && is_same_server(earlier, address));
    match account.zip(address.split_once(SCHEME_END)) {
        Some((account, (scheme, rest))) => format!("{scheme}{SCHEME_END}{account}{rest}"),
        None => address.to_owned(),
    }
}

/// Returns whether `first` and `second` lead to the same server in the same way. Two folders do not.
pub(crate) fn is_same_server(first: &str, second: &str) -> bool {
    first.contains(SCHEME_END) && told_address(first).eq_ignore_ascii_case(&told_address(second))
}

/// Returns whether `address` can be the one of a source: that of a web server, or the full path of a folder, which can begin with a variable.
pub(crate) fn is_source_address(address: &str) -> bool {
    if address.is_empty() || address.chars().count() > ADDRESS_LENGTH || address.chars().any(char::is_control) {
        return false;
    }
    if let Some((scheme, rest)) = address.split_once(SCHEME_END) {
        let is_web = ["http", "https"].iter().any(|web| scheme.eq_ignore_ascii_case(web));
        let server = shown_address(address);
        let has_server = server.split_once(SCHEME_END).is_some_and(|(_, shown)| shown.starts_with(char::is_alphanumeric) || shown.starts_with('['));
        return if is_web { has_server && !address.contains(char::is_whitespace) } else { scheme.eq_ignore_ascii_case("file") && !rest.is_empty() };
    }
    let mut characters = address.chars();
    let has_drive =
        characters.next().is_some_and(|letter| letter.is_ascii_alphabetic()) && characters.next() == Some(':') && matches!(characters.next(), Some('\\' | '/'));
    let has_variable = address.strip_prefix('%').is_some_and(|rest| rest.contains('%'));
    has_drive || has_variable || address.starts_with('/') || address.starts_with(r"\\")
}

/// Returns where the account in `address` is, with the sign behind it, if it holds one.
fn account_place(address: &str) -> Option<Range<usize>> {
    let start = address.find(SCHEME_END)?.saturating_add(SCHEME_END.len());
    let rest = address.get(start..)?;
    let server = rest.split(['/', '\\', '?', '#']).next()?;
    let length = match server.rfind('@') {
        Some(end) => end,
        // A password with a slash in it, which should have been written as a number, is hidden as well: no port has other characters than digits.
        None if server.rsplit_once(':').is_some_and(|(_, port)| port.chars().any(|digit| !digit.is_ascii_digit()) && !port.ends_with(']')) => {
            rest.rfind('@')?
        }
        None => return None,
    };
    Some(start..start.saturating_add(length).saturating_add(1))
}

#[cfg(test)]
#[path = "../tests/unit/source_address.rs"]
mod tests;
