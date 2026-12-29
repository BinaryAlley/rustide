using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>
/// Tests for sources that do not give what they are asked for: each request says why, and the next one works
/// (NUGET-038, NUGET-047, NUGET-048, NUGET-059, NUGET-061 and NUGET-063).
/// </summary>
public sealed class PackageSourceTroubleTests
{
    // Short enough not to wait for, and never enough for a source that never answers.
    private const int ShortWait = 1_000;

    public static TheoryData<string> AskingKinds() => [.. PackageRequest.AskingKinds];

    /// <summary>Covers NUGET-047, NUGET-048, NUGET-059 and NUGET-063: a source that already fails to say what it offers.</summary>
    [Theory]
    [MemberData(nameof(AskingKinds))]
    public async Task Ask_WhenASourceIsInTrouble_ShouldSayWhyAndAnswerTheNextRequest(string kind)
    {
        // Arrange
        MadePackage river = MadePackage.WithFiles("River", "1.2.0");
        using PackageServer good = new(river);
        using PackageServer hanging = new() { Instead = _ => ServerAnswer.Hang };
        using PackageServer locked = new(river) { Account = ("ann", "pass-word") };
        using PackageServer nonsense = new() { Instead = _ => ServerAnswer.Text("<html>Welcome</html>") };
        using PackageServer wrong = new() { Instead = _ => ServerAnswer.Status(500) };
        using PackageServer empty = new() { Instead = _ => ServerAnswer.Status(404) };
        using PackageServer breaking = new() { Instead = _ => ServerAnswer.BreakOff };
        PackageServer gone = new();
        gone.Dispose();
        using PackagePlaces places = new(good);
        places.Configure(
            [
                ("Good", good.Address), ("Hanging", hanging.Address), ("Locked", locked.Address), ("Misled", locked.Address + "?misled"), ("Nonsense", nonsense.Address),
                ("Wrong", wrong.Address), ("Empty", empty.Address), ("Breaking", breaking.Address), ("Gone", gone.Address), ("NoFolder", places.Solution.PathOf("not-there")),
            ],
            """<packageSourceCredentials><Misled><add key="Username" value="ann" /><add key="ClearTextPassword" value="old-word" /></Misled></packageSourceCredentials>""");
        places.Secrets.AddRange([hanging.Key, locked.Key, nonsense.Key, wrong.Key, empty.Key, breaking.Key, gone.Key, "old-word"]);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);
        Dictionary<string, string> failures = [];

        // Act
        foreach (string source in new[] { "Hanging", "Locked", "Misled", "Nonsense", "Wrong", "Empty", "Breaking", "Gone", "NoFolder" })
        {
            PackageAnswer answer = await program.AskAsync(PackageRequest.Asking(kind, source, source == "Hanging" ? ShortWait : PackageRequest.LongestWait));
            failures[source] = answer.Failure;
            Assert.NotEmpty(answer.Outcome["failure"]!["message"]!.GetValue<string>());
        }
        PackageAnswer next = await program.AskAsync(PackageRequest.Asking(kind, "Good"));

