using Microsoft.Build.Evaluation;
using Microsoft.Build.Globbing;

namespace Rustide.Host.Evaluation;

/// <summary>
/// Finds the empty folders of a project that includes its files by pattern, which are in none of its patterns because
/// those name files (FILEOP-031). Like <see cref="ProjectEvaluator"/>, it uses MSBuild's types.
/// </summary>
internal static class EmptyFolders
{
    // Folders that point elsewhere are not followed, because they could lead back to one above them.
    private static readonly EnumerationOptions Options = new() { AttributesToSkip = FileAttributes.ReparsePoint, IgnoreInaccessible = true };

    /// <summary>
    /// Returns the folders below <paramref name="projectFolder"/> that hold nothing at all and in which
    /// <paramref name="globs"/> would take a new file, sorted by path.
    /// </summary>
    /// <param name="projectFolder">The absolute path of the project's folder.</param>
    /// <param name="globs">The project's patterns.</param>
    /// <returns>The folders' absolute paths.</returns>
    public static List<string> Find(string projectFolder, IReadOnlyList<GlobResult> globs)
    {
        List<string> empty = [];
        Probe[] probes = [.. globs.SelectMany(glob => ProbesOf(glob, projectFolder))];
        Stack<string> pending = new([projectFolder]);
        while (pending.TryPop(out string? folder))
        {
            bool isEmpty = true;
            foreach (FileSystemInfo entry in new DirectoryInfo(folder).EnumerateFileSystemInfos("*", Options))
            {
                isEmpty = false;
                // What is below a folder that the project leaves out is left out too, so nothing there is looked at.
                if (entry is DirectoryInfo && probes.Any(probe => probe.TakesFileIn(entry.FullName)))
                {
                    pending.Push(entry.FullName);
                }
            }
            if (isEmpty && folder != projectFolder && !Directory.EnumerateFileSystemEntries(folder).Any())
            {
                empty.Add(folder);
            }
        }
        empty.Sort(StringComparer.Ordinal);
        return empty;
    }

    // The patterns of a GlobResult are matched one by one, because its own MsBuildGlob matches no file of the project.
    private static IEnumerable<Probe> ProbesOf(GlobResult glob, string projectFolder)
    {
        MSBuildGlob[] leftOut = [.. glob.Excludes.Concat(glob.Removes).Where(pattern => pattern.Length > 0).Select(pattern => MSBuildGlob.Parse(projectFolder, pattern))];
        return glob.IncludeGlobs.Select(include => new Probe(MSBuildGlob.Parse(projectFolder, include), leftOut, SampleNameFor(include)));
    }

    // A file name that the last part of a pattern takes, such as `_.cs` for `**/*.cs`.
    private static string SampleNameFor(string include) => include[(include.LastIndexOfAny(['/', '\\']) + 1)..].Replace('*', '_').Replace('?', '_');

    // One pattern that takes files in, those that leave files out of it, and the name of a file it would take.
    private sealed record Probe(MSBuildGlob Include, MSBuildGlob[] LeftOut, string Name)
    {
        public bool TakesFileIn(string folder)
        {
            string path = Path.Combine(folder, Name);
            return Include.IsMatch(path) && !LeftOut.Any(pattern => pattern.IsMatch(path));
        }
    }
}
