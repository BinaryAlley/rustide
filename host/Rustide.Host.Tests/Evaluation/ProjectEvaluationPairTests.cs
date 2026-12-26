using Rustide.Host.Building;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Evaluation;

/// <summary>
/// End-to-end tests of the configuration and platform in which projects are evaluated (BUILDCONFIG-023 to BUILDCONFIG-025): real MSBuild on solution files
/// of both formats. The projects say in their root namespace, and in a file of their own for each pair, which pair they were evaluated in.
/// </summary>
public sealed class ProjectEvaluationPairTests : IDisposable
{
    private const ulong RequestId = 11;

    private static readonly string[] UsualPairs = ["Debug|Any CPU", "Debug|x64", "Release|Any CPU", "Release|x64"];

    private readonly BuildSolution _solution = new();

    public void Dispose() => _solution.Dispose();

    /// <summary>
    /// Covers BUILDCONFIG-023 and BUILDCONFIG-024: a project is evaluated in the pair that the solution file gives it, also when it is not built in it. Its
    /// properties, its files and its start target are those of that pair.
    /// </summary>
    [Theory]
    [InlineData("another platform", "slnx", "Release", "AnyCPU", true)]
    [InlineData("another platform", "sln", "Release", "AnyCPU", true)]
    [InlineData("another configuration", "slnx", "Debug", "x64", true)]
    [InlineData("another configuration", "sln", "Debug", "x64", true)]
    [InlineData("another pair", "slnx", "Debug", "AnyCPU", true)]
    [InlineData("another pair", "sln", "Debug", "AnyCPU", true)]
    [InlineData("a pair whose names the solution does not have", "slnx", "Shipping", "x86", true)]
    [InlineData("a pair whose names the solution does not have", "sln", "Shipping", "x86", true)]
    [InlineData("another pair, not built", "slnx", "Debug", "AnyCPU", false)]
    [InlineData("another pair, not built", "sln", "Debug", "AnyCPU", false)]
    [InlineData("the pair of the same names", "slnx", "Release", "x64", true)]
    [InlineData("the pair of the same names", "sln", "Release", "x64", true)]
    public async Task AnswerRequestAsync_WhenTheSolutionFileGivesTheProjectAPair_ShouldEvaluateItInThatPair(
        string mappedTo, string format, string configuration, string platform, bool isBuilt)
    {
        // Arrange
        string projectPath = WriteProgram("Tool");
        string solutionPath = WriteSolution(format, UsualPairs, ["Tool"], new PairMapping("Tool", "Release|x64", configuration, platform, isBuilt));

        // Act
        EvaluatedProject project = await EvaluateAsync(solutionPath, projectPath, "Release", "x64");

        // Assert
        AssertPair(configuration, platform, project, $"mapped to {mappedTo} in a file of the format {format}");
    }

    /// <summary>Covers BUILDCONFIG-023: the names of the pair are compared with those of the solution file ignoring case.</summary>
    [Theory]
    [InlineData("slnx")]
    [InlineData("sln")]
    public async Task AnswerRequestAsync_WhenThePairIsWrittenInAnotherCase_ShouldFindWhatTheSolutionFileSays(string format)
    {
        // Arrange
        string projectPath = WriteProgram("Tool");
        string solutionPath = WriteSolution(format, UsualPairs, ["Tool"], new PairMapping("Tool", "Release|x64", "Debug", "AnyCPU"));

        // Act
        EvaluatedProject project = await EvaluateAsync(solutionPath, projectPath, "release", "X64");

        // Assert
        AssertPair("Debug", "AnyCPU", project, format);
    }

