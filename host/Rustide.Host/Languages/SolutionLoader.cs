using System.Collections.Immutable;
using System.Text.Json;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.MSBuild;
using Rustide.Host.Evaluation;

namespace Rustide.Host.Languages;

/// <summary>
/// Loads a solution with Roslyn, each project in the pair that the solution file gives it (BUILDCONFIG-026). Roslyn loads everything in one pair, so projects
/// with different pairs are loaded one pair after the other, each time with the projects that they need. Of those, only the ones in their own pair are kept,
/// and the references are led to them. Must not be reached before <see cref="MSBuildRegistration.TryRegister"/> has succeeded.
/// </summary>
/// <param name="solutionPath">The absolute path of the solution file.</param>
/// <param name="configuration">The solution configuration, or <see langword="null"/> for the default.</param>
/// <param name="platform">The solution platform, or <see langword="null"/> for the default.</param>
/// <param name="unloadedProjects">
/// The absolute paths of the projects that the user has unloaded. They are left out, and a project that references one gets its built file instead, or nothing
/// where there is none (SECTX-048).
/// </param>
internal sealed class SolutionLoader(string solutionPath, string? configuration, string? platform, IReadOnlyList<string>? unloadedProjects = null)
{
    private readonly HashSet<string> _unloaded = new((unloadedProjects ?? []).Select(Path.GetFullPath), ProjectPath.Comparer);

    // All projects that were loaded, also those that are not kept.
    private readonly Dictionary<ProjectId, ProjectInfo> _loaded = [];
    private readonly Dictionary<ProjectId, ProjectInfo> _kept = [];
    private readonly Dictionary<string, List<ProjectInfo>> _keptByPath = new(ProjectPath.Comparer);

    /// <summary>
    /// The files of the C# projects that the solution names and whose code is not known after the load (REFHINT-016): the file is not there or cannot be
    /// read, or nothing that the project refers to was found. Those that the user has unloaded are not among them.
    /// </summary>
    public IReadOnlyList<string> UnknownProjects { get; private set; } = [];

    /// <summary>Loads the solution.</summary>
    /// <param name="cancellationToken">Cancels the load.</param>
    /// <returns>A workspace with the solution, which the caller disposes.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public async Task<Workspace> LoadAsync(CancellationToken cancellationToken)
    {
        // Roslyn gives the services that load projects only through a workspace of its own, which takes no projects that were loaded elsewhere.
        using MSBuildWorkspace services = MSBuildWorkspace.Create(RoslynServices.ForWorkspaces);
        AdhocWorkspace workspace = new(services.Services.HostServices, WorkspaceKind.MSBuild);
        try
        {
            await LoadProjectsAsync(workspace, cancellationToken).ConfigureAwait(false);
            workspace.AddSolution(SolutionInfo.Create(SolutionId.CreateNewId(solutionPath), VersionStamp.Default, solutionPath, WithReferencesToKept()));
            return workspace;
        }
        catch
        {
            workspace.Dispose();
            throw;
        }
    }

    private async Task LoadProjectsAsync(Workspace workspace, CancellationToken cancellationToken)
    {
        SolutionPairs pairs = SolutionPairs.Read(solutionPath);
        (string Configuration, string Platform) solutionPair = pairs.Choose(configuration, platform);
        ProjectPair outside = ProjectPair.OfSameNames(solutionPair.Configuration, solutionPair.Platform);
        // Projects that are not there cannot be loaded, and a filter file must not name them.
        (ProjectPair Pair, string[] Paths)[] groups =
        [
            .. pairs.ProjectPaths.Where(path => !_unloaded.Contains(path) && File.Exists(path))
                .GroupBy(path => pairs.PairOf(path, solutionPair) with { IsBuilt = true }, PairComparer.Instance)
                .Select(group => (group.Key, group.ToArray())),
        ];
        // With unloaded projects, only a filter file keeps Roslyn from reading them too.
        bool isComplete = !pairs.ProjectPaths.Any(_unloaded.Contains);
        if (groups.Length <= 1 && isComplete)
        {
            ProjectPair pair = groups.Length == 0 ? outside : groups[0].Pair;
            Keep((await LoaderFor(pair).LoadSolutionInfoAsync(solutionPath, cancellationToken: cancellationToken).ConfigureAwait(false)).Projects, pair);
        }
        else
        {
            foreach ((ProjectPair pair, string[] paths) in groups)
            {
                Keep(await LoadPartAsync(LoaderFor(pair), paths, cancellationToken).ConfigureAwait(false), pair);
            }
        }
        UnknownProjects =
        [
            .. pairs.ProjectPaths.Where(path => !_unloaded.Contains(path) && Path.GetExtension(path).Equals(".csproj", StringComparison.OrdinalIgnoreCase)
                && (!_keptByPath.TryGetValue(path, out List<ProjectInfo>? kept) || kept.Exists(IsUnknown))),
        ];
        // A project outside the solution that only projects with another pair need has not been loaded in its own one yet.
        foreach (string path in _loaded.Values.Select(project => project.FilePath).OfType<string>().Distinct(ProjectPath.Comparer).ToArray())
        {
            if (!_keptByPath.ContainsKey(path) && !_unloaded.Contains(path))
            {
                Keep(await LoaderFor(outside).LoadProjectInfoAsync(path, cancellationToken: cancellationToken).ConfigureAwait(false), outside);
            }
        }

        MSBuildProjectLoader LoaderFor(ProjectPair pair) => new(workspace, pair.ToProperties().ToImmutableDictionary(StringComparer.OrdinalIgnoreCase)
            .SetItem("SolutionDir", Path.GetDirectoryName(solutionPath) + Path.DirectorySeparatorChar));

        void Keep(IEnumerable<ProjectInfo> projects, ProjectPair pair)
        {
            // What an earlier load has kept stays. The target frameworks of a project come together, so they are looked up before any of them is added.
            HashSet<string> known = new(_keptByPath.Keys, ProjectPath.Comparer);
            foreach (ProjectInfo project in projects)
            {
                _loaded.Add(project.Id, project);
                if (project.FilePath is not { } path || known.Contains(path) || _unloaded.Contains(path) || !pairs.PairOf(path, solutionPair).HasNamesOf(pair))
                {
                    continue;
                }
                _kept.Add(project.Id, project);
                if (!_keptByPath.TryGetValue(path, out List<ProjectInfo>? ofPath))
                {
                    _keptByPath[path] = ofPath = [];
                }
                ofPath.Add(project);
            }
        }
    }

