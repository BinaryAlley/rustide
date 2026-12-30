using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Evaluation;

/// <summary>
/// Tests for container projects that are broken, name files elsewhere or say that they are C# projects: SETREE-046 and SETREE-047 of
/// specs/solution-explorer/tree.md. Real MSBuild reads them. Nothing in them needs a container engine.
/// </summary>
public sealed class ContainerProjectLimitsTests : IDisposable
{
    private readonly SampleProjects _projects = new();
    private readonly HostOutput _output = new();

    public void Dispose() => _projects.Dispose();

    /// <summary>SETREE-046: a container project that cannot be read is said to be broken, and the others of the solution are evaluated all the same.</summary>
    [Theory]
    [InlineData("nothing", "")]
    [InlineData("no XML", "services:\n  web:\n    image: shop\n")]
    [InlineData("cut off", "<Project><ItemGroup><None Include=\"compose.yml\"")]
    [InlineData("another document", "<Compose><None Include=\"compose.yml\" /></Compose>")]
    [InlineData("an unclear property", "<Project><PropertyGroup><Name>$([System.IO.File]::Nothing('x'))</Name></PropertyGroup></Project>")]
    public async Task AnswerRequestAsync_WhenAContainerProjectIsBroken_ShouldReportItAsFailedAndTheOthersAsTheyAre(string brokenCase, string content)
    {
        // Arrange
        _projects.WriteFile("Compose/Compose.dcproj", content);
        string projectPath = _projects.PathOf("Compose/Compose.dcproj");

        // Act
        await AnswerAsync([projectPath, _projects.LibraryProjectPath]);

        // Assert
        Assert.Equal(2, _output.ProjectNotifications.Count);
        ProjectEvaluationOutcome.Failed failed = Assert.IsType<ProjectEvaluationOutcome.Failed>(OutcomeOf(projectPath));
        Assert.False(string.IsNullOrWhiteSpace(failed.Message), brokenCase);
        Assert.IsType<ProjectEvaluationOutcome.Evaluated>(OutcomeOf(_projects.LibraryProjectPath));
    }

    /// <summary>SETREE-046: files outside of the folder of the project are named and neither read, made nor changed.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenAContainerProjectNamesFilesOutside_ShouldOnlyNameThem()
    {
        // Arrange
        _projects.WriteFile("Elsewhere/secret.yml", "secret-7301");
        _projects.WriteFile(
            "Compose/Compose.dcproj",
            """
            <Project>
              <ItemGroup>
                <None Include="..\Elsewhere\secret.yml" />
                <None Include="..\Elsewhere\missing.yml" />
                <None Include="compose.yml"><DependentUpon>..\Elsewhere\secret.yml</DependentUpon></None>
              </ItemGroup>
            </Project>
            """);
        string[] before = Everything();

        // Act
        await AnswerAsync([_projects.PathOf("Compose/Compose.dcproj")]);

        // Assert
        EvaluatedProject project = Assert.IsType<ProjectEvaluationOutcome.Evaluated>(OutcomeOf(_projects.PathOf("Compose/Compose.dcproj"))).Project;
        string[] expected = [_projects.PathOf("Elsewhere/secret.yml"), _projects.PathOf("Elsewhere/missing.yml"), _projects.PathOf("Compose/compose.yml")];
        Assert.Equal(expected.Order(StringComparer.Ordinal), project.Items.Select(item => item.Path).Order(StringComparer.Ordinal));
        Assert.Equal(before, Everything());
        Assert.Equal("secret-7301", File.ReadAllText(_projects.PathOf("Elsewhere/secret.yml")));
    }

    /// <summary>
    /// SETREE-047: in any letter case of the ending, tests are not looked for in a container project that has the properties and the packages of a test project,
    /// also when it is one that can be built and run.
    /// </summary>
    [Theory]
    [InlineData("Compose/Compose.dcproj", "")]
    [InlineData("Compose/Compose.DCPROJ", "")]
    [InlineData("Compose/Compose.DcProj", " Sdk=\"Microsoft.NET.Sdk\"")]
    public async Task Run_WhenAContainerProjectHasEverythingOfATestProject_ShouldNotCountItAmongTheTestProjects(string container, string sdk)
    {
        // Arrange
        using BuildSolution solution = new(container, "Shop.Later/Shop.Later.csproj");
        solution.WriteFile(
            "Directory.Build.props",
            """
            <Project>
              <PropertyGroup><IsTestProject>true</IsTestProject><IsTestingPlatformApplication>true</IsTestingPlatformApplication><OutputType>Exe</OutputType></PropertyGroup>
              <ItemGroup><PackageReference Include="Microsoft.NET.Test.Sdk" Version="1.0.0" /></ItemGroup>
            </Project>
            """);
        solution.WriteFile(
            container,
            $"<Project{sdk}><PropertyGroup><TargetFramework>{BuildSolution.TargetFramework}</TargetFramework></PropertyGroup><Import Project=\"../Directory.Build.props\" Condition=\"'$(IsTestProject)' == ''\" /></Project>");
        solution.WriteLibrary("Shop.Later", "public class Nothing;");

        // Act
        TestReport report = await TestProgram.RunAsync(solution.SolutionPath, projects: null);

        // Assert
        Assert.DoesNotContain(report.RunResponse.NotBuiltProjectPaths, path => path.EndsWith(".dcproj", StringComparison.OrdinalIgnoreCase));
        Assert.Contains(solution.PathOf("Shop.Later/Shop.Later.csproj"), report.RunResponse.NotBuiltProjectPaths);
        Assert.Empty(report.Results);
    }

    private ProjectEvaluationOutcome OutcomeOf(string projectPath) =>
        Assert.Single(_output.ProjectNotifications, notification => notification.ProjectPath == projectPath).Outcome;

    private string[] Everything() => [.. Directory.EnumerateFileSystemEntries(_projects.SolutionFolder, "*", SearchOption.AllDirectories).Order(StringComparer.Ordinal)];

    private Task AnswerAsync(string[] projectPaths)
    {
        HostSession session = new(TextReader.Null, _output.Writer, TextWriter.Null);
        return session.AnswerRequestAsync(new EvaluateProjectsRequest(11, _projects.SolutionPath, projectPaths, null, null), CancellationToken.None);
    }
}
