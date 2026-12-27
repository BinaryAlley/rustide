namespace Rustide.Host.Protocol;

/// <summary>The names of where a fix can be applied to everything that is the same (QUICKACT-013).</summary>
internal static class FixAllScope
{
    /// <summary>In the document.</summary>
    public const string Document = "document";

    /// <summary>In the project of the document.</summary>
    public const string Project = "project";

    /// <summary>In the solution.</summary>
    public const string Solution = "solution";

    /// <summary>In the member that the place is in.</summary>
    public const string ContainingMember = "containingMember";

    /// <summary>In the type that the place is in.</summary>
    public const string ContainingType = "containingType";
}
