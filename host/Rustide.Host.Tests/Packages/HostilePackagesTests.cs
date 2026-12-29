using System.IO.Compression;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests for packages and names that try to do harm (NUGET-045, NUGET-050, NUGET-052, NUGET-061 and NUGET-065).</summary>
public sealed class HostilePackagesTests
{
    /// <summary>Covers NUGET-052: a name or a version is no path, neither on this computer nor at the source.</summary>
    [Theory]
    [InlineData("../outside/river", "1.0.0")]
    [InlineData("..\\outside\\river", "1.0.0")]
    [InlineData("..%2Foutside%2Friver", "1.0.0")]
    [InlineData("absolute", "1.0.0")]
    [InlineData("river", "../../../outside/river/1.0.0")]
    [InlineData("river", "1.0.0/../../../outside/river/1.0.0")]
    [InlineData("..", "..")]
    public async Task Read_WhenANameHoldsAPath_ShouldStayWithinThePackages(string name, string version)
    {
        // Arrange: beside the folder with the packages lies one that such a path would reach.
        using PackageServer server = new();
        using PackagePlaces places = new(server);
        places.Unpack(new MadePackage("River"));
        string outside = Path.Combine(Path.GetDirectoryName(places.UnpackedFolder)!, "outside");
        string river = MadePackage.WithFiles("River", "1.0.0", "outside-secret", "outside-secret").UnpackTo(outside);
        places.Secrets.Add("outside-secret");
        name = name == "absolute" ? Path.GetDirectoryName(river)! : name;
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        List<PackageAnswer> answers = [];
        foreach (string? source in new[] { null, PackagePlaces.SourceName })
        {
            answers.Add(await program.AskAsync(PackageRequest.Text(name, version, source: source)));
            answers.Add(await program.AskAsync(PackageRequest.Text(name, version, "license", source)));
            answers.Add(await program.AskAsync(PackageRequest.Icon(name, version, source)));
            answers.Add(await program.AskAsync(PackageRequest.Describe(name, version, source)));
        }

        // Assert
        Assert.All(answers, answer => Assert.Contains(answer.Kind, new[] { "missing", "notFound", "failed" }));
        Assert.All(server.Requests, request => Assert.StartsWith($"/{server.Key}/", request.Target, StringComparison.Ordinal));
        Assert.DoesNotContain(server.Requests, request => request.Path.Split('/').Contains(".."));
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-052: the files that a package names lie in it, not beside it.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task Read_WhenAPackageNamesAFileOutside_ShouldNotGiveIt(bool isAbsolute)
    {
        // Arrange
        using PackagePlaces places = new();
        string secret = places.WriteSecretFile("file-secret");
        string path = isAbsolute ? secret : "../../../secret.txt";
        places.Unpack(new MadePackage("River") { Metadata = $"""<license type="file">{path}</license><readme>{path}</readme><icon>{path}</icon>""" });
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer readme = await program.AskAsync(PackageRequest.Text("River", "1.0.0", source: null));
        PackageAnswer license = await program.AskAsync(PackageRequest.Text("River", "1.0.0", "license", source: null));
        PackageAnswer icon = await program.AskAsync(PackageRequest.Icon("River", "1.0.0", source: null));

        // Assert
        Assert.All([readme, license, icon], answer => Assert.NotEqual("read", answer.Kind));
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-061 and NUGET-062: a package's description refers to a file and to a server, or grows without end when it is read.</summary>
    [Fact]
    public async Task Describe_WhenTheDescriptionRefersElsewhere_ShouldNeitherReadNorAskIt()
    {
        // Arrange
        using PackageServer elsewhere = new();
        using PackagePlaces places = new();
        string secret = new Uri(places.WriteSecretFile("file-secret")).AbsoluteUri;
        string growing = string.Concat(Enumerable.Range(1, 30).Select(number => $"<!ENTITY g{number} \"&g{number - 1};&g{number - 1};&g{number - 1};&g{number - 1};\">"));
        places.Unpack(
            Declaring("Filed", $"""<!ENTITY x SYSTEM "{secret}">""", "&x;"),
            Declaring("Served", $"""<!ENTITY x SYSTEM "{elsewhere.PlaceOf("x")}"><!ENTITY % y SYSTEM "{elsewhere.PlaceOf("y")}"> %y;""", "&x;"),
            Declaring("Growing", $"""<!ENTITY g0 "river">{growing}""", "&g30;"));
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        foreach (string name in new[] { "Filed", "Served", "Growing" })
        {
            await program.AskAsync(PackageRequest.Describe(name, "1.0.0", source: null));
            await program.AskAsync(PackageRequest.Text(name, "1.0.0", source: null));
        }
        PackageAnswer next = await program.AskAsync(PackageRequest.Sources());

        // Assert
        next.AssertKind("listed");
        Assert.Empty(elsewhere.Requests);
        await program.EndAsync();

        static MadePackage Declaring(string name, string entities, string description) => new(name)
        {
            Nuspec = $"""<?xml version="1.0"?><!DOCTYPE package [{entities}]><package><metadata><id>{name}</id><version>1.0.0</version><authors>Ann</authors><description>{description}</description></metadata></package>""",
        };
    }

    /// <summary>Covers NUGET-063: a package whose own description cannot be read is there, but cannot be described.</summary>
    [Theory]
    [InlineData("")]
    [InlineData("<package><metadata><id>River</id>")]
    [InlineData("no description")]
    public async Task Describe_WhenTheDescriptionIsBroken_ShouldFailAndGoOn(string nuspec)
    {
        // Arrange
        using PackagePlaces places = new();
        places.Unpack(new MadePackage("River") { Nuspec = nuspec }, new MadePackage("Pond"));
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer broken = await program.AskAsync(PackageRequest.Describe("River", "1.0.0", source: null));
        PackageAnswer next = await program.AskAsync(PackageRequest.Describe("Pond", "1.0.0", source: null));

        // Assert
        Assert.Equal("failed", broken.Failure);
        next.AssertKind("described");
        await program.EndAsync();
    }

    /// <summary>
    /// Covers NUGET-045 and NUGET-065: a small archive of which each file unpacks to more than a text of .NET can hold, so whoever reads one as a whole fails. The README is
    /// cut, and the picture is too large.
    /// </summary>
    [Fact]
    public async Task Read_WhenAnArchiveUnpacksToVeryMuch_ShouldReadOnlyAsMuchAsIsAllowed()
    {
        // Arrange
        MadePackage river = MadePackage.WithFiles("River", "1.2.0");
        using PackageServer server = new();
        using PackagePlaces places = new(server);
        string feed = places.Solution.PathOf("feed");
        (river with { Archive = GrowingArchive(river) }).WriteTo(feed);
        places.Configure([(PackagePlaces.SourceName, feed)]);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer readme = await program.AskAsync(PackageRequest.Text("River", "1.2.0"));
        PackageAnswer icon = await program.AskAsync(PackageRequest.Icon("River", "1.2.0"));

        // Assert
        readme.AssertKind("read");
        Assert.True(readme.Outcome["isCut"]!.GetValue<bool>());
        Assert.True(readme.Outcome["text"]!.GetValue<string>() == new string('a', 262_143) + "…", "the text is another one");
        icon.AssertIs("""{ "kind": "missing" }""");
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-045: an archive that is none is a failure or counts as nothing, and the next request works.</summary>
    [Fact]
    public async Task Read_WhenTheArchiveIsNone_ShouldNotGiveAnythingAndGoOn()
    {
        // Arrange
        MadePackage broken = MadePackage.WithFiles("River", "1.2.0") with { Archive = "PK\u0003\u0004 and no more"u8.ToArray() };
        using PackageServer server = new();
        using PackagePlaces places = new(server);
        string feed = places.Solution.PathOf("feed");
        broken.WriteTo(feed);
        places.Configure([(PackagePlaces.SourceName, feed)]);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer[] answers =
        [
            await program.AskAsync(PackageRequest.Text("River", "1.2.0")),
            await program.AskAsync(PackageRequest.Icon("River", "1.2.0")),
            await program.AskAsync(PackageRequest.Describe("River", "1.2.0")),
        ];
        PackageAnswer next = await program.AskAsync(PackageRequest.Sources());

        // Assert
        Assert.All(answers, answer => Assert.Contains(answer.Kind, new[] { "missing", "notFound", "failed" }));
        next.AssertKind("listed");
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-063: characters that turn the direction of a line, end it or control a terminal stay in one message and take nothing from the others.</summary>
    [Fact]
    public async Task Search_WhenTextsHoldControlCharacters_ShouldStillTellAllRows()
    {
        // Arrange
        const string Unusual = "\u202Egnp.exe\u2066 one\ntwo\r\nthree\u2028four\u0000five\u001B]0;title\u0007";
        using PackageServer server = new(new MadePackage("River") { Description = Unusual, Authors = Unusual }, new MadePackage("Riverbed"));
        using PackagePlaces places = new(server);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Search("river"));

        // Assert
        JsonObject[] packages = answer.List("found", "packages");
        Assert.Equal(["River", "Riverbed"], packages.Select(package => package["name"]!.GetValue<string>()));
        Assert.Contains("gnp.exe", packages[0]["description"]!.GetValue<string>(), StringComparison.Ordinal);
    }

    /// <summary>Covers NUGET-050: a package on this computer whose description is broken or refers elsewhere is still installed.</summary>
    [Fact]
    public async Task List_WhenTheDescriptionOfAnInstalledPackageIsBroken_ShouldListItWithoutOne()
    {
        // Arrange: what a restore wrote, in the parts that say which packages there are.
        using PackagePlaces places = new();
        string secret = new Uri(places.WriteSecretFile("file-secret")).AbsoluteUri;
        places.Unpack(
            new MadePackage("Broken") { Nuspec = "<package><metadata>" },
            new MadePackage("Filed") { Nuspec = $"""<!DOCTYPE package [<!ENTITY x SYSTEM "{secret}">]><package><metadata><id>Filed</id><version>1.0.0</version><description>&x;</description></metadata></package>""" },
            new MadePackage("River"));
        string project = places.Solution.PathOf("Shop/Shop.csproj");
        string[] names = ["Broken", "Filed", "River"];
        string framework = """{ "framework": "net11.0", "targetAlias": "net11.0", "projectReferences": {} }""";
        string dependencies = string.Join(", ", names.Select(name => $$""" "{{name}}": { "target": "Package", "version": "[1.0.0, )" }"""));
        places.Solution.WriteFile("Shop/obj/project.assets.json", $$"""
            {
              "version": 4,
              "targets": { "net11.0": { {{string.Join(", ", names.Select(name => $$""" "{{name}}/1.0.0": { "type": "package" }"""))}} } },
              "libraries": { {{string.Join(", ", names.Select(name => $$""" "{{name}}/1.0.0": { "sha512": "", "type": "package", "path": "{{name.ToLowerInvariant()}}/1.0.0", "files": [] }"""))}} },
              "projectFileDependencyGroups": { "net11.0": [ {{string.Join(", ", names.Select(name => $"\"{name} >= 1.0.0\""))}} ] },
              "packageFolders": { {{JsonSerializer.Serialize(places.UnpackedFolder)}}: {} },
              "project": {
                "version": "1.0.0",
                "restore": {
                  "projectUniqueName": {{JsonSerializer.Serialize(project)}}, "projectName": "Shop", "projectPath": {{JsonSerializer.Serialize(project)}}, "projectStyle": "PackageReference",
                  "packagesPath": {{JsonSerializer.Serialize(places.UnpackedFolder)}}, "originalTargetFrameworks": ["net11.0"], "frameworks": { "net11.0": {{framework}} }
                },
                "frameworks": { "net11.0": { "framework": "net11.0", "targetAlias": "net11.0", "dependencies": { {{dependencies}} } } }
              }
            }
            """);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Installed(project, places.Solution.PathOf("Shop/obj")));

        // Assert
        JsonObject[] packages = answer.List("listed", "packages");
        Assert.Equal(names, packages.Select(package => package["name"]!.GetValue<string>()));
        Assert.Equal([null, null, "Still water."], packages.Select(package => package["description"]?.GetValue<string>()));
    }

    // The same files as in `package`, but the README and the picture begin right and then go on for more than a gigabyte.
    private static byte[] GrowingArchive(MadePackage package)
    {
        const long Length = (1L << 30) + (1L << 20);
        byte[] block = Encoding.ASCII.GetBytes(new string('a', 1 << 20));
        using MemoryStream stream = new();
        using (ZipArchive archive = new(stream, ZipArchiveMode.Create))
        {
            using (Stream nuspec = archive.CreateEntry("River.nuspec").Open())
            {
                nuspec.Write(Encoding.UTF8.GetBytes(package.NuspecText));
            }
            foreach ((string path, byte[] start) in new[] { ("docs/README.md", Array.Empty<byte>()), ("images/icon.png", MadePackage.Png) })
            {
                using Stream entry = archive.CreateEntry(path, CompressionLevel.Fastest).Open();
                entry.Write(start);
                for (long written = 0; written < Length; written += block.Length)
                {
                    entry.Write(block);
                }
            }
        }
        return stream.ToArray();
    }
}
