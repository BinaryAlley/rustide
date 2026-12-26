using System.Collections.Frozen;
using System.Globalization;
using System.Runtime.CompilerServices;
using Microsoft.Build.Definition;
using Microsoft.Build.Evaluation;
using Microsoft.Build.Evaluation.Context;
using Rustide.Host.Protocol;
using MSBuildProjectItem = Microsoft.Build.Evaluation.ProjectItem;
using ProjectItem = Rustide.Host.Protocol.ProjectItem;

namespace Rustide.Host.Evaluation;

/// <summary>
/// Evaluates projects with MSBuild. Every use of MSBuild's types is in this class, in <see cref="EvaluationInputs"/> and in <see cref="RestoreInputs"/>, which must not be reached before
/// <see cref="MSBuildRegistration.TryRegister"/> has succeeded.
/// </summary>
internal static class ProjectEvaluator
{
    // The item types a project shows as files and folders, by name in any letter case, mapped to their usual spelling.
    private static readonly FrozenDictionary<string, string> ShownItemTypes = new[]
    {
        "Compile", "None", "Content", "EmbeddedResource", "Page", "Resource", "ApplicationDefinition", "AdditionalFiles", "Folder",
    }.ToFrozenDictionary(itemType => itemType, StringComparer.OrdinalIgnoreCase);

    // A project still evaluates when an import is missing or broken, as far as MSBuild allows, but not when its SDK is
    // missing: without the SDK, the project would look empty instead of broken.
    private const ProjectLoadSettings LoadSettings = ProjectLoadSettings.IgnoreMissingImports | ProjectLoadSettings.IgnoreInvalidImports
        | ProjectLoadSettings.IgnoreEmptyImports | ProjectLoadSettings.FailOnUnresolvedSdk;

