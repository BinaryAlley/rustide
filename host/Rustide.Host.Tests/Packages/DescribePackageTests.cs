using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests for the details of a version (<c>describePackageRequest</c>), from a server, a folder and this computer (NUGET-020, NUGET-026, NUGET-061, NUGET-063 and NUGET-065).</summary>
public sealed class DescribePackageTests
{
    /// <summary>Covers NUGET-020, NUGET-026 and NUGET-063; the day is that of universal time.</summary>
    [Fact]
    public async Task Describe_WhenTheSourceSaysEverything_ShouldTellIt()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River"), new MadePackage("River", "1.2.0")
        {
            Served = """
                {
                  "licenseExpression": "MIT OR Apache-2.0", "requireLicenseAcceptance": true, "projectUrl": "https://river.invalid/start", "published": "2026-03-01T23:30:00-05:00",
                  "deprecation": { "reasons": ["Other"], "message": "Dry." }, "vulnerabilities": [{ "advisoryUrl": "https://weak.invalid/1", "severity": "2" }],
                  "dependencyGroups": [
                    { "targetFramework": "net8.0", "dependencies": [{ "id": "Water", "range": "[1.0.0, 2.0.0)" }, { "id": "Stone", "range": "(, )" }] },
                    { "targetFramework": "net10.0" }
                  ]
                }
                """,
        });
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Describe("river", "1.2.0"));

        // Assert
        JsonObject details = answer.Details();
        Assert.Equal("https://gallery.invalid/packages/river/1.2.0", Take(details, "sourcePageAddress"), ignoreCase: true);
        Assert.Equal("https://gallery.invalid/packages/river/1.2.0/report", Take(details, "reportAddress"), ignoreCase: true);
        // Which page has the text of a known license is NuGet's matter; who owns the package and how often it was downloaded, only a search says.
        details["license"]!.AsObject().Remove("address");
        PackageAnswer.AssertSame("""
            {
              "package": { "name": "River", "version": "1.2.0" }, "description": "Still water.", "authors": "Ann, Ben",
              "license": { "kind": "expression", "expression": "MIT OR Apache-2.0" }, "mustAcceptLicense": true,
              "publishedDate": "2026-03-02", "projectAddress": "https://river.invalid/start",
              "deprecation": { "reasons": ["other"], "message": "Dry." }, "vulnerabilities": [{ "severity": "high", "address": "https://weak.invalid/1" }],
              "dependencyGroups": [
                { "framework": "net8.0", "dependencies": [{ "name": "Water", "versionRange": "[1.0.0, 2.0.0)" }, { "name": "Stone" }] },
                { "framework": "net10.0", "dependencies": [] }
              ],
              "leftOutDependencyCount": 0
            }
            """, Without(details, "owners", "isNameReserved", "downloadCount"));
    }

    /// <summary>Covers NUGET-063: the package on this computer is described without asking anybody, as is one in a folder.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task Describe_WhenNoServerIsNamed_ShouldTellWhatThePackageSays(bool isFolder)
    {
        // Arrange
        MadePackage river = new("River", "1.2.0")
        {
            Metadata = """
                <license type="expression">MIT</license><requireLicenseAcceptance>true</requireLicenseAcceptance><projectUrl>https://river.invalid/start</projectUrl>
                <dependencies><group targetFramework="net8.0"><dependency id="Water" version="1.0.0" /></group><group targetFramework="net10.0" /></dependencies>
                """,
        };
        using PackageServer server = new();
        using PackagePlaces places = new(server);
        if (isFolder)
        {
            string feed = places.Solution.PathOf("feed");
            river.WriteTo(feed);
            places.Configure([("Folder", feed), (PackagePlaces.SourceName, server.Address)]);
        }
        else
        {
            places.Unpack(river);
        }

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Describe("river", "1.2.0", isFolder ? "Folder" : null));

        // Assert
        JsonObject details = answer.Details();
        details["license"]!.AsObject().Remove("address");
        PackageAnswer.AssertSame("""
            {
              "package": { "name": "River", "version": "1.2.0" }, "description": "Still water.", "authors": "Ann, Ben", "owners": [], "isNameReserved": false,
              "license": { "kind": "expression", "expression": "MIT" }, "mustAcceptLicense": true, "projectAddress": "https://river.invalid/start", "vulnerabilities": [],
              "dependencyGroups": [{ "framework": "net8.0", "dependencies": [{ "name": "Water", "versionRange": "[1.0.0, )" }] }, { "framework": "net10.0", "dependencies": [] }],
              "leftOutDependencyCount": 0
            }
            """, isFolder ? Without(details, "publishedDate") : details);
        Assert.Empty(server.Requests);
    }

    /// <summary>Covers NUGET-063: neither another version of the package nor the source counts when it is not named.</summary>
    [Theory]
    [InlineData("River", "9.0.0", PackagePlaces.SourceName)]
    [InlineData("Nowhere", "1.0.0", PackagePlaces.SourceName)]
    [InlineData("River", "1.2.0", null)]
    public async Task Describe_WhenNobodyHasTheVersion_ShouldSaySo(string name, string version, string? source)
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River", "1.2.0"));
        using PackagePlaces places = new(server);
        places.Unpack(new MadePackage("River"));

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Describe(name, version, source));

        // Assert
        answer.AssertIs("""{ "kind": "notFound" }""");
        Assert.True(source is not null || server.Requests.Count == 0, "a source was asked that the request does not name");
    }

    /// <summary>Covers NUGET-026: a license in the package, and one that is only an address.</summary>
    [Theory]
    [InlineData("""<license type="file">LICENSE.txt</license>""", "file", null)]
    [InlineData("<licenseUrl>https://river.invalid/license</licenseUrl>", "address", "https://river.invalid/license")]
    public async Task Describe_WhenTheLicenseIsNoExpression_ShouldTellWhereItIs(string metadata, string kind, string? address)
    {
        // Arrange
        using PackagePlaces places = new();
        places.Unpack(new MadePackage("River") { Metadata = metadata, Files = [("LICENSE.txt", "Do what you like."u8.ToArray())] });

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Describe("River", "1.0.0", source: null));

        // Assert
        JsonNode license = answer.Details()["license"]!;
        Assert.Equal(kind, license["kind"]!.GetValue<string>());
        Assert.True(address is null || license["address"]!.GetValue<string>() == address, $"unexpected address: {license["address"]}");
    }

    /// <summary>Covers NUGET-061 and NUGET-065: a link with an account, of another scheme or past the limit counts as none, wherever it stands.</summary>
    [Theory]
    [InlineData("javascript:alert(1)")]
    [InlineData("file:///C:/Windows/win.ini")]
    [InlineData("ftp://river.invalid/")]
    [InlineData("https://ann:link-secret@river.invalid/")]
    [InlineData("no address")]
    [InlineData("long")]
    public async Task Describe_WhenALinkIsNoneToFollow_ShouldLeaveItOut(string link)
    {
        // Arrange
        string address = link == "long" ? "https://river.invalid/" + new string('a', 2_027) : link;
        using PackageServer server = new(new MadePackage("River")
        {
            Served = $$"""{ "projectUrl": "{{address}}", "licenseUrl": "{{address}}", "vulnerabilities": [{ "advisoryUrl": "{{address}}", "severity": "1" }] }""",
        });
        using PackagePlaces places = new(server);
        places.Secrets.Add("link-secret");

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Describe("River", "1.0.0"));

        // Assert
        JsonObject details = answer.Details();
        Assert.Null(details["projectAddress"]);
        Assert.Null(details["license"]);
        Assert.All(details["vulnerabilities"]!.AsArray(), vulnerability => Assert.Null(vulnerability!["address"]));
    }

    /// <summary>Covers NUGET-065: a link at the limit, a description past it, and more dependencies than allowed in all frameworks together, one of them with a name that is too long.</summary>
    [Fact]
    public async Task Describe_WhenThereIsTooMuch_ShouldKeepToTheLimits()
    {
        // Arrange
        string address = "https://river.invalid/" + new string('a', 2_026);
        string first = string.Join(", ", Enumerable.Range(1, 600).Select(number => $$"""{ "id": "First{{number}}", "range": "[1.0.0, )" }""").Prepend($$"""{ "id": "{{new string('n', 257)}}", "range": "[1.0.0, )" }"""));
        string second = string.Join(", ", Enumerable.Range(1, 500).Select(number => $$"""{ "id": "Second{{number}}", "range": "[1.0.0, )" }"""));
        using PackageServer server = new(new MadePackage("River")
        {
            Description = new string('d', 4_097),
            Served = $$"""
                { "projectUrl": "{{address}}", "dependencyGroups": [{ "targetFramework": "net8.0", "dependencies": [{{first}}] }, { "targetFramework": "net10.0", "dependencies": [{{second}}] }] }
                """,
        });
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Describe("River", "1.0.0"));

        // Assert
        JsonObject details = answer.Details();
        int[] counts = [.. details["dependencyGroups"]!.AsArray().Select(group => group!["dependencies"]!.AsArray().Count)];
        Assert.Equal((address, new string('d', 4_095) + "…"), (details["projectAddress"]!.GetValue<string>(), details["description"]!.GetValue<string>()));
        Assert.Equal([600, 400], counts);
        Assert.Equal(101u, details["leftOutDependencyCount"]!.GetValue<uint>());
    }

    private static string? Take(JsonObject details, string name)
    {
        string? value = details[name]?.GetValue<string>();
        details.Remove(name);
        return value;
    }

    private static JsonObject Without(JsonObject details, params string[] names)
    {
        Array.ForEach(names, name => details.Remove(name));
        return details;
    }
}
