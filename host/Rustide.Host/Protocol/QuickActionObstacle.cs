namespace Rustide.Host.Protocol;

/// <summary>The names of why the changes of a quick action cannot be made (QUICKACT-025).</summary>
internal static class QuickActionObstacle
{
    /// <summary>It would make, remove or rename files.</summary>
    public const string Files = "files";

    /// <summary>It would change a project, its references or a file that is not C#.</summary>
    public const string Project = "project";

    /// <summary>It does something besides changing the solution.</summary>
    public const string Other = "other";

    /// <summary>It would change too much.</summary>
    public const string TooMany = "tooMany";
}
