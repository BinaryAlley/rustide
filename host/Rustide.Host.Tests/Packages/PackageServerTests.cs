using System.Diagnostics;
using System.Net;
using System.Text.Json.Nodes;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>
/// Tests for the helpers of the tests in this folder: that the server of packages speaks as NuGet expects, asked by the
/// commands of the .NET SDK and by the restore of the host for builds, and that the trap for credential providers works.
/// </summary>
public sealed class PackageServerTests
{
    private const string Weak = """
        {
          "deprecation": { "reasons": ["Legacy"], "message": "Use Lake.", "alternatePackage": { "id": "Lake", "range": "[2.0.0, )" } },
          "vulnerabilities": [{ "advisoryUrl": "https://weak.invalid/1", "severity": "2" }]
        }
        """;

    [Fact]
    public async Task Search_WhenTheSdkAsks_ShouldFindWhatTheServerHas()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River"), new MadePackage("River", "1.2.0"), new MadePackage("River", "2.0.0-beta.1"), new MadePackage("Pond"));
        using PackagePlaces places = new(server);

        // Act
        string output = await RunDotnetAsync(places, "package", "search", "riv", "--format", "json");

        // Assert
        JsonNode result = JsonNode.Parse(output[output.IndexOf('{', StringComparison.Ordinal)..])!["searchResult"]![0]!;
        JsonNode found = Assert.Single(result["packages"]!.AsArray())!;
        Assert.Equal(("River", "1.2.0"), (found["id"]!.GetValue<string>(), found["latestVersion"]!.GetValue<string>()));
        Assert.Contains(server.Requests, request => request.Query("q") == "riv");
    }

    /// <summary>The versions, the warnings and the archives, with an account, and with the versions in a file of their own.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task Restore_WhenTheServerHasThePackage_ShouldBringItWithItsWarnings(bool hasSeparatePages)
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River", "1.2.0") { Served = Weak }, new MadePackage("River", "1.3.0")) { Account = ("ann", "pass-word"), HasSeparatePages = hasSeparatePages };
        using PackagePlaces places = new("Shop.Core");
        places.Configure([("Own", server.Address)], """<packageSourceCredentials><Own><add key="Username" value="ann" /><add key="ClearTextPassword" value="pass-word" /></Own></packageSourceCredentials>""");
        string project = WriteProject(places, "River", "1.2.0");

        // Act
        BuildReport report = await places.RestoreAsync();
        string deprecated = await RunDotnetAsync(places, "list", project, "package", "--deprecated");
        string vulnerable = await RunDotnetAsync(places, "list", project, "package", "--vulnerable");
        string outdated = await RunDotnetAsync(places, "list", project, "package", "--outdated");

        // Assert
        Assert.Equal("succeeded", report.Response.Outcome);
        Assert.True(File.Exists(Path.Combine(places.UnpackedFolder, "river", "1.2.0", "river.nuspec")), "the package was not unpacked");
        Assert.Contains("Legacy", deprecated, StringComparison.Ordinal);
        Assert.Contains("https://weak.invalid/1", vulnerable, StringComparison.Ordinal);
        Assert.Contains("1.3.0", outdated, StringComparison.Ordinal);
    }

    /// <summary>Without this the tests that no provider is started would show nothing.</summary>
    [Fact]
    public async Task CredentialTrap_WhenARestoreNeedsAnAccount_ShouldNoticeThatItWasStarted()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River")) { Account = ("ann", "pass-word") };
        using PackagePlaces places = new("Shop.Core");
        places.Configure([("Own", server.Address)]);
        WriteProject(places, "River", "1.0.0");
        CredentialTrap trap = new(places);

        // Act
        BuildReport report = await places.RestoreAsync();

        // Assert
        Assert.Equal("failed", report.Response.Outcome);
        Assert.True(trap.WasStarted, "a restore did not start the credential provider");
    }

    [Fact]
    public async Task Server_WhenItAnswersOtherwise_ShouldDoSoAndNoteWhatWasAsked()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River"));
        using HttpClient client = new(new HttpClientHandler { AllowAutoRedirect = false });
        TaskCompletionSource gate = new();
        server.Instead = request => request.Path switch
        {
            "wrong" => ServerAnswer.Status(500),
            "elsewhere" => ServerAnswer.Redirect("http://elsewhere.invalid/"),
            "broken" => ServerAnswer.BreakOff,
            "endless" => ServerAnswer.NeverEnding,
            "flat/river/index.json" => new ServerAnswer.Later(gate.Task),
            _ => null,
        };
        CancellationToken end = TestContext.Current.CancellationToken;

        // Act
        HttpStatusCode wrong = (await client.GetAsync(server.PlaceOf("wrong"), end)).StatusCode;
        Uri? elsewhere = (await client.GetAsync(server.PlaceOf("elsewhere"), end)).Headers.Location;
        Exception? broken = await Record.ExceptionAsync(() => client.GetStringAsync(server.PlaceOf("broken"), end));
        using Stream endless = await client.GetStreamAsync(server.PlaceOf("endless"), end);
        await endless.ReadExactlyAsync(new byte[1_000_000], end);
        Task<string> late = client.GetStringAsync(server.PlaceOf("flat/river/index.json"), end);
        await server.WaitForRequestsAsync(request => request.Path == "flat/river/index.json");
        bool wasEarly = late.IsCompleted;
        gate.SetResult();

        // Assert
        Assert.Equal((HttpStatusCode.InternalServerError, "http://elsewhere.invalid/"), (wrong, elsewhere?.ToString()));
        Assert.IsType<HttpRequestException>(broken);
        Assert.False(wasEarly, "the answer did not wait");
        Assert.Contains("1.0.0", await late, StringComparison.Ordinal);
        Assert.Equal(["wrong", "elsewhere", "broken", "endless", "flat/river/index.json"], server.Requests.Select(request => request.Path));
        Assert.Equal(HttpStatusCode.NotFound, (await client.GetAsync($"{server.Origin}/other-key/v3/index.json", end)).StatusCode);
    }

    private static string WriteProject(PackagePlaces places, string package, string version) => places.Solution.WriteFile("Shop.Core/Shop.Core.csproj", $"""
        <Project Sdk="Microsoft.NET.Sdk">
          <PropertyGroup><TargetFramework>{BuildSolution.TargetFramework}</TargetFramework></PropertyGroup>
          <ItemGroup><PackageReference Include="{package}" Version="{version}" /></ItemGroup>
        </Project>
        """);

    private static async Task<string> RunDotnetAsync(PackagePlaces places, params string[] arguments)
    {
        ProcessStartInfo start = new(HostProgram.DotnetPath, arguments)
        {
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            CreateNoWindow = true,
            WorkingDirectory = places.Folder,
        };
        foreach ((string name, string value) in places.Variables)
        {
            start.Environment[name] = value;
        }
        start.Environment["DOTNET_CLI_UI_LANGUAGE"] = "en";
        using Process process = Process.Start(start)!;
        Task<string> output = process.StandardOutput.ReadToEndAsync(TestContext.Current.CancellationToken);
        string errors = await process.StandardError.ReadToEndAsync(TestContext.Current.CancellationToken);
        await process.WaitForExitAsync(TestContext.Current.CancellationToken);
        Assert.True(process.ExitCode == 0, $"dotnet {string.Join(' ', arguments)} ended with {process.ExitCode}: {await output}{errors}");
        return await output;
    }
}
