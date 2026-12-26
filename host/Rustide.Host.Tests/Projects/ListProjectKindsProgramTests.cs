using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Projects;

/// <summary>
/// Tests for listing the kinds of projects with the host program (<c>Rustide.Host.dll projects</c>), run as the frontend
/// runs it: a process of its own that is spoken to over its standard input and output, with the .NET SDK that runs these
/// tests and with kinds that they made (NEWPROJ-081 and NEWPROJ-082 in specs/shell/new-project.md).
/// </summary>
public sealed class ListProjectKindsProgramTests(MadeProjectKinds kinds) : IClassFixture<MadeProjectKinds>
{
    /// <summary>Covers NEWPROJ-082: a kind of the SDK, in English whatever language the user has.</summary>
    [Fact]
    public async Task List_WhenTheSdkOffersKinds_ShouldDescribeTheConsoleProgram()
    {
        // Act
        ListProjectKindsOutcome.Listed listed = await ListAsync();

        // Assert
        OfferedProjectKind console = Assert.Single(listed.Kinds, kind => kind.ShortNames.Contains("console") && kind.Language == "C#");
        Assert.Equal(("Console App", "ConsoleApp1"), (console.Name, console.SuggestedName));
        Assert.Contains("command-line application", console.Description, StringComparison.Ordinal);
        Assert.Equal(["Common", "Console"], console.Labels);
        ProjectKindEdition newest = console.Editions[0];
        Assert.Contains(new ProjectKindFramework("net11.0", ".NET 11.0"), newest.Frameworks);
        ProjectKindOption topLevel = Assert.Single(newest.Options, option => option.Name == "UseProgramMain");
        Assert.Equal(("Do not use top-level statements", "false", false), (topLevel.DisplayName, topLevel.DefaultValue, topLevel.IsRequired));
        Assert.IsType<ProjectKindOptionType.YesNo>(topLevel.Type);
        // The framework stands apart, whether to restore is Rustide's matter, and this kind hides the third.
        Assert.DoesNotContain(newest.Options, option => option.Name is "Framework" or "skipRestore" or "TargetFrameworkOverride");
        Assert.StartsWith("11.0.", listed.SdkVersion, StringComparison.Ordinal);
    }

    /// <summary>Covers NEWPROJ-058 and NEWPROJ-082: only projects, only for this system, and each kind once in each language.</summary>
    [Fact]
    public async Task List_WhenTheUserInstalledKinds_ShouldOfferTheProjectsAmongThem()
    {
        // Act
        ListProjectKindsOutcome.Listed listed = await ListAsync();

        // Assert
        Assert.Equal(
            ["River.Broken", "River.Editions", "River.Escaping", "River.Many", "River.Options", "River.Text", "River.TooMany", "River.Two"],
            listed.Kinds.Select(kind => kind.Group).Where(group => group.StartsWith("River.", StringComparison.Ordinal)).Order(StringComparer.Ordinal));
        Assert.DoesNotContain(listed.Kinds, kind => kind.ShortNames.Any(name => name is "sln" or "gitignore" or "class"));
        Assert.Equal(listed.Kinds.Count, listed.Kinds.Select(kind => (kind.Group, kind.Language)).Distinct().Count());
    }

    /// <summary>Covers NEWPROJ-058: the editions of two versions are one kind, the newer one first.</summary>
    [Fact]
    public async Task List_WhenAKindHasTwoEditions_ShouldNameTheNewerFirst()
    {
        // Act
        OfferedProjectKind kind = KindOf(await ListAsync(), "Editions");

        // Assert
        Assert.Equal(["net11.0", "net10.0"], kind.Editions.Select(edition => Assert.Single(edition.Frameworks).Value));
        Assert.Equal("For net11.0", kind.Editions[0].Frameworks[0].Name);
    }

