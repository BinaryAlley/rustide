namespace Rustide.Host.Protocol;

/// <summary>The names of why nothing at a position can be renamed (RENAME-003).</summary>
internal static class RenameObstacle
{
    /// <summary>There is no name, or it means nothing that can be renamed.</summary>
    public const string NoName = "noName";

    /// <summary>The symbol comes from a library, or belongs together with one that does.</summary>
    public const string Library = "library";
}
