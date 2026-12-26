using System.Diagnostics;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Building;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Evaluation;

/// <summary>
/// Tests for a <c>global.json</c> above the folder of the host, which counts for the host as long as none lies nearer (NEWPROJ-115 in specs/shell/new-project.md):
/// the host brings one of its own, and without that one it looks for no SDK.
/// </summary>
public sealed class FileAboveTheHostTests(MadeProjectKinds kinds) : IClassFixture<MadeProjectKinds>
{
    /// <summary>Covers NEWPROJ-115: the host and what is published of it have the file, and no folder of the sources has one that would count for our own builds.</summary>
    [Fact]
    public async Task Publish_WhenTheHostIsPackaged_ShouldBringTheFileAtWhichTheSearchEnds()
    {
        // Arrange
        string sources = SourceFolder();
        ProcessStartInfo start = new(HostProgram.DotnetPath,
            ["msbuild", Path.Combine(sources, "Rustide.Host", "Rustide.Host.csproj"), "-t:ComputeResolvedFilesToPublishList", "-getItem:ResolvedFileToPublish", "-p:NoBuild=true", "-nodeReuse:false"])
        {
            RedirectStandardOutput = true,
            CreateNoWindow = true,
            StandardOutputEncoding = Encoding.UTF8,
        };

        // Act
        using Process process = Process.Start(start)!;
        string written = await process.StandardOutput.ReadToEndAsync(TestContext.Current.CancellationToken);
        await process.WaitForExitAsync(TestContext.Current.CancellationToken);

        // Assert
        Assert.True(process.ExitCode == 0, written);
        IEnumerable<string> published = JsonNode.Parse(written)!["Items"]!["ResolvedFileToPublish"]!.AsArray().Select(item => (string)item!["RelativePath"]!);
        Assert.Contains("global.json", published);
        using JsonDocument own = JsonDocument.Parse(await File.ReadAllTextAsync(Path.Combine(AppContext.BaseDirectory, "global.json"), TestContext.Current.CancellationToken));
        Assert.Empty(own.RootElement.EnumerateObject());
        Assert.DoesNotContain(
            Directory.EnumerateFiles(sources, "global.json", SearchOption.AllDirectories),
            file => !Path.GetRelativePath(sources, file).Split(Path.DirectorySeparatorChar).Any(part => part is "bin" or "obj"));
    }

    /// <summary>Covers NEWPROJ-115 and NEWPROJ-114: without the host's own file, both requests about projects are refused with the name of the one above, which names no place itself.</summary>
    [Fact]
    public async Task ProjectsMode_WhenTheHostsOwnFileIsMissing_ShouldRefuseAndNameTheOneAbove()
    {
        // Arrange
        (string hostFolder, string above) = HostBelowAFile();
        string folder = kinds.NewFolder();
        using MovedProgram listing = new(hostFolder, "projects");
        using MovedProgram creating = new(hostFolder, "projects");

        // Act
        JsonNode listed = await listing.AskAsync(ProjectsProgram.LineOf(kinds.ListRequest(folder)), "listProjectKindsResponse");
        JsonNode created = await creating.AskAsync(ProjectsProgram.LineOf(kinds.CreateRequest("Options", Path.Combine(folder, "New"))), "createProjectResponse");

        // Assert
        Assert.Equal(new ListProjectKindsOutcome.SdkBroughtAlong(above), listed.Deserialize(HostOutput.TypeInfoOf<ListProjectKindsResponse>())!.Outcome);
        Assert.Equal(
            new CreateProjectOutcome.Refused(new CreationRefusal.SdkBroughtAlong(above)), created.Deserialize(HostOutput.TypeInfoOf<CreateProjectResponse>())!.Outcome);
        Assert.Empty(FolderContents.Files(folder));
    }

    /// <summary>Covers NEWPROJ-115 for the modes that load, build or test a solution, which find their SDK in the same way: nothing is built, and the message names the file.</summary>
    [Fact]
    public async Task BuildMode_WhenTheHostsOwnFileIsMissing_ShouldBuildNothingAndNameTheOneAbove()
    {
        // Arrange
        (string hostFolder, string above) = HostBelowAFile();
        using BuildSolution solution = new("Shop/Shop.csproj");
        solution.WriteLibrary("Shop", "public class Customer;");
        using MovedProgram program = new(hostFolder, "build");

        // Act
        await program.AskAsync(MovedProgram.LineOf(BuildProgram.RequestFor(solution)), "buildSolutionResponse");

        // Assert
        Assert.Contains(program.Texts, text => text.Contains(above, StringComparison.Ordinal));
        Assert.False(Directory.Exists(solution.PathOf("Shop/bin")), "the project was built");
    }

