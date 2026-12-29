using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>Tests for the lines of the messages about packages (NUGET-063 and NUGET-065 in specs/packages/nuget-window.md). The Rust side has the same lines in its own tests.</summary>
public sealed class PackageMessageCodecTests
{
    private const string River = """{"name":"River","version":"1.2.0"}""";

    private const string ListSources = """{"type":"listPackageSourcesRequest","body":{"requestId":3,"folder":"C:/Café/Water"}}""";

    private const string Search =
        """{"type":"searchPackagesRequest","body":{"requestId":3,"folder":"C:/Water","sourceName":"nuget.org","text":"json \"é\"","shouldIncludePrerelease":true,"skippedCount":20,"maximumCount":100,"maximumWaitMilliseconds":30000}}""";

    private const string ListFiles = """{"type":"listPackageFilesRequest","body":{"requestId":3,"folder":null}}""";

    private const string ListInstalled =
        """{"type":"listInstalledPackagesRequest","body":{"requestId":3,"folder":"C:/Water","projectPath":"C:/Water/Water.csproj","restoreFolder":"C:/Water/obj"}}""";

    private const string Check =
        """{"type":"checkPackagesRequest","body":{"requestId":3,"folder":"C:/Water","sourceName":"nuget.org","packages":[""" + River + """],"maximumWaitMilliseconds":30000}}""";

    private const string ListVersions =
        """{"type":"listPackageVersionsRequest","body":{"requestId":3,"folder":"C:/Water","sourceName":"nuget.org","packageName":"River","shouldIncludePrerelease":false,"maximumWaitMilliseconds":30000}}""";

    private const string Describe =
        """{"type":"describePackageRequest","body":{"requestId":3,"folder":"C:/Water","sourceName":null,"package":""" + River + ""","maximumWaitMilliseconds":30000}}""";

    private const string ReadText =
        """{"type":"readPackageTextRequest","body":{"requestId":3,"folder":"C:/Water","sourceName":"nuget.org","package":""" + River + ""","text":"license","maximumWaitMilliseconds":30000}}""";

    private const string ReadIcon =
        """{"type":"readPackageIconRequest","body":{"requestId":3,"folder":"C:/Water","sourceName":null,"package":""" + River + ""","maximumWaitMilliseconds":1}}""";

    private const string Prepare =
        """{"type":"preparePackageChangeRequest","body":{"requestId":3,"folder":"C:/Water","projectPath":"C:/Water/Water.csproj","restoreFolder":"C:/Water/obj","changes":[{"kind":"install","package":"""
        + River + """},{"kind":"update","package":{"name":"Lake","version":"2.0.0"}},{"kind":"uninstall","packageName":"Pond"}],"maximumPendingBatchCount":1}}""";

    private const string PrepareCentral =
        """{"type":"preparePackageChangeRequest","body":{"requestId":3,"folder":"C:/Water","projectPath":"C:/Water/Water.csproj","restoreFolder":"C:/Water/obj","changes":[{"kind":"uninstall","packageName":"Pond"}],"maximumPendingBatchCount":1,"centralProjectPaths":["C:/Lake/Lake.csproj"]}}""";

    private const string PrepareWithOthers =
        """{"type":"preparePackageChangeRequest","body":{"requestId":3,"folder":"C:/Water","projectPath":"C:/Water/Water.csproj","restoreFolder":"C:/Water/obj","changes":[{"kind":"uninstall","packageName":"Pond"}],"maximumPendingBatchCount":1,"otherProjects":[{"projectPath":"C:/Lake/Lake.csproj","changes":[{"kind":"uninstall","packageName":"Pond"}]}]}}""";

    // The other project in PrepareWithOthers.
    private const string LakeProject = """{"projectPath":"C:/Lake/Lake.csproj","changes":[{"kind":"uninstall","packageName":"Pond"}]}""";

    private static readonly PackageIdentity RiverPackage = new("River", "1.2.0");

