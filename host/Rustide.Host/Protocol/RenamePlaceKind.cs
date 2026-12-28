namespace Rustide.Host.Protocol;

/// <summary>The names of what a <see cref="RenamePlace"/> is part of.</summary>
internal static class RenamePlaceKind
{
    /// <summary>Code, or a reference in a documentation comment.</summary>
    public const string Code = "code";

    /// <summary>The words of a comment.</summary>
    public const string Comment = "comment";

    /// <summary>A string.</summary>
    public const string String = "string";
}
