using System.Text;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A solution in a new temporary folder, with the projects a test writes. Nothing in it needs a download: it names no
/// package source, and its SDK-style projects reference only the framework. Deleted on dispose, which fails while a
/// process keeps one of its files open.
/// </summary>
internal sealed class BuildSolution : IDisposable
{
    /// <summary>The framework the SDK-style projects are built for: the one of the SDK that runs these tests.</summary>
    public const string TargetFramework = "net11.0";

    /// <param name="projects">The paths of the solution's projects, relative to its folder, in the solution's order.</param>
    public BuildSolution(params string[] projects)
    {
        Folder = Directory.CreateTempSubdirectory("rustide-build-tests-").FullName;
        SolutionPath = PathOf("Shop.slnx");
        WriteFile("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>");
        WriteFile("Shop.slnx", $"<Solution>{string.Concat(projects.Select(project => $"""<Project Path="{project}" />"""))}</Solution>");
    }

    public string Folder { get; }

    public string SolutionPath { get; }

    /// <summary>Returns the absolute path of <paramref name="relativePath"/>, a path inside the solution's folder.</summary>
    public string PathOf(string relativePath) => Path.GetFullPath(Path.Combine(Folder, relativePath));

    /// <summary>Writes a file, with its folder.</summary>
    /// <returns>The file's absolute path.</returns>
    public string WriteFile(string relativePath, string content)
    {
        string path = PathOf(relativePath);
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, content, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
        return path;
    }

    /// <summary>Writes the class library <c>name/name.csproj</c> with one source file, <c>name/Code.cs</c>.</summary>
    /// <param name="name">The project's name.</param>
    /// <param name="code">The text of the source file.</param>
    /// <param name="references">The names of the libraries it references.</param>
    /// <param name="properties">More properties, as XML.</param>
    /// <returns>The project file's absolute path.</returns>
    public string WriteLibrary(string name, string code, string[]? references = null, string properties = "")
    {
        IEnumerable<string> items = (references ?? []).Select(reference => $"""<ProjectReference Include="..\{reference}\{reference}.csproj" />""");
        WriteFile($"{name}/Code.cs", code);
        return WriteFile($"{name}/{name}.csproj", $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup><TargetFramework>{TargetFramework}</TargetFramework>{properties}</PropertyGroup>
              <ItemGroup>{string.Concat(items)}</ItemGroup>
            </Project>
            """);
    }

    /// <summary>
    /// Writes the project <c>name/name.csproj</c> whose build, instead of compiling, is only <paramref name="tasks"/>, after
    /// that of the projects it references.
    /// </summary>
    /// <param name="name">The project's name.</param>
    /// <param name="tasks">The tasks of its build, as XML.</param>
    /// <param name="references">The names of the projects it references.</param>
    /// <returns>The project file's absolute path.</returns>
    public string WriteTasks(string name, string tasks, params string[] references)
    {
        IEnumerable<string> items = references.Select(reference => $"""<ProjectReference Include="..\{reference}\{reference}.csproj" />""");
        return WriteFile($"{name}/{name}.csproj", $"""
            <Project>
              <Import Project="Sdk.props" Sdk="Microsoft.NET.Sdk" />
              <PropertyGroup><TargetFramework>{TargetFramework}</TargetFramework></PropertyGroup>
              <ItemGroup>{string.Concat(items)}</ItemGroup>
              <Import Project="Sdk.targets" Sdk="Microsoft.NET.Sdk" />
              <Target Name="Build" DependsOnTargets="ResolveProjectReferences">{tasks}</Target>
            </Project>
            """);
    }

    /// <summary>
    /// Returns a task that writes its process id to <paramref name="idFile"/> and then runs until <paramref name="awaitedFile"/>
    /// exists, which it never does when nobody writes it.
    /// </summary>
    public string WaitTask(string idFile, string awaitedFile)
    {
        string id = PathOf(idFile);
        string awaited = PathOf(awaitedFile);
        // The id file gets its name only once it is complete, so that whoever waits for it never reads half of it.
        string command = OperatingSystem.IsWindows()
            ? $"powershell -NoProfile -Command &quot;Set-Content '{id}.new' $PID; Move-Item '{id}.new' '{id}'; while (!(Test-Path '{awaited}')) {{ Start-Sleep -Milliseconds 20 }}&quot;"
            : $"echo $$ &gt; '{id}.new'; mv '{id}.new' '{id}'; while [ ! -e '{awaited}' ]; do sleep 0.02; done";
        return $"""<Exec Command="{command}" />""";
    }

    /// <summary>Returns a task that prints the file at <paramref name="relativePath"/>, read as UTF-8, as a tool's output.</summary>
    public string PrintTask(string relativePath)
    {
        string command = OperatingSystem.IsWindows() ? "type" : "cat";
        return $"""<Exec Command="{command} &quot;{PathOf(relativePath)}&quot;" StandardOutputImportance="high" StdOutEncoding="utf-8" />""";
    }

    public void Dispose() => Directory.Delete(Folder, recursive: true);
}
