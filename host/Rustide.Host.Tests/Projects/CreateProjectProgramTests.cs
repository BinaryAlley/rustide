using System.Diagnostics;
using Rustide.Host.Projects;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Projects;

/// <summary>
/// Tests for creating projects with the host program (<c>Rustide.Host.dll projects</c>), run as the frontend runs it: a
/// process of its own that is spoken to over its standard input and output, with the .NET SDK that runs these tests and with
/// kinds that they made (NEWPROJ-083 to NEWPROJ-088 in specs/shell/new-project.md). Most are about what must not happen.
/// </summary>
public sealed class CreateProjectProgramTests(MadeProjectKinds kinds) : IClassFixture<MadeProjectKinds>
{
    private static readonly ChosenProjectOption Depth = new("Depth", "12");

    /// <summary>Covers NEWPROJ-042, NEWPROJ-084 and NEWPROJ-085: a kind of the SDK, of which everything that is there afterwards was planned.</summary>
    [Fact]
    public async Task Create_WhenTheKindIsAConsoleProgram_ShouldWriteExactlyWhatItPlanned()
    {
        // Arrange
        string folder = kinds.NewFolder();
        string project = Path.Combine(folder, "River", "River.Gate");

        // Act
        ProjectCreationReport report = await CreateAsync(ConsoleRequest(project));

        // Assert
        string projectFile = Path.Combine(project, "River.Gate.csproj");
        string program = Path.Combine(project, "Program.cs");
        Assert.Equal([projectFile], report.Created.ProjectPaths);
        Assert.Equal((null, program), (report.Created.SolutionPath, report.Created.FileToOpen));
        // Restoring and opening a file are Rustide's own work and so not left out.
        Assert.Empty(report.Created.LeftOutSteps);
        Assert.Equal(new[] { program, projectFile }.Order(StringComparer.Ordinal), FolderContents.Files(folder));
        Assert.Equal(FolderContents.Files(folder), report.Plan.Files.Order(StringComparer.Ordinal));
        Assert.Equal([Path.Combine(folder, "River"), project], report.Plan.Folders);
        Assert.Contains("net11.0", await ReadAsync(projectFile), StringComparison.Ordinal);
    }

    /// <summary>Covers NEWPROJ-023 and NEWPROJ-083: a new solution, above the project or in the same folder. It is empty: the frontend adds the projects.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task Create_WhenASolutionIsAskedFor_ShouldMakeAnEmptyOne(bool isInTheSameFolder)
    {
        // Arrange
        string folder = Path.Combine(kinds.NewFolder(), "River");
        string project = isInTheSameFolder ? folder : Path.Combine(folder, "River.Gate");

        // Act
        ProjectCreationReport report = await CreateAsync(ConsoleRequest(project) with { Solution = new("River", folder) });

        // Assert
        string solution = Path.Combine(folder, "River.slnx");
        Assert.Equal(solution, report.Created.SolutionPath);
        Assert.Equal([Path.Combine(project, "River.Gate.csproj")], report.Created.ProjectPaths);
        Assert.DoesNotContain("csproj", await ReadAsync(solution), StringComparison.Ordinal);
        Assert.Equal(FolderContents.Files(folder), report.Plan.Files.Order(StringComparer.Ordinal));
        Assert.Equal(isInTheSameFolder ? [folder] : [folder, project], report.Plan.Folders);
    }

    /// <summary>Covers NEWPROJ-056 and NEWPROJ-060: the script does not run, and it alone is named as left out.</summary>
    [Fact]
    public async Task Create_WhenTheKindAsksForAScript_ShouldNotRunItAndSaySo()
    {
        // Arrange
        string folder = kinds.NewFolder();

        // Act
        ProjectCreationReport report = await CreateAsync(kinds.CreateRequest("Two", folder, Depth));

        // Assert
        string project = Path.Combine(folder, "Gate");
        Assert.Equal([new LeftOutStep("Writes a file that shows that the script ran", "Run the script yourself")], report.Created.LeftOutSteps);
        Assert.Equal([Path.Combine(project, "Gate", "Gate.csproj"), Path.Combine(project, "Gate.Core", "Gate.Core.csproj")], report.Created.ProjectPaths);
        Assert.Equal(FolderContents.Files(folder), report.Plan.Files.Order(StringComparer.Ordinal));
        Assert.Equal("12", await ReadAsync(Path.Combine(project, "Gate.Core", "depth.txt")));
    }