    private static IEnumerable<(string Line, IMessageToHost Message)> Requests =>
    [
        (ListSources, new ListPackageSourcesRequest(3, "C:/Café/Water")),
        (ListFiles, new ListPackageFilesRequest(3, null)),
        (Search, new SearchPackagesRequest(3, "C:/Water", "nuget.org", "json \"é\"", true, 20, 100, 30_000)),
        (ListInstalled, new ListInstalledPackagesRequest(3, "C:/Water", "C:/Water/Water.csproj", "C:/Water/obj")),
        (Check, new CheckPackagesRequest(3, "C:/Water", "nuget.org", [RiverPackage], 30_000)),
        (ListVersions, new ListPackageVersionsRequest(3, "C:/Water", "nuget.org", "River", false, 30_000)),
        (Describe, new DescribePackageRequest(3, "C:/Water", null, RiverPackage, 30_000)),
        (ReadText, new ReadPackageTextRequest(3, "C:/Water", "nuget.org", RiverPackage, PackageText.License, 30_000)),
        (ReadIcon, new ReadPackageIconRequest(3, "C:/Water", null, RiverPackage, 1)),
        (Prepare, new PreparePackageChangeRequest(
            3, "C:/Water", "C:/Water/Water.csproj", "C:/Water/obj", [new PackageChange.Install(RiverPackage), new PackageChange.Update(new("Lake", "2.0.0")), new PackageChange.Uninstall("Pond")], 1)),
        (PrepareCentral, new PreparePackageChangeRequest(3, "C:/Water", "C:/Water/Water.csproj", "C:/Water/obj", [new PackageChange.Uninstall("Pond")], 1, ["C:/Lake/Lake.csproj"])),
        (PrepareWithOthers, new PreparePackageChangeRequest(
            3, "C:/Water", "C:/Water/Water.csproj", "C:/Water/obj", [new PackageChange.Uninstall("Pond")], 1, null, [new("C:/Lake/Lake.csproj", [new PackageChange.Uninstall("Pond")])])),
    ];