    /// <summary>
    /// Covers BUILDCONFIG-024: a project of which the solution file says nothing, or that is not in it, has the pair of the same names, with <c>AnyCPU</c>
    /// for "Any CPU".
    /// </summary>
    [Theory]
    [InlineData("a project that is not in it", "slnx", "Outside", "Release", "x64", "x64")]
    [InlineData("a project that is not in it", "sln", "Outside", "Release", "x64", "x64")]
    [InlineData("a project that is not in it, for Any CPU", "slnx", "Outside", "Release", "Any CPU", "AnyCPU")]
    [InlineData("a project that is not in it, for Any CPU", "sln", "Outside", "Release", "Any CPU", "AnyCPU")]
    [InlineData("a project without a pair", "sln", "Silent", "Release", "x64", "x64")]
    [InlineData("a project without a pair, for Any CPU", "sln", "Silent", "Release", "Any CPU", "AnyCPU")]
    [InlineData("a configuration that the solution lacks", "slnx", "Tool", "Shipping", "x64", "x64")]
    [InlineData("a configuration that the solution lacks", "sln", "Tool", "Shipping", "x64", "x64")]
    [InlineData("a platform that the solution lacks", "slnx", "Tool", "Release", "ARM64", "ARM64")]
    [InlineData("a platform that the solution lacks", "sln", "Tool", "Release", "ARM64", "ARM64")]
    public async Task AnswerRequestAsync_WhenTheSolutionFileSaysNothing_ShouldEvaluateInThePairOfTheSameNames(
        string silentAbout, string format, string name, string configuration, string platform, string projectPlatform)
    {
        // Arrange
        string projectPath = WriteProgram(name);
        PairMapping[] mappings = [.. UsualPairs.Select(pair => new PairMapping("Tool", pair, "Debug", "x86"))];
        string solutionPath = WriteSolution(format, UsualPairs, ["Tool", "Silent"], mappings);

        // Act
        EvaluatedProject project = await EvaluateAsync(solutionPath, projectPath, configuration, platform);

        // Assert
        AssertPair(configuration, projectPlatform, project, $"a file of the format {format} says nothing about {silentAbout}");
    }

    /// <summary>
    /// Covers BUILDCONFIG-024: a solution file that cannot be read does not keep the projects from being evaluated, in the pair of the same names, and what is
    /// told about the projects says nothing of the file.
    /// </summary>
    [Theory]
    [InlineData("missing", "slnx", null)]
    [InlineData("missing", "sln", null)]
    [InlineData("empty", "slnx", "")]
    [InlineData("empty", "sln", "")]
    [InlineData("cut off", "slnx", "<Solution><Secret")]
    [InlineData("cut off", "sln", "Microsoft Visual Studio Solution File, Format Version 12.00\nProject(\"Secret")]
    [InlineData("of another kind", "slnx", "Secret \0 text")]
    [InlineData("of another kind", "sln", "Secret \0 text")]
    [InlineData("of a format that nobody knows", "txt", "Secret")]
    public async Task AnswerRequestAsync_WhenTheSolutionFileCannotBeRead_ShouldEvaluateInThePairOfTheSameNames(string state, string format, string? text)
    {
        // Arrange
        string projectPath = WriteProgram("Tool");
        string solutionPath = _solution.PathOf($"Hidden.{format}");
        if (text is not null)
        {
            _solution.WriteFile($"Hidden.{format}", text);
        }

        // Act
        HostOutput output = await AnswerAsync(new EvaluateProjectsRequest(RequestId, solutionPath, [projectPath], "Release", "Any CPU"));

        // Assert
        Assert.Equal(new EvaluateProjectsResponse(RequestId, new EvaluationCompletion.Completed()), Assert.Single(output.Responses));
        AssertPair("Release", "AnyCPU", Evaluated(output, projectPath), $"the file is {state}");
        Assert.DoesNotContain("Hidden", output.Text, StringComparison.Ordinal);
        Assert.DoesNotContain("Secret", output.Text, StringComparison.Ordinal);
    }

