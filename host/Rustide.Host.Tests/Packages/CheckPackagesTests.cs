using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>
/// Tests for what is new about installed packages (<c>checkPackagesRequest</c>) and for the versions of one
/// (<c>listPackageVersionsRequest</c>) (NUGET-013, NUGET-022, NUGET-051, NUGET-062, NUGET-063 and NUGET-065).
/// </summary>
public sealed class CheckPackagesTests
{
    /// <summary>Covers NUGET-051: the latest versions that are not hidden, one entry for each package in the order of the request.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task Check_WhenThereAreNewerVersions_ShouldTellTheLatestInTheOrderOfTheRequest(bool hasSeparatePages)
    {
        // Arrange
        using PackageServer server = new(
            new MadePackage("River"), new MadePackage("River", "1.10.0"), new MadePackage("River", "2.0.0-beta.1"), new MadePackage("River", "3.0.0") { IsHidden = true },
            new MadePackage("Pond", "0.1.0-alpha"), new MadePackage("Ghost") { IsHidden = true })
        {
            HasSeparatePages = hasSeparatePages,
        };
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Check(["Pond/0.1.0-alpha", "Nowhere/1.0.0", "River/1.0.0", "Ghost/1.0.0"]));

        // Assert
        answer.AssertIs("""
            {
              "kind": "checked",
              "packages": [
                { "package": { "name": "Pond", "version": "0.1.0-alpha" }, "result": { "kind": "known", "latestVersion": "0.1.0-alpha", "vulnerabilities": [] } },
                { "package": { "name": "Nowhere", "version": "1.0.0" }, "result": { "kind": "unknown" } },
                { "package": { "name": "River", "version": "1.0.0" }, "result": { "kind": "known", "latestStableVersion": "1.10.0", "latestVersion": "2.0.0-beta.1", "vulnerabilities": [] } },
                { "package": { "name": "Ghost", "version": "1.0.0" }, "result": { "kind": "known", "vulnerabilities": [] } }
              ]
            }
            """);
    }

    /// <summary>Covers NUGET-013 and NUGET-051: the warnings of the installed version, not of another.</summary>
    [Fact]
    public async Task Check_WhenTheInstalledVersionHasWarnings_ShouldTellThem()
    {
        // Arrange
        MadePackage weak = new("River")
        {
            Served = """
                {
                  "deprecation": { "reasons": ["Legacy", "CriticalBugs", "Other"], "message": "Use Lake.", "alternatePackage": { "id": "Lake", "range": "[2.0.0, )" } },
                  "vulnerabilities": [
                    { "advisoryUrl": "https://weak.invalid/0", "severity": "0" }, { "advisoryUrl": "https://weak.invalid/1", "severity": "1" },
                    { "advisoryUrl": "https://weak.invalid/2", "severity": "2" }, { "advisoryUrl": "https://weak.invalid/3", "severity": "3" }
                  ]
                }
                """,
        };
        using PackageServer server = new(weak, new MadePackage("River", "1.2.0"));
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Check(["River/1.0.0", "River/1.2.0"]));

        // Assert
        JsonObject[] packages = answer.List("checked", "packages");
        JsonObject result = packages[0]["result"]!.AsObject();
        PackageAnswer.AssertSame("""{ "reasons": ["legacy", "criticalBugs", "other"], "message": "Use Lake.", "alternative": { "name": "Lake", "versionRange": "[2.0.0, )" } }""", result["deprecation"]);
        Assert.Equal(
            ["low https://weak.invalid/0", "moderate https://weak.invalid/1", "high https://weak.invalid/2", "critical https://weak.invalid/3"],
            result["vulnerabilities"]!.AsArray().Select(vulnerability => $"{vulnerability!["severity"]} {vulnerability["address"]}").OrderBy(text => text[^1]));
        PackageAnswer.AssertSame("""{ "kind": "known", "latestStableVersion": "1.2.0", "latestVersion": "1.2.0", "vulnerabilities": [] }""", packages[1]["result"]);
    }

    /// <summary>Covers NUGET-065: of too many weaknesses the first stay, and a message is cut.</summary>
    [Fact]
    public async Task Check_WhenThereAreTooManyWarnings_ShouldKeepToTheLimits()
    {
        // Arrange
        string weaknesses = string.Join(", ", Enumerable.Range(1, 40).Select(number => $$"""{ "advisoryUrl": "https://weak.invalid/{{number}}", "severity": "1" }"""));
        using PackageServer server = new(new MadePackage("River")
        {
            Served = $$"""{ "deprecation": { "reasons": ["Legacy"], "message": "{{new string('m', 4_097)}}" }, "vulnerabilities": [{{weaknesses}}] }""",
        });
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Check(["River/1.0.0"]));

        // Assert
        JsonNode result = Assert.Single(answer.List("checked", "packages"))["result"]!;
        Assert.Equal(32, result["vulnerabilities"]!.AsArray().Count);
        Assert.Equal(new string('m', 4_095) + "…", result["deprecation"]!["message"]!.GetValue<string>());
    }

    /// <summary>Covers NUGET-051 and NUGET-062: one that failed and one that the source may not be asked about take nothing away from the others.</summary>
    [Fact]
    public async Task Check_WhenOnePackageCannotBeAskedAbout_ShouldStillTellTheOthers()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River"), new MadePackage("RiverWild"), new MadePackage("Quiet"))
        {
            Instead = request => request.Path.Contains("riverwild", StringComparison.Ordinal) ? ServerAnswer.Status(500) : null,
        };
        using PackagePlaces places = new(server, """<packageSourceMapping><clear /><packageSource key="Own"><package pattern="River*" /></packageSource></packageSourceMapping>""");

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Check(["RiverWild/1.0.0", "Quiet/1.0.0", "River/1.0.0"]));

        // Assert
        JsonNode[] results = [.. answer.List("checked", "packages").Select(package => package["result"]!)];
        Assert.Equal(["failed", "failed", "known"], results.Select(result => result["kind"]!.GetValue<string>()));
        Assert.Equal(["source: invalidAnswer", "notMapped"], results.Take(2).Select(result => PackageAnswer.FailureOf(result["failure"]!)));
        Assert.DoesNotContain(server.Requests, request => request.Target.Contains("quiet", StringComparison.OrdinalIgnoreCase));
    }

    /// <summary>Covers NUGET-063: with nothing to ask about, nothing failed.</summary>
    [Fact]
    public async Task Check_WhenNoPackageIsNamed_ShouldTellNothing()
    {
        // Arrange
        using PackageServer server = new();
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Check([]));

        // Assert
        answer.AssertIs("""{ "kind": "checked", "packages": [] }""");
    }

    /// <summary>Covers NUGET-022 and NUGET-063: newest first by their numbers, without the hidden ones, and for a folder too, which hides none.</summary>
    [Theory]
    [InlineData(false, false, "1.10.0 1.9.0")]
    [InlineData(false, true, "2.0.0-beta.2* 2.0.0-beta.1* 1.10.0 1.9.0")]
    [InlineData(true, false, "3.0.0 1.10.0 1.9.0")]
    [InlineData(true, true, "3.0.0 2.0.0-beta.2* 2.0.0-beta.1* 1.10.0 1.9.0")]
    public async Task Versions_WhenThereAreSeveral_ShouldListTheNewestFirst(bool isFolder, bool prerelease, string expected)
    {
        // Arrange
        MadePackage[] packages =
            [new("River", "1.9.0"), new("River", "1.10.0"), new("River", "2.0.0-beta.1"), new("River", "2.0.0-beta.2"), new("River", "3.0.0") { IsHidden = true }, new("Pond", "4.0.0")];
        using PackageServer server = new(packages);
        using PackagePlaces places = new(server);
        if (isFolder)
        {
            string feed = places.Solution.PathOf("feed");
            Array.ForEach(packages, package => package.WriteTo(feed));
            places.Configure([(PackagePlaces.SourceName, feed)]);
        }

        // Act: the case of the letters of a name does not matter.
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Versions("rIVER", prerelease));

        // Assert
        Assert.Equal(expected, string.Join(' ', answer.List("listed", "versions").Select(version => $"{version["version"]}{(version["isPrerelease"]!.GetValue<bool>() ? "*" : "")}")));
        Assert.Equal(0u, answer.Outcome["leftOutCount"]!.GetValue<uint>());
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task Versions_WhenTheSourceHasNoSuchPackage_ShouldSaySo(bool isFolder)
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River"));
        using PackagePlaces places = new(server);
        if (isFolder)
        {
            places.Configure([(PackagePlaces.SourceName, Directory.CreateDirectory(places.Solution.PathOf("feed")).FullName)]);
        }

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Versions("Nowhere"));

        // Assert
        answer.AssertIs("""{ "kind": "notFound" }""");
    }

    /// <summary>Covers NUGET-065: the newest 5,000 stay, and the others are counted.</summary>
    [Fact]
    public async Task Versions_WhenThereAreTooMany_ShouldListTheNewestAndCountTheOthers()
    {
        // Arrange
        using PackageServer server = new([.. Enumerable.Range(1, 5_002).Select(number => new MadePackage("River", $"1.0.{number}"))]);
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Versions("River"));

        // Assert
        JsonObject[] versions = answer.List("listed", "versions");
        Assert.Equal((5_000, 2u), (versions.Length, answer.Outcome["leftOutCount"]!.GetValue<uint>()));
        Assert.Equal(("1.0.5002", "1.0.3"), (versions[0]["version"]!.GetValue<string>(), versions[^1]["version"]!.GetValue<string>()));
    }
}