    private static IEnumerable<(IMessageFromHost Message, string Type, string Outcome)> Responses =>
    [
        (new ListPackageSourcesResponse(3, new ListPackageSourcesOutcome.Listed(
            [new("nuget.org", new PackageSourcePlace.Server("https://api.nuget.org"), true), new("Own", new PackageSourcePlace.Folder("D:/Packages"), false)])),
            "listPackageSourcesResponse",
            """{"kind":"listed","sources":[{"name":"nuget.org","place":{"kind":"server","address":"https://api.nuget.org"},"isEnabled":true},{"name":"Own","place":{"kind":"folder","path":"D:/Packages"},"isEnabled":false}]}"""),
        (new ListPackageSourcesResponse(3, new ListPackageSourcesOutcome.Cancelled()), "listPackageSourcesResponse", """{"kind":"cancelled"}"""),
        (new ListPackageSourcesResponse(3, new ListPackageSourcesOutcome.Failed(new PackageFailure.Failed("bad file"))),
            "listPackageSourcesResponse", """{"kind":"failed","failure":{"kind":"failed","message":"bad file"}}"""),
        (new ListPackageFilesResponse(3, new ListPackageFilesOutcome.Listed([new("D:/Water/nuget.config", false), new("D:/All/Own.Config", true)])),
            "listPackageFilesResponse",
            """{"kind":"listed","files":[{"path":"D:/Water/nuget.config","isMachineWide":false},{"path":"D:/All/Own.Config","isMachineWide":true}]}"""),
        (new ListPackageFilesResponse(3, new ListPackageFilesOutcome.Cancelled()), "listPackageFilesResponse", """{"kind":"cancelled"}"""),
        (new ListPackageFilesResponse(3, new ListPackageFilesOutcome.Failed(new PackageFailure.Failed("bad file"))),
            "listPackageFilesResponse", """{"kind":"failed","failure":{"kind":"failed","message":"bad file"}}"""),
        (new SearchPackagesResponse(3, new SearchPackagesOutcome.Found([new("River.Water", "2.0.0", "Flows.", "Ann, Bo", [new("river", null)], 187_000_000, true)], true)),
            "searchPackagesResponse",
            """{"kind":"found","packages":[{"name":"River.Water","version":"2.0.0","description":"Flows.","authors":"Ann, Bo","owners":[{"name":"river","address":null}],"downloadCount":187000000,"isNameReserved":true}],"mayHaveMore":true}"""),
        (new SearchPackagesResponse(3, new SearchPackagesOutcome.Cancelled()), "searchPackagesResponse", """{"kind":"cancelled"}"""),
        (new SearchPackagesResponse(3, new SearchPackagesOutcome.Failed(new PackageFailure.UnknownSource())), "searchPackagesResponse", """{"kind":"failed","failure":{"kind":"unknownSource"}}"""),
        (new ListInstalledPackagesResponse(3, new ListInstalledPackagesOutcome.Listed(
            ["net11.0"],
            [new("River", "1.2.0", new InstalledPackageLevel.TopLevel("[1.0.0, 2.0.0)", PackageObstacle.FromSdk), ["net11.0"], "Flows.", "Ann"), new("Water", null, new InstalledPackageLevel.Transitive(), ["net11.0"], null, null)],
            2)),
            "listInstalledPackagesResponse",
            """{"kind":"listed","frameworks":["net11.0"],"packages":[{"name":"River","version":"1.2.0","level":{"kind":"topLevel","versionRange":"[1.0.0, 2.0.0)","obstacle":"fromSdk"},"frameworks":["net11.0"],"description":"Flows.","authors":"Ann"},{"name":"Water","version":null,"level":{"kind":"transitive"},"frameworks":["net11.0"],"description":null,"authors":null}],"leftOutCount":2}"""),
        (new ListInstalledPackagesResponse(3, new ListInstalledPackagesOutcome.NotRestored()), "listInstalledPackagesResponse", """{"kind":"notRestored"}"""),
        (new ListInstalledPackagesResponse(3, new ListInstalledPackagesOutcome.Cancelled()), "listInstalledPackagesResponse", """{"kind":"cancelled"}"""),
        (new ListInstalledPackagesResponse(3, new ListInstalledPackagesOutcome.Failed(new PackageFailure.NoSdk(null, null))),
            "listInstalledPackagesResponse", """{"kind":"failed","failure":{"kind":"noSdk","requestedVersion":null,"globalJsonPath":null}}"""),
        (new CheckPackagesResponse(3, new CheckPackagesOutcome.Checked(
        [
            new(RiverPackage, new PackageCheckResult.Known("2.0.0", "3.0.0-beta", new([DeprecationReason.Legacy], "Use Lake.", new("Lake", null)), [new(VulnerabilitySeverity.High, null)])),
            new(new("Lake", "1.0.0"), new PackageCheckResult.Unknown()),
            new(new("Own", "1.0.0"), new PackageCheckResult.Failed(new PackageFailure.NotMapped())),
        ])),
            "checkPackagesResponse",
            """{"kind":"checked","packages":[{"package":{"name":"River","version":"1.2.0"},"result":{"kind":"known","latestStableVersion":"2.0.0","latestVersion":"3.0.0-beta","deprecation":{"reasons":["legacy"],"message":"Use Lake.","alternative":{"name":"Lake","versionRange":null}},"vulnerabilities":[{"severity":"high","address":null}]}},{"package":{"name":"Lake","version":"1.0.0"},"result":{"kind":"unknown"}},{"package":{"name":"Own","version":"1.0.0"},"result":{"kind":"failed","failure":{"kind":"notMapped"}}}]}"""),
        (new CheckPackagesResponse(3, new CheckPackagesOutcome.Cancelled()), "checkPackagesResponse", """{"kind":"cancelled"}"""),
        (new CheckPackagesResponse(3, new CheckPackagesOutcome.Failed(new PackageFailure.SdkBroughtAlong("C:/Water/global.json"))),
            "checkPackagesResponse", """{"kind":"failed","failure":{"kind":"sdkBroughtAlong","globalJsonPath":"C:/Water/global.json"}}"""),
        (new ListPackageVersionsResponse(3, new ListPackageVersionsOutcome.Listed([new("2.0.0-beta", true), new("1.0.0", false)], 0)),
            "listPackageVersionsResponse", """{"kind":"listed","versions":[{"version":"2.0.0-beta","isPrerelease":true},{"version":"1.0.0","isPrerelease":false}],"leftOutCount":0}"""),
        (new ListPackageVersionsResponse(3, new ListPackageVersionsOutcome.NotFound()), "listPackageVersionsResponse", """{"kind":"notFound"}"""),
        (new ListPackageVersionsResponse(3, new ListPackageVersionsOutcome.Cancelled()), "listPackageVersionsResponse", """{"kind":"cancelled"}"""),
        (new ListPackageVersionsResponse(3, new ListPackageVersionsOutcome.Failed(new PackageFailure.Source(PackageSourceTrouble.TimedOut, "slow"))),
            "listPackageVersionsResponse", """{"kind":"failed","failure":{"kind":"source","trouble":"timedOut","message":"slow"}}"""),
        (new DescribePackageResponse(3, new DescribePackageOutcome.Described(new(
            RiverPackage, "Flows.", "Ann", [new("river", null)], true, new PackageLicense.ByFile(null), true, 12, "2026-12-29", null, "https://a.example/River", null, null,
            [new(VulnerabilitySeverity.Low, null)], [new("net8.0", [new("Water", "[6.0.0, )")])], 1))),
            "describePackageResponse",
            """{"kind":"described","details":{"package":{"name":"River","version":"1.2.0"},"description":"Flows.","authors":"Ann","owners":[{"name":"river","address":null}],"isNameReserved":true,"license":{"kind":"file","address":null},"mustAcceptLicense":true,"downloadCount":12,"publishedDate":"2026-12-29","projectAddress":null,"sourcePageAddress":"https://a.example/River","reportAddress":null,"deprecation":null,"vulnerabilities":[{"severity":"low","address":null}],"dependencyGroups":[{"framework":"net8.0","dependencies":[{"name":"Water","versionRange":"[6.0.0, )"}]}],"leftOutDependencyCount":1}}"""),
        (new DescribePackageResponse(3, new DescribePackageOutcome.NotFound()), "describePackageResponse", """{"kind":"notFound"}"""),
        (new DescribePackageResponse(3, new DescribePackageOutcome.Cancelled()), "describePackageResponse", """{"kind":"cancelled"}"""),
        (new DescribePackageResponse(3, new DescribePackageOutcome.Failed(new PackageFailure.NotMapped())), "describePackageResponse", """{"kind":"failed","failure":{"kind":"notMapped"}}"""),
        (new ReadPackageTextResponse(3, new ReadPackageTextOutcome.Read("# River\r\n", false)), "readPackageTextResponse", """{"kind":"read","text":"# River\r\n","isCut":false}"""),
        (new ReadPackageTextResponse(3, new ReadPackageTextOutcome.Missing()), "readPackageTextResponse", """{"kind":"missing"}"""),
        (new ReadPackageTextResponse(3, new ReadPackageTextOutcome.Cancelled()), "readPackageTextResponse", """{"kind":"cancelled"}"""),
        (new ReadPackageTextResponse(3, new ReadPackageTextOutcome.Failed(new PackageFailure.NotMapped())), "readPackageTextResponse", """{"kind":"failed","failure":{"kind":"notMapped"}}"""),
        (new ReadPackageIconResponse(3, new ReadPackageIconOutcome.Read(PackageIconFormat.Jpeg, "/9j/")), "readPackageIconResponse", """{"kind":"read","format":"jpeg","content":"/9j/"}"""),
        (new ReadPackageIconResponse(3, new ReadPackageIconOutcome.Missing()), "readPackageIconResponse", """{"kind":"missing"}"""),
        (new ReadPackageIconResponse(3, new ReadPackageIconOutcome.Cancelled()), "readPackageIconResponse", """{"kind":"cancelled"}"""),
        (new ReadPackageIconResponse(3, new ReadPackageIconOutcome.Failed(new PackageFailure.UnknownSource())), "readPackageIconResponse", """{"kind":"failed","failure":{"kind":"unknownSource"}}"""),
        (new PreparePackageChangeResponse(3, new PreparePackageChangeOutcome.Cancelled()), "preparePackageChangeResponse", """{"kind":"cancelled"}"""),
        (new PreparePackageChangeResponse(3, new PreparePackageChangeOutcome.Failed(new PackageFailure.Failed("NU1101"))),
            "preparePackageChangeResponse", """{"kind":"failed","failure":{"kind":"failed","message":"NU1101"}}"""),
        (new PreparePackageChangeResponse(3, new PreparePackageChangeOutcome.Prepared(
            [new("River", "1.0.0", null, ["net11.0"]), new("Pond", null, "2.0.0", ["net10.0", "net11.0"])],
            [new(new("Pond", "2.0.0"), "Somebody", null)],
            [new("Water", ["Lake"])])),
            "preparePackageChangeResponse",
            """{"kind":"prepared","effects":[{"name":"River","versionBefore":"1.0.0","versionAfter":null,"frameworks":["net11.0"]},{"name":"Pond","versionBefore":null,"versionAfter":"2.0.0","frameworks":["net10.0","net11.0"]}],"licenses":[{"package":{"name":"Pond","version":"2.0.0"},"authors":"Somebody","license":null}],"stillNeeded":[{"name":"Water","neededBy":["Lake"]}]}"""),
        (Refusal(new PackageChangeRefusal.NotRestored()), "preparePackageChangeResponse", """{"kind":"refused","reason":{"kind":"notRestored"}}"""),
        (Refusal(new PackageChangeRefusal.NotSupported()), "preparePackageChangeResponse", """{"kind":"refused","reason":{"kind":"notSupported"}}"""),
        (Refusal(new PackageChangeRefusal.Obstacle("River", PackageObstacle.FromSdk)),
            "preparePackageChangeResponse", """{"kind":"refused","reason":{"kind":"obstacle","packageName":"River","obstacle":"fromSdk"}}"""),
        (Refusal(new PackageChangeRefusal.NotInstalled("River")), "preparePackageChangeResponse", """{"kind":"refused","reason":{"kind":"notInstalled","packageName":"River"}}"""),
        (Refusal(new PackageChangeRefusal.AlreadyInstalled("River")), "preparePackageChangeResponse", """{"kind":"refused","reason":{"kind":"alreadyInstalled","packageName":"River"}}"""),
    ];

