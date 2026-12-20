using System.Diagnostics;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A restored solution in a new temporary folder, with two SDK projects: <c>Models</c> declares the class
/// <c>Models.Shelf</c>, and <c>App</c> references <c>Models</c>. Both target the .NET version the tests run on, whose
/// targeting pack comes with the SDK, so restoring needs no download. Deleted on dispose.
/// </summary>
internal sealed class SampleSolution : IDisposable
{
    /// <summary>
    /// The text the frontend has for <see cref="UseDocumentPath"/>. It differs from the file, which does not use
    /// <c>Shelf</c>, so a test sees whether the frontend's text was used.
    /// </summary>
    public const string UseDocumentText = "using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public Shelf Stored { get; } = new Shelf();\n}\n";

    /// <summary>Writes and restores the solution.</summary>
    /// <param name="moreFiles">
    /// Files to add, or to put in the place of the solution's own: the text of each by its path inside the solution folder.
    /// </param>
    public SampleSolution(IReadOnlyDictionary<string, string>? moreFiles = null)
    {
        SolutionFolder = Directory.CreateTempSubdirectory("rustide-host-tests-").FullName;
        string targetFramework = $"net{Environment.Version.Major}.0";

        WriteFile("Sample.slnx", """
            <Solution>
              <Project Path="Models/Models.csproj" />
              <Project Path="App/App.csproj" />
            </Solution>
            """);
        WriteFile("Models/Models.csproj", $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFramework>{targetFramework}</TargetFramework>
              </PropertyGroup>
            </Project>
            """);
        WriteFile("Models/Shelf.cs", "namespace Models;\n\npublic class Shelf;\n");
        WriteFile("App/App.csproj", $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFramework>{targetFramework}</TargetFramework>
              </PropertyGroup>
              <ItemGroup>
                <ProjectReference Include="..\Models\Models.csproj" />
              </ItemGroup>
            </Project>
            """);
        WriteFile("App/Use.cs", "namespace App;\n\ninternal sealed class Use;\n");
        foreach ((string relativePath, string content) in moreFiles ?? new Dictionary<string, string>())
        {
            WriteFile(relativePath, content);
        }

        Restore();
    }

    public string SolutionFolder { get; }

    public string SolutionPath => PathOf("Sample.slnx");

    /// <summary>The path of <c>App/Use.cs</c>, a document of the <c>App</c> project.</summary>
    public string UseDocumentPath => PathOf("App/Use.cs");

    /// <summary>Returns the absolute path of <paramref name="relativePath"/>, a path inside the solution folder.</summary>
    public string PathOf(string relativePath) => Path.GetFullPath(Path.Combine(SolutionFolder, relativePath));

    public void Dispose() => Directory.Delete(SolutionFolder, recursive: true);

    private void WriteFile(string relativePath, string content)
    {
        string path = PathOf(relativePath);
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, content);
    }

    // Runs the `dotnet` the test shell points at (build/environment.ps1), as a user's solution would have been restored.
    // Without build servers: a reused MSBuild node would keep the redirected output open after restore exits.
    private void Restore()
    {
        ProcessStartInfo startInfo = new("dotnet", ["restore", SolutionPath, "--disable-build-servers"])
        {
            WorkingDirectory = SolutionFolder,
            RedirectStandardOutput = true,
        };
        using Process process = Process.Start(startInfo) ?? throw new InvalidOperationException("dotnet restore did not start");
        string standardOutput = process.StandardOutput.ReadToEnd();
        process.WaitForExit();
        Assert.True(process.ExitCode == 0, $"dotnet restore failed:\n{standardOutput}");
    }
}
