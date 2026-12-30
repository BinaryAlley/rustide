using System.Xml.Linq;
using Microsoft.Build.Evaluation;

namespace Rustide.Host.Building;

/// <summary>
/// Keeps the projects of a build from building the unloaded ones that they reference (SECTX-048). MSBuild builds what a project references as a part of that
/// project. For the unloaded ones it is told to ask only where their built file is, so that the compiler reads that file, or says that it is missing.
/// </summary>
internal static class UnloadedReferences
{
    // MSBuild compiles a project again when a file that it imports is newer than what it built. This one is new in every build and changes nothing.
    private static readonly DateTime OldTime = new(2000, 1, 1, 0, 0, 0, DateTimeKind.Utc);

    /// <summary>Writes an MSBuild file for all projects of the build to import behind the common targets.</summary>
    /// <param name="folder">The absolute path of the folder to write it to.</param>
    /// <param name="unloadedProjects">The absolute paths of the unloaded projects.</param>
    /// <param name="ownTargets">The files that projects import at this place by themselves, by the absolute path of the project. The written file imports them.</param>
    /// <returns>The absolute path of the file.</returns>
    public static string WriteTargets(string folder, IReadOnlyList<string> unloadedProjects, IReadOnlyDictionary<string, string> ownTargets)
    {
        // This item has the references that are there once their configurations are known, also those that come by way of another project. Its metadata
        // Targets names what is asked of each of them, which is to be built when there is none.
        IEnumerable<XElement> references = unloadedProjects.Select(path => new XElement(
            "_MSBuildProjectReferenceExistent",
            new XAttribute("Condition", $"'%(_MSBuildProjectReferenceExistent.FullPath)' == '{ProjectCollection.Escape(path)}'"),
            new XElement("Targets", "GetTargetPath")));
        XElement target = new(
            "Target",
            new XAttribute("Name", "RustideKeepUnloadedProjects"),
            new XAttribute("AfterTargets", "PrepareProjectReferences"),
            new XElement("ItemGroup", references));
        IEnumerable<XElement> imports = ownTargets.Select(own => new XElement(
            "Import",
            new XAttribute("Project", ProjectCollection.Escape(own.Value)),
            new XAttribute("Condition", $"'$(MSBuildProjectFullPath)' == '{ProjectCollection.Escape(own.Key)}' And Exists('{ProjectCollection.Escape(own.Value)}')")));
        string path = Path.Combine(folder, "Unloaded.targets");
        new XElement("Project", imports, target).Save(path);
        File.SetLastWriteTimeUtc(path, OldTime);
        return path;
    }
}