    /// <summary>
    /// Covers BUILDCONFIG-020 and BUILDCONFIG-025: a request without a configuration or a platform is one for the default of the solution, so the project has
    /// the pair that the solution file gives it there, and not its own default.
    /// </summary>
    [Theory]
    [InlineData("the usual default", "slnx", "Release|Any CPU;Debug|Any CPU", "Debug|Any CPU", null, null)]
    [InlineData("the usual default", "sln", "Release|Any CPU;Debug|Any CPU", "Debug|Any CPU", null, null)]
    [InlineData("the solution's first names", "slnx", "Release|x64;Staging|x64", "Release|x64", null, null)]
    [InlineData("the solution's first names", "sln", "Staging|x64;Release|x64", "Staging|x64", null, null)]
    [InlineData("the default platform", "slnx", "Debug|x64;Staging|x64", "Staging|x64", "Staging", null)]
    [InlineData("the default configuration", "sln", "Debug|x64;Debug|ARM64", "Debug|ARM64", null, "ARM64")]
    public async Task AnswerRequestAsync_WhenTheRequestLeavesOutNamesOfThePair_ShouldTakeTheDefaultOfTheSolution(
        string leftOut, string format, string pairs, string defaultPair, string? configuration, string? platform)
    {
        // Arrange
        string projectPath = WriteProgram("Tool");
        string solutionPath = WriteSolution(format, pairs.Split(';'), ["Tool"], new PairMapping("Tool", defaultPair, "Shipping", "x86"));

        // Act
        EvaluatedProject project = await EvaluateAsync(solutionPath, projectPath, configuration, platform);

        // Assert
        AssertPair("Shipping", "x86", project, $"{leftOut} of a file of the format {format}");
    }

    /// <summary>
    /// Covers BUILDCONFIG-025: for a folder that is open without a solution, the path is that of the project itself, which is evaluated in the pair of the
    /// same names.
    /// </summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenThePathIsTheProjectItself_ShouldEvaluateItInThePairOfTheSameNames()
    {
        // Arrange
        string projectPath = WriteProgram("Tool");

        // Act
        EvaluatedProject project = await EvaluateAsync(projectPath, projectPath, "Release", "Any CPU");

        // Assert
        AssertPair("Release", "AnyCPU", project, "a project without a solution");
    }

    /// <summary>Covers BUILDCONFIG-024: the solution file counts as it is on the disk when the projects are evaluated, also when a host has read it before.</summary>
    [Theory]
    [InlineData("slnx")]
    [InlineData("sln")]
    public async Task AnswerRequestAsync_WhenTheSolutionFileHasChanged_ShouldGoByWhatItSaysNow(string format)
    {
        // Arrange
        string projectPath = WriteProgram("Tool");
        HostOutput output = new();
        HostSession session = new(TextReader.Null, output.Writer, TextWriter.Null);
        string solutionPath = WriteSolution(format, UsualPairs, ["Tool"], new PairMapping("Tool", "Release|x64", "Shipping", "x86"));
        EvaluateProjectsRequest request = new(RequestId, solutionPath, [projectPath], "Release", "x64");
        await session.AnswerRequestAsync(request, TestContext.Current.CancellationToken);
        WriteSolution(format, UsualPairs, ["Tool"], new PairMapping("Tool", "Release|x64", "Debug", "AnyCPU"));

        // Act
        await session.AnswerRequestAsync(request, TestContext.Current.CancellationToken);

        // Assert
        EvaluatedProject[] projects = [.. output.ProjectNotifications.Select(notification => Assert.IsType<ProjectEvaluationOutcome.Evaluated>(notification.Outcome).Project)];
        Assert.Equal(["Shipping.x86", "Debug.AnyCPU"], projects.Select(project => project.RootNamespace));
    }