    // Roslyn gives an empty project without an output for a project file that cannot be read, and one without references where the framework is missing.
    private static bool IsUnknown(ProjectInfo project) =>
        project.Documents.Count == 0 ? project.OutputFilePath is null : project.MetadataReferences.Count == 0 && project.ProjectReferences.Count == 0;

    // Roslyn takes some of a solution's projects only from a filter file, which names them.
    private async Task<IEnumerable<ProjectInfo>> LoadPartAsync(MSBuildProjectLoader loader, string[] projectPaths, CancellationToken cancellationToken)
    {
        DirectoryInfo folder = Directory.CreateTempSubdirectory("rustide-solution-");
        try
        {
            string filterPath = Path.Combine(folder.FullName, "part.slnf");
            string filter = JsonSerializer.Serialize(new { solution = new { path = solutionPath, projects = projectPaths } });
            await File.WriteAllTextAsync(filterPath, filter, cancellationToken).ConfigureAwait(false);
            return (await loader.LoadSolutionInfoAsync(filterPath, cancellationToken: cancellationToken).ConfigureAwait(false)).Projects;
        }
        finally
        {
            folder.Delete(recursive: true);
        }
    }

    // Two projects may need each other when each is taken in its own pair, though no pair by itself has such a circle. Roslyn cannot work with one, so the
    // reference that closes it is left out.
    private List<ProjectInfo> WithReferencesToKept()
    {
        List<ProjectInfo> projects = [];
        Dictionary<ProjectId, bool> isDone = [];
        foreach (ProjectInfo project in _kept.Values)
        {
            Visit(project);
        }
        return projects;

        void Visit(ProjectInfo project)
        {
            if (!isDone.TryAdd(project.Id, false))
            {
                return;
            }
            List<ProjectReference> references = [];
            List<MetadataReference> builtFiles = [];
            foreach (ProjectReference reference in project.ProjectReferences.Select(ToKept).Distinct())
            {
                if (_loaded.TryGetValue(reference.ProjectId, out ProjectInfo? unloaded) && unloaded.FilePath is { } path && _unloaded.Contains(path))
                {
                    if (BuiltFileOf(unloaded) is { } file)
                    {
                        builtFiles.Add(MetadataReference.CreateFromFile(file, new MetadataReferenceProperties(aliases: reference.Aliases, embedInteropTypes: reference.EmbedInteropTypes)));
                    }
                    continue;
                }
                if (_kept.TryGetValue(reference.ProjectId, out ProjectInfo? needed))
                {
                    Visit(needed);
                    if (!isDone[needed.Id])
                    {
                        continue;
                    }
                }
                references.Add(reference);
            }
            isDone[project.Id] = true;
            projects.Add(project.WithProjectReferences(references).WithMetadataReferences([.. project.MetadataReferences, .. builtFiles]));
        }
    }

    // The compiler reads the reference assembly where a project makes one.
    private static string? BuiltFileOf(ProjectInfo project) => new[] { project.OutputRefFilePath, project.OutputFilePath }.FirstOrDefault(File.Exists);

    // The target framework is part of the name of a project that has several.
    private ProjectReference ToKept(ProjectReference reference)
    {
        if (_kept.ContainsKey(reference.ProjectId)
            || !_loaded.TryGetValue(reference.ProjectId, out ProjectInfo? project)
            || project.FilePath is not { } path
            || !_keptByPath.TryGetValue(path, out List<ProjectInfo>? kept))
        {
            return reference;
        }
        ProjectInfo own = kept.Find(each => each.Name == project.Name) ?? kept[0];
        return new ProjectReference(own.Id, reference.Aliases, reference.EmbedInteropTypes);
    }

    private sealed class PairComparer : IEqualityComparer<ProjectPair>
    {
        public static readonly PairComparer Instance = new();

        public bool Equals(ProjectPair first, ProjectPair second) => first.HasNamesOf(second);

        public int GetHashCode(ProjectPair pair) =>
            HashCode.Combine(StringComparer.OrdinalIgnoreCase.GetHashCode(pair.Configuration), StringComparer.OrdinalIgnoreCase.GetHashCode(pair.Platform));
    }
}
