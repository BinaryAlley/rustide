namespace Rustide.Host.Protocol;

/// <summary>The names of what an <see cref="UnnecessaryRange"/> is (SYNTAX-086).</summary>
internal static class UnnecessaryCodeKind
{
    /// <summary>A <c>using</c> directive that nothing in the file needs.</summary>
    public const string UnusedUsing = "unusedUsing";

    /// <summary>A cast without which the program does the same.</summary>
    public const string RedundantCast = "redundantCast";

    /// <summary>A <c>this</c> without which the name behind it means the same.</summary>
    public const string UnneededThis = "unneededThis";

    /// <summary>A statement that can never run.</summary>
    public const string UnreachableStatement = "unreachableStatement";
}
