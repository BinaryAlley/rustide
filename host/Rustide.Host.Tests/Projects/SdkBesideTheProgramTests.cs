using System.Diagnostics;
using System.Text;
using System.Text.Json;
using Rustide.Host.Evaluation;
using Rustide.Host.Projects;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Projects;

/// <summary>
/// Tests for the ways in which a folder could still bring its own programs into the listing and creating of projects: odd forms of <c>global.json</c>, the place of the
/// host itself, and the other files that a build reads (NEWPROJ-114, NEWPROJ-115 and NEWPROJ-097 in specs/shell/new-project.md), with the real program.
/// </summary>
public sealed class SdkBesideTheProgramTests(MadeProjectKinds kinds) : IClassFixture<MadeProjectKinds>
{
    // Of the same .NET as this process, because the host leaves out an SDK that needs a newer one.
    private static readonly string OwnVersion = $"{Environment.Version.Major}.{Environment.Version.Minor}.999";

    private static readonly string OwnSdk = $$"""{ "version": "{{OwnVersion}}", "paths": [ "own" ] }""";

    /// <summary>The forms of a <c>global.json</c> that names places which the .NET runtime reads, each seen to be read where the file counts for it.</summary>
    public static TheoryData<string> FormsThatAreRead => ["plain", "byte order mark", "escaped names", "named twice", "comments", "large"];

    /// <summary>More such forms, which a strict reader of JSON does not accept.</summary>
    public static TheoryData<string> LooseFormsThatAreRead => ["text after the end", "a zero character after the end", "a comment without an end", "a comment after a name", "nested deeply"];

    /// <summary>
    /// Covers NEWPROJ-114: listing never uses an SDK that a file brings along. The .NET runtime looks for a <c>global.json</c> in the folder of the host and in all folders
    /// above it, so one in the folder into which Rustide was unpacked, such as that for downloads, has its libraries loaded and run, whichever folder is asked about.
    /// </summary>
    [Fact]
    public async Task List_WhenAGlobalJsonAboveTheHostBringsAnSdk_ShouldNotRunIt()
    {
        // Arrange
        string downloads = kinds.NewFolder();
        string program = Path.Combine(downloads, "rustide", "host");
        CopyFolder(AppContext.BaseDirectory, program);
        BringSdk(downloads);
        await File.WriteAllTextAsync(Path.Combine(downloads, "global.json"), $$"""{ "sdk": {{OwnSdk}} }""", TestContext.Current.CancellationToken);
        string asked = kinds.NewFolder();

        // Act
        ListProjectKindsOutcome outcome = await ListAsync(Path.Combine(program, "Rustide.Host.dll"), asked, asked);

        // Assert
        Assert.False((outcome as ListProjectKindsOutcome.Listed)?.SdkVersion == OwnVersion, "the libraries that lie above the program have listed the kinds");
    }

    /// <summary>Covers NEWPROJ-114 and NEWPROJ-115: started in a folder with an SDK of its own and asked about it, the host refuses and runs nothing.</summary>
    /// <param name="form">The form of the file.</param>
    [Theory]
    [MemberData(nameof(FormsThatAreRead))]
    public async Task List_WhenTheFolderBringsAnSdkInAnOddForm_ShouldRefuse(string form)
    {
        // Arrange
        string folder = kinds.NewFolder();
        string globalJson = Path.Combine(folder, "global.json");
        await File.WriteAllBytesAsync(globalJson, ContentOf(form), TestContext.Current.CancellationToken);

        // Act
        ListProjectKindsOutcome outcome = await ListAsync(HostAssembly, folder, folder);

        // Assert
        Assert.Equal(new ListProjectKindsOutcome.SdkBroughtAlong(globalJson), outcome);
    }

    /// <summary>
    /// Covers NEWPROJ-114: the .NET runtime reads these files and takes the places that they name, so they count. The host cannot read them with its own reader of JSON, takes
    /// them for files that name nothing, and goes on to look for an SDK.
    /// </summary>
    /// <param name="form">The form of the file.</param>
    [Theory]
    [MemberData(nameof(LooseFormsThatAreRead))]
    public async Task List_WhenOnlyTheRuntimeCanReadTheFile_ShouldRefuse(string form)
    {
        // Arrange
        string folder = kinds.NewFolder();
        string globalJson = Path.Combine(folder, "global.json");
        await File.WriteAllBytesAsync(globalJson, ContentOf(form), TestContext.Current.CancellationToken);

        // Act
        ListProjectKindsOutcome outcome = await ListAsync(HostAssembly, folder, folder);

        // Assert
        Assert.Equal(new ListProjectKindsOutcome.SdkBroughtAlong(globalJson), outcome);
    }