    /// <summary>Covers NUGET-063.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenLineIsARequestAboutPackages_ShouldReturnTheRequest() =>
        Assert.All(Requests, request =>
        {
            IMessageToHost message = MessageCodec.DecodeMessageToHost(request.Line);
            Assert.IsType(request.Message.GetType(), message);
            Assert.Equivalent(request.Message, message, strict: true);
        });

    /// <summary>Covers NUGET-063.</summary>
    [Fact]
    public void EncodeLine_WhenMessageIsAnAnswerAboutPackages_ShouldWriteTheLine() =>
        Assert.All(Responses, response =>
            Assert.Equal("{\"type\":\"" + response.Type + "\",\"body\":{\"requestId\":3,\"outcome\":" + response.Outcome + "}}", Encoding.UTF8.GetString(MessageCodec.EncodeLine(response.Message)).TrimEnd()));

    /// <summary>Covers NUGET-063: a field that nobody knows or that is missing makes a line no message.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenAFieldIsUnknownOrMissing_ShouldThrow() =>
        Assert.All(Requests, request =>
        {
            Assert.Throws<InvalidMessageException>(() => MessageCodec.DecodeMessageToHost(request.Line.Replace("\"requestId\":3", "\"requestId\":3,\"extra\":1", StringComparison.Ordinal)));
            Assert.Throws<InvalidMessageException>(() => MessageCodec.DecodeMessageToHost(request.Line.Replace("\"requestId\":3,", "", StringComparison.Ordinal)));
        });