    /// <summary>
    /// Evaluates the projects in parallel and reports each one as soon as it is done. Projects not started when
    /// <paramref name="cancellationToken"/> is cancelled are skipped.
    /// </summary>
    /// <param name="projectPaths">The project files to evaluate.</param>
    /// <param name="report">Called once per evaluated project, from any thread, with the path as given and the outcome.</param>
    /// <param name="configuration">The solution configuration to evaluate in, or <see langword="null"/> for the default.</param>
    /// <param name="platform">The solution platform to evaluate in, or <see langword="null"/> for the default.</param>
    /// <param name="cancellationToken">Stops starting new evaluations.</param>
    /// <returns>A task that ends when every started evaluation has been reported.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static Task EvaluateAsync(
        IReadOnlyList<string> projectPaths,
        Action<string, ProjectEvaluationOutcome> report,
        string? configuration,
        string? platform,
        CancellationToken cancellationToken)
    {
        EvaluationContext context = EvaluationContext.Create(EvaluationContext.SharingPolicy.Shared);
        Dictionary<string, string> pair = PairProperties(configuration, platform);
        EvaluationInputs inputs = new();
        RestoreInputs restoreInputs = new();
        ParallelOptions parallelOptions = new() { MaxDegreeOfParallelism = Environment.ProcessorCount, CancellationToken = cancellationToken };
        return Parallel.ForEachAsync(projectPaths, parallelOptions, (projectPath, _) =>
        {
            report(projectPath, Evaluate(projectPath, context, pair, inputs, restoreInputs));
            return ValueTask.CompletedTask;
        });
    }

    private static Dictionary<string, string> PairProperties(string? configuration, string? platform)
    {
        Dictionary<string, string> properties = new(StringComparer.OrdinalIgnoreCase);
        if (ValueOrNull(configuration ?? "") is { } chosenConfiguration)
        {
            properties["Configuration"] = chosenConfiguration;
        }
        if (ValueOrNull(platform ?? "") is { } chosenPlatform)
        {
            properties["Platform"] = chosenPlatform;
        }
        return properties;
    }

    private static Dictionary<string, string> With(Dictionary<string, string> properties, params (string Name, string Value)[] extra)
    {
        Dictionary<string, string> merged = new(properties, StringComparer.OrdinalIgnoreCase);
        foreach ((string name, string value) in extra)
        {
            merged[name] = value;
        }
        return merged;
    }

    private static ProjectEvaluationOutcome Evaluate(
        string projectPath,
        EvaluationContext context,
        Dictionary<string, string> pair,
        EvaluationInputs inputs,
        RestoreInputs restoreInputs)
    {
        using ProjectCollection collection = new();
        try
        {
            ProjectOptions options = new() { ProjectCollection = collection, EvaluationContext = context, LoadSettings = LoadSettings };
            if (pair.Count > 0)
            {
                options.GlobalProperties = new Dictionary<string, string>(pair, StringComparer.OrdinalIgnoreCase);
            }
            Project project = Project.FromFile(projectPath, options);
            IReadOnlyList<string> targetFrameworks = ReadTargetFrameworks(project);
            // A project with several target frameworks shows its files only when evaluated for one of them, as a build
            // for that framework would see it. The first one stands for all.
            if (ValueOrNull(project.GetPropertyValue("TargetFramework")) is null && targetFrameworks.Count > 0)
            {
                options.GlobalProperties = With(pair, ("TargetFramework", targetFrameworks[0]));
                project = Project.FromFile(projectPath, options);
            }
            string? languageVersion = ReadLowestLanguageVersion(project, targetFrameworks.Skip(1), options, pair);
            EvaluatedProject evaluated = Read(project, targetFrameworks, languageVersion);
            return new ProjectEvaluationOutcome.Evaluated(evaluated with { InputFiles = inputs.Find(project), Restore = restoreInputs.Find(project, evaluated.IsSdkStyle) });
        }
        catch (Exception exception)
        {
            return new ProjectEvaluationOutcome.Failed(exception.Message);
        }
        finally
        {
            collection.UnloadAllProjects();
        }
    }

    private static string[] ReadTargetFrameworks(Project project)
    {
        string[] targetFrameworks = project.GetPropertyValue("TargetFrameworks").Split(';', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        return targetFrameworks.Length == 0 && ValueOrNull(project.GetPropertyValue("TargetFramework")) is { } targetFramework ? [targetFramework] : targetFrameworks;
    }

    // A new file has to compile for every target framework, so the lowest version counts. The project is evaluated for the
    // others without the files it includes by default: only the version is of interest, and looking for files takes longest.
    private static string? ReadLowestLanguageVersion(
        Project project,
        IEnumerable<string> otherTargetFrameworks,
        ProjectOptions options,
        Dictionary<string, string> pair)
    {
        string? lowest = ValueOrNull(project.GetPropertyValue("LangVersion"));
        foreach (string targetFramework in otherTargetFrameworks)
        {
            options.GlobalProperties = With(pair, ("TargetFramework", targetFramework), ("EnableDefaultItems", "false"));
            string? version = ValueOrNull(Project.FromFile(project.FullPath, options).GetPropertyValue("LangVersion"));
            if (version is not null && (lowest is null || LanguageVersionRank(version) < LanguageVersionRank(lowest)))
            {
                lowest = version;
            }
        }
        return lowest;
    }

    // Names such as `latest` and `preview` stand for a version newer than any that a number names here.
    private static decimal LanguageVersionRank(string version) => version.ToUpperInvariant() switch
    {
        "ISO-1" => 1,
        "ISO-2" => 2,
        _ => decimal.TryParse(version, NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture, out decimal number) ? number : decimal.MaxValue,
    };

    private static EvaluatedProject Read(Project project, IReadOnlyList<string> targetFrameworks, string? languageVersion)
    {
        bool isSdkStyle = IsTrue(project.GetPropertyValue("UsingMicrosoftNETSdk"));
        // MSBuild lists the globs from the last to the first.
        List<GlobResult> globs = [.. project.GetAllGlobs().AsEnumerable().Reverse().Where(glob => ShownItemTypes.ContainsKey(glob.ItemElement.ItemType))];
        List<ProjectItem> items = ReadShownItems(project);
        if (isSdkStyle)
        {
            items.AddRange(EmptyFolders.Find(project.DirectoryPath, globs).Select(folder => new ProjectItem("Folder", folder, null, null)));
        }
        return new EvaluatedProject(
            IsWebProject: IsTrue(project.GetPropertyValue("UsingMicrosoftNETSdkWeb")),
            IsTestProject: IsTrue(project.GetPropertyValue("IsTestProject")),
            IsSdkStyle: isSdkStyle,
            PropertiesFolder: ValueOrNull(project.GetPropertyValue("AppDesignerFolder")),
            TargetFrameworks: targetFrameworks,
            RootNamespace: ValueOrNull(project.GetPropertyValue("RootNamespace")),
            LanguageVersion: languageVersion,
            Items: items,
            ItemPatterns: [.. globs.Select(glob => new ItemPattern(ShownItemTypes[glob.ItemElement.ItemType], [.. glob.IncludeGlobs], [.. glob.Excludes, .. glob.Removes]))],
            PackageReferences: [.. project.GetItems("PackageReference")
                .Where(item => !IsTrue(item.GetMetadataValue("IsImplicitlyDefined")))
                .Select(item => new PackageReference(
                    item.EvaluatedInclude,
                    ValueOrNull(item.GetMetadataValue("Version")) ?? ValueOrNull(item.GetMetadataValue("VersionOverride"))))],
            ProjectReferences: [.. project.GetItems("ProjectReference").Select(item => item.GetMetadataValue("FullPath"))],
            FrameworkReferences: [.. project.GetItems("FrameworkReference").Select(item => item.EvaluatedInclude)],
            Analyzers: [.. project.GetItems("Analyzer").Select(item => item.GetMetadataValue("FullPath"))],
            StartTarget: ReadStartTarget(project),
            Restore: null);
    }

    // A program is what the output types Exe and WinExe build. How it is started is what `dotnet run` would do, which the .NET SDK
    // gives as properties; a project without them starts the file it builds, through the .NET host when that is a library file.
    private static StartTarget? ReadStartTarget(Project project)
    {
        string outputType = project.GetPropertyValue("OutputType").Trim();
        bool isConsoleProgram = string.Equals(outputType, "Exe", StringComparison.OrdinalIgnoreCase);
        if (!isConsoleProgram && !string.Equals(outputType, "WinExe", StringComparison.OrdinalIgnoreCase))
        {
            return null;
        }
        string? targetPath = ValueOrNull(project.GetPropertyValue("TargetPath"));
        string? command = ValueOrNull(project.GetPropertyValue("RunCommand"));
        IReadOnlyList<string> arguments = CommandLineArguments.Split(project.GetPropertyValue("RunArguments"));
        if (command is null)
        {
            if (targetPath is null)
            {
                return null;
            }
            bool needsHost = targetPath.EndsWith(".dll", StringComparison.OrdinalIgnoreCase);
            command = needsHost ? "dotnet" : targetPath;
            arguments = needsHost ? [targetPath, .. arguments] : arguments;
        }
        return new StartTarget(command, arguments, ReadStartFolder(project, targetPath), isConsoleProgram);
    }

    // A web project finds its files, such as its static ones, from its own folder; any other program starts beside what was built.
    private static string ReadStartFolder(Project project, string? targetPath)
    {
        if (ValueOrNull(project.GetPropertyValue("RunWorkingDirectory")) is { } chosen)
        {
            return Path.GetFullPath(chosen, project.DirectoryPath);
        }
        string? builtFolder = targetPath is null ? null : Path.GetDirectoryName(targetPath);
        return IsTrue(project.GetPropertyValue("UsingMicrosoftNETSdkWeb")) || string.IsNullOrEmpty(builtFolder) ? project.DirectoryPath : builtFolder;
    }

    // The files and folders, in evaluation order, without hidden items, and each path only once: the first item wins.
    private static List<ProjectItem> ReadShownItems(Project project)
    {
        List<ProjectItem> items = [];
        HashSet<string> seenPaths = new(ProjectPath.Comparer);
        foreach (MSBuildProjectItem item in project.AllEvaluatedItems)
        {
            if (!ShownItemTypes.TryGetValue(item.ItemType, out string? itemType)
                || string.Equals(item.GetMetadataValue("Visible").Trim(), "false", StringComparison.OrdinalIgnoreCase))
            {
                continue;
            }
            // A folder's path ends with a separator in MSBuild; it is written without one, like a file's.
            string path = Path.TrimEndingDirectorySeparator(item.GetMetadataValue("FullPath"));
            if (seenPaths.Add(path))
            {
                items.Add(new ProjectItem(itemType, path, ValueOrNull(item.GetMetadataValue("Link")), ValueOrNull(item.GetMetadataValue("DependentUpon"))));
            }
        }
        return items;
    }

    private static bool IsTrue(string value) => string.Equals(value.Trim(), "true", StringComparison.OrdinalIgnoreCase);

    private static string? ValueOrNull(string value) => string.IsNullOrWhiteSpace(value) ? null : value.Trim();
}
