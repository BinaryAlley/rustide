using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Evaluation;

/// <summary>
/// End-to-end tests of project evaluation: real MSBuild, from the .NET SDK the host locates, on hand-written projects.
/// </summary>
public sealed class ProjectEvaluationTests : IDisposable
{
    private readonly SampleProjects _projects = new();
    private readonly HostOutput _output = new();

    public void Dispose() => _projects.Dispose();

    [Fact]
    public async Task AnswerRequestAsync_WhenProjectIsAClassLibrary_ShouldReportItsKindAndFrameworks()
    {
        // Act
        EvaluatedProject project = await EvaluateOneAsync(_projects.LibraryProjectPath);

        // Assert
        Assert.True(project.IsSdkStyle);
        Assert.True(project.IsTestProject);
        Assert.False(project.IsWebProject);
        Assert.Equal("Properties", project.PropertiesFolder);
        Assert.Equal(["net8.0", "net10.0"], project.TargetFrameworks);
    }

    [Fact]
    public async Task AnswerRequestAsync_WhenProjectHasFilesAndFolders_ShouldReportTheShownItems()
    {
        // Act
        EvaluatedProject project = await EvaluateOneAsync(_projects.LibraryProjectPath);

        // Assert
        Assert.Contains(new ProjectItem("Compile", _projects.PathOf("Library/Class1.cs"), null, null), project.Items);
        Assert.Contains(new ProjectItem("Compile", _projects.PathOf("Library/Models/Customer.Designer.cs"), null, "Customer.cs"), project.Items);
        Assert.Contains(new ProjectItem("Compile", _projects.PathOf("Shared/Linked.cs"), @"Shared\Linked.cs", null), project.Items);
        Assert.Contains(new ProjectItem("None", _projects.PathOf("Library/readme.txt"), null, null), project.Items);
        Assert.Contains(new ProjectItem("Folder", _projects.PathOf("Library/Empty"), null, null), project.Items);
        Assert.DoesNotContain(project.Items, item => item.Path == _projects.PathOf("Library/hidden.txt"));
        Assert.DoesNotContain(project.Items, item => item.Path == _projects.PathOf("Library/Library.csproj"));
    }

    [Fact]
    public async Task AnswerRequestAsync_WhenTwoItemsHaveTheSamePath_ShouldReportOnlyTheFirst()
    {
        // Act
        EvaluatedProject project = await EvaluateOneAsync(_projects.LibraryProjectPath);

        // Assert
        ProjectItem customer = Assert.Single(project.Items, item => item.Path == _projects.PathOf("Library/Models/Customer.cs"));
        Assert.Equal("Compile", customer.ItemType);
    }

    [Fact]
    public async Task AnswerRequestAsync_WhenItemsComeFromGlobsAndExplicitIncludes_ShouldReportThemInEvaluationOrder()
    {
        // Act
        EvaluatedProject project = await EvaluateOneAsync(_projects.LibraryProjectPath);

        // Assert
        List<string> paths = [.. project.Items.Select(item => item.Path)];
        Assert.True(paths.IndexOf(_projects.PathOf("Library/Class1.cs")) < paths.IndexOf(_projects.PathOf("Shared/Linked.cs")));
    }

    [Fact]
    public async Task AnswerRequestAsync_WhenProjectHasReferences_ShouldReportThem()
    {
        // Act
        EvaluatedProject project = await EvaluateOneAsync(_projects.LibraryProjectPath);

        // Assert
        Assert.Equal(
            [new PackageReference("Sample.Package", "1.2.3"), new PackageReference("Sample.Overridden", "2.0.0"), new PackageReference("Sample.Unversioned", null)],
            project.PackageReferences);
        Assert.Equal([_projects.WebProjectPath], project.ProjectReferences);
        Assert.Contains(_projects.PathOf("Library/analyzers/Sample.Analyzer.dll"), project.Analyzers);
    }

    [Fact]
    public async Task AnswerRequestAsync_WhenProjectIsAWebProject_ShouldReportItsKindAndSharedFramework()
    {
        // Act
        EvaluatedProject project = await EvaluateOneAsync(_projects.WebProjectPath);

        // Assert
        Assert.True(project.IsWebProject);
        Assert.True(project.IsSdkStyle);
        Assert.False(project.IsTestProject);
        Assert.Equal("Properties", project.PropertiesFolder);
        Assert.Equal(["net10.0"], project.TargetFrameworks);
        Assert.Contains("Microsoft.AspNetCore.App", project.FrameworkReferences);
        Assert.Contains(new ProjectItem("Content", _projects.PathOf("Web/appsettings.json"), null, null), project.Items);
        Assert.Contains(new ProjectItem("Compile", _projects.PathOf("Web/Program.cs"), null, null), project.Items);
    }

