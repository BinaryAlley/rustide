namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A solution folder in a new temporary folder, with hand-written projects: an SDK-style class library that uses most
/// item kinds, a web project, and a project file that is not valid XML. Deleted on dispose.
/// </summary>
internal sealed class SampleProjects : IDisposable
{
    public SampleProjects()
    {
        SolutionFolder = Directory.CreateTempSubdirectory("rustide-host-tests-").FullName;

        WriteFile("Shared/Linked.cs", "internal static class Linked;");
        WriteFile("Library/Class1.cs", "public class Class1;");
        WriteFile("Library/Models/Customer.cs", "public partial class Customer;");
        WriteFile("Library/Models/Customer.Designer.cs", "public partial class Customer;");
        WriteFile("Library/readme.txt", "Read me.");
        WriteFile("Library/hidden.txt", "Hidden.");
        Directory.CreateDirectory(Path.Combine(SolutionFolder, "Library", "Empty"));
        WriteFile("Library/Library.csproj", """
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFrameworks> net8.0 ; net10.0; </TargetFrameworks>
                <IsTestProject>true</IsTestProject>
              </PropertyGroup>
              <ItemGroup>
                <Compile Update="Models\Customer.Designer.cs" DependentUpon="Customer.cs" />
                <Compile Include="..\Shared\Linked.cs" Link="Shared\Linked.cs" />
                <None Update="hidden.txt" Visible="false" />
                <None Include="Models\Customer.cs" />
                <Folder Include="Empty\" />
                <PackageReference Include="Sample.Package" Version="1.2.3" />
                <PackageReference Include="Sample.Overridden" VersionOverride="2.0.0" />
                <PackageReference Include="Sample.Unversioned" />
                <PackageReference Include="Sample.Implicit" Version="1.0.0" IsImplicitlyDefined="true" />
                <ProjectReference Include="..\Web\Web.csproj" />
                <Analyzer Include="analyzers\Sample.Analyzer.dll" />
              </ItemGroup>
            </Project>
            """);

        WriteFile("Web/Program.cs", "System.Console.WriteLine();");
        WriteFile("Web/appsettings.json", "{}");
        WriteFile("Web/Properties/launchSettings.json", "{}");
        WriteFile("Web/Web.csproj", """
            <Project Sdk="Microsoft.NET.Sdk.Web">
              <PropertyGroup>
                <TargetFramework>net10.0</TargetFramework>
              </PropertyGroup>
            </Project>
            """);

        WriteFile("Broken/Broken.csproj", "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup>");
    }

    public string SolutionFolder { get; }

    /// <summary>The path a solution file would have. There is none, so each project has the pair of the same names (BUILDCONFIG-024).</summary>
    public string SolutionPath => PathOf("Sample.slnx");

    public string LibraryProjectPath => PathOf("Library/Library.csproj");

    public string WebProjectPath => PathOf("Web/Web.csproj");

    public string BrokenProjectPath => PathOf("Broken/Broken.csproj");

    /// <summary>Returns the absolute path of <paramref name="relativePath"/>, a path inside the solution folder.</summary>
    public string PathOf(string relativePath) => Path.GetFullPath(Path.Combine(SolutionFolder, relativePath));

    public void Dispose() => Directory.Delete(SolutionFolder, recursive: true);

    /// <summary>
    /// Writes a project <paramref name="name"/> in a folder of that name, next to the others, with
    /// <paramref name="files"/>, paths relative to its folder, as empty files. A path ending with <c>/</c> is an empty folder.
    /// </summary>
    /// <param name="name">The project's name.</param>
    /// <param name="content">The whole text of the project file.</param>
    /// <param name="files">The files and empty folders to make.</param>
    /// <returns>The absolute path of the project file.</returns>
    public string WriteProject(string name, string content, params string[] files)
    {
        string projectFile = $"{name}/{name}.csproj";
        WriteFile(projectFile, content);
        foreach (string file in files)
        {
            if (file.EndsWith('/'))
            {
                Directory.CreateDirectory(PathOf($"{name}/{file}"));
            }
            else
            {
                WriteFile($"{name}/{file}", "");
            }
        }
        return PathOf(projectFile);
    }

    /// <summary>Writes a file, with its folder.</summary>
    public void WriteFile(string relativePath, string content)
    {
        string path = PathOf(relativePath);
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, content);
    }
}
