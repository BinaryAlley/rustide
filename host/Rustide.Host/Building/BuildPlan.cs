using System.Runtime.CompilerServices;
using System.Xml.Linq;
using Microsoft.Build.Construction;
using Microsoft.Build.Definition;
using Microsoft.Build.Evaluation;
using Microsoft.Build.Evaluation.Context;
using Microsoft.Build.Exceptions;
using Microsoft.Build.Execution;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Building;

/// <summary>
/// What a build of a solution covers: which projects, each in which configuration and platform, and which ones each of
/// them needs. It uses MSBuild's types, so it must not be reached before <see cref="MSBuildRegistration.TryRegisterAsync"/> has
/// succeeded.
/// </summary>
internal sealed class BuildPlan
{
    // The property that names a file for each project to import behind the common targets.
    private const string OwnTargetsProperty = "CustomAfterMicrosoftCommonTargets";

    private readonly Dictionary<string, string> _solutionProperties;

    private BuildPlan(
        string configuration,
        string platform,
        IReadOnlyList<PlannedProject> projects,
        IReadOnlyList<IReadOnlyCollection<int>> needs,
        IReadOnlyList<PlannedProject> projectsLeftOut,
        IReadOnlyList<string> neededUnloadedProjects,
        Dictionary<string, string> solutionProperties)
    {
        Configuration = configuration;
        Platform = platform;
        Projects = projects;
        Needs = needs;
        ProjectsLeftOut = projectsLeftOut;
        NeededUnloadedProjects = neededUnloadedProjects;
        _solutionProperties = solutionProperties;
    }

    /// <summary>The solution configuration.</summary>
    public string Configuration { get; }

    /// <summary>The solution platform.</summary>
    public string Platform { get; }

    /// <summary>The projects to build: those of the solution that take part, and those that others need.</summary>
    public IReadOnlyList<PlannedProject> Projects { get; }

    /// <summary>For each of <see cref="Projects"/>, the positions of those it needs.</summary>
    public IReadOnlyList<IReadOnlyCollection<int>> Needs { get; }

    /// <summary>The solution's projects that take no part in the configuration. Empty when only some projects were asked for.</summary>
    public IReadOnlyList<PlannedProject> ProjectsLeftOut { get; }

    /// <summary>
    /// The absolute paths of the unloaded projects that others need. They are not built, and are in no other list; the others take what earlier builds left of
    /// them (SECTX-048).
    /// </summary>
    public IReadOnlyList<string> NeededUnloadedProjects { get; }

    /// <summary>
    /// The files that projects import behind the common targets by a property that they, a file for all projects or the environment set, by the absolute path of
    /// the project. <see cref="ImportEverywhere"/> takes the place of that property, so its file has to import these.
    /// </summary>
    public IReadOnlyDictionary<string, string> OwnTargets { get; private init; } = new Dictionary<string, string>();

