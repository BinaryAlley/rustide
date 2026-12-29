using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests for searching a source (<c>searchPackagesRequest</c>), a server and a folder (NUGET-010, NUGET-011, NUGET-063 and NUGET-065).</summary>
public sealed class SearchPackagesTests
{
    /// <summary>Covers NUGET-010, NUGET-011 and NUGET-063.</summary>
    [Fact]
    public async Task Search_WhenTheSourceSaysEverything_ShouldTellWhatARowShows()
    {
        // Arrange
        MadePackage river = new("River", "1.2.0") { Served = """{ "owners": ["ann"], "totalDownloads": 187000000, "verified": true }""" };
        using PackageServer server = new(new MadePackage("River"), river, new MadePackage("Pond"), new MadePackage("Riverbed"));
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Search("river"));

        // Assert
        answer.AssertIs("""
            {
              "kind": "found",
              "packages": [
                {
                  "name": "River", "version": "1.2.0", "description": "Still water.", "authors": "Ann, Ben",
                  "owners": [{ "name": "ann", "address": "https://gallery.invalid/profiles/ann" }], "downloadCount": 187000000, "isNameReserved": true
                },
                { "name": "Riverbed", "version": "1.0.0", "description": "Still water.", "authors": "Ann, Ben", "owners": [], "isNameReserved": false }
              ],
              "mayHaveMore": false
            }
            """);
    }

    /// <summary>Covers NUGET-063: an empty text finds the most used ones, in the order of the source.</summary>
    [Fact]
    public async Task Search_WhenTheTextIsEmpty_ShouldFindWhatTheSourceNamesFirst()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River"), new MadePackage("Pond"), new MadePackage("Lake"));
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Search(""));

        // Assert
        Assert.Equal(["River 1.0.0", "Pond 1.0.0", "Lake 1.0.0"], RowsOf(answer));
    }

    /// <summary>Covers NUGET-063: parts, of which the last says that there are no more.</summary>
    [Fact]
    public async Task Search_WhenThereAreMoreThanAPart_ShouldTellThemPartByPart()
    {
        // Arrange
        using PackageServer server = new([.. Enumerable.Range(1, 5).Select(number => new MadePackage($"River{number}"))]);
        using PackagePlaces places = new(server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer first = await program.AskAsync(PackageRequest.Search("river", maximum: 2));
        PackageAnswer second = await program.AskAsync(PackageRequest.Search("river", skipped: 2, maximum: 2));
        PackageAnswer last = await program.AskAsync(PackageRequest.Search("river", skipped: 4, maximum: 2));

        // Assert
        Assert.Equal(["River1 1.0.0", "River2 1.0.0"], RowsOf(first));
        Assert.Equal(["River3 1.0.0", "River4 1.0.0"], RowsOf(second));
        Assert.Equal(["River5 1.0.0"], RowsOf(last));
        Assert.Equal((true, true, false), (MayHaveMore(first), MayHaveMore(second), MayHaveMore(last)));
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-063: versions before a release only when they are asked for; for a folder too.</summary>
    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public async Task Search_WhenThereArePrereleaseVersions_ShouldCountThemOnlyIfAsked(bool isFolder, bool prerelease)
    {
        // Arrange
        MadePackage[] packages = [new("River"), new("River", "1.2.0"), new("River", "2.0.0-beta.1"), new("RiverDelta", "0.1.0-alpha"), new("Pond")];
        using PackageServer server = new(packages);
        using PackagePlaces places = new(server);
        if (isFolder)
        {
            UseFolder(places, packages);
        }

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Search("river", prerelease));

        // Assert
        Assert.Equal(prerelease ? ["River 2.0.0-beta.1", "RiverDelta 0.1.0-alpha"] : ["River 1.2.0"], RowsOf(answer).Order(StringComparer.Ordinal));
        Assert.Equal(isFolder, server.Requests.Count == 0);
    }

    /// <summary>Covers NUGET-063: a folder knows neither owners nor downloads.</summary>
    [Fact]
    public async Task Search_WhenTheSourceIsAFolder_ShouldTellWhatThePackagesSay()
    {
        // Arrange
        using PackagePlaces places = new();
        UseFolder(places, new MadePackage("River"), new MadePackage("Pond"));

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Search("river"));

        // Assert
        answer.AssertIs("""
            {
              "kind": "found",
              "packages": [{ "name": "River", "version": "1.0.0", "description": "Still water.", "authors": "Ann, Ben", "owners": [], "isNameReserved": false }],
              "mayHaveMore": false
            }
            """);
    }

    /// <summary>Covers NUGET-065: what is at its limit stays, one more is cut, and no character is cut in half.</summary>
    [Theory]
    [InlineData(512, false)]
    [InlineData(513, true)]
    public async Task Search_WhenATextIsLong_ShouldCutItAtTheLimit(int length, bool isCut)
    {
        // Arrange
        string text = Clefs(length);
        using PackageServer server = new(new MadePackage("River") { Description = text, Authors = text });
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Search("river"));

        // Assert
        JsonObject row = Assert.Single(answer.List("found", "packages"));
        string expected = isCut ? Clefs(511) + "…" : text;
        Assert.Equal((expected, expected), (row["description"]!.GetValue<string>(), row["authors"]!.GetValue<string>()));
    }

    /// <summary>Covers NUGET-065: what names something is left out and never cut, and of too many owners the first ones stay.</summary>
    [Fact]
    public async Task Search_WhenNamesAreTooLongOrTooMany_ShouldLeaveThemOut()
    {
        // Arrange
        string longest = "river" + new string('n', 251);
        string[] owners = [new string('o', 257), .. Enumerable.Range(1, 40).Select(number => $"owner{number}")];
        using PackageServer server = new(
            new MadePackage(longest + "n"), new MadePackage(longest), new MadePackage("River") { Served = new JsonObject { ["owners"] = JsonSerializer.SerializeToNode(owners) }.ToJsonString() });
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Search("river"));

        // Assert
        Assert.Equal([$"{longest} 1.0.0", "River 1.0.0"], RowsOf(answer));
        Assert.Equal(
            Enumerable.Range(1, 32).Select(number => $"owner{number}"),
            answer.List("found", "packages")[1]["owners"]!.AsArray().Select(owner => owner!["name"]!.GetValue<string>()));
    }

    private static string Clefs(int count) => string.Concat(Enumerable.Repeat("𝄞", count));

    private static bool MayHaveMore(PackageAnswer answer) => answer.Outcome["mayHaveMore"]!.GetValue<bool>();

    private static IEnumerable<string> RowsOf(PackageAnswer answer) => answer.List("found", "packages").Select(package => $"{package["name"]} {package["version"]}");

    private static void UseFolder(PackagePlaces places, params MadePackage[] packages)
    {
        string feed = places.Solution.PathOf("feed");
        foreach (MadePackage package in packages)
        {
            package.WriteTo(feed);
        }
        places.Configure([(PackagePlaces.SourceName, feed)]);
    }
}