    /// <summary>Covers NEWPROJ-058: the framework decides which edition of the kind is used, and without one it is the newest.</summary>
    [Theory]
    [InlineData("net10.0", "net10.0", "edition 100")]
    [InlineData("net11.0", "net11.0", "edition 200")]
    [InlineData(null, "net11.0", "edition 200")]
    public async Task Create_WhenAFrameworkIsChosen_ShouldUseTheEditionThatOffersIt(string? framework, string expectedFramework, string expectedEdition)
    {
        // Arrange
        string folder = kinds.NewFolder();

        // Act
        ProjectCreationReport report = await CreateAsync(kinds.CreateRequest("Editions", folder) with { Framework = framework });

        // Assert
        Assert.Contains(expectedFramework, await ReadAsync(Assert.Single(report.Created.ProjectPaths)), StringComparison.Ordinal);
        Assert.Equal(expectedEdition, await ReadAsync(Path.Combine(folder, "Gate", "edition.txt")));
    }

    /// <summary>Covers NEWPROJ-084: what is there already and in nobody's way stays, and is not planned.</summary>
    [Fact]
    public async Task Create_WhenTheFolderHoldsOtherFiles_ShouldLeaveThemAlone()
    {
        // Arrange
        string folder = kinds.NewFolder();
        string notes = Write(Path.Combine(folder, "Gate", "notes.txt"), "mine");

        // Act
        ProjectCreationReport report = await CreateAsync(kinds.CreateRequest("Options", folder));

        // Assert
        Assert.Single(report.Created.ProjectPaths);
        Assert.Equal("mine", await ReadAsync(notes));
        Assert.DoesNotContain(notes, report.Plan.Files);
        Assert.Empty(report.Plan.Folders);
    }

    /// <summary>Covers NEWPROJ-061 and NEWPROJ-085: a kind that writes beside the folder of the project.</summary>
    [Fact]
    public async Task Create_WhenTheKindWritesOutsideTheFolder_ShouldRefuseAndWriteNothing()
    {
        // Arrange
        string folder = kinds.NewFolder();

        // Act
        CreationRefusal refusal = await RefusedAsync(folder, kinds.CreateRequest("Escaping", folder));

        // Assert
        Assert.Equal(new CreationRefusal.OutsideFolder(Path.Combine(folder, "beside", "Gate.csproj")), refusal);
    }

    /// <summary>Covers NEWPROJ-061 and NEWPROJ-085: nothing is written over, whatever stands where a file has to go.</summary>
    [Theory]
    [InlineData("file")]
    [InlineData("folder")]
    [InlineData("link that leads nowhere")]
    public async Task Create_WhenSomethingIsWhereAFileHasToGo_ShouldRefuseAndLeaveIt(string obstacle)
    {
        // Arrange
        string folder = kinds.NewFolder();
        string place = Path.Combine(folder, "Gate", "Gate.Core", "Gate.Core.csproj");
        Directory.CreateDirectory(Path.GetDirectoryName(place)!);
        switch (obstacle)
        {
            case "file":
                Write(place, "mine");
                break;
            case "folder":
                Directory.CreateDirectory(place);
                break;
            default:
                Link(place, Path.Combine(folder, "nowhere"));
                break;
        }

        // Act
        CreationRefusal refusal = await RefusedAsync(folder, kinds.CreateRequest("Two", folder, Depth));

        // Assert
        Assert.Equal(new CreationRefusal.AlreadyExists(place), refusal);
    }

    /// <summary>Covers NEWPROJ-061 and NEWPROJ-085: the solution file is no exception.</summary>
    [Fact]
    public async Task Create_WhenTheSolutionFileExists_ShouldRefuseAndLeaveIt()
    {
        // Arrange
        string folder = kinds.NewFolder();
        string solution = Write(Path.Combine(folder, "River.slnx"), "<Solution />");

        // Act
        CreationRefusal refusal = await RefusedAsync(folder, kinds.CreateRequest("Options", folder) with { Solution = new("River", folder) });

        // Assert
        Assert.Equal(new CreationRefusal.AlreadyExists(solution), refusal);
    }

