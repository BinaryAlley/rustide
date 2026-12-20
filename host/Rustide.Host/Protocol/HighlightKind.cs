namespace Rustide.Host.Protocol;

/// <summary>The names of what a name does at a <see cref="HighlightedRange"/>.</summary>
internal static class HighlightKind
{
    /// <summary>It is declared there.</summary>
    public const string Definition = "definition";

    /// <summary>It is used there.</summary>
    public const string Reference = "reference";
}
