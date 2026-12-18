namespace Rustide.Host.Evaluation;

/// <summary>How the paths of projects and their files are compared.</summary>
internal static class ProjectPath
{
    /// <summary>Windows and macOS file systems ignore letter case by default; Linux file systems do not.</summary>
    public static readonly StringComparer Comparer =
        OperatingSystem.IsWindows() || OperatingSystem.IsMacOS() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal;
}