    /// <summary>Covers NEWPROJ-061 and NEWPROJ-085: a link inside the project's folder would lead the files elsewhere, also when its target is not there yet.</summary>
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task Create_WhenALinkIsInTheWay_ShouldRefuseAndWriteNothingBehindIt(bool isTargetThere)
    {
        // Arrange
        string folder = kinds.NewFolder();
        string target = Path.Combine(folder, "elsewhere");
        if (isTargetThere)
        {
            Directory.CreateDirectory(target);
        }
        Directory.CreateDirectory(Path.Combine(folder, "Gate"));
        string link = Path.Combine(folder, "Gate", "Gate.Core");
        Link(link, target);

        // Act
        CreationRefusal refusal = await RefusedAsync(folder, kinds.CreateRequest("Two", folder, Depth));

        // Assert
        string path = Assert.IsType<CreationRefusal.OutsideFolder>(refusal).Path;
        Assert.StartsWith(link + Path.DirectorySeparatorChar, path, StringComparison.Ordinal);
        Assert.Equal(isTargetThere, Directory.Exists(target));
    }

    /// <summary>Covers NEWPROJ-083 and NEWPROJ-085: what the engine itself would leave out without a word is refused.</summary>
    [Theory]
    [InlineData("Water")]
    [InlineData("container")]
    [InlineData("Framework")]
    public async Task Create_WhenAnOptionIsUnknown_ShouldRefuse(string option)
    {
        // Arrange
        string folder = kinds.NewFolder();

        // Act
        CreationRefusal refusal = await RefusedAsync(folder, kinds.CreateRequest("Options", folder, new ChosenProjectOption(option, "true")));

        // Assert
        AssertNotOffered(MissingOffer.Option, option, refusal);
    }

    /// <summary>Covers NEWPROJ-082 and NEWPROJ-085: the kind has this option, but the list does not offer it, so nobody can choose it.</summary>
    [Fact]
    public async Task Create_WhenAnOptionIsNotListed_ShouldRefuse()
    {
        // Arrange
        string folder = kinds.NewFolder();

        // Act
        CreationRefusal restore = await RefusedAsync(folder, ConsoleRequest(Path.Combine(folder, "River.Gate")) with { Options = [new("skipRestore", "false")] });
        CreationRefusal hidden = await RefusedAsync(folder, kinds.CreateRequest("Options", folder, new ChosenProjectOption("Secret", "true")));

        // Assert
        AssertNotOffered(MissingOffer.Option, "skipRestore", restore);
        AssertNotOffered(MissingOffer.Option, "Secret", hidden);
    }

    /// <summary>Covers NEWPROJ-057 and NEWPROJ-085: the kind in another language is another kind.</summary>
    [Fact]
    public async Task Create_WhenTheSdkDoesNotOfferTheKindOrTheFramework_ShouldRefuse()
    {
        // Arrange
        string folder = kinds.NewFolder();
        CreateProjectRequest request = kinds.CreateRequest("Editions", folder);

        // Act
        CreationRefusal kind = await RefusedAsync(folder, request with { Group = "River.Lake" });
        CreationRefusal language = await RefusedAsync(folder, request with { Language = "F#" });
        CreationRefusal item = await RefusedAsync(folder, request with { Group = "River.Item" });
        CreationRefusal framework = await RefusedAsync(folder, request with { Framework = "net9.0" });

        // Assert
        AssertNotOffered(MissingOffer.Kind, "River.Lake", kind);
        AssertNotOffered(MissingOffer.Kind, "River.Editions", language);
        AssertNotOffered(MissingOffer.Kind, "River.Item", item);
        AssertNotOffered(MissingOffer.Framework, "net9.0", framework);
    }

    /// <summary>Covers NEWPROJ-085: the kind demands the option although it has a default.</summary>
    [Fact]
    public async Task Create_WhenADemandedOptionIsMissing_ShouldRefuse()
    {
        // Arrange
        string folder = kinds.NewFolder();

        // Act
        CreationRefusal refusal = await RefusedAsync(folder, kinds.CreateRequest("Two", folder));

        // Assert
        Assert.Equal(new CreationRefusal.MissingOption("Depth"), refusal);
    }

