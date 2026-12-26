//! The [`UsualKind`] type.

use rustide_host_protocol::OfferedProjectKind;

use crate::kind_listings::is_called;

/// The platforms of a kind that runs everywhere.
const EVERYWHERE: &[&str] = &["Linux", "macOS", "Windows"];

/// The platform of a kind for Windows Forms or WPF.
const WINDOWS: &[&str] = &["Windows"];

/// The picture of a kind that nothing is known about.
const OTHER_PICTURE: &str = "other";

/// The short names of the parts for Blazor that are no program of their own. They have a picture, but no sentence of ours.
const BLAZOR_PARTS: [&str; 2] = ["blazorwebworker", "blazorwasm-servicedefaults"];

/// All usual kinds.
const USUAL_KINDS: &[UsualKind] = &[
    usual(&["console"], "console", "A program that runs in a terminal and talks to its user in text."),
    usual(&["classlib"], "class-library", "Code without a program of its own, for other projects to share."),
    usual(&["razorclasslib"], "control-library", "Pages and components that several web sites can share."),
    usual(&["mstest"], "test", "Automatic tests for your code, written with MSTest."),
    usual(&["nunit"], "test", "Automatic tests for your code, written with NUnit."),
    usual(&["xunit"], "test", "Automatic tests for your code, written with xUnit."),
    usual(&["mstest-playwright"], "test", "Tests that use a web site in a real browser, written with MSTest and Playwright."),
    usual(&["nunit-playwright"], "test", "Tests that use a web site in a real browser, written with NUnit and Playwright."),
    usual(&["web"], "web-site", "A web server that answers with one line of text, to build on from nothing."),
    usual(&["webapp", "razor"], "web-site", "A web site in which each page has its own file and the code that belongs to it."),
    usual(&["mvc"], "web-site", "A web site that keeps its data, its pages and the handling of requests apart."),
    usual(&["blazor"], "web-site", "A web site with interactive pages, on the server or in the browser, without writing JavaScript."),
    usual(&["blazorwasm"], "web-site", "A web site whose code runs wholly in the browser, so any server for files can host it."),
    usual(&["webapi"], "web-api", "A server that other programs ask for data over HTTP."),
    usual(&["webapiaot"], "web-api", "A server for data over HTTP that is compiled to machine code, to start fast and stay small."),
    usual(&["grpc"], "web-api", "A server whose functions other programs call over gRPC, with messages in a compact form."),
    usual(&["worker"], "service", "A program without a window that keeps working in the background."),
    usual(&["mcpserver"], "service", "A server that gives AI agents tools to work with."),
    for_windows(&["winforms"], "desktop", "A desktop program for Windows whose windows are put together from ready controls."),
    for_windows(&["wpf"], "desktop", "A desktop program for Windows whose windows are described in XAML."),
    for_windows(&["winformslib"], "class-library", "Code for Windows Forms programs to share, such as whole windows."),
    for_windows(&["wpflib"], "class-library", "Code for WPF programs to share, such as whole windows."),
    for_windows(&["winformscontrollib"], "control-library", "Controls of your own for the windows of Windows Forms programs."),
    for_windows(&["wpfcustomcontrollib"], "control-library", "New controls for WPF programs whose look can be exchanged."),
    for_windows(&["wpfusercontrollib"], "control-library", "Controls for WPF programs, put together from those that exist."),
];

/// What Rustide knows by itself about a kind of project that the .NET SDK usually brings (NEWPROJ-070).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UsualKind {
    /// The short names, of which a kind has at least one.
    pub short_names: &'static [&'static str],
    /// The name of its picture.
    pub picture: &'static str,
    /// What it is, in a sentence.
    pub sentence: &'static str,
    /// Where its projects run.
    pub platforms: &'static [&'static str],
}

impl UsualKind {
    /// Returns what is known about `kind`, if it is a usual one.
    pub(crate) fn of(kind: &OfferedProjectKind) -> Option<&'static Self> {
        USUAL_KINDS.iter().find(|usual| usual.short_names.iter().any(|name| is_called(kind, name)))
    }
}

/// Returns the name of the picture of `kind`.
pub(crate) fn picture_of(kind: &OfferedProjectKind) -> &'static str {
    let is_blazor_part = BLAZOR_PARTS.iter().any(|name| is_called(kind, name));
    UsualKind::of(kind).map_or(if is_blazor_part { "class-library" } else { OTHER_PICTURE }, |usual| usual.picture)
}

/// Returns `language` as people write it (NEWPROJ-118).
pub(crate) const fn language_text(language: &str) -> &str {
    if language.eq_ignore_ascii_case("VB") { "Visual Basic" } else { language }
}

/// Returns the name of the mark that lies over the picture of a kind for `language`, if there is one for it.
pub(crate) fn language_mark(language: &str) -> Option<&'static str> {
    match language.to_lowercase().as_str() {
        "c#" => Some("language-csharp"),
        "f#" => Some("language-fsharp"),
        "vb" => Some("language-visual-basic"),
        _ => None,
    }
}

/// Returns a usual kind that runs everywhere.
const fn usual(short_names: &'static [&'static str], picture: &'static str, sentence: &'static str) -> UsualKind {
    UsualKind { short_names, picture, sentence, platforms: EVERYWHERE }
}

/// Returns a usual kind that runs on Windows only.
const fn for_windows(short_names: &'static [&'static str], picture: &'static str, sentence: &'static str) -> UsualKind {
    UsualKind { short_names, picture, sentence, platforms: WINDOWS }
}

#[cfg(test)]
#[path = "../tests/unit/usual_kind.rs"]
mod tests;
