using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Evaluation;

/// <summary>
/// End-to-end tests of what project evaluation says for the sake of restoring packages (RESTORE-003 in
/// specs/packages/restore-on-open.md): where a restore writes to, and which files decide what it brings.
/// </summary>
public sealed class ProjectEvaluationForRestoringTests : IDisposable
{
    private const string LibraryProject = """<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net10.0</TargetFramework></PropertyGroup></Project>""";

    private readonly SampleProjects _projects = new();
    private readonly HostOutput _output = new();

    public void Dispose() => _projects.Dispose();

    [Fact]
    public async Task AnswerRequestAsync_WhenProjectIsSdkStyle_ShouldReportItsFolderAndItselfFirst()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Plain", LibraryProject);

        // Act
        RestoreFiles? files = await EvaluateAsync(projectPath);

        // Assert
        Assert.NotNull(files);
        Assert.Equal(_projects.PathOf("Plain/obj"), Path.TrimEndingDirectorySeparator(files.Folder));
        Assert.Equal(projectPath, files.Inputs[0]);
    }

    [Theory]
    [InlineData("<MSBuildProjectExtensionsPath>../elsewhere/</MSBuildProjectExtensionsPath>")]
    [InlineData("<BaseIntermediateOutputPath>../elsewhere/</BaseIntermediateOutputPath>")]
    public async Task AnswerRequestAsync_WhenProjectHasAFolderOfItsOwnForThat_ShouldReportThatFolder(string property)
    {
        // Arrange
        string projectPath = _projects.WriteProject("Moved", LibraryProject);
        // It has to be known before the SDK is imported, so projects set it in this file.
        File.WriteAllText(_projects.PathOf("Moved/Directory.Build.props"), $"<Project><PropertyGroup>{property}</PropertyGroup></Project>");

        // Act
        RestoreFiles? files = await EvaluateAsync(projectPath);

        // Assert
        Assert.NotNull(files);
        Assert.Equal(_projects.PathOf("elsewhere"), Path.TrimEndingDirectorySeparator(files.Folder));
    }

    /// <summary>Every file that can change which packages come, or where from, and that the user may edit.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenFilesDecideAboutPackages_ShouldReportEachOnce()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Many", """
            <Project Sdk="Microsoft.NET.Sdk">
              <Import Project="../shared/Own.props" />
              <PropertyGroup><TargetFramework>net10.0</TargetFramework></PropertyGroup>
            </Project>
            """);
        string[] others =
        [
            Write("Directory.Build.props", "<Project />"),
            Write("Directory.Build.targets", "<Project />"),
            Write("Directory.Packages.props", "<Project />"),
            Write("shared/Own.props", """<Project><Import Project="Deeper.props" /></Project>"""),
            Write("shared/Deeper.props", "<Project />"),
            Write("nuget.config", "<configuration />"),
            Write("Many/nuget.config", "<configuration />"),
            Write("Many/packages.lock.json", "{}"),
        ];

        // Act
        RestoreFiles? files = await EvaluateAsync(projectPath);

        // Assert
        Assert.NotNull(files);
        Assert.All([projectPath, .. others], path => Assert.Single(files.Inputs, input => input == path));
    }

    /// <summary>The files of the SDK never change without its version, and those that a restore writes are its results.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenAProjectWasRestored_ShouldReportNeitherItsResultsNorTheSdk()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Restored", LibraryProject);
        string[] results = [Write("Restored/obj/Restored.csproj.nuget.g.props", "<Project />"), Write("Restored/obj/Restored.csproj.nuget.g.targets", "<Project />")];

        // Act
        RestoreFiles? files = await EvaluateAsync(projectPath);

        // Assert
        Assert.NotNull(files);
        Assert.DoesNotContain(files.Inputs, results.Contains);
        Assert.DoesNotContain(files.Inputs, input => Path.GetFileName(input).StartsWith("Microsoft.NET.", StringComparison.Ordinal));
    }

    /// <summary>A project that names its packages in no way that a restore understands takes no part.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenNothingIsRestoredForTheProject_ShouldReportNoFiles()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Old", """
            <Project ToolsVersion="15.0" xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
              <PropertyGroup><TargetFrameworkVersion>v4.8</TargetFrameworkVersion></PropertyGroup>
              <Import Project="$(MSBuildToolsPath)\Microsoft.CSharp.targets" />
            </Project>
            """);

        // Act
        RestoreFiles? files = await EvaluateAsync(projectPath);

        // Assert
        Assert.Null(files);
    }

    private string Write(string relativePath, string content)
    {
        string path = _projects.PathOf(relativePath);
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, content);
        return path;
    }

    private async Task<RestoreFiles?> EvaluateAsync(string projectPath)
    {
        HostSession session = new(TextReader.Null, _output.Writer, TextWriter.Null);
        await session.AnswerRequestAsync(new EvaluateProjectsRequest(11, _projects.SolutionFolder, [projectPath]), CancellationToken.None);
        return Assert.IsType<ProjectEvaluationOutcome.Evaluated>(Assert.Single(_output.ProjectNotifications).Outcome).Project.Restore;
    }
}
