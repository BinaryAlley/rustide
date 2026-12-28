//! Where the documentation of an entry's code is (ERRORLIST-030).

use rustide_workspace::ErrorListEntry;

use crate::WebPages;

/// The beginnings of the codes of the .NET compilers, the SDK, the build and the package manager, each with where the pages of these codes are. The address of
/// a page ends with the code in small letters.
const KNOWN_CODES: [(&str, &str); 5] = [
    ("CS", "https://learn.microsoft.com/dotnet/csharp/language-reference/compiler-messages/"),
    ("FS", "https://learn.microsoft.com/dotnet/fsharp/language-reference/compiler-messages/"),
    ("NETSDK", "https://learn.microsoft.com/dotnet/core/tools/sdk-errors/"),
    ("NU", "https://learn.microsoft.com/nuget/reference/errors-and-warnings/"),
    ("MSB", "https://learn.microsoft.com/visualstudio/msbuild/errors/"),
];

/// Returns the address of the page about the code of `entry`: the one that came with it, or that of a code that is known. An address that is none of the web is
/// not used, and neither is the page of the code then: whoever chose it meant something else.
pub(crate) fn help_address(entry: &ErrorListEntry) -> Option<String> {
    let code = entry.code.as_deref()?;
    if let Some(address) = &entry.help_address {
        return WebPages::is_address(address).then(|| address.clone());
    }
    let pages = |(beginning, pages): (&str, &str)| {
        let number = code.strip_prefix(beginning)?;
        let is_number = !number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit());
        is_number.then(|| format!("{pages}{}", code.to_lowercase()))
    };
    KNOWN_CODES.into_iter().find_map(pages)
}
