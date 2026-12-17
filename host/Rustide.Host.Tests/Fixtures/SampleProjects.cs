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

    public string LibraryProjectPath => PathOf("Library/Library.csproj");

    public string WebProjectPath => PathOf("Web/Web.csproj");

    public string BrokenProjectPath => PathOf("Broken/Broken.csproj");

    /// <summary>Returns the absolute path of <paramref name="relativePath"/>, a path inside the solution folder.</summary>
    public string PathOf(string relativePath) => Path.GetFullPath(Path.Combine(SolutionFolder, relativePath));

    public void Dispose() => Directory.Delete(SolutionFolder, recursive: true);

    private void WriteFile(string relativePath, string content)
    {
        string path = PathOf(relativePath);
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, content);
    }
}
