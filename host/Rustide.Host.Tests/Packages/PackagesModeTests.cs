using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>
/// Tests for the host for packages as a program (<c>Rustide.Host.dll packages</c>): how it takes many requests, cancels them
/// and ends (NUGET-045, NUGET-046, NUGET-049, NUGET-063 and NUGET-065 in specs/packages/nuget-window.md).
/// </summary>
public sealed class PackagesModeTests
{
    /// <summary>Covers NUGET-046: a host that nobody asks anything ends when its input does.</summary>
    [Fact]
    public async Task Host_WhenItsInputEndsWithoutARequest_ShouldEnd()
    {
        // Arrange
        using PackagePlaces places = new();
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act and assert
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-046: a request that is quick does not wait for a source that is not.</summary>
    [Fact]
    public async Task Ask_WhenAnotherRequestStillRuns_ShouldAnswerBoth()
    {
        // Arrange
        TaskCompletionSource gate = new();
        using PackageServer server = new(new MadePackage("River")) { Instead = request => request.Path == "search" ? new ServerAnswer.Later(gate.Task) : null };
        using PackagePlaces places = new(server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);
        ulong search = program.Send(PackageRequest.Search("River"));
        await server.WaitForRequestsAsync(request => request.Path == "search");

        // Act
        PackageAnswer versions = await program.AskAsync(PackageRequest.Versions("River"));
        PackageAnswer sources = await program.AskAsync(PackageRequest.Sources());
        gate.SetResult();
        PackageAnswer found = await program.ReceiveAsync();

        // Assert
        versions.AssertKind("listed");
        sources.AssertKind("listed");
        Assert.Equal((search, "searchPackagesResponse", "found"), (found.RequestId, found.Type, found.Kind));
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-046: eight at the same time, the others in their order, and a waiting one can be cancelled.</summary>
    [Fact]
    public async Task Ask_WhenThereAreMoreThanEight_ShouldLetTheOthersWaitInTheirOrder()
    {
        // Arrange
        Dictionary<string, TaskCompletionSource> gates = Enumerable.Range(1, 11).ToDictionary(number => $"river{number}", _ => new TaskCompletionSource());
        using PackageServer server = new() { Instead = request => request.Path == "search" ? new ServerAnswer.Later(gates[request.Query("q")!].Task) : null };
        using PackagePlaces places = new(server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);
        ulong[] requestIds = [.. Enumerable.Range(1, 11).Select(number => program.Send(PackageRequest.Search($"river{number}")))];
        await server.WaitForRequestsAsync(request => request.Path == "search", count: 8);

        // Act: the tenth is cancelled while it waits, then one of the first eight ends, and then another.
        program.SendCancellation(requestIds[9]);
        PackageAnswer cancelled = await program.ReceiveAsync();
        string[] first = Searched();
        gates["river3"].SetResult();
        PackageAnswer third = await program.ReceiveAsync();
        await server.WaitForRequestsAsync(request => request.Path == "search", count: 9);
        string[] second = Searched();
        gates["river5"].SetResult();
        PackageAnswer fifth = await program.ReceiveAsync();
        await server.WaitForRequestsAsync(request => request.Path == "search", count: 10);

        // Assert
        Assert.Equal((requestIds[9], "cancelled"), (cancelled.RequestId, cancelled.Kind));
        Assert.Equal(Enumerable.Range(1, 8).Select(number => $"river{number}").Order(StringComparer.Ordinal), first.Order(StringComparer.Ordinal));
        Assert.Equal((requestIds[2], requestIds[4]), (third.RequestId, fifth.RequestId));
        Assert.Equal("river9", second[^1]);
        Assert.Equal("river11", Searched()[^1]);

        string[] Searched() => [.. server.Requests.Where(request => request.Path == "search").Select(request => request.Query("q")!)];
    }

    /// <summary>Covers NUGET-046: the answer comes although the source never does, and is the last thing about the request.</summary>
    [Theory]
    [MemberData(nameof(AskingKinds))]
    public async Task Cancel_WhenTheSourceHangs_ShouldAnswerAndGoOn(string kind)
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River", "1.2.0")) { Instead = request => request.Path == "v3/index.json" ? null : ServerAnswer.Hang };
        using PackagePlaces places = new(server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);
        ulong requestId = program.Send(PackageRequest.Asking(kind));
        await server.WaitForRequestsAsync(request => request.Path != "v3/index.json");

        // Act
        program.SendCancellation(requestId);
        PackageAnswer answer = await program.ReceiveAsync();
        PackageAnswer next = await program.AskAsync(PackageRequest.Sources());

        // Assert
        Assert.Equal((requestId, $"{kind}Response"), (answer.RequestId, answer.Type));
        answer.AssertIs("""{ "kind": "cancelled" }""");
        next.AssertKind("listed");
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-046: also while the very first answer of the source is awaited.</summary>
    [Fact]
    public async Task Cancel_WhenTheIndexOfTheSourceHangs_ShouldAnswer()
    {
        // Arrange
        using PackageServer server = new() { Instead = _ => ServerAnswer.Hang };
        using PackagePlaces places = new(server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);
        ulong requestId = program.Send(PackageRequest.Search("River"));
        await server.WaitForRequestsAsync(_ => true);

        // Act
        program.SendCancellation(requestId);
        PackageAnswer answer = await program.ReceiveAsync();

        // Assert
        Assert.Equal((requestId, "cancelled"), (answer.RequestId, answer.Kind));
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-046: what was answered, or never asked, cannot be cancelled, and nothing is said about it.</summary>
    [Fact]
    public async Task Cancel_WhenTheRequestIsAnsweredOrUnknown_ShouldSayNothing()
    {
        // Arrange
        using PackagePlaces places = new();
        using PackagesProgram program = await PackagesProgram.StartAsync(places);
        PackageAnswer answered = await program.AskAsync(PackageRequest.Sources());

        // Act
        program.SendCancellation(answered.RequestId);
        program.SendCancellation(4_711);
        PackageAnswer next = await program.AskAsync(PackageRequest.Sources());

        // Assert
        next.AssertKind("listed");
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-046: it waits for no source, neither for one that is asked nor for one that would be asked next.</summary>
    [Fact]
    public async Task Host_WhenItsInputEndsWhileSourcesHang_ShouldEndWithoutWaitingForThem()
    {
        // Arrange
        using PackageServer server = new() { Instead = request => request.Path == "search" ? ServerAnswer.Hang : null };
        using PackagePlaces places = new(server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);
        for (int number = 0; number < 10; number++)
        {
            program.Send(PackageRequest.Search($"river{number}"));
        }
        await server.WaitForRequestsAsync(request => request.Path == "search", count: 8);

        // Act
        (int exitCode, string[] lines) = await program.CloseAsync();

        // Assert: had it waited, the time of the requests would have run out.
        Assert.Equal(0, exitCode);
        Assert.DoesNotContain(lines, line => line.Contains("timedOut", StringComparison.Ordinal));
        Assert.Equal(8, server.Requests.Count(request => request.Path == "search"));
    }

    /// <summary>Covers NUGET-046: a request of another kind, and a line that is no message, get no answer but a line on standard error.</summary>
    [Theory]
    [InlineData("""{ "type": "listProjectKindsRequest", "body": { "requestId": 90, "folder": "D:/Quiet", "cacheFolder": "D:/Quiet", "userSettingsFolder": null } }""")]
    [InlineData("""{ "type": "readMindsRequest", "body": { "requestId": 90 } }""")]
    [InlineData("""{ "type": "searchPackagesRequest", "body": { "requestId": 90 } }""")]
    [InlineData("no message at all")]
    public async Task Ask_WhenTheLineIsNoRequestAboutPackages_ShouldOnlyNoteItAndGoOn(string line)
    {
        // Arrange
        using PackagePlaces places = new();
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        program.SendLine(line);
        PackageAnswer next = await program.AskAsync(PackageRequest.Sources());

        // Assert
        next.AssertKind("listed");
        await program.EndAsync();
        Assert.NotEmpty(program.Diagnostics.Trim());
    }

    /// <summary>Covers NUGET-065: a request past a limit is no message.</summary>
    [Fact]
    public async Task Ask_WhenARequestIsPastALimit_ShouldNotAnswerIt()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River", "1.2.0"));
        using PackagePlaces places = new(server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);
        string longName = new('n', 257);
        PackageRequest[] wrong =
        [
            PackageRequest.Search(new string('t', 1_025)),
            PackageRequest.Search("River", skipped: 10_001),
            PackageRequest.Search("River", maximum: 101),
            PackageRequest.Search("River", maximum: 0),
            PackageRequest.Search("River", source: longName),
            PackageRequest.Search("River", wait: 100_001),
            PackageRequest.Search("River", wait: 0),
            PackageRequest.Check([.. Enumerable.Repeat("River/1.2.0", 101)]),
            PackageRequest.Check([$"{longName}/1.2.0"]),
            PackageRequest.Versions(longName),
            PackageRequest.Describe("River", longName),
            PackageRequest.Text("River", "1.2.0", text: "secrets"),
            PackageRequest.Installed(new string('p', 32_768), places.Folder),
        ];

        // Act
        foreach (PackageRequest request in wrong)
        {
            program.SendWrong(request);
        }
        PackageAnswer next = await program.AskAsync(PackageRequest.Sources());

        // Assert
        next.AssertKind("listed");
        await program.EndAsync();
        Assert.Empty(server.Requests);
    }

    /// <summary>Covers NUGET-065: what is at its limit is a message; the limit of the text counts characters, not halves of them.</summary>
    [Fact]
    public async Task Ask_WhenARequestIsAtItsLimits_ShouldAnswerIt()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River", "1.2.0"));
        using PackagePlaces places = new(server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer found = await program.AskAsync(PackageRequest.Search(string.Concat(Enumerable.Repeat("𝄞", 1_024)), skipped: 10_000, maximum: 100));
        PackageAnswer checkedOnes = await program.AskAsync(PackageRequest.Check([.. Enumerable.Repeat("River/1.2.0", 100)]));

        // Assert
        found.AssertIs("""{ "kind": "found", "packages": [], "mayHaveMore": false }""");
        Assert.Equal(100, checkedOnes.List("checked", "packages").Length);
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-063: a host that was started for something else does not answer.</summary>
    [Fact]
    public async Task Ask_WhenTheHostWasStartedForProjects_ShouldNotAnswer()
    {
        // Arrange
        await using MadeProjectKinds kinds = new();
        using ProjectsProgram program = new(kinds);
        await program.ReceiveReadyAsync();

        // Act
        program.SendLine(JsonSerializer.Serialize(new { type = "listPackageSourcesRequest", body = new { requestId = 8, folder = kinds.NewFolder() } }));
        (int exitCode, string[] lines) = await program.CloseAsync();

        // Assert
        Assert.Equal(0, exitCode);
        Assert.Empty(lines);
    }

    /// <summary>Covers NUGET-049: every request says which SDK is missing and which file asks for it.</summary>
    [Theory]
    [InlineData("listPackageSources")]
    [InlineData("listInstalledPackages")]
    [InlineData("searchPackages")]
    [InlineData("readPackageIcon")]
    public async Task Ask_WhenThereIsNoSdk_ShouldSayWhichAndWhere(string kind)
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River", "1.2.0"));
        using PackagePlaces places = new(server);
        string globalJson = places.Solution.WriteFile("global.json", """{ "sdk": { "version": "99.0.100", "rollForward": "disable" } }""");

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, RequestOf(kind, places));

        // Assert
        answer.AssertIs($$"""{ "kind": "failed", "failure": { "kind": "noSdk", "requestedVersion": "99.0.100", "globalJsonPath": {{JsonSerializer.Serialize(globalJson)}} } }""");
        Assert.Empty(server.Requests);
    }

    /// <summary>Covers NUGET-049: what lies in a solution is not run for a search.</summary>
    [Theory]
    [InlineData("listPackageSources")]
    [InlineData("listInstalledPackages")]
    [InlineData("searchPackages")]
    [InlineData("readPackageIcon")]
    public async Task Ask_WhenTheSolutionBringsAnSdkAlong_ShouldRefuseAndNameTheFile(string kind)
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River", "1.2.0"));
        using PackagePlaces places = new(server);
        string globalJson = places.Solution.WriteFile("global.json", """{ "sdk": { "paths": [ "own", "$host$" ] } }""");

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, RequestOf(kind, places));

        // Assert
        answer.AssertIs($$"""{ "kind": "failed", "failure": { "kind": "sdkBroughtAlong", "globalJsonPath": {{JsonSerializer.Serialize(globalJson)}} } }""");
        Assert.Empty(server.Requests);
    }

    public static TheoryData<string> AskingKinds() => [.. PackageRequest.AskingKinds];

    private static PackageRequest RequestOf(string kind, PackagePlaces places) => kind switch
    {
        "listPackageSources" => PackageRequest.Sources(),
        "listInstalledPackages" => PackageRequest.Installed(places.Solution.PathOf("Shop/Shop.csproj"), places.Solution.PathOf("Shop/obj")),
        _ => PackageRequest.Asking(kind),
    };
}