    /// <summary>Covers NEWPROJ-037 and NEWPROJ-082: the options with their types, and which has an effect when.</summary>
    [Fact]
    public async Task List_WhenAKindHasOptions_ShouldDescribeEachThatIsNotHidden()
    {
        // Act
        ListProjectKindsOutcome.Listed listed = await ListAsync();

        // Assert
        IReadOnlyList<ProjectKindOption> options = Assert.Single(KindOf(listed, "Options").Editions).Options;
        Assert.Equal(["Container", "System", "Title", "Silent"], options.Select(option => option.Name));
        Assert.Equal(new ProjectKindOption("Container", "Container", "Whether it runs in one", new ProjectKindOptionType.YesNo(), "false", false, null), options[0]);
        Assert.Equal(("Container system", "linux", null), (options[1].DisplayName, options[1].DefaultValue, options[1].Description));
        IReadOnlyList<ProjectKindOptionChoice> systems = Assert.IsType<ProjectKindOptionType.Choice>(options[1].Type).Choices;
        Assert.Equal(new ProjectKindOptionChoice("linux", "Linux", "A small one"), systems[0]);
        // Without a name for display the value stands for itself.
        Assert.Equal(("windows", "windows"), (systems[1].Value, systems[1].DisplayName));
        Assert.NotNull(options[1].UsableWith);
        Assert.Equal(["Container"], options[1].UsableWith!.OptionNames);
        Assert.Equal(["true"], Assert.Single(options[1].UsableWith!.ValueCombinations));
        Assert.IsType<ProjectKindOptionType.Text>(options[2].Type);
        Assert.NotEmpty(options[3].DisplayName);
        ProjectKindOption depth = Assert.Single(Assert.Single(KindOf(listed, "Two").Editions).Options, option => option.Name == "Depth");
        Assert.IsType<ProjectKindOptionType.Number>(depth.Type);
        Assert.True(depth.IsRequired);
    }

    /// <summary>Covers NEWPROJ-088: a long description is cut, and a kind whose name is too long is left out and counted.</summary>
    [Fact]
    public async Task List_WhenAKindIsPastALimit_ShouldCutItsDescriptionOrLeaveItOut()
    {
        // Act
        ListProjectKindsOutcome.Listed listed = await ListAsync();

        // Assert
        string? description = KindOf(listed, "Many").Description;
        Assert.NotNull(description);
        Assert.Equal(ProjectMessageLimits.DescriptionLength, description.Length);
        Assert.EndsWith("d…", description, StringComparison.Ordinal);
        Assert.Equal(1u, listed.LeftOutKindCount);
    }

    /// <summary>Covers NEWPROJ-081: nothing is written but the cache, neither to the settings of <c>dotnet new</c> nor to the user's folder.</summary>
    [Fact]
    public async Task List_WhenItEnds_ShouldHaveWrittenOnlyToTheCacheFolder()
    {
        // Arrange
        string folder = kinds.NewFolder();
        string missing = Path.Combine(folder, "not", "there");
        string cache = Path.Combine(folder, "cache");
        IReadOnlyList<string> settings = FolderContents.Describe(kinds.UserSettingsFolder);

        // Act
        ListProjectKindsOutcome outcome = await ProjectsProgram.ListAsync(kinds, kinds.ListRequest(missing) with { CacheFolder = cache });

        // Assert
        Assert.IsType<ListProjectKindsOutcome.Listed>(outcome);
        Assert.Equal(settings, FolderContents.Describe(kinds.UserSettingsFolder));
        Assert.Empty(FolderContents.Describe(kinds.ProfileFolder));
        Assert.All(FolderContents.Files(folder), file => Assert.StartsWith(cache + Path.DirectorySeparatorChar, file, StringComparison.Ordinal));
        Assert.False(Directory.Exists(missing));
    }

    /// <summary>Covers NEWPROJ-081: without settings of the user, or with a folder that is not there, the kinds of the SDK remain.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task List_WhenTheUserHasNoSettings_ShouldOfferTheKindsOfTheSdk(bool isNamed)
    {
        // Arrange
        string folder = kinds.NewFolder();
        string missing = Path.Combine(folder, ".templateengine");

        // Act
        ListProjectKindsOutcome outcome = await ProjectsProgram.ListAsync(kinds, kinds.ListRequest(folder) with { UserSettingsFolder = isNamed ? missing : null });

        // Assert
        ListProjectKindsOutcome.Listed listed = Assert.IsType<ListProjectKindsOutcome.Listed>(outcome);
        Assert.Contains(listed.Kinds, kind => kind.ShortNames.Contains("console"));
        Assert.DoesNotContain(listed.Kinds, kind => kind.Group.StartsWith("River.", StringComparison.Ordinal));
        Assert.False(Directory.Exists(missing));
    }