    /// <summary>Covers NUGET-065: numbers and names at the edge of what is allowed.</summary>
    [Theory]
    [InlineData(Search, "\"skippedCount\":20", "\"skippedCount\":10000", true)]
    [InlineData(Search, "\"skippedCount\":20", "\"skippedCount\":10001", false)]
    [InlineData(Search, "\"maximumCount\":100", "\"maximumCount\":1", true)]
    [InlineData(Search, "\"maximumCount\":100", "\"maximumCount\":0", false)]
    [InlineData(Search, "\"maximumCount\":100", "\"maximumCount\":101", false)]
    [InlineData(Search, "30000", "100000", true)]
    [InlineData(Search, "30000", "100001", false)]
    [InlineData(Search, "30000", "0", false)]
    [InlineData(ReadText, "\"license\"", "\"readme\"", true)]
    [InlineData(ReadText, "\"license\"", "\"licence\"", false)]
    [InlineData(ReadText, "30000", "0", false)]
    [InlineData(Check, River, "", true)]
    [InlineData(Check, River, "null", false)]
    [InlineData(Prepare, "\"Pond\"", "\"rIVER\"", false)]
    [InlineData(Prepare, "\"maximumPendingBatchCount\":1", "\"maximumPendingBatchCount\":0", false)]
    [InlineData(Prepare, "{\"kind\":\"uninstall\",\"packageName\":\"Pond\"}", "null", false)]
    [InlineData(Prepare, "\"kind\":\"uninstall\"", "\"kind\":\"remove\"", false)]
    public void DecodeMessageToHost_WhenAValueIsAtOrPastItsLimit_ShouldTakeOnlyTheAllowedOnes(string line, string valid, string changed, bool isMessage)
    {
        // Arrange
        string changedLine = line.Replace(valid, changed, StringComparison.Ordinal);

        // Act
        Exception? exception = Record.Exception(() => MessageCodec.DecodeMessageToHost(changedLine));

        // Assert
        Assert.NotEqual(line, changedLine);
        Assert.Equal(isMessage, exception is null);
        Assert.True(exception is null or InvalidMessageException, exception?.ToString());
    }

