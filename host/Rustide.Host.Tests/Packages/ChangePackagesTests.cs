using System.Globalization;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>
/// Tests for trying out a change to the packages of a project (<c>preparePackageChangeRequest</c>): what the answer says about it, and that nothing in the
/// solution changes, which <see cref="ChangeableProjects.ChangeAsync(string, string[])"/> checks each time (NUGET-035, NUGET-053, NUGET-057, NUGET-063 and NUGET-065).
/// </summary>
public sealed class ChangePackagesTests : IClassFixture<ChangeableProjects>
{
    private readonly ChangeableProjects _projects;

    public ChangePackagesTests(ChangeableProjects projects)
    {
        _projects = projects;
        projects.Renew();
    }

    public static TheoryData<string> FittingNames() => [.. PackageChangeCase.Fitting.Select(change => change.Name)];

    public static TheoryData<string> FailingNames() => [.. PackageChangeCase.Failing.Select(change => change.Name)];

    /// <summary>Covers NUGET-053, NUGET-057 and NUGET-063: what comes, goes and changes, as in the restore that would follow.</summary>
    [Theory]
    [MemberData(nameof(FittingNames))]
    public async Task Change_WhenItFits_ShouldSayWhatComesGoesAndChanges(string name)
    {
        // Arrange
        PackageChangeCase change = PackageChangeCase.Named(name);

        // Act
        PackageChangeReport report = await _projects.ChangeAsync(change.Project, change.Changes);

        // Assert
        Assert.Equal(change.Effects, report.Effects);
        Assert.Empty(report.Errors);
        Assert.Empty(report.Licensed);
    }

    /// <summary>Covers NUGET-053: new packages, also those that come with others, lie on this computer afterwards.</summary>
    [Fact]
    public async Task Change_WhenPackagesAreNew_ShouldDownloadThem()
    {
        // Arrange
        // Pond comes with Varied. Water, which comes with Weir, is there already, since other projects have it.
        string[] names = ["Ferry", "Weir", "Varied", "Pond"];
        string[] before = [.. names.Where(name => _projects.IsUnpacked(name))];

        // Act
        PackageChangeReport report = await _projects.ChangeAsync("Bare", "install Ferry/1.0.0", "install Weir/1.0.0", "install Varied/1.0.0");

        // Assert
        report.Answer.AssertKind("prepared");
        Assert.Empty(before);
        Assert.All(names, name => Assert.True(_projects.IsUnpacked(name), $"{name} was not unpacked"));
        Assert.True(_projects.IsUnpacked("Water", "2.0.0"), "a package was not unpacked");
    }

