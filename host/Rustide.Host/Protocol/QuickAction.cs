namespace Rustide.Host.Protocol;

/// <summary>Something that the language offers to change at a place (QUICKACT-023).</summary>
/// <param name="Action">Its number in the list.</param>
/// <param name="Title">What it does, in the words of Roslyn, at most <see cref="MaximumTitleLength"/> UTF-16 code units.</param>
/// <param name="Group">The number of its group, which is the same for neighbors without a line between them.</param>
/// <param name="Kind">What it is for, one of <see cref="QuickActionKind"/>.</param>
/// <param name="Diagnostic">What it fixes, or <see langword="null"/> for a refactoring.</param>
/// <param name="FixAllScopes">Where it can fix everything that is the same, each one of <see cref="FixAllScope"/>; empty when it cannot.</param>
/// <param name="Children">The actions of its submenu. An action that has some only opens the submenu.</param>
internal sealed record QuickAction(
    uint Action,
    string Title,
    uint Group,
    string Kind,
    QuickActionDiagnostic? Diagnostic,
    IReadOnlyList<string> FixAllScopes,
    IReadOnlyList<QuickAction> Children)
{
    /// <summary>The largest length of a title.</summary>
    public const int MaximumTitleLength = 1_000;
}