        // Assert: whether a connection that ends too early is no answer or no connection, nobody can say.
        Assert.Contains(failures["Breaking"], new[] { "source: unreachable", "source: invalidAnswer" });
        failures.Remove("Breaking");
        Assert.Equal(
            new Dictionary<string, string>
            {
                ["Hanging"] = "source: timedOut",
                ["Locked"] = "source: needsSigningIn",
                ["Misled"] = "source: needsSigningIn",
                ["Nonsense"] = "source: invalidAnswer",
                ["Wrong"] = "source: invalidAnswer",
                ["Empty"] = "source: invalidAnswer",
                ["Gone"] = "source: unreachable",
                ["NoFolder"] = "source: unreachable",
            },
            failures);
        Assert.NotEqual("failed", next.Kind);
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-048 and NUGET-063: a source that says what it offers and then fails.</summary>
    [Theory]
    [MemberData(nameof(AskingKinds))]
    public async Task Ask_WhenASourceFailsLater_ShouldSayWhyAndAnswerTheNextRequest(string kind)
    {
        // Arrange
        using PackageServer server = new(MadePackage.WithFiles("River", "1.2.0"));
        using PackagePlaces places = new(server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        server.Instead = Later(ServerAnswer.Hang);
        PackageAnswer hanging = await program.AskAsync(PackageRequest.Asking(kind, wait: ShortWait));
        server.Instead = Later(ServerAnswer.Status(500));
        PackageAnswer wrong = await program.AskAsync(PackageRequest.Asking(kind));
        server.Instead = null;
        PackageAnswer next = await program.AskAsync(PackageRequest.Asking(kind));

        // Assert
        Assert.Equal(("source: timedOut", "source: invalidAnswer"), (hanging.Failure, wrong.Failure));
        Assert.NotEqual("failed", next.Kind);
        await program.EndAsync();

        static Func<SentRequest, ServerAnswer?> Later(ServerAnswer answer) => request => request.Path == "v3/index.json" ? null : answer;
    }

    /// <summary>Covers NUGET-048: an answer without an end neither fills the memory nor keeps the host from the next request.</summary>
    [Theory]
    [MemberData(nameof(AskingKinds))]
    public async Task Ask_WhenAnAnswerNeverEnds_ShouldEndAndAnswerTheNextRequest(string kind)
    {
        // Arrange
        using PackageServer server = new(MadePackage.WithFiles("River", "1.2.0")) { Instead = request => request.Path == "v3/index.json" ? null : ServerAnswer.NeverEnding };
        using PackagePlaces places = new(server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer endless = await program.AskAsync(PackageRequest.Asking(kind, wait: ShortWait));
        server.Instead = null;
        PackageAnswer next = await program.AskAsync(PackageRequest.Asking(kind));

        // Assert: a text may also have been cut at its limit, and a picture counts as none when it is too large.
        Assert.True(
            endless.Kind == "missing" || (endless.Kind == "read" && endless.Outcome["isCut"]!.GetValue<bool>()) || endless.Failure is "source: timedOut" or "source: invalidAnswer",
            $"unexpected outcome: {endless.Kind}");
        Assert.NotEqual("failed", next.Kind);
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-063: a source that has nothing to search in, or no versions.</summary>
    [Theory]
    [InlineData("searchPackages")]
    [InlineData("listPackageVersions")]
    public async Task Ask_WhenTheSourceDoesNotOfferIt_ShouldSaySo(string kind)
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River", "1.2.0"));
        server.Resources.Clear();
        server.Resources["Catalog/3.0.0"] = server.PlaceOf("catalog/index.json");
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Asking(kind));

        // Assert
        Assert.Equal("source: notOffered", answer.Failure);
    }

    /// <summary>Covers NUGET-063: a name that no file has, or one that is switched off; the case of the letters does not matter.</summary>
    [Theory]
    [MemberData(nameof(AskingKinds))]
    public async Task Ask_WhenTheSourceIsUnknownOrSwitchedOff_ShouldSaySo(string kind)
    {
        // Arrange
        using PackageServer server = new(MadePackage.WithFiles("River", "1.2.0"));
        using PackagePlaces places = new(server);
        places.Configure([("Own", server.Address), ("Asleep", server.Address + "?asleep")], """<disabledPackageSources><clear /><add key="Asleep" value="true" /></disabledPackageSources>""");
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer unknown = await program.AskAsync(PackageRequest.Asking(kind, "Nobody"));
        PackageAnswer asleep = await program.AskAsync(PackageRequest.Asking(kind, "Asleep"));
        int requestCount = server.Requests.Count;
        PackageAnswer other = await program.AskAsync(PackageRequest.Asking(kind, "oWN"));

        // Assert
        Assert.Equal(("unknownSource", "unknownSource", 0), (unknown.Failure, asleep.Failure, requestCount));
        Assert.NotEqual("failed", other.Kind);
        await program.EndAsync();
    }
}