    /// <summary>Covers NEWPROJ-085.</summary>
    [Theory]
    [InlineData("Two", "Depth", "deep")]
    [InlineData("Options", "Container", "perhaps")]
    [InlineData("Options", "System", "macos")]
    [InlineData("Options", "System", "")]
    public async Task Create_WhenAnOptionCannotHaveItsValue_ShouldRefuse(string kind, string option, string value)
    {
        // Arrange
        string folder = kinds.NewFolder();

        // Act
        CreationRefusal refusal = await RefusedAsync(folder, kinds.CreateRequest(kind, folder, new ChosenProjectOption(option, value)));

        // Assert
        Assert.Equal(new CreationRefusal.InvalidOptionValue(option), refusal);
    }

    /// <summary>Covers NEWPROJ-027, NEWPROJ-028 and NEWPROJ-085: a name is one part of a path and never more, on every system.</summary>
    [Theory]
    [InlineData("")]
    [InlineData(" ")]
    [InlineData(".")]
    [InlineData("..")]
    [InlineData("../Gate")]
    [InlineData("Lake/Gate")]
    [InlineData("Lake\\Gate")]
    [InlineData("C:Gate")]
    [InlineData("Gate?")]
    [InlineData("Gate.")]
    [InlineData("CON")]
    [InlineData("Gate\u0001")]
    public async Task Create_WhenANameIsWrong_ShouldRefuse(string name)
    {
        // Arrange
        string folder = kinds.NewFolder();
        CreateProjectRequest request = kinds.CreateRequest("Options", folder);

        // Act
        CreationRefusal project = await RefusedAsync(folder, request with { ProjectName = name });
        CreationRefusal solution = await RefusedAsync(folder, request with { Solution = new(name, folder) });

        // Assert
        Assert.Equal(new CreationRefusal.InvalidName(name), project);
        Assert.Equal(new CreationRefusal.InvalidName(name), solution);
    }

    /// <summary>Covers NEWPROJ-085: a folder that is not a full path would depend on where the host was started.</summary>
    [Fact]
    public async Task Create_WhenAFolderIsWrong_ShouldRefuse()
    {
        // Arrange
        string folder = kinds.NewFolder();
        string file = Write(Path.Combine(folder, "file"), "mine");
        CreateProjectRequest request = kinds.CreateRequest("Options", folder);

        // Act
        CreationRefusal relative = await RefusedAsync(folder, request with { ProjectFolder = "Gate" });
        CreationRefusal occupied = await RefusedAsync(folder, request with { ProjectFolder = file });
        CreationRefusal relativeSolution = await RefusedAsync(folder, request with { Solution = new("River", "River") });

        // Assert
        Assert.Equal(new CreationRefusal.InvalidFolder("Gate"), relative);
        Assert.Equal(new CreationRefusal.InvalidFolder(file), occupied);
        Assert.Equal(new CreationRefusal.InvalidFolder("River"), relativeSolution);
    }

    /// <summary>Covers NEWPROJ-057 and NEWPROJ-085.</summary>
    [Fact]
    public async Task Create_WhenAGlobalJsonNamesAMissingSdk_ShouldRefuse()
    {
        // Arrange
        string folder = kinds.NewFolder();
        string globalJson = Write(Path.Combine(folder, "global.json"), """{ "sdk": { "version": "99.0.100", "rollForward": "disable" } }""");

        // Act
        CreationRefusal refusal = await RefusedAsync(folder, kinds.CreateRequest("Options", folder));

        // Assert
        Assert.Equal(new CreationRefusal.NoSdk("99.0.100", globalJson), refusal);
    }

    /// <summary>Covers NEWPROJ-085 and NEWPROJ-088.</summary>
    [Fact]
    public async Task Create_WhenTheKindMakesTooManyFilesOrNoProject_ShouldRefuse()
    {
        // Arrange
        string folder = kinds.NewFolder();

        // Act
        CreationRefusal tooMany = await RefusedAsync(folder, kinds.CreateRequest("TooMany", folder));
        CreationRefusal noProject = await RefusedAsync(folder, kinds.CreateRequest("Text", folder));

        // Assert
        Assert.Equal(new CreationRefusal.TooManyFiles(), tooMany);
        Assert.Equal(new CreationRefusal.NoProject(), noProject);
    }

