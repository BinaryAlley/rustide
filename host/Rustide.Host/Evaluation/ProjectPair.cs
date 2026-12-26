namespace Rustide.Host.Evaluation;

/// <summary>
/// The configuration and platform that a project has in a pair of the solution (BUILDCONFIG-023). <see cref="SolutionPairs"/> finds it for building,
/// evaluating and the language services.
/// </summary>
/// <param name="Configuration">The project's own configuration.</param>
/// <param name="Platform">The project's own platform, as the project names it, such as <c>AnyCPU</c>.</param>
/// <param name="IsBuilt">Whether a build of the solution in its pair builds the project.</param>
internal readonly record struct ProjectPair(string Configuration, string Platform, bool IsBuilt)
{
    /// <summary>Returns the pair of a project of which the solution file says nothing: the one of the same names. Solutions write "Any CPU" for their projects' <c>AnyCPU</c>.</summary>
    /// <param name="solutionConfiguration">The solution configuration.</param>
    /// <param name="solutionPlatform">The solution platform, as the solution names it.</param>
    /// <returns>The pair.</returns>
    public static ProjectPair OfSameNames(string solutionConfiguration, string solutionPlatform) =>
        new(solutionConfiguration, string.Equals(solutionPlatform, "Any CPU", StringComparison.OrdinalIgnoreCase) ? "AnyCPU" : solutionPlatform, IsBuilt: true);

    /// <summary>Returns whether <paramref name="other"/> has the same names, ignoring case, so that a project is the same in both.</summary>
    /// <param name="other">The pair to compare with.</param>
    /// <returns>Whether the names are the same.</returns>
    public bool HasNamesOf(ProjectPair other) =>
        string.Equals(Configuration, other.Configuration, StringComparison.OrdinalIgnoreCase) && string.Equals(Platform, other.Platform, StringComparison.OrdinalIgnoreCase);

    /// <summary>Returns the global properties with which MSBuild evaluates a project in this pair. The project keeps its own default for a blank name.</summary>
    /// <returns>The properties, whose names are compared ignoring case.</returns>
    public Dictionary<string, string> ToProperties()
    {
        Dictionary<string, string> properties = new(StringComparer.OrdinalIgnoreCase);
        if (!string.IsNullOrWhiteSpace(Configuration))
        {
            properties["Configuration"] = Configuration;
        }
        if (!string.IsNullOrWhiteSpace(Platform))
        {
            properties["Platform"] = Platform;
        }
        return properties;
    }
}