    [Fact]
    public async Task AnswerRequestAsync_WhenAConfigurationAndPlatformAreGiven_ShouldEvaluateInThatPair()
    {
        // Arrange
        string projectPath = _projects.WriteProject(
            "Conditioned",
            """
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFramework>net10.0</TargetFramework>
              </PropertyGroup>
              <PropertyGroup Condition="'$(Configuration)|$(Platform)' == 'Release|x64'">
                <RootNamespace>ReleaseNamespace</RootNamespace>
              </PropertyGroup>
              <PropertyGroup Condition="'$(Configuration)|$(Platform)' == 'Debug|AnyCPU'">
                <RootNamespace>DebugNamespace</RootNamespace>
              </PropertyGroup>
            </Project>
            """);

        // Act
        await AnswerAsync([projectPath], CancellationToken.None, configuration: "Release", platform: "x64");

        // Assert
        EvaluatedProject project = Assert.IsType<ProjectEvaluationOutcome.Evaluated>(Assert.Single(_output.ProjectNotifications).Outcome).Project;
        Assert.Equal("ReleaseNamespace", project.RootNamespace);
    }

    /// <summary>SETREE-046, SETREE-047: a container project loads with its files, and has nothing of a C# project.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenProjectIsAContainerProject_ShouldReportItsFilesAndNothingOfACSharpProject()
    {
        // Arrange
        _projects.WriteFile(
            "Compose/Compose.dcproj",
            """
            <Project ToolsVersion="15.0" Sdk="Microsoft.Docker.Sdk">
              <PropertyGroup>
                <DockerTargetOS>Linux</DockerTargetOS>
              </PropertyGroup>
              <ItemGroup>
                <None Include="compose.override.yml">
                  <DependentUpon>compose.yml</DependentUpon>
                </None>
                <None Include="compose.yml" />
                <None Include="launchSettings.json" />
              </ItemGroup>
            </Project>
            """);

        // Act
        EvaluatedProject project = await EvaluateOneAsync(_projects.PathOf("Compose/Compose.dcproj"));

        // Assert
        Assert.Equal(
            [
                new ProjectItem("None", _projects.PathOf("Compose/compose.override.yml"), null, "compose.yml"),
                new ProjectItem("None", _projects.PathOf("Compose/compose.yml"), null, null),
                new ProjectItem("None", _projects.PathOf("Compose/launchSettings.json"), null, null),
            ],
            project.Items);
        Assert.False(project.IsSdkStyle || project.IsWebProject || project.IsTestProject);
        Assert.Null(project.StartTarget);
        Assert.Null(project.Restore);
        Assert.Empty(project.PackageReferences);
    }

    [Fact]
    public async Task AnswerRequestAsync_WhenProjectFileIsMalformed_ShouldReportTheProjectAsFailedAndComplete()
    {
        // Act
        await AnswerAsync([_projects.BrokenProjectPath, _projects.PathOf("Missing/Missing.csproj")], CancellationToken.None);

        // Assert
        Assert.Equal(2, _output.ProjectNotifications.Count);
        foreach (ProjectEvaluatedNotification notification in _output.ProjectNotifications)
        {
            ProjectEvaluationOutcome.Failed failed = Assert.IsType<ProjectEvaluationOutcome.Failed>(notification.Outcome);
            Assert.False(string.IsNullOrWhiteSpace(failed.Message));
        }
        Assert.IsType<EvaluationCompletion.Completed>(Assert.Single(_output.Responses).Completion);
    }

    [Fact]
    public async Task AnswerRequestAsync_WhenSeveralProjectsAreRequested_ShouldReportEachOnceThenRespond()
    {
        // Arrange
        string[] projectPaths = [_projects.LibraryProjectPath, _projects.WebProjectPath, _projects.BrokenProjectPath];

        // Act
        await AnswerAsync(projectPaths, CancellationToken.None);

        // Assert
        Assert.Equal(projectPaths.Order(), _output.ProjectNotifications.Select(notification => notification.ProjectPath).Order());
        Assert.All(_output.ProjectNotifications, notification => Assert.Equal(11UL, notification.RequestId));
        Assert.Equal("evaluateProjectsResponse", _output.MessageTypes[^1]);
        Assert.Equal(new EvaluateProjectsResponse(11, new EvaluationCompletion.Completed()), Assert.Single(_output.Responses));
    }

