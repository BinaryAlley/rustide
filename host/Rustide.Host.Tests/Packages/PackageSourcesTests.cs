using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests for listing the sources of packages (<c>listPackageSourcesRequest</c>), which asks none of them (NUGET-061, NUGET-063 and NUGET-065).</summary>
public sealed class PackageSourcesTests
{
    /// <summary>Covers NUGET-061 and NUGET-063: in their order, also those that are switched off, and of a server only scheme, host and unusual port.</summary>
    [Fact]
    public async Task List_WhenThereAreServersAndFolders_ShouldTellWhereTheyAreAndNoMore()
    {
        // Arrange
        using PackageServer server = new();
        using PackagePlaces places = new(server);
        places.Configure(
            [
                ("Zebra", server.Address),
                ("Asleep", "https://packages.invalid/path-secret/index.json?key=query-secret"),
                ("Near", "feed"),
                ("Account", "https://ann:word-secret@packages.invalid:8443/index.json"),
            ],
            """<disabledPackageSources><clear /><add key="Asleep" value="true" /></disabledPackageSources>""");
        places.Secrets.AddRange(["path-secret", "query-secret", "word-secret", "ann:"]);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Sources());

        // Assert
        answer.AssertIs($$"""
            {
              "kind": "listed",
              "sources": [
                { "name": "Zebra", "place": { "kind": "server", "address": "{{server.Origin}}" }, "isEnabled": true },
                { "name": "Asleep", "place": { "kind": "server", "address": "https://packages.invalid" }, "isEnabled": false },
                { "name": "Near", "place": { "kind": "folder", "path": {{JsonSerializer.Serialize(places.Solution.PathOf("feed"))}} }, "isEnabled": true },
                { "name": "Account", "place": { "kind": "server", "address": "https://packages.invalid:8443" }, "isEnabled": true }
              ]
            }
            """);
        Assert.Empty(server.Requests);
    }

    [Fact]
    public async Task List_WhenThereIsNoSource_ShouldListNone()
    {
        // Arrange
        using PackagePlaces places = new();

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Sources());

        // Assert
        answer.AssertIs("""{ "kind": "listed", "sources": [] }""");
    }

    /// <summary>Covers NUGET-040: the files of the folders above count too.</summary>
    [Fact]
    public async Task List_WhenAFolderAboveHasAConfiguration_ShouldCountIt()
    {
        // Arrange
        using PackagePlaces places = new();
        places.Configure([("Above", "feed")]);
        places.Solution.WriteFile("inner/nuget.config", """<configuration><packageSources><add key="Within" value="feed" /></packageSources></configuration>""");
        PackageRequest request = PackageRequest.Sources();
        request.Fields["folder"] = places.Solution.PathOf("inner");

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, request);

        // Assert
        Assert.Equal(["Above", "Within"], NamesOf(answer).Order(StringComparer.Ordinal));
    }

    /// <summary>Covers NUGET-061: a name that is an address is shortened in the same way, and still names the source in other requests.</summary>
    [Fact]
    public async Task List_WhenTheNameOfASourceIsAnAddress_ShouldShortenIt()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River"));
        using PackagePlaces places = new(server);
        places.Configure([(server.Address, server.Address)]);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer sources = await program.AskAsync(PackageRequest.Sources());
        string name = Assert.Single(NamesOf(sources));
        PackageAnswer found = await program.AskAsync(PackageRequest.Search("River", source: name));

        // Assert
        Assert.Equal(server.Origin, name);
        found.AssertKind("found");
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-065: what names something is never cut, so a source with a name that is too long is left out.</summary>
    [Fact]
    public async Task List_WhenANameIsTooLong_ShouldLeaveOutTheSource()
    {
        // Arrange
        using PackagePlaces places = new();
        string longest = new('n', 256);
        places.Configure([(longest, "feed"), (new string('m', 257), "feed"), ("Last", "feed")]);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Sources());

        // Assert
        Assert.Equal([longest, "Last"], NamesOf(answer));
    }

    /// <summary>Covers NUGET-065: of too many the first ones stay.</summary>
    [Fact]
    public async Task List_WhenThereAreTooManySources_ShouldListTheFirst()
    {
        // Arrange
        using PackagePlaces places = new();
        places.Configure(Enumerable.Range(1, 257).Select(number => ($"Source{number}", $"feed{number}")));

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Sources());

        // Assert
        Assert.Equal(Enumerable.Range(1, 256).Select(number => $"Source{number}"), NamesOf(answer));
    }

    /// <summary>Covers NUGET-063: a configuration that cannot be read is a failure in words, and no secret of it is told.</summary>
    [Fact]
    public async Task List_WhenTheConfigurationIsBroken_ShouldFailWithAMessage()
    {
        // Arrange
        using PackagePlaces places = new();
        places.Secrets.Add("word-secret");
        places.Solution.WriteFile("nuget.config", """<configuration><packageSources><add key="Own" value="https://ann:word-secret@packages.invalid/" </packageSources>""");

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Sources());

        // Assert
        Assert.Equal("failed", answer.Failure);
        Assert.NotEmpty(answer.Outcome["failure"]!["message"]!.GetValue<string>());
    }

    private static IEnumerable<string> NamesOf(PackageAnswer answer) => answer.List("listed", "sources").Select((JsonObject source) => source["name"]!.GetValue<string>());
}
