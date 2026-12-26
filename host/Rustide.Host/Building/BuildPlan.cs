using System.Runtime.CompilerServices;
using System.Xml.Linq;
using Microsoft.Build.Construction;
using Microsoft.Build.Definition;
using Microsoft.Build.Evaluation;
using Microsoft.Build.Evaluation.Context;
using Microsoft.Build.Exceptions;
using Microsoft.Build.Execution;
using Rustide.Host.Evaluation;

namespace Rustide.Host.Building;

/// <summary>
/// What a build of a solution covers: which projects, each in which configuration and platform, and which ones each of
/// them needs. It uses MSBuild's types, so it must not be reached before <see cref="MSBuildRegistration.TryRegister"/> has
/// succeeded.
/// </summary>
internal sealed class BuildPlan
{
    private readonly Dictionary<string, string> _solutionProperties;

    private BuildPlan(
        string configuration,
        string platform,
        IReadOnlyList<PlannedProject> projects,
        IReadOnlyList<IReadOnlyCollection<int>> needs,
        IReadOnlyList<PlannedProject> projectsLeftOut,
        Dictionary<string, string> solutionProperties)
    {
        Configuration = configuration;
        Platform = platform;
        Projects = projects;
        Needs = needs;
        ProjectsLeftOut = projectsLeftOut;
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

    /// <summary>The solution's projects that take no part in the configuration.</summary>
    public IReadOnlyList<PlannedProject> ProjectsLeftOut { get; }

    /// <summary>Reads the solution and evaluates its projects, in parallel, and those they need in turn.</summary>
    /// <param name="solutionPath">The absolute path of the solution file.</param>
    /// <param name="requestedConfiguration">The solution configuration, or <see langword="null"/> for the default.</param>
    /// <param name="requestedPlatform">The solution platform, or <see langword="null"/> for the default.</param>
    /// <param name="cancellationToken">Stops starting new evaluations.</param>
    /// <returns>The plan. Projects that cannot be read are part of it.</returns>
    /// <exception cref="InvalidProjectFileException">Thrown when the solution file cannot be read.</exception>
    /// <exception cref="InvalidDataException">Thrown when the solution does not have the configuration or platform.</exception>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static BuildPlan Read(string solutionPath, string? requestedConfiguration, string? requestedPlatform, CancellationToken cancellationToken) =>
        Read(solutionPath, requestedConfiguration, requestedPlatform, coversAllProjects: false, cancellationToken);

    /// <summary>
    /// Reads the solution as <see cref="Read(string, string?, string?, CancellationToken)"/> does, for restoring packages. Projects that take no part in the
    /// configuration are covered too: they are open like the others, and without their packages nothing is known about their code.
    /// </summary>
    /// <param name="solutionPath">The absolute path of the solution file.</param>
    /// <param name="requestedConfiguration">The solution configuration, or <see langword="null"/> for the default.</param>
    /// <param name="requestedPlatform">The solution platform, or <see langword="null"/> for the default.</param>
    /// <param name="cancellationToken">Stops starting new evaluations.</param>
    /// <returns>The plan. Projects that cannot be read are part of it.</returns>
    /// <exception cref="InvalidProjectFileException">Thrown when the solution file cannot be read.</exception>
    /// <exception cref="InvalidDataException">Thrown when the solution does not have the configuration or platform.</exception>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static BuildPlan ReadForRestoring(string solutionPath, string? requestedConfiguration, string? requestedPlatform, CancellationToken cancellationToken) =>
        Read(solutionPath, requestedConfiguration, requestedPlatform, coversAllProjects: true, cancellationToken);

    private static BuildPlan Read(string solutionPath, string? requestedConfiguration, string? requestedPlatform, bool coversAllProjects, CancellationToken cancellationToken)
    {
        SolutionFile solution = SolutionFile.Parse(solutionPath);
        (string configuration, string platform) = ChoosePair(solution, requestedConfiguration, requestedPlatform);
        Reader reader = new(SolutionPropertiesOf(solutionPath));
        reader.AddSolution(solution, configuration, platform, coversAllProjects);
        reader.AddWhatIsNeeded(cancellationToken);
        return reader.ToPlan(solution, configuration, platform);
    }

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

    // Names are compared ignoring case. The defaults are "Debug" and "Any CPU", or else the solution's first.
    private static (string Configuration, string Platform) ChoosePair(SolutionFile solution, string? requestedConfiguration, string? requestedPlatform)
    {
        string configuration = Choose(solution.SolutionConfigurations.Select(pair => pair.ConfigurationName), requestedConfiguration, "Debug", "configuration");
        string platform = Choose(solution.SolutionConfigurations.Select(pair => pair.PlatformName), requestedPlatform, "Any CPU", "platform");
        return (configuration, platform);

        static string Choose(IEnumerable<string> names, string? requested, string usual, string kind)
        {
            string wanted = requested ?? usual;
            string[] known = [.. names.Where(name => !string.IsNullOrEmpty(name))];
            return known.FirstOrDefault(name => string.Equals(name, wanted, StringComparison.OrdinalIgnoreCase))
                ?? (known.Length == 0 ? wanted : requested is null ? known[0] : throw new InvalidDataException($"The solution has no {kind} \"{requested}\"."));
        }
    }

    // Collects the projects of a plan, starting with those of the solution.
    private sealed class Reader(Dictionary<string, string> solutionProperties)
    {
        private readonly List<PlannedProject> _projects = [];
        private readonly List<HashSet<int>> _needs = [];
        private readonly Dictionary<string, int> _positions = new(ProjectPath.Comparer);
        private readonly Dictionary<string, PlannedProject> _leftOut = new(ProjectPath.Comparer);

        public void AddSolution(SolutionFile solution, string configuration, string platform, bool coversAllProjects)
        {
            foreach (ProjectInSolution project in solution.ProjectsInOrder.Where(project => project.ProjectType != SolutionProjectType.SolutionFolder))
            {
                string path = Path.GetFullPath(project.AbsolutePath);
                // Other projects take in the files of a shared project; by itself it is never built.
                if (project.ProjectType == SolutionProjectType.SharedProject)
                {
                    _leftOut.TryAdd(path, new PlannedProject(path, null, null));
                }
                else if (!project.ProjectConfigurations.TryGetValue($"{configuration}|{platform}", out ProjectConfigurationInSolution? own))
                {
                    // A project for which the file says nothing is built in the pair of the same names. Projects write "AnyCPU".
                    Add(new PlannedProject(path, configuration, string.Equals(platform, "Any CPU", StringComparison.OrdinalIgnoreCase) ? "AnyCPU" : platform));
                }
                else
                {
                    PlannedProject planned = new(path, own.ConfigurationName, own.PlatformName);
                    if (own.IncludeInBuild || coversAllProjects)
                    {
                        Add(planned);
                    }
                    else
                    {
                        _leftOut.TryAdd(path, planned);
                    }
                }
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
                    };
                    foreach (string path in evaluation.References)
                    {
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
            return new BuildPlan(configuration, platform, _projects, _needs, [.. _leftOut.Values], properties);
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
            return Add(_leftOut.Remove(path, out PlannedProject? leftOut) ? leftOut : new PlannedProject(path, neededBy.Configuration, neededBy.Platform));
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
                bool isTestProject = instances.Any(each => string.Equals(each.GetPropertyValue("IsTestProject").Trim(), "true", StringComparison.OrdinalIgnoreCase));
                string restoreFolder = instance.GetPropertyValue("MSBuildProjectExtensionsPath").Trim();
                return new Evaluation(true, targetFramework.Length == 0 ? null : targetFramework, references, isTestProject)
                {
                    RestoreFolder = restoreFolder.Length == 0 ? null : Path.GetFullPath(restoreFolder, instance.Directory),
                };
            }
            catch (Exception)
            {
                // The project is built all the same, and fails with MSBuild's own message.
                return new Evaluation(false, null, [], false);
            }

            ProjectInstance Load(Dictionary<string, string> properties) => ProjectInstance.FromFile(
                project.Path, new ProjectOptions { ProjectCollection = collection, EvaluationContext = context, GlobalProperties = properties });
        }

        private void AddSolutionDependencies(SolutionFile solution)
        {
            foreach (ProjectInSolution project in solution.ProjectsInOrder.Where(project => project.Dependencies.Count > 0))
            {
                if (!_positions.TryGetValue(Path.GetFullPath(project.AbsolutePath), out int position))
                {
                    continue;
                }
                foreach (string identifier in project.Dependencies)
                {
                    if (solution.ProjectsByGuid.TryGetValue(identifier, out ProjectInSolution? needed) && _positions.TryGetValue(Path.GetFullPath(needed.AbsolutePath), out int neededPosition))
                    {
                        _needs[position].Add(neededPosition);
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
            if (differing.Count == 0)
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
                differing.Select(position => _projects[position]).Select(project => new XElement(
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
        }
    }
}
