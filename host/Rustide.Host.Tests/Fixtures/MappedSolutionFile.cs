using System.Text;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>What a solution file says about one project in one pair of the solution.</summary>
/// <param name="Project">The project's name: its file is <c>name/name.csproj</c>.</param>
/// <param name="SolutionPair">The pair of the solution, such as <c>Release|x64</c>.</param>
/// <param name="Configuration">The project's own configuration.</param>
/// <param name="Platform">The project's own platform, as a project names it, such as <c>AnyCPU</c>.</param>
/// <param name="IsBuilt">Whether the project is built in the pair.</param>
internal sealed record PairMapping(string Project, string SolutionPair, string Configuration, string Platform, bool IsBuilt = true);

/// <summary>
/// Writes solution files that map the pairs of the solution to other ones of the projects, with the same meaning in either format, <c>sln</c> or <c>slnx</c>.
/// </summary>
internal static class MappedSolutionFile
{
    /// <summary>Returns the text of a solution file in the format <paramref name="format"/>.</summary>
    /// <param name="format">The extension of the file: <c>sln</c> or <c>slnx</c>.</param>
    /// <param name="pairs">The pairs of the solution, such as <c>Debug|Any CPU</c>: every configuration with every platform.</param>
    /// <param name="projects">The names of the projects.</param>
    /// <param name="mappings">What the file says about the projects. About everything else it says nothing.</param>
    /// <returns>The text.</returns>
    public static string TextOf(string format, string[] pairs, string[] projects, params PairMapping[] mappings) =>
        format == "sln" ? OlderFormat(pairs, projects, mappings) : NewerFormat(pairs, projects, mappings);

    private static string OlderFormat(string[] pairs, string[] projects, PairMapping[] mappings)
    {
        StringBuilder text = new("Microsoft Visual Studio Solution File, Format Version 12.00\n");
        foreach (string project in projects)
        {
            text.Append($"Project(\"{{9A19103F-16F7-4668-BE54-9A1E7A4F7556}}\") = \"{project}\", \"{project}\\{project}.csproj\", \"{IdentifierOf(project)}\"\nEndProject\n");
        }
        text.Append("Global\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\n");
        text.AppendJoin("", pairs.Select(pair => $"\t\t{pair} = {pair}\n"));
        text.Append("\tEndGlobalSection\n\tGlobalSection(ProjectConfigurationPlatforms) = postSolution\n");
        foreach (PairMapping mapping in mappings)
        {
            string line = $"\t\t{IdentifierOf(mapping.Project)}.{mapping.SolutionPair}.";
            string own = $"{mapping.Configuration}|{(mapping.Platform == "AnyCPU" ? "Any CPU" : mapping.Platform)}\n";
            text.Append($"{line}ActiveCfg = {own}");
            if (mapping.IsBuilt)
            {
                text.Append($"{line}Build.0 = {own}");
            }
        }
        return text.Append("\tEndGlobalSection\nEndGlobal\n").ToString();

        string IdentifierOf(string project) => $"{{{Array.IndexOf(projects, project) + 1:D8}-0000-0000-0000-000000000000}}";
    }

    private static string NewerFormat(string[] pairs, string[] projects, PairMapping[] mappings)
    {
        StringBuilder text = new("<Solution>\n  <Configurations>\n");
        text.AppendJoin("", pairs.Select(pair => pair.Split('|')[0]).Distinct().Select(name => $"    <BuildType Name=\"{name}\" />\n"));
        text.AppendJoin("", pairs.Select(pair => pair.Split('|')[1]).Distinct().Select(name => $"    <Platform Name=\"{name}\" />\n"));
        text.Append("  </Configurations>\n");
        foreach (string project in projects)
        {
            text.Append($"  <Project Path=\"{project}/{project}.csproj\">\n");
            foreach (PairMapping mapping in mappings.Where(mapping => mapping.Project == project))
            {
                text.Append($"    <BuildType Solution=\"{mapping.SolutionPair}\" Project=\"{mapping.Configuration}\" />\n");
                text.Append($"    <Platform Solution=\"{mapping.SolutionPair}\" Project=\"{mapping.Platform}\" />\n");
                if (!mapping.IsBuilt)
                {
                    text.Append($"    <Build Solution=\"{mapping.SolutionPair}\" Project=\"false\" />\n");
                }
            }
            text.Append("  </Project>\n");
        }
        return text.Append("</Solution>\n").ToString();
    }
}
