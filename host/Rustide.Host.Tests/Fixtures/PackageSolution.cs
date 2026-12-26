using System.IO.Compression;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A <see cref="BuildSolution"/> whose projects can use the package <c>Tiny</c>, which is made here. Its only package
/// source is a folder of the solution, and packages are unpacked into another one, so nothing is downloaded and the
/// user's own packages are neither used nor changed.
/// </summary>
internal sealed class PackageSolution : IDisposable
{
    /// <param name="projects">The names of the solution's projects.</param>
    public PackageSolution(params string[] projects)
    {
        Solution = new BuildSolution([.. projects.Select(project => $"{project}/{project}.csproj")]);
        Solution.WriteFile("nuget.config", """<configuration><packageSources><clear /><add key="own" value="feed" /></packageSources></configuration>""");
        Directory.CreateDirectory(Solution.PathOf("feed"));
        using ZipArchive package = ZipFile.Open(SourcePath, ZipArchiveMode.Create);
        using StreamWriter description = new(package.CreateEntry("Tiny.nuspec").Open());
        description.Write("""
            <?xml version="1.0"?>
            <package><metadata><id>Tiny</id><version>1.0.0</version><authors>Rustide</authors><description>A package for tests.</description></metadata></package>
            """);
    }

    public BuildSolution Solution { get; }

    /// <summary>The package in the package source.</summary>
    public string SourcePath => Solution.PathOf("feed/Tiny.1.0.0.nupkg");

    /// <summary>The folder that the package is unpacked into.</summary>
    public string UnpackedPath => Solution.PathOf("packages/tiny/1.0.0");

    /// <summary>Writes a class library that uses <paramref name="package"/>.</summary>
    /// <returns>The project file's absolute path.</returns>
    public string WriteLibrary(string name, string package = "Tiny")
    {
        Solution.WriteFile($"{name}/Code.cs", "public class Customer;");
        return Solution.WriteFile($"{name}/{name}.csproj", $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup><TargetFramework>{BuildSolution.TargetFramework}</TargetFramework></PropertyGroup>
              <ItemGroup><PackageReference Include="{package}" Version="1.0.0" /></ItemGroup>
            </Project>
            """);
    }

    /// <summary>Returns the path of <paramref name="file"/> among what a restore of the project <paramref name="name"/> writes.</summary>
    public string ResultOf(string name, string file = "project.nuget.cache") => Solution.PathOf($"{name}/obj/{file}");

    /// <summary>Starts the host program for this solution.</summary>
    public BuildProgram StartProgram() => new(("NUGET_PACKAGES", Solution.PathOf("packages")));

    /// <summary>Runs one request with a new program, taking all output at once.</summary>
    /// <param name="restore">One of <see cref="RestoreChoice"/>.</param>
    public async Task<BuildReport> RunAsync(string restore)
    {
        using BuildProgram program = StartProgram();
        return await program.BuildAsync(BuildProgram.RequestFor(Solution, restore));
    }

    public void Dispose() => Solution.Dispose();
}
