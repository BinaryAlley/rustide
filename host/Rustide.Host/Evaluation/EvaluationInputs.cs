using System.Collections.Concurrent;
using System.Text.RegularExpressions;
using Microsoft.Build.Construction;
using Microsoft.Build.Evaluation;

namespace Rustide.Host.Evaluation;

/// <summary>
/// Finds the files that decide what evaluating a project gives and does, so that the frontend knows when a changed file makes another evaluation run
/// something else (MCPOPTIONS-061). It uses MSBuild's types, so <see cref="ProjectEvaluator"/> alone uses it. It may be used from several threads at once.
/// </summary>
internal sealed partial class EvaluationInputs
{
    // The files of one evaluation of many projects are mostly the same, so what stands in each is looked up once.
    private readonly ConcurrentDictionary<string, FileReferences> _references = new(ProjectPath.Comparer);

    // Where the folders really lie, by the path they were found under.
    private readonly ConcurrentDictionary<string, string> _realFolders = new(ProjectPath.Comparer);

    /// <summary>
    /// Finds the files that the evaluation of <paramref name="project"/> read, or would have read if they had been there: the project file, what it and
    /// its imports import, and what their conditions look for. A file that is reached through a link is there under its own path as well. The files of the
    /// .NET SDK are left out.
    /// </summary>
    /// <param name="project">The project, already evaluated.</param>
    /// <returns>The absolute paths, or <see langword="null"/> when a file is read in a way that does not say which files that are.</returns>
    public IReadOnlyList<string>? Find(Project project)
    {
        string sdkRoot = DotNetRoot(project);
        HashSet<string> paths = new(ProjectPath.Comparer);
        foreach (ProjectRootElement file in project.Imports.Select(import => import.ImportedProject).Prepend(project.Xml).Where(file => !IsInside(file.FullPath, sdkRoot)))
        {
            paths.Add(file.FullPath);
            FileReferences references = _references.GetOrAdd(file.FullPath, _ => ReadReferences(file));
            if (references.IsUnclear)
            {
                return null;
            }
            foreach (string reference in references.Paths)
            {
                foreach (string part in project.ExpandString(reference).Split(';', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
                {
                    if (part.AsSpan().ContainsAny('*', '?') || PathIn(file.DirectoryPath, part) is not { } path)
                    {
                        return null;
                    }
                    if (!IsInside(path, sdkRoot))
                    {
                        paths.Add(path);
                    }
                }
            }
        }
        return [.. paths.Concat(paths.Select(RealPath)).Distinct(ProjectPath.Comparer)];
    }

    /// <summary>Returns the folder of the .NET SDK that <paramref name="project"/> was evaluated with.</summary>
    /// <param name="project">The project, already evaluated.</param>
    /// <returns>The folder, or an empty text when it is not known; then every file counts as the project's own.</returns>
    public static string DotNetRoot(Project project)
    {
        // The tools are in <root>/sdk/<version>.
        string toolsFolder = Path.TrimEndingDirectorySeparator(project.GetPropertyValue("MSBuildToolsPath"));
        return Path.GetDirectoryName(Path.GetDirectoryName(toolsFolder)) ?? "";
    }

    /// <summary>Returns whether <paramref name="path"/> is somewhere in <paramref name="folder"/>.</summary>
    /// <param name="path">An absolute path.</param>
    /// <param name="folder">An absolute path, or an empty text for a folder that is not known, which holds nothing.</param>
    /// <returns>Whether it is, by the names alone.</returns>
    public static bool IsInside(string path, string folder) =>
        folder.Length > 0 && path.StartsWith(Path.TrimEndingDirectorySeparator(folder) + Path.DirectorySeparatorChar, ProjectPath.Comparison);

    // Follows the links in the path. What is not there, or cannot be looked at, keeps its name.
    private string RealPath(string path)
    {
        if (Path.GetDirectoryName(path) is not { } folder)
        {
            return path;
        }
        string place = Path.Combine(_realFolders.GetOrAdd(folder, RealPath), Path.GetFileName(path));
        try
        {
            FileSystemInfo entry = Directory.Exists(place) ? new DirectoryInfo(place) : new FileInfo(place);
            return entry.ResolveLinkTarget(returnFinalTarget: true)?.FullName ?? place;
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
        {
            return place;
        }
    }

    private static string? PathIn(string folder, string path)
    {
        try
        {
            return Path.GetFullPath(path.Replace('\\', Path.DirectorySeparatorChar), folder);
        }
        catch (ArgumentException)
        {
            return null;
        }
    }

    private static FileReferences ReadReferences(ProjectRootElement file)
    {
        string text = file.RawXml;
        if (ReadsFiles().IsMatch(text))
        {
            return new FileReferences(true, []);
        }
        IEnumerable<string> imports = file.Imports.Where(import => string.IsNullOrEmpty(import.Sdk)).Select(import => import.Project);
        // An element that cannot have a condition, such as Otherwise, gives null for it, whatever its type says.
        IEnumerable<string> lookedFor = file.AllChildren.Select(element => element.Condition ?? "")
            .SelectMany(condition => LooksForFile().Matches(condition))
            .Select(match => match.Groups["path"].Value);
        return new FileReferences(false, [.. imports.Concat(lookedFor).Distinct(StringComparer.Ordinal)]);
    }

    // A property function that reads or lists what is on the disk, or that looks for a file in the folders above. System.IO.Path only takes paths apart, and
    // the frontend counts a file whose name ends as those that are mostly looked for above by its name alone.
    [GeneratedRegex(@"System\.IO\.(?!Path\b)|FileAbove\((?![^<]*?\.(?:props|targets)\b)", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex ReadsFiles();

    [GeneratedRegex(@"\bExists\s*\(\s*(?:'(?<path>[^']*)'|(?<path>[^')\s]+))\s*\)", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex LooksForFile();

    // What stands in one file: whether it reads files that it does not name, and otherwise the paths it names, before their properties are known.
    private sealed record FileReferences(bool IsUnclear, IReadOnlyList<string> Paths);
}