    /// <summary>Covers NUGET-053: the folder that the configuration file chooses is the one that packages are unpacked into, and no other.</summary>
    [Fact]
    public async Task Change_WhenTheConfigurationChoosesAPackageFolder_ShouldUnpackOnlyThere()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("Pond"));
        using PackagePlaces places = new("Bare");
        string chosen = Path.Combine(Path.GetDirectoryName(places.UnpackedFolder)!, "chosen");
        places.Variables["NUGET_PACKAGES"] = "";
        places.Configure([(PackagePlaces.SourceName, server.Address)], $"""<config><add key="globalPackagesFolder" value="{chosen}" /></config>""");
        string project = places.WriteProject("Bare", "");
        Assert.Equal("succeeded", (await places.RestoreAsync()).Response.Outcome);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageChangeReport report = await program.ChangeAsync(PackageRequest.Change(project, places.Solution.PathOf("Bare/obj"), ["install Pond/1.0.0"]));

        // Assert
        Assert.Equal(["Pond >1.0.0 net11.0"], report.Effects);
        Assert.True(File.Exists(Path.Combine(chosen, "pond", "1.0.0", ".nupkg.metadata")), "the package is not in the chosen folder");
        Assert.False(Directory.Exists(places.UnpackedFolder), "something was unpacked into another folder");
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-021 and NUGET-064: a transitive package can be installed in the version that is there. Whether it counts as an effect is not said.</summary>
    [Fact]
    public async Task Install_WhenThePackageIsTransitiveInThisVersion_ShouldBePreparedAndLetNothingComeOrGo()
    {
        // Act
        PackageChangeReport report = await _projects.ChangeAsync("Simple", "install Water/1.0.0");

        // Assert
        Assert.Empty(report.VersionEffects);
        Assert.Empty(report.StillNeeded);
    }

    /// <summary>Covers NUGET-035: it goes on, the package stays as a transitive one, and the packages and projects that need it are named.</summary>
    [Theory]
    [InlineData("Same", "uninstall Water", "Water: River")]
    [InlineData("Several", "uninstall Water", "Water: Pool, River")]
    [InlineData("Several", "uninstall Water;uninstall River", "Water: Pool")]
    [InlineData("Several", "uninstall Water;uninstall River;uninstall Pool", "")]
    [InlineData("Above", "uninstall River", "River: Simple")]
    [InlineData("Simple", "uninstall River", "")]
    public async Task Uninstall_WhenOthersNeedThePackage_ShouldNameThem(string project, string changes, string expected)
    {
        // Act
        PackageChangeReport report = await _projects.ChangeAsync(project, changes.Split(';'));

        // Assert
        Assert.Equal(expected, string.Join("; ", report.StillNeeded));
        Assert.All(report.StillNeeded, needed => Assert.DoesNotContain(report.Effects, effect => effect.StartsWith(needed.Split(':')[0] + " ", StringComparison.Ordinal) && effect.Contains("> ", StringComparison.Ordinal)));
    }

    /// <summary>Covers NUGET-065: of more than 32 packages that need another, 32 are named.</summary>
    [Fact]
    public async Task Uninstall_WhenVeryManyNeedThePackage_ShouldNameAsManyAsAreAllowed()
    {
        // Act
        PackageChangeReport report = await _projects.ChangeAsync("Crowded", "uninstall Water");

        // Assert
        JsonObject water = Assert.Single(report.Answer.List("prepared", "stillNeeded"));
        string[] names = [.. water["neededBy"]!.AsArray().Select(name => name!.GetValue<string>())];
        Assert.Equal(32, names.Distinct().Count());
        Assert.All(names, name => Assert.StartsWith("Bulk", name, StringComparison.Ordinal));
    }

    /// <summary>Covers NUGET-053, step 3: the packages that come new or in another version and want it, but none that was there or goes.</summary>
    [Theory]
    [InlineData("Bare", "install Toll/1.0.0", "Toll/1.0.0")]
    [InlineData("Bare", "install Ferry/1.0.0", "Toll/1.0.0")]
    [InlineData("Bare", "install Free/1.0.0", "")]
    [InlineData("Bare", "install Toll/2.0.0;install Lock/1.0.0;install Pond/1.0.0", "Lock/1.0.0 Toll/2.0.0")]
    [InlineData("Licensed", "update Toll/2.0.0", "Toll/2.0.0")]
    [InlineData("Licensed", "install Pond/1.0.0", "")]
    [InlineData("Licensed", "uninstall Toll", "")]
    public async Task Change_WhenPackagesWantTheirLicenseAccepted_ShouldNameThoseThatComeOrChange(string project, string changes, string expected)
    {
        // Act
        PackageChangeReport report = await _projects.ChangeAsync(project, changes.Split(';'));

        // Assert
        Assert.Equal(expected, string.Join(' ', report.Licensed));
    }

    /// <summary>Covers NUGET-053 and NUGET-061: how each package says its license; an address that is no link of a page, or has an account, counts as none.</summary>
    [Theory]
    [InlineData("Toll", """{ "kind": "expression", "expression": "MIT" }""")]
    [InlineData("Lock", """{ "kind": "file" }""")]
    [InlineData("Quay", """{ "kind": "address", "address": "https://quay.invalid/license" }""")]
    [InlineData("Script", "null")]
    [InlineData("Known", "null")]
    [InlineData("Dock", "null")]
    public async Task Change_WhenAPackageWantsItsLicenseAccepted_ShouldSayWhichLicense(string name, string expected)
    {
        // Act
        PackageChangeReport report = await _projects.ChangeAsync("Bare", $"install {name}/1.0.0");

        // Assert: where a page with the text is, is the matter of each source.
        JsonNode? license = report.LicenseOf(name)["license"];
        if (license is JsonObject said && said["kind"]!.GetValue<string>() != "address")
        {
            said.Remove("address");
        }
        PackageAnswer.AssertSame(expected, license);
    }

    /// <summary>Covers NUGET-065: the authors of a package that wants its license accepted, whole or cut within the limit.</summary>
    [Fact]
    public async Task Change_WhenAPackageWantsItsLicenseAccepted_ShouldNameItsAuthors()
    {
        // Act
        PackageChangeReport report = await _projects.ChangeAsync("Bare", "install Toll/1.0.0", "install Dock/1.0.0");

        // Assert
        Assert.Equal("Ann, Ben", report.LicenseOf("Toll")["authors"]!.GetValue<string>());
        Assert.Equal(new string('a', 511) + "…", report.LicenseOf("Dock")["authors"]!.GetValue<string>());
    }

    /// <summary>Covers NUGET-053, step 2, and NUGET-063: NuGet's errors are in the output, and the answer gives the first of them.</summary>
    [Theory]
    [MemberData(nameof(FailingNames))]
    public async Task Change_WhenItDoesNotFit_ShouldFailWithTheWordsOfNuGet(string name)
    {
        // Arrange
        PackageChangeCase change = PackageChangeCase.Named(name);

        // Act
        PackageChangeReport report = await _projects.ChangeAsync(change.Project, change.Changes);

        // Assert
        AssertDoesNotFit(report);
        Assert.Equal([change.ErrorCode], report.Errors.Select(error => error.Code).Distinct());
    }

    /// <summary>Covers NUGET-053: one change that does not fit lets all fail, and every error is told.</summary>
    [Fact]
    public async Task Change_WhenSeveralDoNotFit_ShouldTellEachErrorAndAnswerWithTheFirst()
    {
        // Act
        PackageChangeReport report = await _projects.ChangeAsync("Simple", "install Pond/1.4.0", "update River/9.0.0", "install Nowhere/1.0.0");

        // Assert
        AssertDoesNotFit(report);
        Assert.Equal(["NU1101", "NU1102"], report.Errors.Select(error => error.Code).Distinct().Order(StringComparer.Ordinal));
    }

    /// <summary>Covers NUGET-057: what is written into the project is one plain version, so nothing else is prepared.</summary>
    [Theory]
    [InlineData("1.*")]
    [InlineData("[1.0.0,2.0.0)")]
    [InlineData("latest")]
    public async Task Install_WhenTheVersionIsNoPlainOne_ShouldFail(string version)
    {
        // Act
        PackageChangeReport report = await _projects.ChangeAsync("Bare", $"install Pond/{version}");
        PackageChangeReport next = await _projects.ChangeAsync("Bare", "install Pond/1.4.0");

        // Assert
        report.Answer.AssertKind("failed");
        Assert.Equal(["Pond >1.4.0 net11.0"], next.Effects);
    }

    /// <summary>Covers NUGET-065: as many changes as a request may hold.</summary>
    [Fact]
    public async Task Change_WhenThereAreAsManyAsAllowed_ShouldPrepareAll()
    {
        // Act
        PackageChangeReport report = await _projects.ChangeAsync("Bare", [.. Enumerable.Range(0, ChangeableProjects.BulkCount).Select(number => $"install Bulk{number:D2}/1.0.0")]);

        // Assert
        Assert.Equal(Enumerable.Range(0, ChangeableProjects.BulkCount).Select(number => $"Bulk{number:D2} >1.0.0 net11.0").Append("Water >1.0.0 net11.0"), report.Effects);
    }

    /// <summary>Covers NUGET-065: a change with 10,000 effects is prepared, and one with more fails instead of leaving some out.</summary>
    [Theory]
    [InlineData(9_998, "prepared")]
    [InlineData(9_999, "failed")]
    public async Task Change_WhenItAffectsVeryManyPackages_ShouldFailPastTheLimit(int count, string expected)
    {
        // Arrange: notes that name many packages besides River and Water, which all go with River.
        string project = $"Many{count}";
        string notesPath = Path.Combine(_projects.Places.CopyProject("Simple", project), "project.assets.json");
        JsonNode notes = JsonNode.Parse(await File.ReadAllTextAsync(notesPath, TestContext.Current.CancellationToken))!;
        foreach (string name in Enumerable.Range(0, count).Select(number => "Z" + number.ToString("D5", CultureInfo.InvariantCulture)))
        {
            notes["targets"]!.AsObject().Single().Value![$"{name}/1.0.0"] = new JsonObject { ["type"] = "package" };
            notes["libraries"]![$"{name}/1.0.0"] = new JsonObject { ["sha512"] = "", ["type"] = "package", ["path"] = $"{name}/1.0.0".ToLowerInvariant(), ["files"] = new JsonArray() };
        }
        await File.WriteAllTextAsync(notesPath, notes.ToJsonString(), TestContext.Current.CancellationToken);

        // Act
        PackageChangeReport report = await _projects.ChangeAsync(project, "uninstall River");

        // Assert
        report.Answer.AssertKind(expected);
        if (expected == "prepared")
        {
            Assert.Equal(count + 2, report.Effects.Count);
        }
    }

    private static void AssertDoesNotFit(PackageChangeReport report)
    {
        Assert.Equal("failed", report.Answer.Failure);
        Assert.NotEmpty(report.Errors);
        Assert.Contains(report.Errors[0].Text, report.Answer.Outcome["failure"]!["message"]!.GetValue<string>(), StringComparison.Ordinal);
    }
}
