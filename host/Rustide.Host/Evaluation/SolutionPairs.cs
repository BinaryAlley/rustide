using System.Runtime.CompilerServices;
using Microsoft.Build.Construction;

namespace Rustide.Host.Evaluation;

/// <summary>
/// What a solution file says about the configuration and platform of each of its projects in each pair of the solution. Building, evaluating and the language
/// services all find the pair of a project here (BUILDCONFIG-024). It reads the file with MSBuild, as a build does, so <see cref="Read"/> and
/// <see cref="From"/> must not be reached before <see cref="MSBuildRegistration.TryRegister"/> has succeeded. It keeps none of MSBuild's types.
/// </summary>
internal sealed class SolutionPairs
{
    // Of a file that cannot be read nothing is known, so every project has the pair of the same names.
    private static readonly SolutionPairs Unknown = new([], [], new Dictionary<string, Dictionary<string, ProjectPair>>(ProjectPath.Comparer));

    private static readonly Lock LatestLock = new();

    // The frontend asks for each project of a solution by itself, so the file is read once for each state in which it is found, not once for each request.
    private static (FileState State, SolutionPairs Pairs)? _latest;

    private readonly string[] _configurations;
    private readonly string[] _platforms;
    private readonly Dictionary<string, Dictionary<string, ProjectPair>> _projects;

    private SolutionPairs(string[] configurations, string[] platforms, Dictionary<string, Dictionary<string, ProjectPair>> projects)
    {
        _configurations = configurations;
        _platforms = platforms;
        _projects = projects;
    }

    /// <summary>The absolute paths of the projects of the solution.</summary>
    public IReadOnlyCollection<string> ProjectPaths => _projects.Keys;

    /// <summary>
    /// Reads the solution file as it is on the disk now. When it cannot be read, or is no solution file, nothing is known of any project: this never fails.
    /// </summary>
    /// <param name="solutionPath">The absolute path of the solution file, or of a project that is open without a solution.</param>
    /// <returns>What the file says.</returns>
    public static SolutionPairs Read(string solutionPath)
    {
        lock (LatestLock)
        {
            try
            {
                FileInfo file = new(solutionPath);
                if (!file.Exists)
                {
                    return Unknown;
                }
                FileState state = new(solutionPath, file.Length, file.LastWriteTimeUtc);
                if (_latest is not { } latest || latest.State != state)
                {
                    // MSBuild does not tell a file that another program keeps to itself from a damaged one. This open file does, and keeps it readable meanwhile.
                    using FileStream readable = new(solutionPath, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
                    latest = (state, ParseOrUnknown(solutionPath));
                    _latest = latest;
                }
                return latest.Pairs;
            }
            // The file may be readable the next time without having changed, so this is not kept.
            catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or ArgumentException or NotSupportedException)
            {
                return Unknown;
            }
        }
    }

    /// <summary>Returns what <paramref name="solution"/> says about its projects.</summary>
    /// <param name="solution">The solution, as MSBuild has read it.</param>
    /// <returns>The pairs of its projects.</returns>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static SolutionPairs From(SolutionFile solution)
    {
        Dictionary<string, Dictionary<string, ProjectPair>> projects = new(ProjectPath.Comparer);
        foreach (ProjectInSolution project in solution.ProjectsInOrder.Where(project => project.ProjectType != SolutionProjectType.SolutionFolder))
        {
            Dictionary<string, ProjectPair> pairs = new(StringComparer.OrdinalIgnoreCase);
            foreach ((string solutionPair, ProjectConfigurationInSolution own) in project.ProjectConfigurations)
            {
                pairs[solutionPair] = new ProjectPair(own.ConfigurationName, own.PlatformName, own.IncludeInBuild);
            }
            projects.TryAdd(Path.GetFullPath(project.AbsolutePath), pairs);
        }
        return new SolutionPairs(
            NamesOf(solution.SolutionConfigurations.Select(pair => pair.ConfigurationName)),
            NamesOf(solution.SolutionConfigurations.Select(pair => pair.PlatformName)),
            projects);

        static string[] NamesOf(IEnumerable<string> names) => [.. names.Where(name => !string.IsNullOrEmpty(name)).Distinct(StringComparer.OrdinalIgnoreCase)];
    }