    /// <summary>Covers NUGET-065: lengths count characters, not the units of UTF-16.</summary>
    [Theory]
    [InlineData(ListSources, "C:/Café/Water", 32_767)]
    [InlineData(Search, "nuget.org", 256)]
    [InlineData(Search, "json \\\"é\\\"", 1_024)]
    [InlineData(ListInstalled, "C:/Water/Water.csproj", 32_767)]
    [InlineData(ListInstalled, "C:/Water/obj", 32_767)]
    [InlineData(Check, "1.2.0", 256)]
    [InlineData(ListVersions, "River", 256)]
    [InlineData(Describe, "River", 256)]
    [InlineData(ReadIcon, "1.2.0", 256)]
    [InlineData(Prepare, "Pond", 256)]
    [InlineData(Prepare, "River", 256)]
    public void DecodeMessageToHost_WhenATextIsLong_ShouldTakeItUpToTheLimit(string line, string text, int limit)
    {
        // Arrange
        string longest = string.Concat(Enumerable.Repeat("🌊", limit));

        // Act
        Exception? atTheLimit = Record.Exception(() => MessageCodec.DecodeMessageToHost(line.Replace($"\"{text}\"", $"\"{longest}\"", StringComparison.Ordinal)));
        Exception? pastTheLimit = Record.Exception(() => MessageCodec.DecodeMessageToHost(line.Replace($"\"{text}\"", $"\"{longest}n\"", StringComparison.Ordinal)));

        // Assert
        Assert.Null(atTheLimit);
        Assert.IsType<InvalidMessageException>(pastTheLimit);
    }

