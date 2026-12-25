namespace Rustide.Host.Evaluation;

/// <summary>How the paths of projects and their files are compared.</summary>
internal static class ProjectPath
{
    /// <summary>Windows and macOS file systems ignore letter case by default; Linux file systems do not.</summary>
    public static readonly StringComparer Comparer =
        OperatingSystem.IsWindows() || OperatingSystem.IsMacOS() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal;

    /// <summary>The same as <see cref="Comparer"/>, for comparing parts of paths.</summary>
    public static readonly StringComparison Comparison =
        OperatingSystem.IsWindows() || OperatingSystem.IsMacOS() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal;
}
