using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Evaluation;

/// <summary>End-to-end tests of what a project's properties come to: real MSBuild, from the .NET SDK the host locates, on hand-written projects.</summary>
public sealed class ProjectPropertiesTests : IDisposable
{
    private const string Project =
        """
        <Project Sdk="Microsoft.NET.Sdk">
          <PropertyGroup>
            <TargetFramework>net10.0</TargetFramework>
            <Nullable>enable</Nullable>
          </PropertyGroup>
          <PropertyGroup Condition="'$(Configuration)|$(Platform)'=='Debug|AnyCPU'">
            <DefineConstants>$(DefineConstants);WATER</DefineConstants>
          </PropertyGroup>
        </Project>
        """;

    private readonly SampleProjects _projects = new();

    public void Dispose() => _projects.Dispose();

    /// <summary>Covers PROJPROP-021 and PROJPROP-022: each property comes with its value, how it is written and the file that sets it.</summary>
    [Fact]
    public async Task RunAsync_WhenPropertiesAreAskedFor_ShouldTellValueTextAndFile()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Gate", Project);

        // Act
        JsonNode outcome = await AskAsync(projectPath, ["Debug"], ["Nullable", "AssemblyName", "NoSuchProperty"]);

        // Assert
        Assert.Equal("evaluated", Text(outcome["kind"]));
        JsonArray properties = PropertiesOf(outcome, 0);
        Assert.Equal(["Nullable", "AssemblyName"], properties.Select(property => Text(property!["name"])));
        Assert.Equal(("enable", projectPath), (Text(properties[0]!["value"]), Text(properties[0]!["sourcePath"])));
        Assert.Equal(("Gate", "$(MSBuildProjectName)"), (Text(properties[1]!["value"]), Text(properties[1]!["written"])));
        Assert.NotEqual(projectPath, Text(properties[1]!["sourcePath"]));
    }

    /// <summary>Covers PROJPROP-033: each configuration has its own result.</summary>
    [Fact]
    public async Task RunAsync_WhenAValueDependsOnTheConfiguration_ShouldTellItForEach()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Gate", Project);

        // Act
        JsonNode outcome = await AskAsync(projectPath, ["Debug", "Release"], ["DefineConstants"]);

        // Assert
        Assert.Contains("WATER", Text(PropertiesOf(outcome, 0)[0]!["value"]), StringComparison.Ordinal);
        Assert.DoesNotContain("WATER", Text(PropertiesOf(outcome, 1)[0]!["value"]), StringComparison.Ordinal);
    }

    /// <summary>Covers PROJPROP-036: a value of an imported file names that file.</summary>
    [Fact]
    public async Task RunAsync_WhenDirectoryBuildPropsSetsAProperty_ShouldNameThatFile()
    {
        // Arrange
        string projectPath = _projects.WriteProject("Gate", Project);
        string propsPath = Path.Combine(Path.GetDirectoryName(projectPath)!, "Directory.Build.props");
        await File.WriteAllTextAsync(propsPath, "<Project><PropertyGroup><AllowUnsafeBlocks>true</AllowUnsafeBlocks></PropertyGroup></Project>", TestContext.Current.CancellationToken);

        // Act
        JsonNode outcome = await AskAsync(projectPath, ["Debug"], ["AllowUnsafeBlocks"]);

        // Assert
        Assert.Equal(propsPath, Text(PropertiesOf(outcome, 0)[0]!["sourcePath"]));
    }

    /// <summary>Covers PROJPROP-043: the usings of the project and those of .NET come with the file that names them, and without the implicit ones only the own are left.</summary>
    [Theory]
    [InlineData("enable", true)]
    [InlineData("disable", false)]
    public async Task RunAsync_WhenTheProjectHasGlobalUsings_ShouldTellThemWithTheirFiles(string implicitUsings, bool hasImported)
    {
        // Arrange
        string text = Project.Replace("<Nullable>enable</Nullable>", $"<ImplicitUsings>{implicitUsings}</ImplicitUsings>", StringComparison.Ordinal)
            .Replace("</Project>", """<ItemGroup><Using Include="System.Math" Static="True" /><Using Include="River.Depth" Alias="Depth" /></ItemGroup></Project>""", StringComparison.Ordinal);
        string projectPath = _projects.WriteProject("Gate", text);

        // Act
        JsonNode outcome = await AskAsync(projectPath, ["Debug", "Release"], []);

        // Assert
        JsonNode?[] usings = [.. outcome["globalUsings"]!.AsArray()];
        JsonNode?[] own = [.. usings.Where(item => Text(item!["sourcePath"]) == projectPath)];
        Assert.Equal([("System.Math", "", true), ("River.Depth", "Depth", false)], own.Select(item => (Text(item!["name"]), Text(item["alias"]), item["isStatic"]!.GetValue<bool>())));
        Assert.Equal(hasImported, usings.Any(item => Text(item!["name"]) == "System.Linq" && Text(item["sourcePath"]) != projectPath));
    }

    /// <summary>Covers the edge case of a broken file.</summary>
    [Theory]
    [InlineData("<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup>")]
    [InlineData("<Project Sdk=\"No.Such.Sdk\" />")]
    public async Task RunAsync_WhenTheProjectIsBroken_ShouldSayWhy(string text)
    {
        // Act
        JsonNode outcome = await AskAsync(_projects.WriteProject("Gate", text), ["Debug"], ["Nullable"]);

        // Assert
        Assert.Equal("failed", Text(outcome["kind"]));
        Assert.NotEmpty(Text(outcome["message"]));
    }

    /// <summary>Covers PROJPROP-021: a path that is not absolute is refused.</summary>
    [Fact]
    public async Task RunAsync_WhenThePathIsNotAbsolute_ShouldFail()
    {
        // Act
        JsonNode outcome = await AskAsync("Gate.csproj", ["Debug"], ["Nullable"]);

        // Assert
        Assert.Equal("failed", Text(outcome["kind"]));
    }

    private static string Text(JsonNode? node) => node?.GetValue<string>() ?? "";

    private static JsonArray PropertiesOf(JsonNode outcome, int index) => outcome["configurations"]![index]!["properties"]!.AsArray();

    private async Task<JsonNode> AskAsync(string projectPath, string[] configurations, string[] names)
    {
        HostOutput output = new();
        string line = JsonSerializer.Serialize(new
        {
            type = "projectPropertiesRequest",
            body = new
            {
                requestId = 1UL,
                solutionPath = _projects.SolutionPath,
                projectPath,
                pairs = configurations.Select(configuration => new { configuration, platform = "AnyCPU" }),
                names,
            },
        });
        await new HostSession(new StringReader(line + "\n"), output.Writer, TextWriter.Null).RunAsync();
        string answer = Assert.Single(output.Lines, written => written.Contains("projectPropertiesResponse", StringComparison.Ordinal));
        return JsonNode.Parse(answer)!["body"]!["outcome"]!;
    }
}