    /// <summary>
    /// Returns the pair of the solution that is meant, in the solution's own spelling. For a name that is left out it is the default (BUILDCONFIG-020):
    /// "Debug" and "Any CPU", or else the solution's first. A name that the solution does not have stays as it is.
    /// </summary>
    /// <param name="requestedConfiguration">The solution configuration, or <see langword="null"/> for the default.</param>
    /// <param name="requestedPlatform">The solution platform, or <see langword="null"/> for the default.</param>
    /// <returns>The configuration and the platform.</returns>
    public (string Configuration, string Platform) Choose(string? requestedConfiguration, string? requestedPlatform)
    {
        return (NameIn(_configurations, requestedConfiguration, "Debug"), NameIn(_platforms, requestedPlatform, "Any CPU"));

        static string NameIn(string[] known, string? requested, string usual)
        {
            string? given = string.IsNullOrWhiteSpace(requested) ? null : requested.Trim();
            return Find(known, given ?? usual) ?? given ?? known.FirstOrDefault() ?? usual;
        }
    }

    /// <summary>Returns the same as <see cref="Choose"/> for a build, which refuses a pair that the solution does not have.</summary>
    /// <param name="requestedConfiguration">The solution configuration, or <see langword="null"/> for the default.</param>
    /// <param name="requestedPlatform">The solution platform, or <see langword="null"/> for the default.</param>
    /// <returns>The configuration and the platform.</returns>
    /// <exception cref="InvalidDataException">Thrown when the solution does not have the configuration or platform.</exception>
    public (string Configuration, string Platform) ChooseForBuild(string? requestedConfiguration, string? requestedPlatform)
    {
        Check(_configurations, requestedConfiguration, "configuration");
        Check(_platforms, requestedPlatform, "platform");
        return Choose(requestedConfiguration, requestedPlatform);

        static void Check(string[] known, string? requested, string kind)
        {
            if (requested is not null && known.Length > 0 && Find(known, requested) is null)
            {
                throw new InvalidDataException($"The solution has no {kind} \"{requested}\".");
            }
        }
    }

    /// <summary>
    /// Returns the pair of a project in a pair of the solution: the one that the file gives it, also when the project is not built in it, or the one of the
    /// same names when the file says nothing about it.
    /// </summary>
    /// <param name="projectPath">The absolute path of the project, which may be outside the solution.</param>
    /// <param name="solutionPair">The pair of the solution, as <see cref="Choose"/> returns it.</param>
    /// <returns>The project's own pair.</returns>
    public ProjectPair PairOf(string projectPath, (string Configuration, string Platform) solutionPair) =>
        _projects.TryGetValue(Path.GetFullPath(projectPath), out Dictionary<string, ProjectPair>? pairs)
        && pairs.TryGetValue($"{solutionPair.Configuration}|{solutionPair.Platform}", out ProjectPair own)
            ? own
            : ProjectPair.OfSameNames(solutionPair.Configuration, solutionPair.Platform);

    private static string? Find(string[] known, string name) => known.FirstOrDefault(each => string.Equals(each, name, StringComparison.OrdinalIgnoreCase));

    // A damaged file stays damaged until it changes, so that is kept like what a sound one says. MSBuild fails on one with exceptions of many kinds.
    [MethodImpl(MethodImplOptions.NoInlining)]
    private static SolutionPairs ParseOrUnknown(string solutionPath)
    {
        try
        {
            return From(SolutionFile.Parse(solutionPath));
        }
        catch (Exception exception) when (exception is not (IOException or UnauthorizedAccessException))
        {
            return Unknown;
        }
    }

    private readonly record struct FileState(string Path, long Length, DateTime WrittenAt);
}
