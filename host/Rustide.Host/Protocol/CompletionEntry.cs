namespace Rustide.Host.Protocol;

/// <summary>One suggestion of a completion list.</summary>
/// <param name="Id">Identifies the entry for describing or committing it; unique among every list of the document.</param>
/// <param name="DisplayText">The name shown.</param>
/// <param name="DisplaySuffix">Shown right after the name, such as <c>&lt;&gt;</c> after a generic type's name; empty for most entries.</param>
/// <param name="SecondaryText">Shown at the right end of the row, such as a namespace or a snippet's title; empty for most entries.</param>
/// <param name="FilterText">The text the typed word is matched against.</param>
/// <param name="SortText">The text that orders the entry among equally good matches.</param>
/// <param name="Kind">What the entry is: one of the names in <see cref="CompletionEntryKinds"/>.</param>
/// <param name="Accessibility">Who may use it: <c>public</c>, <c>protected</c>, <c>internal</c> or <c>private</c>.</param>
/// <param name="IsFromUnimportedNamespace">Whether it comes from a namespace the document does not import.</param>
/// <param name="IsPreselected">Whether the position expects it, such as the type after <c>new</c>.</param>
/// <param name="InsertionText">The text that replaces the word on commit, or <see langword="null"/> when committing needs a <see cref="CompletionCommitRequest"/>.</param>
internal sealed record CompletionEntry(
    uint Id,
    string DisplayText,
    string DisplaySuffix,
    string SecondaryText,
    string FilterText,
    string SortText,
    string Kind,
    string Accessibility,
    bool IsFromUnimportedNamespace,
    bool IsPreselected,
    string? InsertionText);

/// <summary>The names of the kinds of <see cref="CompletionEntry"/>, as the protocol writes them.</summary>
internal static class CompletionEntryKinds
{
    /// <summary>Every kind name, in the order of the filter bar's buttons, then <c>enumMember</c> and <c>other</c>.</summary>
    public static readonly IReadOnlyList<string> All =
    [
        "namespace", "class", "structure", "interface", "enum", "delegate", "constant", "field", "event", "property", "method",
        "extensionMethod", "localOrParameter", "keyword", "snippet", "enumMember", "other",
    ];
}
