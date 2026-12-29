using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>
/// Tests for trying out a change while it is cancelled, while nobody takes its output, and while a source is in trouble or has secrets (NUGET-044,
/// NUGET-046, NUGET-056, NUGET-059, NUGET-061, NUGET-062, NUGET-063 and NUGET-068).
/// </summary>
public sealed class PackageChangeTroubleTests : IClassFixture<ChangeableProjects>
{
    private const string Archive = "flat/pond/1.4.0/pond.1.4.0.nupkg";

    private readonly ChangeableProjects _projects;

    public PackageChangeTroubleTests(ChangeableProjects projects)
    {
        _projects = projects;
        projects.Renew();
    }

    private PackageRequest InstallPond => _projects.RequestFor("Bare", "install Pond/1.4.0");

    /// <summary>
    /// Covers NUGET-046 and NUGET-056: whatever hangs, the answer comes and is the last thing about the change, nothing has changed, other requests are
    /// answered meanwhile, and the same change works afterwards.
    /// </summary>
    [Theory]
    [InlineData("the source")]
    [InlineData("the download")]
    [InlineData("the middle of the download")]
    public async Task Cancel_WhenSomethingHangs_ShouldAnswerAndGoOn(string what)
    {
        // Arrange
        _projects.Server.Instead = request => (what, request.Path) switch
        {
            ("the source", _) => ServerAnswer.Hang,
            ("the download", Archive) => ServerAnswer.Hang,
            ("the middle of the download", Archive) => new ServerAnswer.Half(new MadePackage("Pond", "1.4.0").ToArchive()),
            _ => null,
        };
        int requestCount = _projects.Server.Requests.Count;
        IReadOnlyList<string> before = FolderContents.Describe(_projects.Places.Folder);
        using PackagesProgram program = await PackagesProgram.StartAsync(_projects.Places);
        ulong change = await SendAsync(program, InstallPond, request => what == "the source" || request.Path == Archive, requestCount);

        // Act
        ulong sources = program.Send(PackageRequest.Sources());
        PackageAnswer meanwhile = await NextAnswerAsync(program);
        program.SendCancellation(change);
        PackageChangeReport cancelled = await program.FollowAsync(change);
        bool isUnpacked = _projects.IsUnpacked("Pond", "1.4.0");
        _projects.Server.Instead = null;
        PackageChangeReport again = await program.ChangeAsync(InstallPond);

        // Assert
        Assert.Equal((sources, "listed"), (meanwhile.RequestId, meanwhile.Kind));
        cancelled.Answer.AssertIs("""{ "kind": "cancelled" }""");
        Assert.False(isUnpacked, "a package that was not downloaded counts as one that is there");
        Assert.Equal(["Pond >1.4.0 net11.0"], again.Effects);
        Assert.Equal(before, FolderContents.Describe(_projects.Places.Folder));
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-046: right behind the request.</summary>
    [Fact]
    public async Task Cancel_WhenTheChangeWasOnlyJustSent_ShouldAnswer()
    {
        // Arrange
        _projects.Server.Instead = _ => ServerAnswer.Hang;
        using PackagesProgram program = await PackagesProgram.StartAsync(_projects.Places);

        // Act
        ulong change = program.Send(InstallPond);
        program.SendCancellation(change);
        PackageChangeReport report = await program.FollowAsync(change);

        // Assert
        report.Answer.AssertIs("""{ "kind": "cancelled" }""");
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-046: while eight others are worked on; the change is never begun.</summary>
    [Fact]
    public async Task Cancel_WhenTheChangeStillWaits_ShouldAnswerWithoutAskingTheSource()
    {
        // Arrange
        _projects.Server.Instead = request => request.Path == "search" ? ServerAnswer.Hang : null;
        int requestCount = _projects.Server.Requests.Count;
        using PackagesProgram program = await PackagesProgram.StartAsync(_projects.Places);
        for (int number = 0; number < 8; number++)
        {
            program.Send(PackageRequest.Search($"river{number}"));
        }
        ulong change = program.Send(InstallPond);

        // Act
        program.SendCancellation(change);
        PackageChangeReport report = await program.FollowAsync(change);

        // Assert
        report.Answer.AssertIs("""{ "kind": "cancelled" }""");
        Assert.Empty(report.Batches);
        await program.CloseAsync();
        Assert.DoesNotContain(_projects.Server.Requests.Skip(requestCount), request => request.Path.Contains("pond", StringComparison.Ordinal));
    }

    /// <summary>Covers NUGET-046: a host whose input ends waits for no download, and leaves no half of a package behind.</summary>
    [Fact]
    public async Task Host_WhenItsInputEndsDuringADownload_ShouldEndWithoutAnAnswer()
    {
        // Arrange
        _projects.Server.Instead = request => request.Path == Archive ? new ServerAnswer.Half(new MadePackage("Pond", "1.4.0").ToArchive()) : null;
        int requestCount = _projects.Server.Requests.Count;
        using PackagesProgram program = await PackagesProgram.StartAsync(_projects.Places);
        await SendAsync(program, InstallPond, request => request.Path == Archive, requestCount);

        // Act
        (int exitCode, string[] lines) = await program.CloseAsync();

        // Assert
        Assert.Equal(0, exitCode);
        Assert.DoesNotContain(lines, line => line.Contains("preparePackageChangeResponse", StringComparison.Ordinal));
        Assert.False(_projects.IsUnpacked("Pond", "1.4.0"), "a package that was not downloaded counts as one that is there");
    }

    /// <summary>Covers NUGET-063: not more output comes than was allowed until it is taken, other requests are answered meanwhile, and no error is left out.</summary>
    [Fact]
    public async Task Change_WhenItsOutputIsNotTaken_ShouldHoldItBackAndThenTellEveryError()
    {
        // Arrange
        string[] names = [.. Enumerable.Range(0, 100).Select(number => $"Nowhere{number:D2}")];
        PackageRequest request = _projects.RequestFor("Bare", [.. names.Select(name => $"install {name}/1.0.0")]);
        request.Fields["maximumPendingBatchCount"] = 1;
        using PackagesProgram program = await PackagesProgram.StartAsync(_projects.Places);
        ulong change = program.Send(request);
        List<BuildOutputNotification> batches = [];
        (PackageAnswer? answer, BuildOutputNotification? first) = await program.ReceiveAnyAsync();
        Assert.True(first is not null, $"the change ended without a word: {answer?.Outcome}");
        batches.Add(first);

        // Act: until the answer to another request comes, no second batch may.
        program.Send(PackageRequest.Sources());
        PackageAnswer next = await NextAnswerAsync(program);
        PackageAnswer? prepared = null;
        if (next.RequestId == change)
        {
            prepared = next;
            next = await NextAnswerAsync(program);
        }
        next.AssertKind("listed");
        program.SendTaken(change);
        if (prepared is null)
        {
            PackageChangeReport rest = await program.FollowAsync(change);
            prepared = rest.Answer;
            batches.AddRange(rest.Batches);
        }

        // Assert
        PackageChangeReport report = new(prepared, batches);
        Assert.Equal("failed", report.Answer.Failure);
        Assert.All(names, name => Assert.Contains(report.Errors, error => error.Code == "NU1101" && error.Text.Contains(name, StringComparison.Ordinal)));
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-046 and NUGET-063: output that nobody ever takes does not hold up the answer to a cancellation.</summary>
    [Fact]
    public async Task Cancel_WhenItsOutputIsNotTaken_ShouldAnswer()
    {
        // Arrange
        _projects.Server.Instead = request => request.Path == Archive ? ServerAnswer.Hang : null;
        int requestCount = _projects.Server.Requests.Count;
        PackageRequest request = InstallPond;
        request.Fields["maximumPendingBatchCount"] = 1;
        using PackagesProgram program = await PackagesProgram.StartAsync(_projects.Places);
        ulong change = await SendAsync(program, request, sent => sent.Path == Archive, requestCount);

        // Act
        program.SendCancellation(change);
        List<BuildOutputNotification> batches = [];
        PackageAnswer? answer = null;
        while (answer is null)
        {
            (answer, BuildOutputNotification? batch) = await program.ReceiveAnyAsync();
            batches.AddRange(batch is null ? [] : [batch]);
        }

        // Assert
        answer.AssertIs("""{ "kind": "cancelled" }""");
        Assert.InRange(batches.Count, 0, 1);
        await program.EndAsync();
    }

    /// <summary>
    /// Covers NUGET-044, NUGET-059, NUGET-061 and NUGET-068: a source in trouble is named as the reason, the error is in the output, neither says more of its
    /// address than its server, and the next change works. That no secret is told is looked at in every message.
    /// </summary>
    [Theory]
    [InlineData("an error", "source: invalidAnswer")]
    [InlineData("nonsense", "source: invalidAnswer")]
    [InlineData("another account", "source: needsSigningIn")]
    public async Task Change_WhenTheSourceIsInTrouble_ShouldSayWhyAndGoOn(string trouble, string expected)
    {
        // Arrange
        _projects.Server.Instead = _ => trouble switch
        {
            "an error" => ServerAnswer.Status(500),
            "nonsense" => ServerAnswer.Text("<html>Welcome</html>"),
            _ => new ServerAnswer.Complete(401, [], "WWW-Authenticate: Basic realm=\"packages\"\r\n"),
        };
        using PackagesProgram program = await PackagesProgram.StartAsync(_projects.Places);

        // Act
        PackageChangeReport failed = await program.ChangeAsync(InstallPond);
        _projects.Server.Instead = null;
        PackageChangeReport next = await program.ChangeAsync(InstallPond);

        // Assert
        Assert.Equal(expected, failed.Answer.Failure);
        AssertTellsNoAddress(failed, _projects.Server);
        Assert.Equal(["Pond >1.4.0 net11.0"], next.Effects);
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-053 and NUGET-068: nobody listens at the address of the source any more.</summary>
    [Fact]
    public async Task Change_WhenTheSourceIsGone_ShouldSayThatItCannotBeReached()
    {
        // Arrange
        using PackageServer server = new();
        using PackagePlaces places = await RestoredAsync(server);
        server.Dispose();
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageChangeReport report = await program.ChangeAsync(RequestFor(places, "install Pond/1.0.0"));

        // Assert
        Assert.Equal("source: unreachable", report.Answer.Failure);
        AssertTellsNoAddress(report, server);
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-059 and NUGET-062: the source gets its account and the names of the packages that are not here, but nothing about the solution.</summary>
    [Fact]
    public async Task Change_WhenItAsksTheSource_ShouldSendOnlyItsAccountAndWhatIsMissing()
    {
        // Arrange
        int requestCount = _projects.Server.Requests.Count;

        // Act
        PackageChangeReport report = await _projects.ChangeAsync("Simple", "install Pond/1.4.0", "update River/1.3.0");

        // Assert
        SentRequest[] requests = [.. _projects.Server.Requests.Skip(requestCount)];
        report.Answer.AssertKind("prepared");
        Assert.NotNull(Assert.Single(requests, request => request.Path == Archive).Header("Authorization"));
        Assert.DoesNotContain(requests, request => request.Path.StartsWith("flat/water", StringComparison.Ordinal));
        Assert.All(requests, request => Assert.DoesNotContain("Simple", request.Head, StringComparison.OrdinalIgnoreCase));
        Assert.All(requests, request => Assert.DoesNotContain(Path.GetFileName(_projects.Places.Folder), request.Head, StringComparison.OrdinalIgnoreCase));
    }

    /// <summary>Covers NUGET-062: a source is only asked about names that are mapped to it, and nobody about a name that is mapped to none.</summary>
    [Fact]
    public async Task Change_WhenPackagesAreMappedToSources_ShouldAskNoOtherSourceAboutThem()
    {
        // Arrange
        MadePackage[] packages = [new("Pond"), new("Private.Lake"), new("Unmapped")];
        using PackageServer open = new(packages);
        using PackageServer own = new(packages);
        using PackagePlaces places = await RestoredAsync(open, own);
        places.Secrets.Add(own.Key);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageChangeReport mapped = await program.ChangeAsync(RequestFor(places, "install Private.Lake/1.0.0", "install Pond/1.0.0"));
        PackageChangeReport unmapped = await program.ChangeAsync(RequestFor(places, "install Unmapped/1.0.0"));

        // Assert
        Assert.Equal(["Pond >1.0.0 net11.0", "Private.Lake >1.0.0 net11.0"], mapped.Effects);
        unmapped.Answer.AssertKind("failed");
        Assert.DoesNotContain(open.Requests, request => request.Target.Contains("lake", StringComparison.OrdinalIgnoreCase));
        Assert.DoesNotContain(own.Requests, request => request.Target.Contains("pond", StringComparison.OrdinalIgnoreCase));
        Assert.DoesNotContain(open.Requests.Concat(own.Requests), request => request.Target.Contains("unmapped", StringComparison.OrdinalIgnoreCase));
        await program.EndAsync();
    }

    // Sends the change, and waits until the server got a request that is meant, among those after the first `requestCount`.
    private async Task<ulong> SendAsync(PackagesProgram program, PackageRequest request, Func<SentRequest, bool> isMeant, int requestCount)
    {
        ulong change = program.Send(request);
        int earlier = _projects.Server.Requests.Take(requestCount).Count(isMeant);
        Task asked = _projects.Server.WaitForRequestsAsync(isMeant, earlier + 1);
        // Only a guard: a host that answers instead of asking the source would let the test wait for much longer.
        Assert.True(await Task.WhenAny(asked, Task.Delay(TimeSpan.FromMinutes(1))) == asked, "the host did not ask the source for the package");
        await asked;
        return change;
    }

    // The next answer, whatever a change says before it.
    private static async Task<PackageAnswer> NextAnswerAsync(PackagesProgram program)
    {
        while (true)
        {
            (PackageAnswer? answer, BuildOutputNotification? batch) = await program.ReceiveAnyAsync();
            if (answer is not null)
            {
                return answer;
            }
            program.SendTaken(batch!.RequestId);
        }
    }

    private static void AssertTellsNoAddress(PackageChangeReport report, PackageServer server)
    {
        string message = report.Answer.Outcome["failure"]!["message"]!.GetValue<string>();
        Assert.NotEmpty(message);
        Assert.NotEmpty(report.Errors);
        Assert.All(report.Outputs.Select(output => output.Text).Append(message), text => Assert.DoesNotContain(server.Origin + "/", text, StringComparison.OrdinalIgnoreCase));
    }

    // A solution with the project Bare, restored with `open` as its source; with `own`, only that one is asked about names that begin with Private.
    private static async Task<PackagePlaces> RestoredAsync(PackageServer open, PackageServer? own = null)
    {
        PackagePlaces places = new("Bare");
        places.Secrets.Add(open.Key);
        if (own is null)
        {
            places.Configure([("Open", open.Address)]);
        }
        else
        {
            places.Configure(
                [("Open", open.Address), ("Private", own.Address)],
                """<packageSourceMapping><packageSource key="Open"><package pattern="Pond" /></packageSource><packageSource key="Private"><package pattern="Private.*" /></packageSource></packageSourceMapping>""");
        }
        places.WriteProject("Bare", "");
        Assert.Equal("succeeded", (await places.RestoreAsync()).Response.Outcome);
        return places;
    }

    private static PackageRequest RequestFor(PackagePlaces places, params string[] changes) =>
        PackageRequest.Change(places.Solution.PathOf("Bare/Bare.csproj"), places.Solution.PathOf("Bare/obj"), changes);
}
