using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Projects;

/// <summary>
/// Which files and folders a creation makes, decided before the first of them is made (NEWPROJ-061, NEWPROJ-084). Nothing
/// that is in it exists when it is made. <see cref="CreationWriter"/> carries it out and looks again.
/// </summary>
/// <param name="ProjectFolder">The absolute path of the project's folder.</param>
/// <param name="Files">The absolute path of each file with its content.</param>
/// <param name="Folders">The absolute paths of the folders, an outer one before what is in it.</param>
internal sealed record CreationPlan(string ProjectFolder, IReadOnlyList<(string Path, byte[] Content)> Files, IReadOnlyList<string> Folders)
{
    /// <summary>Plans to write what the engine made.</summary>
    /// <param name="projectFolder">The absolute path of the project's folder.</param>
    /// <param name="project">What the engine made for it.</param>
    /// <param name="solution">The absolute path of the solution file with its content, or <see langword="null"/> when there is none.</param>
    /// <param name="refusal">Why the project must not be created, when there is no plan.</param>
    /// <returns>The plan, or <see langword="null"/> when the project must not be created.</returns>
    public static CreationPlan? Make(string projectFolder, ProducedFiles project, (string Path, byte[] Content)? solution, out CreationRefusal? refusal)
    {
        refusal = RefusePlaces(projectFolder, project, solution?.Path);
        if (refusal is not null)
        {
            return null;
        }
        List<(string Path, byte[] Content)> files = [.. project.Files.Select(file => (file, project.ContentOf(file)))];
        SortedSet<string> folders = new(StringComparer.Ordinal);
        AddMissing(folders, projectFolder);
        foreach (string folder in project.Folders.Concat(project.Files.Select(file => Path.GetDirectoryName(file)!)))
        {
            AddMissing(folders, folder);
        }
        if (solution is { } solutionFile)
        {
            files.Add(solutionFile);
            AddMissing(folders, Path.GetDirectoryName(solutionFile.Path)!);
        }
        if (files.Count + folders.Count > ProjectMessageLimits.PlannedPathCount)
        {
            refusal = new CreationRefusal.TooManyFiles();
            return null;
        }
        // The path of a folder is the start of the paths in it, so it comes before them.
        return new CreationPlan(projectFolder, files, [.. folders]);
    }

    /// <summary>Returns the folders between <paramref name="projectFolder"/> and <paramref name="path"/>, both left out, the outermost first.</summary>
    /// <param name="projectFolder">The absolute path of the project's folder.</param>
    /// <param name="path">A path in it.</param>
    public static IEnumerable<string> FoldersOnTheWay(string projectFolder, string path)
    {
        for (int end = path.IndexOf(Path.DirectorySeparatorChar, WithSeparator(projectFolder).Length); end >= 0; end = path.IndexOf(Path.DirectorySeparatorChar, end + 1))
        {
            yield return path[..end];
        }
    }

    /// <summary>Returns whether <paramref name="path"/> lies in <paramref name="folder"/> as far as its text tells.</summary>
    public static bool IsInside(string folder, string path) => path.StartsWith(WithSeparator(folder), ProjectPath.Comparison);

    /// <summary>Returns whether <paramref name="path"/> is a link, also one that leads nowhere.</summary>
    public static bool IsLink(string path) => new FileInfo(path).LinkTarget is not null;

    private static string WithSeparator(string folder) => Path.EndsInDirectorySeparator(folder) ? folder : folder + Path.DirectorySeparatorChar;

    private static CreationRefusal? RefusePlaces(string projectFolder, ProducedFiles project, string? solutionPath)
    {
        foreach (string file in project.Files)
        {
            if (!IsInside(projectFolder, file))
            {
                return new CreationRefusal.OutsideFolder(file);
            }
            if (RefuseWay(projectFolder, file) is { } refusal)
            {
                return refusal;
            }
            if (IsSomethingAt(file) || file.Equals(solutionPath, ProjectPath.Comparison))
            {
                return new CreationRefusal.AlreadyExists(file);
            }
        }
        foreach (string folder in project.Folders.Where(folder => !folder.Equals(projectFolder, ProjectPath.Comparison)))
        {
            if (!IsInside(projectFolder, folder))
            {
                return new CreationRefusal.OutsideFolder(folder);
            }
            // A path in the folder has the folder itself on its way.
            if (RefuseWay(projectFolder, Path.Combine(folder, "file")) is { } refusal)
            {
                return refusal;
            }
        }
        if (solutionPath is null)
        {
            return null;
        }
        // A folder of the kind can stand where the solution file goes, by itself or because a file is in it.
        bool isFolderOfKind = project.Folders.Contains(solutionPath, ProjectPath.Comparer) || project.Folders.Concat(project.Files).Any(path => IsInside(solutionPath, path));
        return isFolderOfKind || IsSomethingAt(solutionPath) ? new CreationRefusal.AlreadyExists(solutionPath) : null;
    }

    private static CreationRefusal? RefuseWay(string projectFolder, string path)
    {
        foreach (string folder in FoldersOnTheWay(projectFolder, path))
        {
            if (IsLink(folder))
            {
                return new CreationRefusal.OutsideFolder(path);
            }
            if (File.Exists(folder))
            {
                return new CreationRefusal.AlreadyExists(folder);
            }
        }
        return null;
    }

    private static bool IsSomethingAt(string path) => File.Exists(path) || Directory.Exists(path) || IsLink(path);

    private static void AddMissing(SortedSet<string> folders, string folder)
    {
        for (string? missing = folder; missing is not null && !Directory.Exists(missing) && folders.Add(missing); missing = Path.GetDirectoryName(missing))
        {
        }
    }
}
