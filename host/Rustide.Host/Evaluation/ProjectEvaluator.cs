using System.Collections.Frozen;
using System.Runtime.CompilerServices;
using Microsoft.Build.Definition;
using Microsoft.Build.Evaluation;
using Microsoft.Build.Evaluation.Context;
using Rustide.Host.Protocol;
using MSBuildProjectItem = Microsoft.Build.Evaluation.ProjectItem;
using ProjectItem = Rustide.Host.Protocol.ProjectItem;

namespace Rustide.Host.Evaluation;

/// <summary>
/// Evaluates projects with MSBuild. Every use of MSBuild's types is in this class, which must not be reached before
/// <see cref="MSBuildRegistration.TryRegister"/> has succeeded.
/// </summary>
internal static class ProjectEvaluator
{
    // The item types a project shows as files and folders, by name in any letter case, mapped to their usual spelling.
    private static readonly FrozenDictionary<string, string> ShownItemTypes = new[]
    {
        "Compile", "None", "Content", "EmbeddedResource", "Page", "Resource", "ApplicationDefinition", "AdditionalFiles", "Folder",
    }.ToFrozenDictionary(itemType => itemType, StringComparer.OrdinalIgnoreCase);

    // Windows and macOS file systems ignore letter case by default; Linux file systems do not.
    private static readonly StringComparer PathComparer =
        OperatingSystem.IsWindows() || OperatingSystem.IsMacOS() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal;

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
    /// <param name="cancellationToken">Stops starting new evaluations.</param>
    /// <returns>A task that ends when every started evaluation has been reported.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static Task EvaluateAsync(IReadOnlyList<string> projectPaths, Action<string, ProjectEvaluationOutcome> report, CancellationToken cancellationToken)
    {
        EvaluationContext context = EvaluationContext.Create(EvaluationContext.SharingPolicy.Shared);
        ParallelOptions parallelOptions = new() { MaxDegreeOfParallelism = Environment.ProcessorCount, CancellationToken = cancellationToken };
        return Parallel.ForEachAsync(projectPaths, parallelOptions, (projectPath, _) =>
        {
            report(projectPath, Evaluate(projectPath, context));
            return ValueTask.CompletedTask;
        });
    }

    private static ProjectEvaluationOutcome Evaluate(string projectPath, EvaluationContext context)
    {
        using ProjectCollection collection = new();
        try
        {
            ProjectOptions options = new() { ProjectCollection = collection, EvaluationContext = context, LoadSettings = LoadSettings };
            Project project = Project.FromFile(projectPath, options);
            IReadOnlyList<string> targetFrameworks = ReadTargetFrameworks(project);
            // A project with several target frameworks shows its files only when evaluated for one of them, as a build
            // for that framework would see it. The first one stands for all.
            if (ValueOrNull(project.GetPropertyValue("TargetFramework")) is null && targetFrameworks.Count > 0)
            {
                options.GlobalProperties = new Dictionary<string, string> { ["TargetFramework"] = targetFrameworks[0] };
                project = Project.FromFile(projectPath, options);
            }
            return new ProjectEvaluationOutcome.Evaluated(Read(project, targetFrameworks));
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

    private static EvaluatedProject Read(Project project, IReadOnlyList<string> targetFrameworks)
    {
        return new EvaluatedProject(
            IsWebProject: IsTrue(project.GetPropertyValue("UsingMicrosoftNETSdkWeb")),
            IsTestProject: IsTrue(project.GetPropertyValue("IsTestProject")),
            IsSdkStyle: IsTrue(project.GetPropertyValue("UsingMicrosoftNETSdk")),
            PropertiesFolder: ValueOrNull(project.GetPropertyValue("AppDesignerFolder")),
            TargetFrameworks: targetFrameworks,
            Items: ReadShownItems(project),
            PackageReferences: [.. project.GetItems("PackageReference")
                .Where(item => !IsTrue(item.GetMetadataValue("IsImplicitlyDefined")))
                .Select(item => new PackageReference(
                    item.EvaluatedInclude,
                    ValueOrNull(item.GetMetadataValue("Version")) ?? ValueOrNull(item.GetMetadataValue("VersionOverride"))))],
            ProjectReferences: [.. project.GetItems("ProjectReference").Select(item => item.GetMetadataValue("FullPath"))],
            FrameworkReferences: [.. project.GetItems("FrameworkReference").Select(item => item.EvaluatedInclude)],
            Analyzers: [.. project.GetItems("Analyzer").Select(item => item.GetMetadataValue("FullPath"))]);
    }

    // The files and folders, in evaluation order, without hidden items, and each path only once: the first item wins.
    private static List<ProjectItem> ReadShownItems(Project project)
    {
        List<ProjectItem> items = [];
        HashSet<string> seenPaths = new(PathComparer);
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
