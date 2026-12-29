using System.Collections.Concurrent;
using Microsoft.Build.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Evaluation;

/// <summary>
/// Finds the files that say whether the packages of a project have to be restored (RESTORE-003). It uses MSBuild's types, so
/// <see cref="ProjectEvaluator"/> alone uses it. It may be used from several threads at once.
/// </summary>
internal sealed class RestoreInputs
{
    // Names are compared ignoring case, because NuGet accepts several spellings where the file system tells them apart.
    private static readonly EnumerationOptions AnyLetterCase = new() { MatchCasing = MatchCasing.CaseInsensitive, IgnoreInaccessible = true, AttributesToSkip = FileAttributes.None };

    // The projects of a solution share most of the folders above them, so each is looked into once.
    private readonly ConcurrentDictionary<string, string[]> _configurationFiles = new(ProjectPath.Comparer);

    /// <summary>Finds the files for <paramref name="project"/>.</summary>
    /// <param name="project">The project, already evaluated.</param>
    /// <param name="isSdkStyle">Whether it uses the .NET SDK, so that a restore writes files for it even without a package.</param>
    /// <returns>The files, or <see langword="null"/> when nothing is ever restored for the project.</returns>
    public RestoreFiles? Find(Project project, bool isSdkStyle)
    {
        string writtenFolder = project.GetPropertyValue("MSBuildProjectExtensionsPath").Trim();
        if (writtenFolder.Length == 0 || (!isSdkStyle && project.GetItems("PackageReference").Count == 0))
        {
            return null;
        }
        string folder = Path.GetFullPath(writtenFolder, project.DirectoryPath);
        string[] foldersLeftOut = [EvaluationInputs.DotNetRoot(project), folder, .. PackageFolders(project)];
        IEnumerable<string> imports = project.Imports.Select(import => import.ImportedProject.FullPath)
            .Where(path => !foldersLeftOut.Any(leftOut => EvaluationInputs.IsInside(path, leftOut)) && File.Exists(path));
        string[] inputs = [.. imports.Prepend(project.FullPath).Concat(ConfigurationFilesAbove(project.DirectoryPath)).Concat(LockFile(project)).Distinct(ProjectPath.Comparer)];
        // The frontend takes a list without files for one that is not known, and restores.
        return new RestoreFiles(folder, inputs.Length > RestoreFiles.MaximumInputCount ? [] : inputs, CentralVersionsFile(project));
    }

    // NuGet takes the versions from there only when the project imports the file and has them managed centrally.
    private static string? CentralVersionsFile(Project project)
    {
        string named = project.GetPropertyValue("DirectoryPackagesPropsPath").Trim();
        if (named.Length == 0 || !project.GetPropertyValue("ManagePackageVersionsCentrally").Trim().Equals("true", StringComparison.OrdinalIgnoreCase))
        {
            return null;
        }
        string path = Path.GetFullPath(named, project.DirectoryPath);
        return project.Imports.Any(import => ProjectPath.Comparer.Equals(import.ImportedProject.FullPath, path)) ? path : null;
    }

    // Files of packages never change. These properties are there once the project was restored; before, it imports nothing from there.
    private static IEnumerable<string> PackageFolders(Project project) =>
        $"{project.GetPropertyValue("NuGetPackageRoot")};{project.GetPropertyValue("NuGetPackageFolders")}"
            .Split(';', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
            .Where(Path.IsPathFullyQualified)
            .Select(Path.GetFullPath);

    private static IEnumerable<string> LockFile(Project project)
    {
        string chosen = project.GetPropertyValue("NuGetLockFilePath").Trim();
        string path = Path.GetFullPath(chosen.Length == 0 ? "packages.lock.json" : chosen, project.DirectoryPath);
        return File.Exists(path) ? [path] : [];
    }

    private IEnumerable<string> ConfigurationFilesAbove(string projectFolder)
    {
        for (string? folder = projectFolder; folder is not null; folder = Path.GetDirectoryName(folder))
        {
            foreach (string path in _configurationFiles.GetOrAdd(folder, ConfigurationFilesIn))
            {
                yield return path;
            }
        }
    }

    private static string[] ConfigurationFilesIn(string folder)
    {
        try
        {
            return Directory.GetFiles(folder, "nuget.config", AnyLetterCase);
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
        {
            return [];
        }
    }
}
