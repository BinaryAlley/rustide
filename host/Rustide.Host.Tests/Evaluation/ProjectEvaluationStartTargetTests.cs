using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Evaluation;

/// <summary>
/// End-to-end tests of what project evaluation says about starting the program that a project builds (STARTBAR-015): real
/// MSBuild, from the .NET SDK the host locates, on hand-written projects.
/// </summary>
public sealed class ProjectEvaluationStartTargetTests : IDisposable
{
    private readonly SampleProjects _projects = new();

    public void Dispose() => _projects.Dispose();

    /// <summary>Covers STARTBAR-015: a project that builds no program has no start target.</summary>
    [Theory]
    [InlineData("")]
    [InlineData("<OutputType>Library</OutputType>")]
    public async Task AnswerRequestAsync_WhenProjectBuildsALibrary_ShouldReportNoStartTarget(string properties)
    {
        // Arrange
        string projectPath = _projects.WriteProject("Plain", SdkProject(properties));

        // Act
        EvaluatedProject project = await EvaluateAsync(projectPath);

        // Assert
        Assert.Null(project.StartTarget);
    }

    /// <summary>Covers STARTBAR-015: a console program is started from the folder it is built into, and what is started names what the project builds.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenProjectBuildsAConsoleProgram_ShouldReportHowItIsStarted()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Tool", SdkProject("<OutputType>Exe</OutputType>"));

        // Act
        EvaluatedProject project = await EvaluateAsync(projectPath);