    /// <summary>Covers BUILDCONFIG-024 for a project with several target frameworks, which is evaluated for each of them: always in its own pair.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenTheProjectHasSeveralTargetFrameworks_ShouldKeepItsPairForEach()
    {
        // Arrange: the lowest language version is that of the second framework, in the pair of the project alone.
        string projectPath = _solution.WriteFile("Tool/Tool.csproj", $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFrameworks>{BuildSolution.TargetFramework};net10.0</TargetFrameworks>
                <RootNamespace>$(Configuration).$(Platform)</RootNamespace>
                <LangVersion>13.0</LangVersion>
              </PropertyGroup>
              <PropertyGroup Condition="'$(TargetFramework)|$(Configuration)|$(Platform)' == 'net10.0|Debug|AnyCPU'"><LangVersion>8.0</LangVersion></PropertyGroup>
            </Project>
            """);
        string solutionPath = WriteSolution("slnx", UsualPairs, ["Tool"], new PairMapping("Tool", "Release|x64", "Debug", "AnyCPU"));

        // Act
        EvaluatedProject project = await EvaluateAsync(solutionPath, projectPath, "Release", "x64");

        // Assert
        Assert.Equal(("Debug.AnyCPU", "8.0"), (project.RootNamespace, project.LanguageVersion));
    }

    /// <summary>
    /// Covers BUILDCONFIG-024, "in one place": each of several projects of one request is evaluated in the pair in which a build of the solution has it,
    /// whatever the solution file says about it.
    /// </summary>
    [Theory]
    [InlineData("slnx", "Release", "x64")]
    [InlineData("sln", "Release", "x64")]
    [InlineData("slnx", "Debug", "Any CPU")]
    [InlineData("sln", "Debug", "Any CPU")]
    [InlineData("slnx", null, null)]
    [InlineData("sln", null, null)]
    public async Task AnswerRequestAsync_WhenThereAreSeveralProjects_ShouldEvaluateEachInThePairThatABuildHasForIt(string format, string? configuration, string? platform)
    {
        // Arrange
        string[] names = ["Mapped", "Left", "Same", "Silent"];
        string[] projectPaths = [.. names.Select(WriteProgram)];
        string solutionPath = WriteSolution(
            format,
            UsualPairs,
            names,
            new PairMapping("Mapped", "Release|x64", "Debug", "AnyCPU"),
            new PairMapping("Mapped", "Debug|Any CPU", "Release", "x64"),
            new PairMapping("Left", "Release|x64", "Shipping", "x86", IsBuilt: false),
            new PairMapping("Left", "Debug|Any CPU", "Shipping", "x86", IsBuilt: false),
            new PairMapping("Same", "Release|x64", "Release", "x64"),
            new PairMapping("Same", "Debug|Any CPU", "Debug", "AnyCPU"));

        // Act
        HostOutput output = await AnswerAsync(new EvaluateProjectsRequest(RequestId, solutionPath, projectPaths, configuration, platform));

        // Assert
        BuildPlan plan = BuildPlan.ReadForRestoring(solutionPath, configuration, platform, TestContext.Current.CancellationToken);
        Assert.Equal(names.Length, plan.Projects.Count);
        Assert.Equal(
            plan.Projects.Select(project => $"{Path.GetFileName(project.Path)}: {project.Configuration}.{project.Platform}").Order(),
            projectPaths.Select(path => $"{Path.GetFileName(path)}: {Evaluated(output, path).RootNamespace}").Order());
    }

    /// <summary>
    /// Covers BUILDCONFIG-024 and STARTBAR-015: what an evaluation names as the program to start is the file that a build of the same solution in the same
    /// pair has made.
    /// </summary>
    [Theory]
    [InlineData("slnx", "Release", "x64")]
    [InlineData("sln", "Release", "x64")]
    [InlineData("slnx", null, null)]
    public async Task AnswerRequestAsync_WhenTheSolutionWasBuilt_ShouldNameTheFileThatTheBuildMade(string format, string? configuration, string? platform)
    {
        // Arrange
        string projectPath = WriteProgram("Tool");
        PairMapping[] mappings = [new("Tool", "Release|x64", "Debug", "AnyCPU"), new("Tool", "Debug|Any CPU", "Release", "x64")];
        string solutionPath = WriteSolution(format, UsualPairs, ["Tool"], mappings);
        BuildReport report;
        using (BuildProgram program = new())
        {
            report = await program.BuildAsync(BuildProgram.RequestFor(_solution) with { SolutionPath = solutionPath, Configuration = configuration, Platform = platform });
        }

        // Act
        EvaluatedProject project = await EvaluateAsync(solutionPath, projectPath, configuration, platform);

        // Assert
        Assert.Equal("succeeded", report.Response.Outcome);
        StartTarget target = Assert.IsType<StartTarget>(project.StartTarget);
        string started = Assert.Single([target.Command, .. target.Arguments], part => Path.GetFileNameWithoutExtension(part) == "Tool");
        Assert.True(File.Exists(started), $"the build did not make {started}");
    }

    /// <summary>
    /// Covers BUILDCONFIG-025: a request with a path that is not absolute, of the solution or of one of the projects, is refused: the answer says so, and
    /// nothing is evaluated.
    /// </summary>
    [Theory]
    [InlineData("an empty path", "")]
    [InlineData("a name", "Shop.slnx")]
    [InlineData("a path from the current folder", "./Shop.slnx")]
    [InlineData("a path that leads out of the current folder", "../Shop.slnx")]
    [InlineData("a path from the current folder of a drive", "C:Shop.slnx")]
    public async Task AnswerRequestAsync_WhenAPathIsNotAbsolute_ShouldRefuseTheRequest(string kind, string relativePath)
    {
        // Arrange
        string projectPath = WriteProgram("Tool");
        (string Field, EvaluateProjectsRequest Request)[] requests =
        [
            ("solutionPath", new(RequestId, relativePath, [projectPath], "Release", "Any CPU")),
            ("projectPaths", new(RequestId, _solution.SolutionPath, [projectPath, relativePath], "Release", "Any CPU")),
        ];

        foreach ((string field, EvaluateProjectsRequest request) in requests)
        {
            // Act
            HostOutput output = await AnswerAsync(request);

            // Assert
            EvaluationCompletion completion = Assert.Single(output.Responses).Completion;
            Assert.True(completion is EvaluationCompletion.Failed, $"{kind} in {field}: the request ended as {completion}");
            Assert.Contains("absolute", ((EvaluationCompletion.Failed)completion).Message, StringComparison.OrdinalIgnoreCase);
            Assert.Empty(output.ProjectNotifications);
        }
    }

    private static EvaluatedProject Evaluated(HostOutput output, string projectPath)
    {
        ProjectEvaluatedNotification notification = Assert.Single(output.ProjectNotifications, notification => notification.ProjectPath == projectPath);
        return Assert.IsType<ProjectEvaluationOutcome.Evaluated>(notification.Outcome).Project;
    }

    private static async Task<HostOutput> AnswerAsync(EvaluateProjectsRequest request)
    {
        HostOutput output = new();
        await new HostSession(TextReader.Null, output.Writer, TextWriter.Null).AnswerRequestAsync(request, TestContext.Current.CancellationToken);
        return output;
    }

    private static async Task<EvaluatedProject> EvaluateAsync(string solutionPath, string projectPath, string? configuration, string? platform) =>
        Evaluated(await AnswerAsync(new EvaluateProjectsRequest(RequestId, solutionPath, [projectPath], configuration, platform)), projectPath);

    // The properties, the files and the start target must all be those of the one pair. The usual platform has no folder of its own.
    private void AssertPair(string configuration, string platform, EvaluatedProject project, string place)
    {
        string folder = platform == "AnyCPU" ? $"/bin/{configuration}/" : $"/bin/{platform}/{configuration}/";
        string startFolder = Assert.IsType<StartTarget>(project.StartTarget).WorkingDirectory.Replace('\\', '/') + "/";
        string[] ownFiles = [.. project.Items.Select(item => Path.GetFileName(item.Path)).Where(name => name.EndsWith(".pair", StringComparison.Ordinal))];
        Assert.True(project.RootNamespace == $"{configuration}.{platform}", $"{place}: evaluated in {project.RootNamespace} instead of {configuration}.{platform}");
        Assert.Equal([$"{configuration}.{platform}.pair"], ownFiles);
        Assert.Contains(folder, startFolder[_solution.Folder.Length..], StringComparison.OrdinalIgnoreCase);
    }

    private string WriteSolution(string format, string[] pairs, string[] projects, params PairMapping[] mappings) =>
        _solution.WriteFile($"Shop.{format}", MappedSolutionFile.TextOf(format, pairs, projects, mappings));

    // Writes a program whose root namespace and one file are named after the pair it is evaluated in, and returns the path of its project.
    private string WriteProgram(string name)
    {
        _solution.WriteFile($"{name}/Program.cs", "internal static class Program { private static void Main() { } }");
        return _solution.WriteFile($"{name}/{name}.csproj", $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFramework>{BuildSolution.TargetFramework}</TargetFramework>
                <OutputType>Exe</OutputType>
                <RootNamespace>$(Configuration).$(Platform)</RootNamespace>
              </PropertyGroup>
              <ItemGroup><None Include="$(Configuration).$(Platform).pair" /></ItemGroup>
            </Project>
            """);
    }
}
