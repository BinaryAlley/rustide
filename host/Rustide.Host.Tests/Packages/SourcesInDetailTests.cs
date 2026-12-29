using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests for what NUGET-068 decides about sources: their names, what a search leaves out, and that every answer is a fresh one.</summary>
public sealed class SourcesInDetailTests
{
    /// <summary>Covers NUGET-068: two sources that would have the same name can be told apart, and each name asks its own source.</summary>
    [Fact]
    public async Task List_WhenNamesAreTheSameAfterShortening_ShouldNumberThemAndFindEach()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River"));
        using PackagePlaces places = new(server);
        places.Configure(
        [
            ("https://packages.invalid/one", "one"),
            ("https://packages.invalid/two", server.Address),
            ("https://packages.invalid (3)", "three"),
            ("https://packages.invalid/four", "four"),
        ]);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer sources = await program.AskAsync(PackageRequest.Sources());
        PackageAnswer second = await program.AskAsync(PackageRequest.Versions("River", source: "HTTPS://packages.invalid (2)"));

        // Assert
        Assert.Equal(
            ["https://packages.invalid", "https://packages.invalid (2)", "https://packages.invalid (3)", "https://packages.invalid (4)"],
            sources.List("listed", "sources").Select(source => source["name"]!.GetValue<string>()));
        second.AssertKind("listed");
        Assert.NotEmpty(server.Requests);
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-068: characters that could make a name look like another one are replaced, and the shown name is the one that asks.</summary>
    [Fact]
    public async Task List_WhenANameHoldsHarmfulCharacters_ShouldReplaceThemAndFindTheSource()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River"));
        using PackagePlaces places = new(server);
        places.Configure([("Own\u202Efeed\u200F\u2066", server.Address)]);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer sources = await program.AskAsync(PackageRequest.Sources());
        PackageAnswer found = await program.AskAsync(PackageRequest.Search("River", source: "Own\uFFFDfeed\uFFFD\uFFFD"));

        // Assert
        Assert.Equal("Own\uFFFDfeed\uFFFD\uFFFD", Assert.Single(sources.List("listed", "sources"))["name"]!.GetValue<string>());
        Assert.Single(found.List("found", "packages"));
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-068: what could not be installed from here is no result, but a full part stays a full one.</summary>
    [Fact]
    public async Task Search_WhenAResultIsMappedToAnotherSource_ShouldLeaveItOut()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River"), new MadePackage("Lake.Deep"));
        using PackagePlaces places = new(server, $"""
            <packageSourceMapping><clear />
              <packageSource key="{PackagePlaces.SourceName}"><package pattern="*" /></packageSource>
              <packageSource key="Other"><package pattern="Lake.*" /></packageSource>
            </packageSourceMapping>
            """);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Search("", maximum: 2));

        // Assert
        Assert.Equal(["River"], NamesOf(answer));
        Assert.True(answer.Outcome["mayHaveMore"]!.GetValue<bool>());
    }

    /// <summary>Covers NUGET-068: packages and owners whose names cannot be shown as they are, or that NuGet does not allow, are left out; other texts stay as they are.</summary>
    [Fact]
    public async Task Search_WhenNamesHoldHarmfulCharacters_ShouldLeaveThemOut()
    {
        // Arrange
        using PackageServer server = new()
        {
            Instead = request => request.Query("q") is null ? null : ServerAnswer.Text("""
                { "totalHits": 5, "data": [
                    { "id": "River", "version": "1.0.0", "description": "Still \u202E water.", "owners": ["ann", "b\u202Eo", "c\u0007y"] },
                    { "id": "Ri\u202Ever", "version": "1.0.0" }, { "id": "Ri\nver", "version": "1.0.0" }, { "id": "../River", "version": "1.0.0" }, { "id": "", "version": "1.0.0" }
                ] }
                """),
        };
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Search("river"));

        // Assert
        JsonObject river = Assert.Single(answer.List("found", "packages"));
        Assert.Equal(("River", "Still \u202E water."), (river["name"]!.GetValue<string>(), river["description"]!.GetValue<string>()));
        Assert.Equal(["ann"], river["owners"]!.AsArray().Select(owner => owner!["name"]!.GetValue<string>()));
    }

    /// <summary>Covers NUGET-068: the second answer is as fresh as the first, and none is left on the disk.</summary>
    [Fact]
    public async Task Ask_WhenAskedTwice_ShouldAskTheSourceAgainAndKeepNothing()
    {
        // Arrange
        using PackageServer server = new(MadePackage.WithFiles("River", "1.2.0"));
        using PackagePlaces places = new(server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        foreach (string kind in PackageRequest.AskingKinds)
        {
            await program.AskAsync(PackageRequest.Asking(kind));
        }
        string[] first = [.. server.Requests.Select(request => request.Path)];
        foreach (string kind in PackageRequest.AskingKinds)
        {
            await program.AskAsync(PackageRequest.Asking(kind));
        }

        // Assert
        Assert.Equal(first.Order(StringComparer.Ordinal), server.Requests.Skip(first.Length).Select(request => request.Path).Order(StringComparer.Ordinal));
        Assert.All(
            [places.UnpackedFolder, places.Variables["NUGET_HTTP_CACHE_PATH"], places.Variables["NUGET_PLUGINS_CACHE_PATH"], places.Variables["NUGET_SCRATCH"]],
            folder => Assert.False(Directory.Exists(folder) && Directory.EnumerateFiles(folder, "*", SearchOption.AllDirectories).Any(), folder));
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-059: a password that this computer cannot read is a failure with words, and the host goes on.</summary>
    [Fact]
    public async Task Ask_WhenThePasswordCannotBeRead_ShouldFailAndAnswerTheNextRequest()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River"));
        using PackagePlaces places = new(server, $"""
            <packageSourceCredentials><{PackagePlaces.SourceName}><add key="Username" value="ann-account" /><add key="Password" value="bm90LWEtcGFzc3dvcmQ=" /></{PackagePlaces.SourceName}></packageSourceCredentials>
            """);
        places.Secrets.AddRange(["ann-account", "bm90LWEtcGFzc3dvcmQ="]);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer unread = await program.AskAsync(PackageRequest.Search("River"));
        PackageAnswer sources = await program.AskAsync(PackageRequest.Sources());

        // Assert
        Assert.Equal("failed", unread.Failure);
        Assert.Empty(server.Requests);
        sources.AssertKind("listed");
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-053 as far as the host goes today: it says that it cannot try a change out, and does not look as if it had.</summary>
    [Fact]
    public async Task Prepare_WhenAskedToChangePackages_ShouldSayThatItCannot()
    {
        // Arrange
        using PackagePlaces places = new("Water");
        JsonObject fields = JsonNode.Parse("""{ "changes": [{ "kind": "uninstall", "packageName": "River" }], "maximumPendingBatchCount": 1 }""")!.AsObject();
        fields["projectPath"] = places.Solution.PathOf("Water/Water.csproj");
        fields["restoreFolder"] = places.Solution.PathOf("Water/obj");

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, new PackageRequest("preparePackageChange", fields));

        // Assert
        Assert.Equal("failed", answer.Failure);
    }

    private static IEnumerable<string> NamesOf(PackageAnswer answer) => answer.List("found", "packages").Select(package => package["name"]!.GetValue<string>());
}