        // Assert
        StartTarget target = Assert.IsType<StartTarget>(project.StartTarget);
        Assert.True(target.IsConsoleProgram);
        Assert.True(Path.IsPathFullyQualified(target.WorkingDirectory), target.WorkingDirectory);
        Assert.StartsWith(_projects.PathOf("Tool/bin"), target.WorkingDirectory, StringComparison.OrdinalIgnoreCase);
        string[] started = [target.Command, .. target.Arguments];
        Assert.Contains(started, part => Path.GetFileNameWithoutExtension(part) == "Tool" && part.StartsWith(target.WorkingDirectory, StringComparison.OrdinalIgnoreCase));
        Assert.DoesNotContain(started, string.IsNullOrWhiteSpace);
    }

    /// <summary>Covers STARTBAR-015: a program with windows of its own is told from a console program.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenProjectBuildsAProgramWithWindows_ShouldReportThatItWantsNoConsole()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Windowed", SdkProject("<OutputType>WinExe</OutputType>"));

        // Act
        EvaluatedProject project = await EvaluateAsync(projectPath);

        // Assert
        Assert.False(Assert.IsType<StartTarget>(project.StartTarget).IsConsoleProgram);
    }

    /// <summary>Covers STARTBAR-015: the arguments that the project names for a start follow, each as one argument.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenProjectNamesStartArguments_ShouldReportEachAsOneArgument()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Tool", SdkProject("<OutputType>Exe</OutputType><StartArguments>--name \"two words\" last</StartArguments>"));

        // Act
        EvaluatedProject project = await EvaluateAsync(projectPath);

        // Assert
        StartTarget target = Assert.IsType<StartTarget>(project.StartTarget);
        Assert.Equal(["--name", "two words", "last"], target.Arguments.TakeLast(3));
    }

    /// <summary>Covers STARTBAR-015: the working directory that the project names counts from the project's folder.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenProjectNamesARunWorkingDirectory_ShouldReportItFromTheProjectFolder()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Tool", SdkProject("<OutputType>Exe</OutputType><RunWorkingDirectory>data</RunWorkingDirectory>"));

        // Act
        EvaluatedProject project = await EvaluateAsync(projectPath);

        // Assert
        Assert.Equal(_projects.PathOf("Tool/data"), Assert.IsType<StartTarget>(project.StartTarget).WorkingDirectory);
    }

    /// <summary>Covers STARTBAR-015: a web project starts in its own folder, from where it finds its files.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenProjectIsAWebProject_ShouldReportItsOwnFolderAsTheWorkingDirectory()
    {
        // Act
        EvaluatedProject project = await EvaluateAsync(_projects.WebProjectPath);

        // Assert
        StartTarget target = Assert.IsType<StartTarget>(project.StartTarget);
        Assert.Equal(Path.GetDirectoryName(_projects.WebProjectPath), target.WorkingDirectory);
        Assert.True(target.IsConsoleProgram);
    }

    /// <summary>Covers STARTBAR-015 and BUILDCONFIG-021: what is started is what the chosen configuration builds.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenAnotherConfigurationIsChosen_ShouldReportTheProgramOfThatConfiguration()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Tool", SdkProject("<OutputType>Exe</OutputType>"));
        StartTarget debug = Assert.IsType<StartTarget>((await EvaluateAsync(projectPath, "Debug")).StartTarget);

        // Act
        EvaluatedProject project = await EvaluateAsync(projectPath, "Release");

        // Assert
        StartTarget release = Assert.IsType<StartTarget>(project.StartTarget);
        Assert.NotEqual(debug.WorkingDirectory, release.WorkingDirectory);
        Assert.Contains("Release", release.WorkingDirectory, StringComparison.Ordinal);
    }

    /// <summary>
    /// Covers STARTBAR-015 and BUILDCONFIG-021: a project that is read again in the solution's pair Debug and Any CPU, which it calls Debug and AnyCPU
    /// itself, is what it was at first: its program is where a build puts it, and what it says for that pair alone holds.
    /// </summary>
    [Theory]
    [InlineData("Any CPU")]
    [InlineData("any cpu")]
    [InlineData("AnyCPU")]
    public async Task AnswerRequestAsync_WhenThePairOfTheSolutionIsTheUsualOne_ShouldReportWhatWasReportedWithoutAPair(string platform)
    {
        // Arrange
        string projectPath = _projects.WriteProject("Tool", """
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup><TargetFramework>net10.0</TargetFramework><OutputType>Exe</OutputType></PropertyGroup>
              <PropertyGroup Condition="'$(Configuration)|$(Platform)' == 'Debug|AnyCPU'"><RootNamespace>OfTheUsualPair</RootNamespace></PropertyGroup>
            </Project>
            """);
        EvaluatedProject first = await EvaluateAsync(projectPath);

        // Act
        EvaluatedProject again = await EvaluateAsync(projectPath, "Debug", platform);

        // Assert
        StartTarget expected = Assert.IsType<StartTarget>(first.StartTarget);
        StartTarget actual = Assert.IsType<StartTarget>(again.StartTarget);
        Assert.Equal((expected.Command, expected.WorkingDirectory), (actual.Command, actual.WorkingDirectory));
        Assert.Equal(expected.Arguments, actual.Arguments);
        Assert.Equal("OfTheUsualPair", first.RootNamespace);
        Assert.Equal(first.RootNamespace, again.RootNamespace);
    }

    /// <summary>Covers STARTBAR-015: a platform that is not the usual one counts, so the program is where a build for it puts it.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenAnotherPlatformIsChosen_ShouldReportTheProgramOfThatPlatform()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Tool", SdkProject("<OutputType>Exe</OutputType>"));

        // Act
        EvaluatedProject project = await EvaluateAsync(projectPath, "Debug", "x64");

        // Assert
        Assert.StartsWith(_projects.PathOf("Tool/bin/x64/Debug"), Assert.IsType<StartTarget>(project.StartTarget).WorkingDirectory, StringComparison.OrdinalIgnoreCase);
    }

    private static string SdkProject(string properties) =>
        $"""<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net10.0</TargetFramework>{properties}</PropertyGroup></Project>""";

    private async Task<EvaluatedProject> EvaluateAsync(string projectPath, string? configuration = null, string? platform = null)
    {
        HostOutput output = new();
        HostSession session = new(TextReader.Null, output.Writer, TextWriter.Null);
        await session.AnswerRequestAsync(new EvaluateProjectsRequest(11, _projects.SolutionFolder, [projectPath], configuration, platform), CancellationToken.None);
        ProjectEvaluatedNotification notification = Assert.Single(output.ProjectNotifications);
        return Assert.IsType<ProjectEvaluationOutcome.Evaluated>(notification.Outcome).Project;
    }
}