    /// <summary>Covers NEWPROJ-085 and NEWPROJ-088: few files, but too much in them together.</summary>
    [Fact]
    public async Task Create_WhenTheKindMakesTooMuch_ShouldRefuse()
    {
        // Arrange
        const int FileLength = 8 * 1024 * 1024;
        IEnumerable<string> copies = Enumerable.Range(0, (int)(ProducedFiles.MaximumContentLength / FileLength) + 1).Select(number => $$"""{ "source": "copied/", "target": "copy{{number}}/" }""");
        string sources = $$"""[ { "source": "./", "target": "./", "exclude": [ "copied/**", ".template.config/**" ] }, {{string.Join(", ", copies)}} ]""";
        string settings = await InstalledKind.InstallAsync(kinds.NewFolder(), "{}", sources, ("copied/large.txt", new string('w', FileLength)));
        string folder = kinds.NewFolder();

        // Act
        CreationRefusal refusal = await RefusedAsync(folder, kinds.CreateRequest("Installed", folder) with { UserSettingsFolder = settings });

        // Assert
        Assert.Equal(new CreationRefusal.TooManyFiles(), refusal);
    }

    /// <summary>Covers NEWPROJ-084 and NEWPROJ-086: what a cancelled creation left was planned, and nothing is added after the response.</summary>
    [Fact]
    public async Task Create_WhenItIsCancelledInTheMiddle_ShouldStopWithNothingUnplanned()
    {
        // Arrange
        string folder = kinds.NewFolder();
        using ProjectsProgram program = new(kinds);
        await program.ReceiveReadyAsync();
        program.SendLine(ProjectsProgram.LineOf(kinds.CreateRequest("Many", folder)));
        ProjectCreationPlannedNotification plan = Assert.IsType<ProjectCreationPlannedNotification>(await program.ReceiveAsync());

        // Act
        program.SendCancellation();
        IMessageFromHost last = await program.ReceiveAsync();
        IReadOnlyList<string> left = FolderContents.Files(folder);
        (int exitCode, string[] lines) = await program.CloseAsync();

        // Assert
        Assert.Equal(new CreateProjectResponse(HostProgram.RequestId, new CreateProjectOutcome.Cancelled()), last);
        Assert.Equal(MadeProjectKinds.ManyFileCount + 1, plan.Files.Count);
        AssertPlanned(folder, plan);
        Assert.Equal(left, FolderContents.Files(folder));
        Assert.Equal(0, exitCode);
        Assert.Empty(lines);
    }

    /// <summary>Covers NEWPROJ-086: cancelled before anything was planned, nothing is there.</summary>
    [Fact]
    public async Task Create_WhenItIsCancelledAtOnce_ShouldLeaveNothingUnplanned()
    {
        // Arrange
        string folder = kinds.NewFolder();
        using ProjectsProgram program = new(kinds);
        await program.ReceiveReadyAsync();

        // Act
        program.SendLine(ProjectsProgram.LineOf(kinds.CreateRequest("Many", folder)));
        program.SendCancellation();
        ProjectCreationReport report = new(await program.FollowToTheEndAsync());

        // Assert
        Assert.IsType<CreateProjectOutcome.Cancelled>(report.Outcome);
        AssertPlanned(folder, report.PlanOrNull);
    }

    /// <summary>Covers NEWPROJ-080: when the frontend is gone, the host stops, and what it left was planned.</summary>
    [Fact]
    public async Task Create_WhenTheInputEndsInTheMiddle_ShouldStopWithNothingUnplanned()
    {
        // Arrange
        string folder = kinds.NewFolder();
        using ProjectsProgram program = new(kinds);
        await program.ReceiveReadyAsync();
        program.SendLine(ProjectsProgram.LineOf(kinds.CreateRequest("Many", folder)));
        ProjectCreationPlannedNotification plan = Assert.IsType<ProjectCreationPlannedNotification>(await program.ReceiveAsync());

        // Act
        (int exitCode, _) = await program.CloseAsync();

        // Assert
        Assert.Equal(0, exitCode);
        AssertPlanned(folder, plan);
        Assert.True(FolderContents.Files(folder).Count < plan.Files.Count, "the host went on to the end");
    }

