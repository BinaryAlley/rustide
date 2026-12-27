namespace Rustide.Host.Protocol;

/// <summary>The names of what a <see cref="QuickAction"/> is for (QUICKACT-023).</summary>
internal static class QuickActionKind
{
    /// <summary>It fixes an error.</summary>
    public const string Error = "error";

    /// <summary>It fixes a warning.</summary>
    public const string Warning = "warning";

    /// <summary>It follows a suggestion.</summary>
    public const string Suggestion = "suggestion";

    /// <summary>It rewrites code that is fine.</summary>
    public const string Refactoring = "refactoring";
}