    [Fact]
    public async Task AnswerRequestAsync_WhenCancelledBeforeAnyProjectStarted_ShouldSkipEveryProjectAndRespondCancelled()
    {
        // Arrange
        using CancellationTokenSource cancellation = new();
        await cancellation.CancelAsync();

        // Act
        await AnswerAsync([_projects.LibraryProjectPath, _projects.WebProjectPath], cancellation.Token);

        // Assert
        Assert.Empty(_output.ProjectNotifications);
        Assert.Equal(new EvaluateProjectsResponse(11, new EvaluationCompletion.Cancelled()), Assert.Single(_output.Responses));
    }

    /// <summary>Covers MCPOPTIONS-061: the files that decide what an evaluation does are reported, also those that are not there yet, without the SDK's.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenProjectImportsAndLooksForFiles_ShouldReportThemAsInputs()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Inputs", """
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFramework>net10.0</TargetFramework>
                <Shared>shared</Shared>
              </PropertyGroup>
              <Import Project="$(Shared).xml" />
              <Import Project="absent.settings" Condition="Exists('absent.settings')" />
              <PropertyGroup Condition="Exists('$(MSBuildProjectDirectory)\flag.txt')">
                <DefineConstants>FLAG</DefineConstants>
              </PropertyGroup>
            </Project>
            """);
        await File.WriteAllTextAsync(_projects.PathOf("Inputs/shared.xml"), """<Project><Import Project="nested.xml" Condition="false" /></Project>""", TestContext.Current.CancellationToken);

        // Act
        EvaluatedProject project = await EvaluateOneAsync(projectPath);

        // Assert
        Assert.NotNull(project.InputFiles);
        foreach (string name in new[] { "Inputs.csproj", "shared.xml", "nested.xml", "absent.settings", "flag.txt" })
        {
            Assert.Contains(_projects.PathOf($"Inputs/{name}"), project.InputFiles);
        }
        Assert.DoesNotContain(project.InputFiles, path => path.EndsWith("Microsoft.NET.Sdk.props", StringComparison.OrdinalIgnoreCase));
    }

    /// <summary>Covers MCPOPTIONS-061: when nobody can say which files an evaluation reads, it says so, and the frontend counts every file.</summary>
    [Theory]
    [InlineData("""<PropertyGroup><Text>$([System.IO.File]::ReadAllText('$(MSBuildProjectDirectory)/version.txt'))</Text></PropertyGroup>""")]
    [InlineData("""<PropertyGroup><Above>$([MSBuild]::GetPathOfFileAbove('version.txt'))</Above></PropertyGroup>""")]
    [InlineData("""<Import Project="parts/*.xml" />""")]
    public async Task AnswerRequestAsync_WhenProjectReadsFilesThatItDoesNotName_ShouldReportNoInputs(string part)
    {
        // Arrange
        string projectPath = _projects.WriteProject(
            "Unclear",
            $"""<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net10.0</TargetFramework></PropertyGroup>{part}</Project>""",
            "version.txt");

        // Act
        EvaluatedProject project = await EvaluateOneAsync(projectPath);

        // Assert
        Assert.Null(project.InputFiles);
    }

    /// <summary>
    /// Covers MCPOPTIONS-061: elements that cannot have a condition do not keep the project from being evaluated, and its files are reported all the same.
    /// </summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenProjectHasElementsWithoutConditions_ShouldReportItsInputs()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Unconditional", """
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup><TargetFramework>net10.0</TargetFramework></PropertyGroup>
              <Choose>
                <When Condition="Exists('flag.txt')"><PropertyGroup><Flag>true</Flag></PropertyGroup></When>
                <Otherwise><PropertyGroup><Flag>false</Flag></PropertyGroup></Otherwise>
              </Choose>
              <ProjectExtensions><Note>text</Note></ProjectExtensions>
            </Project>
            """);

        // Act
        EvaluatedProject project = await EvaluateOneAsync(projectPath);

        // Assert
        Assert.NotNull(project.InputFiles);
        Assert.Contains(_projects.PathOf("Unconditional/flag.txt"), project.InputFiles);
    }

    private async Task<EvaluatedProject> EvaluateOneAsync(string projectPath)
    {
        await AnswerAsync([projectPath], CancellationToken.None);
        ProjectEvaluatedNotification notification = Assert.Single(_output.ProjectNotifications);
        Assert.Equal(projectPath, notification.ProjectPath);
        return Assert.IsType<ProjectEvaluationOutcome.Evaluated>(notification.Outcome).Project;
    }

    private Task AnswerAsync(string[] projectPaths, CancellationToken cancellationToken, string? configuration = null, string? platform = null)
    {
        HostSession session = new(TextReader.Null, _output.Writer, TextWriter.Null);
        return session.AnswerRequestAsync(new EvaluateProjectsRequest(11, _projects.SolutionPath, projectPaths, configuration, platform), cancellationToken);
    }
}
