namespace Rustide.Host.Evaluation;

/// <summary>
/// The configuration and platform that a project gets for a pair of the solution when nothing is known of a mapping in the solution file: those of the same
/// names (BUILDCONFIG-023). Building, evaluating and the language services all take it from here.
/// </summary>
internal static class ProjectPair
{
    /// <summary>Returns the name by which projects know the solution's platform <paramref name="solutionPlatform"/>: solutions write "Any CPU" for their <c>AnyCPU</c>.</summary>
    /// <param name="solutionPlatform">The platform, as the solution names it.</param>
    /// <returns>The platform, as a project names it.</returns>
    public static string PlatformOf(string solutionPlatform) =>
        string.Equals(solutionPlatform, "Any CPU", StringComparison.OrdinalIgnoreCase) ? "AnyCPU" : solutionPlatform;

    /// <summary>Returns the global properties with which MSBuild evaluates a project in a pair of the solution.</summary>
    /// <param name="solutionConfiguration">The solution configuration; the project keeps its own default when it is <see langword="null"/> or blank.</param>
    /// <param name="solutionPlatform">The solution platform; the project keeps its own default when it is <see langword="null"/> or blank.</param>
    /// <returns>The properties, whose names are compared ignoring case.</returns>
    public static Dictionary<string, string> PropertiesOf(string? solutionConfiguration, string? solutionPlatform)
    {
        Dictionary<string, string> properties = new(StringComparer.OrdinalIgnoreCase);
        if (!string.IsNullOrWhiteSpace(solutionConfiguration))
        {
            properties["Configuration"] = solutionConfiguration.Trim();
        }
        if (!string.IsNullOrWhiteSpace(solutionPlatform))
        {
            properties["Platform"] = PlatformOf(solutionPlatform.Trim());
        }
        return properties;
    }
}
