using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests for what the host sends, to whom, and what it does not follow (NUGET-052, NUGET-059 and NUGET-062). The servers note every request.</summary>
public sealed class SentRequestsTests
{
    private const string OwnForLakeOnly = """<packageSourceMapping><clear /><packageSource key="Own"><package pattern="Lake" /></packageSource><packageSource key="Other"><package pattern="*" /></packageSource></packageSourceMapping>""";

    /// <summary>Covers NUGET-062: the text goes to the source as it was typed, and cannot change the rest of the request.</summary>
    [Theory]
    [InlineData("river bed", false)]
    [InlineData("a&skip=99#b=c+d%20/?", true)]
    [InlineData("Fluß 𝄞", false)]
    public async Task Search_WhenATextIsTyped_ShouldSendItAsItIs(string text, bool prerelease)
    {
        // Arrange
        using PackageServer server = new();
        using PackagePlaces places = new(server);

        // Act
        await PackagesProgram.AskOnceAsync(places, PackageRequest.Search(text, prerelease, skipped: 3, maximum: 7));

        // Assert
        SentRequest search = Assert.Single(server.Requests, request => request.Path == "search");
        Assert.Equal((text, "3", "7"), (search.Query("q"), search.Query("skip"), search.Query("take")));
        Assert.Equal(prerelease, bool.Parse(search.Query("prerelease")!));
    }

    /// <summary>Covers NUGET-062: NuGet's own name, and nothing about the solution, its files or the user.</summary>
    [Fact]
    public async Task Ask_WhateverIsAsked_ShouldSendNothingAboutTheSolution()
    {
        // Arrange
        using PackageServer server = new(MadePackage.WithFiles("River", "1.2.0"));
        using PackagePlaces places = new(server);
        places.Solution.WriteFile("Quietproject/Quietproject.csproj", "<Project />");
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        await program.AskAsync(PackageRequest.Installed(places.Solution.PathOf("Quietproject/Quietproject.csproj"), places.Solution.PathOf("Quietproject/obj")));
        foreach (string kind in PackageRequest.AskingKinds)
        {
            await program.AskAsync(PackageRequest.Asking(kind));
        }
        await program.EndAsync();

        // Assert
        Assert.NotEmpty(server.Requests);
        string[] unsaid = [Path.GetFileName(places.Folder), "Quietproject", "Shop.slnx", Path.GetFileName(Path.GetDirectoryName(places.ProfileFolder))!];
        Assert.All(server.Requests, request =>
        {
            Assert.StartsWith("GET ", request.Head, StringComparison.Ordinal);
            Assert.Contains("NuGet", request.Header("User-Agent"), StringComparison.Ordinal);
            Assert.All(unsaid, name => Assert.DoesNotContain(name, Uri.UnescapeDataString(request.Head), StringComparison.OrdinalIgnoreCase));
        });
    }

