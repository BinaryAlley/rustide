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

    /// <summary>Returns the projects at <paramref name="paths"/> as a set. What no file can have as its absolute path is passed over, since it is no project.</summary>
    /// <param name="paths">The absolute paths, or null for none.</param>
    /// <returns>The paths, each once.</returns>
    public static HashSet<string> SetOf(IReadOnlyList<string>? paths)
    {
        HashSet<string> projects = new(Comparer);
        foreach (string path in (paths ?? []).Where(Path.IsPathFullyQualified))
        {
            try
            {
                projects.Add(Path.GetFullPath(path));
            }
            catch (Exception exception) when (exception is ArgumentException or IOException or NotSupportedException)
            {
                // It is too long, or has a character that no path has.
            }
        }
        return projects;
    }
}