    /// <summary>Covers NEWPROJ-115 and SYNTAX-082: agents read what is said about a solution that cannot be loaded, so it does not name the folder.</summary>
    [Fact]
    public void DescribeMissing_WhenAFileAboveTheHostCounts_ShouldSaySoAndNameItsFolderOnlyForPeople()
    {
        // Arrange
        string above = Path.Combine(kinds.NewFolder(), "global.json");
        File.WriteAllText(above, "{}");
        string hostFolder = Directory.CreateDirectory(Path.Combine(Path.GetDirectoryName(above)!, "host")).FullName;
        string solutionFolder = kinds.NewFolder();

        // Act
        string forPeople = RequestedSdk.DescribeMissing(solutionFolder, hostFolder);
        string forLoading = RequestedSdk.DescribeMissingForLoading(solutionFolder, hostFolder);

        // Assert
        Assert.Contains(above, forPeople, StringComparison.Ordinal);
        Assert.Contains("global.json", forLoading, StringComparison.Ordinal);
        Assert.DoesNotContain(Path.GetDirectoryName(above)!, forLoading, StringComparison.Ordinal);
    }

    /// <summary>Covers NEWPROJ-115: only a file above the host's folder is in the way, and none at all is not.</summary>
    [Theory]
    [InlineData(false, false, false)]
    [InlineData(true, false, true)]
    [InlineData(true, true, false)]
    public void FindFileAboveTheHost_WhenAsked_ShouldReturnOnlyAFileThatCountsInPlaceOfItsOwn(bool isOneAbove, bool hasItsOwn, bool isFound)
    {
        // Arrange
        string outer = kinds.NewFolder();
        string hostFolder = Directory.CreateDirectory(Path.Combine(outer, "rustide", "host")).FullName + Path.DirectorySeparatorChar;
        string above = Path.Combine(outer, "global.json");
        if (isOneAbove)
        {
            File.WriteAllText(above, "{}");
        }
        if (hasItsOwn)
        {
            File.WriteAllText(Path.Combine(hostFolder, "global.json"), "{}");
        }

        // Act
        string? found = RequestedSdk.FindFileAboveTheHost(hostFolder);

        // Assert
        Assert.Equal(isFound ? above : null, found);
    }

    private static string SourceFolder()
    {
        DirectoryInfo? folder = new(AppContext.BaseDirectory);
        while (folder is not null && !File.Exists(Path.Combine(folder.FullName, "Rustide.Host.slnx")))
        {
            folder = folder.Parent;
        }
        return folder?.FullName ?? throw new InvalidOperationException("The tests do not run below the folder of their sources.");
    }

    // Copies the host without its own file into a folder below one with a file that chooses nothing.
    private (string HostFolder, string Above) HostBelowAFile()
    {
        string outer = kinds.NewFolder();
        string hostFolder = Path.Combine(outer, "rustide", "host");
        foreach (string file in Directory.EnumerateFiles(AppContext.BaseDirectory, "*", SearchOption.AllDirectories))
        {
            string copy = Path.Combine(hostFolder, Path.GetRelativePath(AppContext.BaseDirectory, file));
            Directory.CreateDirectory(Path.GetDirectoryName(copy)!);
            File.Copy(file, copy);
        }
        File.Delete(Path.Combine(hostFolder, "global.json"));
        string above = Path.Combine(outer, "global.json");
        File.WriteAllText(above, "{}");
        return (hostFolder, above);
    }

    private sealed class MovedProgram(string hostFolder, string mode) : HostProgram(mode, hostFolder: hostFolder)
    {
        /// <summary>All texts in the messages that the program has sent.</summary>
        public List<string> Texts { get; } = [];

        public static string LineOf(BuildSolutionRequest request) => LineOf("buildSolutionRequest", request);

        /// <summary>Sends <paramref name="line"/> and returns the body of the first message of the type <paramref name="answer"/>.</summary>
        public async Task<JsonNode> AskAsync(string line, string answer)
        {
            SendLine(line);
            while (true)
            {
                (string type, JsonNode body) = await ReceiveEnvelopeAsync();
                Texts.AddRange(TextsOf(body));
                if (type == answer)
                {
                    return body;
                }
            }
        }

        private static IEnumerable<string> TextsOf(JsonNode? node) => node switch
        {
            JsonObject members => members.SelectMany(member => TextsOf(member.Value)),
            JsonArray elements => elements.SelectMany(TextsOf),
            JsonValue value when value.TryGetValue(out string? text) => [text],
            _ => [],
        };
    }
}