    /// <summary>Covers NUGET-062: the names of the installed packages are sent, their versions are not.</summary>
    [Fact]
    public async Task Check_WhenPackagesAreInstalled_ShouldNotSendTheirVersions()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("River"), new MadePackage("Pond"));
        using PackagePlaces places = new(server);

        // Act
        await PackagesProgram.AskOnceAsync(places, PackageRequest.Check(["River/7.7.7-mine", "Pond/7.7.8-mine"]));

        // Assert
        Assert.Contains(server.Requests, request => request.Target.Contains("river", StringComparison.OrdinalIgnoreCase));
        Assert.DoesNotContain(server.Requests, request => request.Head.Contains("7.7.", StringComparison.Ordinal));
    }

    /// <summary>Covers NUGET-062: a source is not asked about a name that is mapped to another one.</summary>
    [Theory]
    [InlineData("listPackageVersions")]
    [InlineData("describePackage")]
    [InlineData("readPackageText")]
    [InlineData("readPackageIcon")]
    public async Task Ask_WhenThePackageIsMappedToAnotherSource_ShouldNotAskThisOne(string kind)
    {
        // Arrange
        using PackageServer own = new(MadePackage.WithFiles("River", "1.2.0"));
        using PackageServer other = new(MadePackage.WithFiles("River", "1.2.0"));
        using PackagePlaces places = new(own);
        places.Configure([("Own", own.Address), ("Other", other.Address)], OwnForLakeOnly);
        places.Secrets.Add(other.Key);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer refused = await program.AskAsync(PackageRequest.Asking(kind));
        int otherCount = other.Requests.Count;
        PackageAnswer answered = await program.AskAsync(PackageRequest.Asking(kind, "Other"));

        // Assert
        Assert.Equal(("notMapped", 0), (refused.Failure, otherCount));
        Assert.NotEqual("failed", answered.Kind);
        Assert.DoesNotContain(own.Requests, request => request.Target.Contains("river", StringComparison.OrdinalIgnoreCase));
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-059: neither another source that wants one, nor a server to which the source sends the host on, gets the account.</summary>
    [Fact]
    public async Task Ask_WhenAnotherServerWantsAnAccount_ShouldNotSendThatOfTheSource()
    {
        // Arrange
        using PackageServer other = new() { Account = ("ben", "other-word") };
        using PackageServer own = new(new MadePackage("River", "1.2.0")) { Account = ("ann", "pass-word") };
        using PackagePlaces places = new(own);
        places.Configure(
            [("Own", own.Address), ("Other", other.Address)],
            """<packageSourceCredentials><Own><add key="Username" value="ann" /><add key="ClearTextPassword" value="pass-word" /></Own></packageSourceCredentials>""");
        places.Secrets.AddRange([other.Key, "pass-word"]);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer found = await program.AskAsync(PackageRequest.Search("River"));
        PackageAnswer refused = await program.AskAsync(PackageRequest.Search("River", source: "Other"));
        own.Instead = request => request.Path == "search" ? ServerAnswer.Redirect(other.PlaceOf("search")) : null;
        await program.AskAsync(PackageRequest.Search("Lake"));
        await program.EndAsync();

        // Assert
        found.AssertKind("found");
        Assert.Equal("source: needsSigningIn", refused.Failure);
        Assert.Contains(own.Requests, request => request.Header("Authorization") is not null);
        Assert.NotEmpty(other.Requests);
        Assert.All(other.Requests, request => Assert.Null(request.Header("Authorization")));
    }

    /// <summary>Covers NUGET-052: texts and pictures are not loaded from another place that the source sends the host to.</summary>
    [Fact]
    public async Task Read_WhenTheSourceRedirectsElsewhere_ShouldNotFollow()
    {
        // Arrange
        MadePackage river = MadePackage.WithFiles("River", "1.2.0");
        using PackageServer elsewhere = new(river);
        using PackageServer server = new(river)
        {
            Instead = request => request.Path.StartsWith("flat/", StringComparison.Ordinal) ? ServerAnswer.Redirect(elsewhere.PlaceOf(request.Path)) : null,
        };
        using PackagePlaces places = new(server);
        places.Secrets.Add(elsewhere.Key);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer readme = await program.AskAsync(PackageRequest.Text("River", "1.2.0"));
        PackageAnswer license = await program.AskAsync(PackageRequest.Text("River", "1.2.0", "license"));
        PackageAnswer icon = await program.AskAsync(PackageRequest.Icon("River", "1.2.0"));

        // Assert
        Assert.All([readme, license, icon], answer => Assert.NotEqual("read", answer.Kind));
        Assert.Empty(elsewhere.Requests);
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-052: another server counts when the index of the source names it, as large sources keep their files elsewhere.</summary>
    [Fact]
    public async Task Read_WhenTheIndexNamesAnotherServer_ShouldLoadFromIt()
    {
        // Arrange
        MadePackage river = MadePackage.WithFiles("River", "1.2.0");
        using PackageServer files = new(river);
        using PackageServer server = new(river);
        server.Resources["PackageBaseAddress/3.0.0"] = files.PlaceOf("flat/");
        server.Resources["ReadmeUriTemplate/6.13.0"] = files.PlaceOf("flat/{lower_id}/{lower_version}/readme");
        using PackagePlaces places = new(server);
        places.Secrets.Add(files.Key);

        // Act
        PackageAnswer readme = await PackagesProgram.AskOnceAsync(places, PackageRequest.Text("River", "1.2.0"));

        // Assert
        readme.AssertIs("""{ "kind": "read", "text": "# River", "isCut": false }""");
        Assert.NotEmpty(files.Requests);
    }

    /// <summary>Covers NUGET-052: an address that the author chose is told where it is a link, but never loaded, not for a package on this computer either.</summary>
    [Fact]
    public async Task Ask_WhenTheAuthorChoseAddresses_ShouldNeverLoadThem()
    {
        // Arrange
        using PackageServer chosen = new() { Instead = _ => new ServerAnswer.Complete(200, MadePackage.Png, "") };
        string address = $"{chosen.Origin}/chosen";
        MadePackage river = new("River", "1.2.0")
        {
            Metadata = $"<iconUrl>{address}</iconUrl><licenseUrl>{address}</licenseUrl><projectUrl>{address}</projectUrl>",
            Served = $$"""{ "iconUrl": "{{address}}", "licenseUrl": "{{address}}", "projectUrl": "{{address}}", "readmeUrl": "{{address}}" }""",
        };
        using PackageServer server = new(river);
        using PackagePlaces places = new(server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        foreach (string kind in PackageRequest.AskingKinds)
        {
            await program.AskAsync(PackageRequest.Asking(kind));
        }
        PackageAnswer icon = await program.AskAsync(PackageRequest.Icon("River", "1.2.0"));
        PackageAnswer license = await program.AskAsync(PackageRequest.Text("River", "1.2.0", "license"));
        places.Unpack(river);
        PackageAnswer local = await program.AskAsync(PackageRequest.Describe("River", "1.2.0", source: null));
        PackageAnswer localIcon = await program.AskAsync(PackageRequest.Icon("River", "1.2.0", source: null));

        // Assert
        Assert.All([icon, license, localIcon], answer => answer.AssertIs("""{ "kind": "missing" }"""));
        Assert.Equal(address, local.Details()["projectAddress"]!.GetValue<string>());
        Assert.Empty(chosen.Requests);
        await program.EndAsync();
    }
}