    /// <summary>Covers NUGET-065: how many packages one request can name.</summary>
    [Theory]
    [InlineData(100, true)]
    [InlineData(101, false)]
    public void DecodeMessageToHost_WhenThereAreManyPackages_ShouldTakeAHundred(int count, bool isMessage)
    {
        // Arrange
        string packages = string.Join(',', Enumerable.Range(0, count).Select(number => $$"""{"name":"P{{number}}","version":"1.0.0"}"""));
        string changes = string.Join(',', Enumerable.Range(0, count).Select(number => $$"""{"kind":"uninstall","packageName":"P{{number}}"}"""));
        int start = Prepare.IndexOf("[", StringComparison.Ordinal) + 1;
        StringBuilder change = new(Prepare);
        change.Remove(start, Prepare.LastIndexOf(']') - start).Insert(start, changes);

        // Act
        Exception? check = Record.Exception(() => MessageCodec.DecodeMessageToHost(Check.Replace(River, packages, StringComparison.Ordinal)));
        Exception? prepare = Record.Exception(() => MessageCodec.DecodeMessageToHost(change.ToString()));
        Exception? nothing = Record.Exception(() => MessageCodec.DecodeMessageToHost(change.Replace(changes, "").ToString()));

        // Assert
        Assert.Equal((isMessage, isMessage), (check is null, prepare is null));
        Assert.IsType<InvalidMessageException>(nothing);
    }

    /// <summary>Covers NUGET-065 and NUGET-098: how many other projects one request can name.</summary>
    [Theory]
    [InlineData(0, true)]
    [InlineData(10_000, true)]
    [InlineData(10_001, false)]
    public void DecodeMessageToHost_WhenThereAreManyOtherProjects_ShouldTakeTenThousand(int count, bool isMessage)
    {
        // Arrange
        string others = string.Join(',', Enumerable.Range(0, count).Select(number => LakeProject.Replace("Lake.csproj", $"{number}.csproj", StringComparison.Ordinal)));
        string line = PrepareWithOthers.Replace(LakeProject, others, StringComparison.Ordinal);

        // Act
        Exception? exception = Record.Exception(() => MessageCodec.DecodeMessageToHost(line));

        // Assert
        Assert.NotEqual(PrepareWithOthers, line);
        Assert.Equal(isMessage, exception is null);
        Assert.True(exception is null or InvalidMessageException, exception?.ToString());
    }

    /// <summary>
    /// Covers NUGET-063, NUGET-065 and NUGET-098: another project has the rules of the project itself, a path and at least one change, at most a hundred, and
    /// each package once.
    /// </summary>
    [Fact]
    public void DecodeMessageToHost_WhenAnotherProjectIsMalformed_ShouldThrow()
    {
        // Arrange
        const string Change = """{"kind":"uninstall","packageName":"Pond"}""";
        const string Path = "\"projectPath\":\"C:/Lake/Lake.csproj\"";
        string tooMany = string.Join(',', Enumerable.Range(0, 101).Select(number => $$"""{"kind":"uninstall","packageName":"P{{number}}"}"""));
        string tooLong = "C:/" + string.Concat(Enumerable.Repeat("🌊", 32_765));
        string[] malformed =
        [
            "null",
            "\"C:/Lake/Lake.csproj\"",
            $$"""{"changes":[{{Change}}]}""",
            $$"""{"projectPath":null,"changes":[{{Change}}]}""",
            $$"""{"projectPath":"{{tooLong}}","changes":[{{Change}}]}""",
            $$"""{{{Path}}}""",
            $$"""{{{Path}},"changes":null}""",
            $$"""{{{Path}},"changes":[]}""",
            $$"""{{{Path}},"changes":[null]}""",
            $$"""{{{Path}},"changes":[{{Change}},{{Change.Replace("Pond", "pOND", StringComparison.Ordinal)}}]}""",
            $$"""{{{Path}},"changes":[{{tooMany}}]}""",
            $$"""{{{Path}},"changes":[{{Change}}],"extra":1}""",
        ];

        Assert.All(malformed, other =>
        {
            // Act
            Exception? exception = Record.Exception(() => MessageCodec.DecodeMessageToHost(PrepareWithOthers.Replace(LakeProject, other, StringComparison.Ordinal)));

            // Assert
            Assert.IsType<InvalidMessageException>(exception);
        });
    }

    private static PreparePackageChangeResponse Refusal(PackageChangeRefusal reason) => new(3, new PreparePackageChangeOutcome.Refused(reason));
}
