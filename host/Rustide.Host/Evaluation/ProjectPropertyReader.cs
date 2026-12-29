using System.Runtime.CompilerServices;
using Microsoft.Build.Definition;
using Microsoft.Build.Evaluation;
using Microsoft.Build.Evaluation.Context;
using Rustide.Host.Protocol;

namespace Rustide.Host.Evaluation;

/// <summary>
/// Reads what properties of a project come to (PROJPROP-021, PROJPROP-022). It uses MSBuild's types, as <see cref="ProjectEvaluator"/> does, and must not be
/// reached before <see cref="MSBuildRegistration.TryRegisterAsync"/> has succeeded.
/// </summary>
internal static class ProjectPropertyReader
{
    private const ProjectLoadSettings LoadSettings = ProjectLoadSettings.IgnoreMissingImports | ProjectLoadSettings.IgnoreInvalidImports
        | ProjectLoadSettings.IgnoreEmptyImports | ProjectLoadSettings.FailOnUnresolvedSdk;

    /// <summary>Evaluates the project once for each pair, without looking for the files it includes by default.</summary>
    /// <param name="projectPath">The absolute path of the project file.</param>
    /// <param name="pairs">The pairs.</param>
    /// <param name="names">The names of the properties.</param>
    /// <param name="cancellationToken">Stops between two pairs.</param>
    /// <returns>The properties that have a value, for each pair, and the global usings of the first pair (PROJPROP-043).</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static (IReadOnlyList<EvaluatedConfiguration> Configurations, IReadOnlyList<EvaluatedUsing> GlobalUsings) Read(
        string projectPath,
        IReadOnlyList<ConfigurationPair> pairs,
        IReadOnlyList<string> names,
        CancellationToken cancellationToken)
    {
        EvaluationContext context = EvaluationContext.Create(EvaluationContext.SharingPolicy.Shared);
        List<EvaluatedConfiguration> configurations = [];
        IReadOnlyList<EvaluatedUsing>? globalUsings = null;
        foreach (ConfigurationPair pair in pairs)
        {
            cancellationToken.ThrowIfCancellationRequested();
            using ProjectCollection collection = new();
            try
            {
                Dictionary<string, string> globalProperties = new ProjectPair(pair.Configuration, pair.Platform, IsBuilt: true).ToProperties();
                globalProperties["EnableDefaultItems"] = "false";
                ProjectOptions options = new()
                {
                    ProjectCollection = collection, EvaluationContext = context, LoadSettings = LoadSettings, GlobalProperties = globalProperties,
                };
                Project project = Project.FromFile(projectPath, options);
                configurations.Add(new EvaluatedConfiguration(pair, [.. names.Select(name => ReadProperty(project, name)).OfType<EvaluatedProperty>()]));
                globalUsings ??= [.. project.GetItems("Using").Select(ReadUsing)];
            }
            finally
            {
                collection.UnloadAllProjects();
            }
        }
        return (configurations, globalUsings ?? []);
    }

    private static EvaluatedUsing ReadUsing(Microsoft.Build.Evaluation.ProjectItem item) => new(
        item.EvaluatedInclude,
        item.GetMetadataValue("Alias") is { Length: > 0 } alias ? alias : null,
        string.Equals(item.GetMetadataValue("Static"), "true", StringComparison.OrdinalIgnoreCase),
        item.Xml.ContainingProject.FullPath);

    private static EvaluatedProperty? ReadProperty(Project project, string name) => project.GetProperty(name) is { } property
        ? new EvaluatedProperty(name, property.EvaluatedValue, property.UnevaluatedValue, property.Xml?.ContainingProject.FullPath)
        : null;
}
