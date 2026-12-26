using System.Diagnostics.CodeAnalysis;
using System.Runtime.CompilerServices;
using Microsoft.Build.Definition;
using Microsoft.Build.Evaluation;
using Microsoft.Build.Exceptions;
using Microsoft.Build.Execution;
using Rustide.Host.Building;
using Rustide.Host.Evaluation;

namespace Rustide.Host.Testing;

/// <summary>
/// Finds the test projects of a solution and what each of them builds. A test project is one that says so in its
/// evaluation, with the property <c>IsTestProject</c>. It uses MSBuild's types, so it must not be reached before
/// <see cref="MSBuildRegistration.TryRegisterAsync"/> has succeeded.
/// </summary>
internal static class TestTargets
{
    /// <summary>
    /// Reads the solution as a build of it does, and evaluates its test projects once for each of their target frameworks.
    /// Nothing is built or restored: a project whose packages were never restored does not say that it holds tests yet.
    /// </summary>
    /// <param name="solutionPath">The absolute path of the solution file.</param>
    /// <param name="configuration">The solution configuration, or <see langword="null"/> for the default.</param>
    /// <param name="platform">The solution platform, or <see langword="null"/> for the default.</param>
    /// <param name="cancellationToken">Stops the evaluations.</param>
    /// <param name="targets">The targets, in the order of the solution's projects, when the method returns <see langword="true"/>.</param>
    /// <param name="failure">Why the solution could not be read, when the method returns <see langword="false"/>.</param>
    /// <returns>Whether the solution could be read.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static bool TryFind(
        string solutionPath,
        string? configuration,
        string? platform,
        CancellationToken cancellationToken,
        [NotNullWhen(true)] out IReadOnlyList<TestTarget>? targets,
        [NotNullWhen(false)] out string? failure)
    {
        targets = null;
        failure = null;
        BuildPlan plan;
        try
        {
            plan = BuildPlan.Read(solutionPath, configuration, platform, cancellationToken);
        }
        catch (Exception exception) when (exception is InvalidProjectFileException or InvalidDataException or IOException or UnauthorizedAccessException)
        {
            failure = exception.Message;
            return false;
        }
        using ProjectCollection collection = new();
        List<TestTarget> found = [];
        foreach (PlannedProject project in plan.Projects.Where(project => project.IsTestProject))
        {
            cancellationToken.ThrowIfCancellationRequested();
            try
            {
                found.AddRange(TargetsOf(project, plan.GlobalPropertiesOf(project), collection));
            }
            catch (InvalidProjectFileException)
            {
                // The file changed since the plan was read. A build says what is wrong with it.
            }
        }
        targets = found;
        return true;
    }

    private static IEnumerable<TestTarget> TargetsOf(PlannedProject project, Dictionary<string, string> properties, ProjectCollection collection)
    {
        ProjectInstance outer = Load(project.Path, properties, collection);
        string ownFramework = outer.GetPropertyValue("TargetFramework").Trim();
        if (ownFramework.Length > 0)
        {
            return IsTrue(outer, "IsTestProject") ? [TargetOf(project.Path, ownFramework, outer)] : [];
        }
        return
        [
            .. outer.GetPropertyValue("TargetFrameworks")
                .Split(';', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
                .Distinct(StringComparer.OrdinalIgnoreCase)
                .Select(framework => (Framework: framework, Inner: Load(project.Path, new(properties, StringComparer.OrdinalIgnoreCase) { ["TargetFramework"] = framework }, collection)))
                // A project can hold tests for some of its target frameworks only.
                .Where(each => IsTrue(each.Inner, "IsTestProject"))
                .Select(each => TargetOf(project.Path, each.Framework, each.Inner)),
        ];
    }

    private static TestTarget TargetOf(string projectPath, string targetFramework, ProjectInstance instance)
    {
        string targetPath = instance.GetPropertyValue("TargetPath").Trim();
        bool isForDotNetFramework = string.Equals(instance.GetPropertyValue("TargetFrameworkIdentifier").Trim(), ".NETFramework", StringComparison.OrdinalIgnoreCase);
        return new TestTarget(
            projectPath, targetFramework, targetPath.Length == 0 ? "" : Path.GetFullPath(targetPath), IsTrue(instance, "IsTestingPlatformApplication"), isForDotNetFramework);
    }

    private static ProjectInstance Load(string path, Dictionary<string, string> properties, ProjectCollection collection) =>
        ProjectInstance.FromFile(path, new ProjectOptions { ProjectCollection = collection, GlobalProperties = properties });

    private static bool IsTrue(ProjectInstance instance, string property) =>
        string.Equals(instance.GetPropertyValue(property).Trim(), "true", StringComparison.OrdinalIgnoreCase);
}