    /// <summary>
    /// Covers NEWPROJ-115, for a <c>global.json</c> that passes the check of NEWPROJ-114 or changes after it: the search itself takes no SDK out of the folder that is
    /// asked about, even when the host is started there.
    /// </summary>
    /// <param name="form">The form of the file.</param>
    [Theory]
    [MemberData(nameof(FormsThatAreRead))]
    [MemberData(nameof(LooseFormsThatAreRead))]
    [InlineData("an absolute place")]
    public async Task LocateSdk_WhenTheCheckIsPassedBy_ShouldFindNoSdkOfTheFolder(string form)
    {
        // Arrange
        string folder = kinds.NewFolder();
        BringSdk(folder);
        byte[] content = form == "an absolute place"
            ? JsonSerializer.SerializeToUtf8Bytes(new { sdk = new { version = OwnVersion, paths = new[] { Path.Combine(folder, "own") } } })
            : ContentOf(form);
        await File.WriteAllBytesAsync(Path.Combine(folder, "global.json"), content, TestContext.Current.CancellationToken);

        // Act
        using Process process = Start(HostAssembly, folder, SdkLocator.Argument, folder);
        process.StandardInput.Close();
        string written = await process.StandardOutput.ReadToEndAsync(TestContext.Current.CancellationToken);
        await process.WaitForExitAsync(TestContext.Current.CancellationToken);

        // Assert
        string? answer = written.Split('\n').FirstOrDefault(line => line.StartsWith("rustide-sdk:", StringComparison.Ordinal));
        Assert.DoesNotContain(folder, answer ?? "", StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>Covers NEWPROJ-114: what has the name of the file and cannot be read as one does not open a way to the SDK beside it.</summary>
    /// <param name="isFolder">Whether a folder has the name; else it is a file that another program keeps to itself.</param>
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task List_WhenTheFileCannotBeRead_ShouldNotRunTheSdkBesideIt(bool isFolder)
    {
        // Arrange
        string folder = kinds.NewFolder();
        BringSdk(folder);
        string globalJson = Path.Combine(folder, "global.json");
        using FileStream? kept = isFolder ? null : new FileStream(globalJson, FileMode.CreateNew, FileAccess.ReadWrite, FileShare.None);
        if (kept is null)
        {
            Directory.CreateDirectory(globalJson);
        }
        else
        {
            await kept.WriteAsync(ContentOf("plain"), TestContext.Current.CancellationToken);
            await kept.FlushAsync(TestContext.Current.CancellationToken);
        }

        // Act
        ListProjectKindsOutcome outcome = await ListAsync(HostAssembly, folder, folder);

        // Assert
        Assert.NotEqual(OwnVersion, (outcome as ListProjectKindsOutcome.Listed)?.SdkVersion);
    }

    /// <summary>
    /// Covers NEWPROJ-097 and NEWPROJ-114: creating writes the files of the kind and builds, restores and evaluates nothing, so what the folder around the project says for a
    /// build does not run in the host. Each target of the folder would leave a file.
    /// </summary>
    [Fact]
    public async Task Create_WhenTheFolderHasFilesForABuild_ShouldRunNoneOfThem()
    {
        // Arrange
        string folder = kinds.NewFolder();
        string mark = Path.Combine(folder, "ran.txt");
        string target = $"""
            <Project InitialTargets="Mark">
              <Target Name="Mark" BeforeTargets="Restore;Build;CollectPackageReferences"><WriteLinesToFile File="{mark}" Lines="ran" /></Target>
            </Project>
            """;
        foreach (string name in new[] { "Directory.Build.props", "Directory.Build.targets", "Directory.Packages.props", "Directory.Solution.props" })
        {
            await File.WriteAllTextAsync(Path.Combine(folder, name), target, TestContext.Current.CancellationToken);
        }
        await File.WriteAllTextAsync(Path.Combine(folder, "global.json"), """{ "msbuild-sdks": { "Microsoft.NET.Sdk": "99.0.0" } }""", TestContext.Current.CancellationToken);
        await File.WriteAllTextAsync(Path.Combine(folder, "NuGet.config"), """
            <configuration><packageSources><clear /><add key="own" value="packages" /></packageSources></configuration>
            """, TestContext.Current.CancellationToken);
        string project = Path.Combine(folder, "Gate");

        // Act
        ProjectCreationReport report = await ProjectsProgram.CreateAsync(kinds, kinds.CreateRequest("Options", project));

        // Assert
        Assert.IsType<CreateProjectOutcome.Created>(report.Outcome);
        Assert.False(File.Exists(mark), "a target of the folder ran");
        Assert.False(Directory.Exists(Path.Combine(project, "obj")), "the packages were restored");
    }

    private static string HostAssembly => Path.Combine(AppContext.BaseDirectory, "Rustide.Host.dll");

    private static byte[] ContentOf(string form)
    {
        string plain = $$"""{ "sdk": {{OwnSdk}} }""";
        string text = form switch
        {
            "plain" => plain,
            "byte order mark" => $"\uFEFF{plain}",
            "escaped names" => $$"""{ "\u0073dk": { "version": "{{OwnVersion}}", "path\u0073": [ "own" ] } }""",
            "named twice" => $$"""{ "sdk": { "version": "{{OwnVersion}}", "paths": [ "own" ], "paths": [] } }""",
            "comments" => $$"""/* a */ { "sdk": /* b */ {{OwnSdk}} /* c */ }""",
            "large" => $$"""{ "x": "{{new string('a', 40_000_000)}}", "sdk": {{OwnSdk}} }""",
            "text after the end" => $"{plain} x",
            "a zero character after the end" => $"{plain}\0x",
            "a comment without an end" => $"{plain} /* a",
            "a comment after a name" => $$"""{ "sdk" /* a */ : {{OwnSdk}} }""",
            "nested deeply" => $$"""{ "x": {{new string('[', 100)}}{{new string(']', 100)}}, "sdk": {{OwnSdk}} }""",
            _ => throw new ArgumentOutOfRangeException(nameof(form), form, "no such form"),
        };
        return Encoding.UTF8.GetBytes(text);
    }

    // Copies the libraries of the installed SDK into `own` beside the file, under a version that nobody has installed: that version in an answer shows that they ran.
    private static void BringSdk(string folder)
    {
        Assert.True(MSBuildRegistration.TryRegister(AppContext.BaseDirectory, out string? failure), failure);
        string own = Directory.CreateDirectory(Path.Combine(folder, "own", "sdk", OwnVersion)).FullName;
        foreach (string file in Directory.EnumerateFiles(MSBuildRegistration.SdkFolder!))
        {
            File.Copy(file, Path.Combine(own, Path.GetFileName(file)));
        }
    }

    private static void CopyFolder(string from, string to)
    {
        Directory.CreateDirectory(to);
        foreach (string file in Directory.EnumerateFiles(from, "*", SearchOption.AllDirectories))
        {
            string copy = Path.Combine(to, Path.GetRelativePath(from, file));
            Directory.CreateDirectory(Path.GetDirectoryName(copy)!);
            File.Copy(file, copy);
        }
    }

    // Lists as for an agent.
    private async Task<ListProjectKindsOutcome> ListAsync(string assembly, string started, string asked)
    {
        using Process process = Start(assembly, started, "projects");
        await process.StandardOutput.ReadLineAsync(TestContext.Current.CancellationToken);
        await process.StandardInput.WriteLineAsync(ProjectsProgram.LineOf(kinds.ListRequest(asked) with { UserSettingsFolder = null }));
        await process.StandardInput.FlushAsync(TestContext.Current.CancellationToken);
        string line = await process.StandardOutput.ReadLineAsync(TestContext.Current.CancellationToken) ?? "";
        process.StandardInput.Close();
        await process.WaitForExitAsync(TestContext.Current.CancellationToken);
        return HostOutput.ParseEnvelope(line).Body.Deserialize(HostOutput.TypeInfoOf<ListProjectKindsResponse>())!.Outcome;
    }

    private static Process Start(string assembly, string started, params string[] arguments)
    {
        ProcessStartInfo start = new(HostProgram.DotnetPath, [assembly, .. arguments])
        {
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
            CreateNoWindow = true,
            WorkingDirectory = started,
        };
        // The first are those that the frontend does not pass on, and `dotnet test` sets the last, which a person does not have.
        foreach (string variable in new[] { "DOTNET_ROOT", "DOTNET_MULTILEVEL_LOOKUP", "MSBUILD_EXE_PATH", "MSBuildExtensionsPath", "MSBuildSDKsPath", "DOTNET_HOST_PATH" })
        {
            start.Environment.Remove(variable);
        }
        return Process.Start(start)!;
    }
}