    /// <summary>Covers NEWPROJ-057 and NEWPROJ-082: the version that is missing and the file that asks for it.</summary>
    [Fact]
    public async Task List_WhenAGlobalJsonNamesAMissingSdk_ShouldSayWhichAndWhere()
    {
        // Arrange
        string folder = kinds.NewFolder();
        string globalJson = Path.Combine(folder, "global.json");
        await File.WriteAllTextAsync(globalJson, """{ "sdk": { "version": "99.0.100", "rollForward": "disable" } }""", TestContext.Current.CancellationToken);

        // Act
        ListProjectKindsOutcome outcome = await ProjectsProgram.ListAsync(kinds, kinds.ListRequest(Path.Combine(folder, "inner")));

        // Assert
        Assert.Equal(new ListProjectKindsOutcome.NoSdk("99.0.100", globalJson), outcome);
    }

    /// <summary>Covers NEWPROJ-086.</summary>
    [Fact]
    public async Task List_WhenItIsCancelled_ShouldSaySo()
    {
        // Arrange: with a cache of its own, so that there is something to do.
        using ProjectsProgram program = new(kinds);
        await program.ReceiveReadyAsync();
        string folder = kinds.NewFolder();

        // Act
        program.SendLine(ProjectsProgram.LineOf(kinds.ListRequest(folder) with { CacheFolder = Path.Combine(folder, "cache") }));
        program.SendCancellation();
        IReadOnlyList<IMessageFromHost> messages = await program.FollowToTheEndAsync();

        // Assert
        Assert.Equal(new ListProjectKindsResponse(HostProgram.RequestId, new ListProjectKindsOutcome.Cancelled()), Assert.Single(messages));
    }

    /// <summary>Covers NEWPROJ-080: one process answers one request, and says that it leaves out the others.</summary>
    [Fact]
    public async Task List_WhenASecondRequestComes_ShouldIgnoreIt()
    {
        // Arrange
        using ProjectsProgram program = new(kinds);
        await program.ReceiveReadyAsync();
        string folder = kinds.NewFolder();
        program.SendLine(ProjectsProgram.LineOf(kinds.ListRequest(folder)));
        Assert.Single(await program.FollowAsync());

        // Act
        program.SendLine(ProjectsProgram.LineOf(kinds.ListRequest(folder) with { RequestId = 8 }));
        program.SendLine(ProjectsProgram.LineOf(kinds.CreateRequest("Options", folder) with { RequestId = 9 }));
        (int exitCode, string[] lines) = await program.CloseAsync();

        // Assert
        Assert.Equal(0, exitCode);
        Assert.Empty(lines);
        Assert.Equal(2, program.Diagnostics.Split('\n').Count(line => line.StartsWith("Ignored", StringComparison.Ordinal)));
        Assert.Empty(FolderContents.Describe(folder));
    }

    /// <summary>Covers NEWPROJ-080: a host that nobody asks anything ends when its input does.</summary>
    [Fact]
    public async Task Host_WhenItsInputEndsWithoutARequest_ShouldEnd()
    {
        // Arrange
        using ProjectsProgram program = new(kinds);
        await program.ReceiveReadyAsync();

        // Act
        (int exitCode, string[] lines) = await program.CloseAsync();

        // Assert
        Assert.Equal(0, exitCode);
        Assert.Empty(lines);
        Assert.Empty(FolderContents.Describe(kinds.ProfileFolder));
    }

    private static OfferedProjectKind KindOf(ListProjectKindsOutcome.Listed listed, string kind) => Assert.Single(listed.Kinds, offered => offered.Group == $"River.{kind}");

    private async Task<ListProjectKindsOutcome.Listed> ListAsync() =>
        Assert.IsType<ListProjectKindsOutcome.Listed>(await ProjectsProgram.ListAsync(kinds, kinds.ListRequest(kinds.NewFolder())));
}
