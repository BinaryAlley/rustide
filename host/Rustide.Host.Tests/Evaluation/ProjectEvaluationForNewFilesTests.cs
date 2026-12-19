using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Evaluation;

/// <summary>
/// End-to-end tests of what project evaluation says for the sake of new files: the C# version and root namespace they
/// are written for, the patterns that take them in, and the empty folders the project shows.
/// </summary>
public sealed class ProjectEvaluationForNewFilesTests : IDisposable
{
    // A project that names its files one by one, as those made before SDK-style projects do.
    private const string ListingProject = """
        <Project ToolsVersion="15.0" xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
          <PropertyGroup>
            <TargetFrameworkVersion>v4.8</TargetFrameworkVersion>
            <RootNamespace>Sample.Old</RootNamespace>
          </PropertyGroup>
          <ItemGroup>
            <Compile Include="Program.cs" />
          </ItemGroup>
          <Import Project="$(MSBuildToolsPath)\Microsoft.CSharp.targets" />
        </Project>
        """;

    private readonly SampleProjects _projects = new();
    private readonly HostOutput _output = new();

    public void Dispose() => _projects.Dispose();

    /// <summary>
    /// Covers FILEOP-029: the version is the one the project compiles with, also where the project sets none. Of several
    /// target frameworks the lowest counts, because the file has to compile for all of them.
    /// </summary>
    [Theory]
    [InlineData("<TargetFramework>net10.0</TargetFramework>", "14.0")]
    [InlineData("<TargetFramework>netstandard2.1</TargetFramework>", "8.0")]
    [InlineData("<TargetFramework>netstandard2.0</TargetFramework>", "7.3")]
    [InlineData("<TargetFramework>net48</TargetFramework>", "7.3")]
    [InlineData("<TargetFramework>net48</TargetFramework><LangVersion>latest</LangVersion>", "latest")]
    [InlineData("<TargetFramework>net10.0</TargetFramework><LangVersion>9</LangVersion>", "9")]
    [InlineData("<TargetFrameworks>net10.0;netstandard2.0</TargetFrameworks>", "7.3")]
    [InlineData("<TargetFrameworks>netstandard2.0;net10.0</TargetFrameworks>", "7.3")]
    public async Task AnswerRequestAsync_WhenProjectHasATargetFramework_ShouldReportTheLanguageVersionItCompilesWith(string properties, string expected)
    {
        // Arrange
        string projectPath = _projects.WriteProject("Versioned", SdkProject(properties));

        // Act
        EvaluatedProject project = await EvaluateAsync(projectPath);

        // Assert
        Assert.Equal(expected, project.LanguageVersion);
    }

    [Fact]
    public async Task AnswerRequestAsync_WhenProjectListsItsFiles_ShouldReportItsVersionAndNamespaceAndNoPattern()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Old", ListingProject, "Program.cs", "Nothing/");

        // Act
        EvaluatedProject project = await EvaluateAsync(projectPath);

        // Assert
        Assert.False(project.IsSdkStyle);
        Assert.Equal("7.3", project.LanguageVersion);
        Assert.Equal("Sample.Old", project.RootNamespace);
        Assert.Empty(project.ItemPatterns);
        Assert.DoesNotContain(project.Items, item => item.ItemType == "Folder");
    }

    /// <summary>Covers FILEOP-026.</summary>
    [Theory]
    [InlineData("", "Named")]
    [InlineData("<RootNamespace>Sample.Company</RootNamespace>", "Sample.Company")]
    public async Task AnswerRequestAsync_WhenProjectIsSdkStyle_ShouldReportItsRootNamespace(string properties, string expected)
    {
        // Arrange
        string projectPath = _projects.WriteProject("Named", SdkProject("<TargetFramework>net10.0</TargetFramework>" + properties));

        // Act
        EvaluatedProject project = await EvaluateAsync(projectPath);

        // Assert
        Assert.Equal(expected, project.RootNamespace);
    }

    /// <summary>Covers FILEOP-012 and FILEOP-091: what decides whether a new file is in the project without a change to the project file.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenProjectIncludesFilesByPattern_ShouldReportEachPatternWithWhatItLeavesOut()
    {
        // Arrange
        const string Items = """<ItemGroup><Compile Remove="Old/**" /><Content Include="Pages/**/*.html" Exclude="Pages/Drafts/**" /></ItemGroup>""";
        string projectPath = _projects.WriteProject("Patterns", SdkProject("<TargetFramework>net10.0</TargetFramework>", Items));

        // Act
        EvaluatedProject project = await EvaluateAsync(projectPath);

        // Assert
        ItemPattern compile = Assert.Single(project.ItemPatterns, pattern => pattern.ItemType == "Compile");
        Assert.Equal(["**/*.cs"], compile.Includes);
        Assert.Contains("Old/**", compile.Excludes);
        Assert.Contains("**/.*/**", compile.Excludes);
        ItemPattern none = Assert.Single(project.ItemPatterns, pattern => pattern.ItemType == "None" && pattern.Includes.Contains("**/*"));
        Assert.Contains("**/*.cs", none.Excludes);
        ItemPattern content = Assert.Single(project.ItemPatterns, pattern => pattern.ItemType == "Content" && pattern.Includes.Contains("Pages/**/*.html"));
        Assert.Contains("Pages/Drafts/**", content.Excludes);
    }

    /// <summary>Covers FILEOP-031.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenSdkStyleProjectHasEmptyFolders_ShouldReportThoseItDoesNotLeaveOut()
    {
        // Arrange
        string projectPath = _projects.WriteProject(
            "Folders",
            SdkProject("<TargetFramework>net10.0</TargetFramework>", """<ItemGroup><Compile Remove="Left/**" /><None Remove="Left/**" /></ItemGroup>"""),
            "Nothing/",
            "Outer/Inner/",
            "Models/Customer.cs",
            "Models/Nothing/",
            "OnlyLeftOut/Sample.user",
            "Left/Order.cs",
            "bin/Debug/",
            "obj/Nothing/",
            ".git/hooks/");

        // Act
        EvaluatedProject project = await EvaluateAsync(projectPath);

        // Assert
        string[] expected = ["Folders/Models/Nothing", "Folders/Nothing", "Folders/Outer/Inner"];
        Assert.Equal(expected.Select(_projects.PathOf), project.Items.Where(item => item.ItemType == "Folder").Select(item => item.Path).Order(StringComparer.Ordinal));
    }

    private static string SdkProject(string properties, string items = "") =>
        $"""<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup>{properties}</PropertyGroup>{items}</Project>""";

    private async Task<EvaluatedProject> EvaluateAsync(string projectPath)
    {
        HostSession session = new(TextReader.Null, _output.Writer, TextWriter.Null);
        await session.AnswerRequestAsync(new EvaluateProjectsRequest(11, _projects.SolutionFolder, [projectPath]), CancellationToken.None);
        return Assert.IsType<ProjectEvaluationOutcome.Evaluated>(Assert.Single(_output.ProjectNotifications).Outcome).Project;
    }
}
