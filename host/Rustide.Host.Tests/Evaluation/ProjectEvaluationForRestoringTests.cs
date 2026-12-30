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

    /// <summary>
    /// Covers RESTORE-053: a project may name as many files as the protocol allows. With one more the host names none, which says that they
    /// are not known, and the project is evaluated all the same.
    /// </summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenAProjectImportsMoreFilesThanMayBeNamed_ShouldNameNone()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Many", """
            <Project Sdk="Microsoft.NET.Sdk">
              <Import Project="imported/*.props" />
              <PropertyGroup><TargetFramework>net10.0</TargetFramework></PropertyGroup>
            </Project>
            """);
        WriteImports(0, 1);
        RestoreFiles? withOne = await EvaluateAsync(projectPath);
        Assert.NotNull(withOne);
        int countAtTheLimit = 10_000 - withOne.Inputs.Count + 1;
        WriteImports(1, countAtTheLimit);

        // Act
        RestoreFiles? atTheLimit = await EvaluateAsync(projectPath);
        WriteImports(countAtTheLimit, countAtTheLimit + 1);
        RestoreFiles? beyondIt = await EvaluateAsync(projectPath);

        // Assert
        Assert.Equal((10_000, 0), (atTheLimit?.Inputs.Count, beyondIt?.Inputs.Count));
        Assert.Equal(withOne.Folder, beyondIt?.Folder);
    }

    /// <summary>
    /// Covers NUGET-057: the file with the versions of the packages is named when the project follows it, and not when there is none, when the project
    /// does not import it, or when it only lies there.
    /// </summary>
    [Theory]
    [InlineData("true", "", true)]
    [InlineData("false", "", false)]
    [InlineData("true", "<ManagePackageVersionsCentrally>false</ManagePackageVersionsCentrally>", false)]
    [InlineData("true", "<ImportDirectoryPackagesProps>false</ImportDirectoryPackagesProps><ManagePackageVersionsCentrally>true</ManagePackageVersionsCentrally>", false)]
    public async Task AnswerRequestAsync_WhenAFileHasTheVersionsOfThePackages_ShouldNameItOnlyWhenTheProjectFollowsIt(string isManaged, string ownProperties, bool isNamed)
    {
        // Arrange
        string projectPath = _projects.WriteProject("Following", $"""
            <Project>
              <PropertyGroup>{ownProperties}</PropertyGroup>
              <Import Project="Sdk.props" Sdk="Microsoft.NET.Sdk" />
              <PropertyGroup><TargetFramework>net10.0</TargetFramework>{ownProperties}</PropertyGroup>
              <Import Project="Sdk.targets" Sdk="Microsoft.NET.Sdk" />
            </Project>
            """);
        string central = Write("Following/Directory.Packages.props", $"<Project><PropertyGroup><ManagePackageVersionsCentrally>{isManaged}</ManagePackageVersionsCentrally></PropertyGroup></Project>");

        // Act
        RestoreFiles? files = await EvaluateAsync(projectPath);

        // Assert
        Assert.NotNull(files);
        Assert.Equal(isNamed ? central : null, files.CentralVersionsFile);
    }

    /// <summary>Covers RESTORE-053: a file that is imported twice, also under another spelling of its path, is named once.</summary>
    [Fact]
    public async Task AnswerRequestAsync_WhenAFileIsImportedTwice_ShouldReportItOnce()
    {
        // Arrange
        string shared = Write("shared/Own.props", "<Project />");
        string projectPath = _projects.WriteProject("Twice", """
            <Project Sdk="Microsoft.NET.Sdk">
              <Import Project="../shared/Own.props" />
              <Import Project="../Twice/../shared/./Own.props" />
              <PropertyGroup><TargetFramework>net10.0</TargetFramework></PropertyGroup>
            </Project>
            """);

        // Act
        RestoreFiles? files = await EvaluateAsync(projectPath);

        // Assert
        Assert.NotNull(files);
        Assert.Single(files.Inputs, input => input == shared);
        Assert.Equal(files.Inputs.Count, files.Inputs.Distinct().Count());
        Assert.All(files.Inputs, input => Assert.True(Path.IsPathFullyQualified(input), input));
    }

    /// <summary>
    /// Covers RESTORE-053: a project can say anything about the folder for its packages. What the host names is an absolute path or nothing,
    /// and the project beside it is evaluated as always.
    /// </summary>
    [Theory]
    [InlineData("a long name", 40_000)]
    [InlineData("a&lt;b&gt;|c?", 1)]
    [InlineData("line&#10;break", 1)]
    [InlineData("C:beside", 1)]
    [InlineData("%00", 1)]
    [InlineData(" ", 1)]
    public async Task AnswerRequestAsync_WhenTheFolderForPackagesCannotBeAPath_ShouldNameAnAbsoluteOneOrNone(string folder, int repetitions)
    {
        // Arrange
        string hostilePath = _projects.WriteProject("Hostile", LibraryProject);
        string repeated = string.Concat(Enumerable.Repeat(folder, repetitions));
        Write("Hostile/Directory.Build.props", $"<Project><PropertyGroup><MSBuildProjectExtensionsPath>{repeated}</MSBuildProjectExtensionsPath></PropertyGroup></Project>");
        string plainPath = _projects.WriteProject("Plain", LibraryProject);

        // Act
        IReadOnlyList<ProjectEvaluatedNotification> evaluated = await EvaluateAllAsync(hostilePath, plainPath);

        // Assert
        Assert.Equal([hostilePath, plainPath], evaluated.Select(each => each.ProjectPath).Order());
        ProjectEvaluationOutcome hostile = evaluated.Single(each => each.ProjectPath == hostilePath).Outcome;
        if (hostile is ProjectEvaluationOutcome.Evaluated { Project.Restore: { } files })
        {
            Assert.True(Path.IsPathFullyQualified(files.Folder), files.Folder);
            Assert.All(files.Inputs, input => Assert.True(Path.IsPathFullyQualified(input), input));
        }
        ProjectEvaluationOutcome plain = evaluated.Single(each => each.ProjectPath == plainPath).Outcome;
        Assert.Equal(plainPath, Assert.IsType<ProjectEvaluationOutcome.Evaluated>(plain).Project.Restore?.Inputs[0]);
    }

    /// <summary>Writes the files that the project <c>Many</c> imports, from the number <paramref name="start"/> up to, but without, <paramref name="end"/>.</summary>
    private void WriteImports(int start, int end)
    {
        for (int number = start; number < end; number++)
        {
            Write($"Many/imported/{number}.props", "<Project />");
        }
    }


    private async Task<IReadOnlyList<ProjectEvaluatedNotification>> EvaluateAllAsync(params string[] projectPaths)
    {
        HostOutput output = new();
        HostSession session = new(TextReader.Null, output.Writer, TextWriter.Null);
        await session.AnswerRequestAsync(new EvaluateProjectsRequest(12, _projects.SolutionPath, projectPaths), CancellationToken.None);
        return output.ProjectNotifications;
    }
    private string Write(string relativePath, string content)
    {
        string path = _projects.PathOf(relativePath);
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, content);
        return path;
    }

    /// <summary>Evaluates one project in a session of its own, and returns what it says for the sake of restoring.</summary>
    private async Task<RestoreFiles?> EvaluateAsync(string projectPath) =>
        Assert.IsType<ProjectEvaluationOutcome.Evaluated>(Assert.Single(await EvaluateAllAsync(projectPath)).Outcome).Project.Restore;
}