    /// <summary>Reads the solution and evaluates its projects, in parallel, and those they need in turn.</summary>
    /// <param name="solutionPath">The absolute path of the solution file.</param>
    /// <param name="requestedConfiguration">The solution configuration, or <see langword="null"/> for the default.</param>
    /// <param name="requestedPlatform">The solution platform, or <see langword="null"/> for the default.</param>
    /// <param name="cancellationToken">Stops starting new evaluations.</param>
    /// <param name="unloadedProjects">The absolute paths of the projects that the user has unloaded.</param>
    /// <returns>The plan. Projects that cannot be read are part of it.</returns>
    /// <exception cref="InvalidProjectFileException">Thrown when the solution file cannot be read.</exception>
    /// <exception cref="InvalidDataException">Thrown when the solution does not have the configuration or platform.</exception>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static BuildPlan Read(
        string solutionPath,
        string? requestedConfiguration,
        string? requestedPlatform,
        CancellationToken cancellationToken,
        IReadOnlyList<string>? unloadedProjects = null) =>
        Read(
            (solutionPath, requestedConfiguration, requestedPlatform),
            unloadedProjects,
            (reader, solution, pairs, pair) => reader.AddSolution(solution, pairs, pair, coversAllProjects: false),
            cancellationToken);

    /// <summary>
    /// Reads the solution as <see cref="Read(string, string?, string?, CancellationToken, IReadOnlyList{string}?)"/> does, for some of its projects. They are covered even when they
    /// take no part in the configuration, and nothing is said of the others (BUILD-015).
    /// </summary>
    /// <param name="request">The request, which names the projects.</param>
    /// <param name="projectPaths">The absolute paths of the project files.</param>
    /// <param name="cancellationToken">Stops starting new evaluations.</param>
    /// <returns>The plan. It covers what the projects need too, unless the task is to clean them.</returns>
    /// <exception cref="InvalidProjectFileException">Thrown when the solution file cannot be read.</exception>
    /// <exception cref="InvalidDataException">
    /// Thrown when the solution does not have the configuration, the platform or one of the projects, or when one is a shared project or unloaded.
    /// </exception>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static BuildPlan ReadForProjects(BuildSolutionRequest request, IReadOnlyList<string> projectPaths, CancellationToken cancellationToken) =>
        Read(
            (request.SolutionPath, request.Configuration, request.Platform),
            request.UnloadedProjectPaths,
            (reader, solution, pairs, pair) => reader.AddChosen(solution, pairs, pair, projectPaths, request.Task != BuildTask.Clean),
            cancellationToken);

    /// <summary>
    /// Reads the solution as <see cref="Read(string, string?, string?, CancellationToken, IReadOnlyList{string}?)"/> does, for restoring packages. Projects that take no part in the
    /// configuration are covered too: they are open like the others, and without their packages nothing is known about their code.
    /// </summary>
    /// <param name="solutionPath">The absolute path of the solution file.</param>
    /// <param name="requestedConfiguration">The solution configuration, or <see langword="null"/> for the default.</param>
    /// <param name="requestedPlatform">The solution platform, or <see langword="null"/> for the default.</param>
    /// <param name="cancellationToken">Stops starting new evaluations.</param>
    /// <param name="unloadedProjects">The absolute paths of the projects that the user has unloaded.</param>
    /// <returns>The plan. Projects that cannot be read are part of it.</returns>
    /// <exception cref="InvalidProjectFileException">Thrown when the solution file cannot be read.</exception>
    /// <exception cref="InvalidDataException">Thrown when the solution does not have the configuration or platform.</exception>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static BuildPlan ReadForRestoring(
        string solutionPath,
        string? requestedConfiguration,
        string? requestedPlatform,
        CancellationToken cancellationToken,
        IReadOnlyList<string>? unloadedProjects = null) =>
        Read(
            (solutionPath, requestedConfiguration, requestedPlatform),
            unloadedProjects,
            (reader, solution, pairs, pair) => reader.AddSolution(solution, pairs, pair, coversAllProjects: true),
            cancellationToken);

    private static BuildPlan Read(
        (string Path, string? Configuration, string? Platform) requested, IReadOnlyList<string>? unloadedProjects, AddFirst addFirst, CancellationToken cancellationToken)
    {
        SolutionFile solution = SolutionFile.Parse(requested.Path);
        SolutionPairs pairs = SolutionPairs.From(solution);
        (string configuration, string platform) = pairs.ChooseForBuild(requested.Configuration, requested.Platform);
        Reader reader = new(SolutionPropertiesOf(requested.Path), ProjectPath.SetOf(unloadedProjects));
        addFirst(reader, solution, pairs, (configuration, platform));
        reader.AddWhatIsNeeded(cancellationToken);
        return reader.ToPlan(solution, configuration, platform);
    }

    // Gives a reader the projects of the solution that a plan starts with.
    private delegate void AddFirst(Reader reader, SolutionFile solution, SolutionPairs pairs, (string Configuration, string Platform) solutionPair);

    /// <summary>
    /// Has every project import the MSBuild file at <paramref name="targetsPath"/> behind the common targets, which works for whatever
    /// <see cref="GlobalPropertiesOf"/> returns from then on.
    /// </summary>
    /// <param name="targetsPath">The absolute path of the file.</param>
    public void ImportEverywhere(string targetsPath) => _solutionProperties[OwnTargetsProperty] = targetsPath;

    /// <summary>Returns the global properties <paramref name="project"/> is built with, the same that a project which references it passes on.</summary>
    /// <param name="project">One of <see cref="Projects"/>.</param>
    /// <returns>The properties by name.</returns>
    public Dictionary<string, string> GlobalPropertiesOf(PlannedProject project) => WithPair(_solutionProperties, project.Configuration, project.Platform);

    /// <summary>
    /// Returns the global properties to restore packages with. As on the command line, all projects get the solution's
    /// configuration. They get a platform only when it is the same for all, since solutions name platforms differently.
    /// </summary>
    /// <returns>The properties by name.</returns>
    public Dictionary<string, string> GlobalPropertiesForRestore()
    {
        string? platform = Projects.Select(project => project.Platform).Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1 ? Projects[0].Platform : null;
        return WithPair(_solutionProperties, Configuration, platform);
    }

    private static Dictionary<string, string> WithPair(Dictionary<string, string> properties, string? configuration, string? platform)
    {
        Dictionary<string, string> result = new(properties, StringComparer.OrdinalIgnoreCase);
        if (configuration is not null)
        {
            result["Configuration"] = configuration;
        }
        if (platform is not null)
        {
            result["Platform"] = platform;
        }
        return result;
    }

    // The properties that MSBuild documents for projects of a solution.
    private static Dictionary<string, string> SolutionPropertiesOf(string solutionPath) => new(StringComparer.OrdinalIgnoreCase)
    {
        ["SolutionDir"] = Path.GetDirectoryName(solutionPath) + Path.DirectorySeparatorChar,
        ["SolutionExt"] = Path.GetExtension(solutionPath),
        ["SolutionFileName"] = Path.GetFileName(solutionPath),
        ["SolutionName"] = Path.GetFileNameWithoutExtension(solutionPath),
        ["SolutionPath"] = solutionPath,
        // A project outside the solution is built in the configuration and platform of the one that needs it.
        ["ShouldUnsetParentConfigurationAndPlatform"] = "false",
        // The compiler's tasks share a program that keeps running, which makes many projects much faster. This build has one of
        // its own, so that ending it disturbs no other build on the computer, and no other build's outlives this one.
        ["SharedCompilationId"] = $"rustide-{Guid.NewGuid():N}",
    };

    // Collects the projects of a plan, starting with those of the solution.
    private sealed class Reader(Dictionary<string, string> solutionProperties, HashSet<string> unloaded)
    {
        // The unloaded projects that others need, in the pair they have, each with the pair of the first project that needs it.
        private readonly Dictionary<string, (PlannedProject Own, PlannedProject NeededBy)> _neededUnloaded = new(ProjectPath.Comparer);

        // What the evaluated projects import behind the common targets, by the path of the project.
        private readonly Dictionary<string, string> _ownTargets = new(ProjectPath.Comparer);

        // The unloaded projects of the solution, in the pair they have.
        private readonly Dictionary<string, PlannedProject> _unloadedInSolution = new(ProjectPath.Comparer);

        private readonly List<PlannedProject> _projects = [];
        private readonly List<HashSet<int>> _needs = [];
        private readonly Dictionary<string, int> _positions = new(ProjectPath.Comparer);
        private readonly Dictionary<string, PlannedProject> _leftOut = new(ProjectPath.Comparer);

        // For a plan of some projects: what the solution file says that each project needs, besides its references.
        private readonly Dictionary<string, List<string>> _solutionNeeds = new(ProjectPath.Comparer);
        private bool _coversWholeSolution = true;
        private bool _followsNeeds = true;

        public void AddSolution(SolutionFile solution, SolutionPairs pairs, (string Configuration, string Platform) solutionPair, bool coversAllProjects)
        {
            foreach (ProjectInSolution project in ProjectsOf(solution))
            {
                (PlannedProject planned, bool isBuilt) = Plan(project, pairs, solutionPair);
                if (IsUnloaded(planned))
                {
                    continue;
                }
                if (project.ProjectType != SolutionProjectType.SharedProject && (isBuilt || coversAllProjects))
                {
                    Add(planned with { IsChosen = true });
                }
                else
                {
                    _leftOut.TryAdd(planned.Path, planned);
                }
            }
        }

        // Adds only the projects at projectPaths. The others wait among those left out until one of them turns out to be needed.
        public void AddChosen(SolutionFile solution, SolutionPairs pairs, (string Configuration, string Platform) solutionPair, IReadOnlyList<string> projectPaths, bool followsNeeds)
        {
            _coversWholeSolution = false;
            _followsNeeds = followsNeeds;
            HashSet<string> sharedProjects = new(ProjectPath.Comparer);
            HashSet<string> takingPart = new(ProjectPath.Comparer);
            foreach (ProjectInSolution project in ProjectsOf(solution))
            {
                (PlannedProject planned, bool isBuilt) = Plan(project, pairs, solutionPair);
                if (IsUnloaded(planned))
                {
                    continue;
                }
                _leftOut.TryAdd(planned.Path, planned);
                if (project.ProjectType == SolutionProjectType.SharedProject)
                {
                    sharedProjects.Add(planned.Path);
                }
                if (isBuilt)
                {
                    takingPart.Add(planned.Path);
                }
            }
            foreach ((string path, string needed) in SolutionDependenciesOf(solution).Where(dependency => takingPart.Contains(dependency.Needed)))
            {
                if (!_solutionNeeds.TryGetValue(path, out List<string>? needs))
                {
                    _solutionNeeds[path] = needs = [];
                }
                needs.Add(needed);
            }
            foreach (string path in projectPaths.Select(Path.GetFullPath).Distinct(ProjectPath.Comparer))
            {
                if (sharedProjects.Contains(path))
                {
                    throw new InvalidDataException($"{path} is a shared project. It is built only as a part of the projects that take in its files.");
                }
                if (unloaded.Contains(path))
                {
                    throw new InvalidDataException($"{path} is unloaded, so it cannot be built.");
                }
                if (!_leftOut.Remove(path, out PlannedProject? chosen))
                {
                    throw new InvalidDataException($"The solution has no project {path}.");
                }
                Add(chosen with { IsChosen = true });
            }
        }

        // Evaluates wave after wave: the projects known so far, then those that the ones before were found to need.
        public void AddWhatIsNeeded(CancellationToken cancellationToken)
        {
            using ProjectCollection collection = new();
            EvaluationContext context = EvaluationContext.Create(EvaluationContext.SharingPolicy.Shared);
            ParallelOptions options = new() { MaxDegreeOfParallelism = Environment.ProcessorCount, CancellationToken = cancellationToken };
            for (int start = 0; start < _projects.Count;)
            {
                int end = _projects.Count;
                Evaluation[] evaluations = new Evaluation[end - start];
                Parallel.For(start, end, options, position => evaluations[position - start] = Evaluate(_projects[position], collection, context));
                for (int position = start; position < end; position++)
                {
                    Evaluation evaluation = evaluations[position - start];
                    _projects[position] = _projects[position] with
                    {
                        IsReadable = evaluation.IsReadable,
                        TargetFramework = evaluation.TargetFramework,
                        IsTestProject = evaluation.IsTestProject,
                        RestoreFolder = evaluation.RestoreFolder,
                        IsPackable = evaluation.IsPackable,
                    };
                    if (evaluation.OwnTargets is { } ownTargets)
                    {
                        _ownTargets[_projects[position].Path] = ownTargets;
                    }
                    if (!_followsNeeds)
                    {
                        continue;
                    }
                    foreach (string path in evaluation.References.Concat(_solutionNeeds.GetValueOrDefault(_projects[position].Path, [])))
                    {
                        if (unloaded.Contains(path))
                        {
                            PlannedProject neededBy = _projects[position];
                            _neededUnloaded.TryAdd(path, (_unloadedInSolution.GetValueOrDefault(path, neededBy with { Path = path }), neededBy));
                            continue;
                        }
                        _needs[position].Add(PositionOf(path, _projects[position]));
                    }
                }
                start = end;
            }
        }

        public BuildPlan ToPlan(SolutionFile solution, string configuration, string platform)
        {
            AddSolutionDependencies(solution);
            Dictionary<string, string> properties = new(solutionProperties, StringComparer.OrdinalIgnoreCase);
            if (PairsOfReferences(solution) is { } pairs)
            {
                properties["CurrentSolutionConfigurationContents"] = pairs;
            }
            return new BuildPlan(configuration, platform, _projects, _needs, _coversWholeSolution ? [.. _leftOut.Values] : [], [.. _neededUnloaded.Keys], properties)
            {
                OwnTargets = _ownTargets,
            };
        }

        // Keeps an unloaded project out of every list, but remembers its pair for those that need it.
        private bool IsUnloaded(PlannedProject project)
        {
            if (!unloaded.Contains(project.Path))
            {
                return false;
            }
            _unloadedInSolution.TryAdd(project.Path, project);
            return true;
        }

        private static IEnumerable<ProjectInSolution> ProjectsOf(SolutionFile solution) =>
            solution.ProjectsInOrder.Where(project => project.ProjectType != SolutionProjectType.SolutionFolder);

        // Returns the project in its own pair, and whether it takes part in the configuration.
        private static (PlannedProject Planned, bool IsBuilt) Plan(ProjectInSolution project, SolutionPairs pairs, (string Configuration, string Platform) solutionPair)
        {
            string path = Path.GetFullPath(project.AbsolutePath);
            // Other projects take in the files of a shared project; by itself it is never built.
            if (project.ProjectType == SolutionProjectType.SharedProject)
            {
                return (new PlannedProject(path, null, null), false);
            }
            ProjectPair own = pairs.PairOf(path, solutionPair);
            return (new PlannedProject(path, own.Configuration, own.Platform), own.IsBuilt);
        }

        private int Add(PlannedProject project)
        {
            if (_positions.TryAdd(project.Path, _projects.Count))
            {
                _projects.Add(project);
                _needs.Add([]);
            }
            return _positions[project.Path];
        }

        // A needed project is built even when the solution leaves it out, in the pair the solution has for it. One outside
        // the solution is built in the pair of the first project that needs it.
        private int PositionOf(string path, PlannedProject neededBy)
        {
            if (_positions.TryGetValue(path, out int position))
            {
                return position;
            }
            PlannedProject needed = _leftOut.Remove(path, out PlannedProject? leftOut) ? leftOut : new PlannedProject(path, neededBy.Configuration, neededBy.Platform);
            return Add(needed with { IsChosen = _coversWholeSolution });
        }

        private Evaluation Evaluate(PlannedProject project, ProjectCollection collection, EvaluationContext context)
        {
            try
            {
                Dictionary<string, string> properties = WithPair(solutionProperties, project.Configuration, project.Platform);
                ProjectInstance instance = Load(properties);
                string targetFramework = instance.GetPropertyValue("TargetFramework");
                List<ProjectInstance> instances = [instance];
                if (targetFramework.Length == 0)
                {
                    // A reference may be there for one target framework only, and so may what a package says about the project.
                    instances.AddRange(instance.GetPropertyValue("TargetFrameworks")
                        .Split(';', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
                        .Select(framework => Load(new Dictionary<string, string>(properties, StringComparer.OrdinalIgnoreCase) { ["TargetFramework"] = framework })));
                }
                string[] references = [.. instances.SelectMany(each => each.GetItems("ProjectReference")).Select(item => Path.GetFullPath(item.GetMetadataValue("FullPath")))];
                // A container project can get the property from a file that MSBuild includes in all projects of a folder, and has no tests all the same.
                bool isTestProject = !Path.GetExtension(project.Path).Equals(".dcproj", StringComparison.OrdinalIgnoreCase)
                    && instances.Any(each => string.Equals(each.GetPropertyValue("IsTestProject").Trim(), "true", StringComparison.OrdinalIgnoreCase));
                string ownTargets = instance.GetPropertyValue(OwnTargetsProperty).Trim();
                string restoreFolder = instance.GetPropertyValue("MSBuildProjectExtensionsPath").Trim();
                return new Evaluation(true, targetFramework.Length == 0 ? null : targetFramework, references, isTestProject)
                {
                    RestoreFolder = restoreFolder.Length == 0 ? null : Path.GetFullPath(restoreFolder, instance.Directory),
                    // MSBuild takes a relative path from the folder of the common targets, where nobody has a file.
                    OwnTargets = Path.IsPathFullyQualified(ownTargets) ? ownTargets : null,
                    IsPackable = !string.Equals(instance.GetPropertyValue("IsPackable").Trim(), "false", StringComparison.OrdinalIgnoreCase),
                };
            }
            catch (Exception)
            {
                // The project is built all the same, and fails with MSBuild's own message.
                return new Evaluation(false, null, [], false) { IsPackable = true };
            }

            ProjectInstance Load(Dictionary<string, string> properties) => ProjectInstance.FromFile(
                project.Path, new ProjectOptions { ProjectCollection = collection, EvaluationContext = context, GlobalProperties = properties });
        }

        private void AddSolutionDependencies(SolutionFile solution)
        {
            foreach ((string path, string needed) in SolutionDependenciesOf(solution))
            {
                if (_positions.TryGetValue(path, out int position) && _positions.TryGetValue(needed, out int neededPosition))
                {
                    _needs[position].Add(neededPosition);
                }
            }
        }

        private static IEnumerable<(string Path, string Needed)> SolutionDependenciesOf(SolutionFile solution)
        {
            foreach (ProjectInSolution project in solution.ProjectsInOrder)
            {
                foreach (string identifier in project.Dependencies)
                {
                    if (solution.ProjectsByGuid.TryGetValue(identifier, out ProjectInSolution? needed))
                    {
                        yield return (Path.GetFullPath(project.AbsolutePath), Path.GetFullPath(needed.AbsolutePath));
                    }
                }
            }
        }

        // MSBuild's targets read this property to find the pair of a referenced project. Without it, a reference gets the pair
        // of the project that references it, so the property only lists projects for which that would be wrong. All projects
        // get the property, so a list of all of them would make the work grow with the square of their number.
        private string? PairsOfReferences(SolutionFile solution)
        {
            SortedSet<int> differing = [];
            for (int position = 0; position < _projects.Count; position++)
            {
                differing.UnionWith(_needs[position].Where(needed => !HasSamePair(_projects[needed], _projects[position])));
            }
            PlannedProject[] differingUnloaded = [.. _neededUnloaded.Values.Where(needed => !HasSamePair(needed.Own, needed.NeededBy)).Select(needed => needed.Own)];
            if (differing.Count == 0 && differingUnloaded.Length == 0)
            {
                return null;
            }
            Dictionary<string, string> identifiers = new(ProjectPath.Comparer);
            foreach (ProjectInSolution project in solution.ProjectsInOrder)
            {
                identifiers.TryAdd(project.AbsolutePath, project.ProjectGuid);
            }
            return new XElement(
                "SolutionConfiguration",
                differing.Select(position => _projects[position]).Concat(differingUnloaded).Select(project => new XElement(
                    "ProjectConfiguration",
                    new XAttribute("Project", identifiers.GetValueOrDefault(project.Path, "")),
                    new XAttribute("AbsolutePath", project.Path),
                    new XAttribute("BuildProjectInSolution", "True"),
                    $"{project.Configuration}|{project.Platform}"))).ToString(SaveOptions.DisableFormatting);
        }

        private static bool HasSamePair(PlannedProject first, PlannedProject second) =>
            string.Equals(first.Configuration, second.Configuration, StringComparison.OrdinalIgnoreCase)
            && string.Equals(first.Platform, second.Platform, StringComparison.OrdinalIgnoreCase);

        private readonly record struct Evaluation(bool IsReadable, string? TargetFramework, string[] References, bool IsTestProject)
        {
            public string? RestoreFolder { get; init; }

            public bool IsPackable { get; init; }

            public string? OwnTargets { get; init; }
        }
    }
}