    /// <summary>Covers NEWPROJ-045 and NEWPROJ-085: one file cannot be written. The host says why, and what is there was planned.</summary>
    [Fact]
    public async Task Create_WhenAFileCannotBeWritten_ShouldFailWithNothingUnplanned()
    {
        // Arrange
        string folder = kinds.NewFolder();

        // Act
        ProjectCreationReport report = await CreateAsync(kinds.CreateRequest("Broken", folder));

        // Assert
        Assert.NotEmpty(Assert.IsType<CreateProjectOutcome.Failed>(report.Outcome).Message);
        AssertPlanned(folder, report.PlanOrNull);
    }

    /// <summary>Covers NEWPROJ-081 and NEWPROJ-083: neither the settings of <c>dotnet new</c> nor the user's folder change, and what the host remembers goes to its folder.</summary>
    [Fact]
    public async Task Create_WhenItEnds_ShouldNotHaveChangedTheSettingsOfTheUser()
    {
        // Arrange
        IReadOnlyList<string> settings = FolderContents.Describe(kinds.UserSettingsFolder);
        string folder = kinds.NewFolder();

        // Act
        ProjectCreationReport report = await CreateAsync(kinds.CreateRequest("Options", folder));

        // Assert
        Assert.Single(report.Created.ProjectPaths);
        Assert.Equal(settings, FolderContents.Describe(kinds.UserSettingsFolder));
        Assert.Empty(FolderContents.Describe(kinds.ProfileFolder));
    }

    private static void AssertNotOffered(string missing, string name, CreationRefusal refusal)
    {
        CreationRefusal.NotOffered notOffered = Assert.IsType<CreationRefusal.NotOffered>(refusal);
        Assert.Equal((missing, name, null), (notOffered.Missing, notOffered.Name, notOffered.GlobalJsonPath));
        Assert.StartsWith("11.0.", notOffered.SdkVersion, StringComparison.Ordinal);
    }

    // Fails when something is in the folder that the plan does not name; without a plan nothing may be there.
    private static void AssertPlanned(string folder, ProjectCreationPlannedNotification? plan)
    {
        Assert.Empty(FolderContents.Files(folder).Except(plan?.Files ?? []));
        Assert.Empty(FolderContents.Folders(folder).Except(plan?.Folders ?? []));
    }

    private static string Write(string path, string content)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, content);
        return path;
    }

    private static Task<string> ReadAsync(string path) => File.ReadAllTextAsync(path, TestContext.Current.CancellationToken);

    // Makes `link` lead to the folder `target`, which need not exist. Windows needs no special right for a junction, as it does for other links.
    private static void Link(string link, string target)
    {
        if (!OperatingSystem.IsWindows())
        {
            Directory.CreateSymbolicLink(link, target);
            return;
        }
        ProcessStartInfo start = new("cmd", ["/c", "mklink", "/J", link, target]) { CreateNoWindow = true, RedirectStandardOutput = true };
        using Process process = Process.Start(start)!;
        process.StandardOutput.ReadToEnd();
        process.WaitForExit();
        Assert.Equal(0, process.ExitCode);
    }

    private Task<ProjectCreationReport> CreateAsync(CreateProjectRequest request) => ProjectsProgram.CreateAsync(kinds, request);

    // Returns why the request was refused, after checking that nothing changed in the folder of the test.
    private async Task<CreationRefusal> RefusedAsync(string folder, CreateProjectRequest request)
    {
        IReadOnlyList<string> before = FolderContents.Describe(folder);
        ProjectCreationReport report = await CreateAsync(request);
        CreationRefusal refusal = report.Refusal;
        Assert.Equal(before, FolderContents.Describe(folder));
        return refusal;
    }

    private CreateProjectRequest ConsoleRequest(string projectFolder) => new(
        HostProgram.RequestId, kinds.CacheFolder, kinds.UserSettingsFolder, "Microsoft.Common.Console", "C#", "net11.0", "River.Gate", projectFolder, [], Solution: null);
}
