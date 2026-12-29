using System.Text;
using System.Text.Json;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests for the texts and the picture of a package (<c>readPackageTextRequest</c>, <c>readPackageIconRequest</c>) (NUGET-052, NUGET-063 and NUGET-065).</summary>
public sealed class PackageTextAndIconTests
{
    /// <summary>Where a package can lie.</summary>
    public enum Place
    {
        /// <summary>Unpacked on this computer.</summary>
        Here,

        /// <summary>On a server.</summary>
        Server,

        /// <summary>In a folder with packages.</summary>
        Folder,
    }

    /// <summary>Covers NUGET-052 and NUGET-063; for a package on this computer no source is asked although the request names one.</summary>
    [Theory]
    [InlineData(Place.Here)]
    [InlineData(Place.Server)]
    [InlineData(Place.Folder)]
    public async Task Read_WhenThePackageHasTextsAndAPicture_ShouldGiveThem(Place place)
    {
        // Arrange
        MadePackage river = MadePackage.WithFiles("River", "1.2.0", "# River\n\nFlows.", "Do what you like.");
        using PackageServer server = new(place == Place.Server ? [river] : []);
        using PackagePlaces places = PlacesWith(river, place, server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer readme = await program.AskAsync(PackageRequest.Text("River", "1.2.0"));
        PackageAnswer license = await program.AskAsync(PackageRequest.Text("River", "1.2.0", "license"));
        PackageAnswer icon = await program.AskAsync(PackageRequest.Icon("River", "1.2.0"));

        // Assert
        readme.AssertIs("""{ "kind": "read", "text": "# River\n\nFlows.", "isCut": false }""");
        license.AssertIs("""{ "kind": "read", "text": "Do what you like.", "isCut": false }""");
        icon.AssertIs($$"""{ "kind": "read", "format": "png", "content": "{{Convert.ToBase64String(MadePackage.Png)}}" }""");
        Assert.Equal(place == Place.Server, server.Requests.Count > 0);
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-063: a package without them, one that nobody has, and one that only a source has that the request does not name.</summary>
    [Theory]
    [InlineData("Plain", "1.0.0", PackagePlaces.SourceName)]
    [InlineData("Nowhere", "1.0.0", PackagePlaces.SourceName)]
    [InlineData("River", "1.2.0", null)]
    public async Task Read_WhenThereIsNothing_ShouldSayMissing(string name, string version, string? source)
    {
        // Arrange
        using PackageServer server = new(MadePackage.WithFiles("River", "1.2.0"), new MadePackage("Plain") { Metadata = """<license type="expression">MIT</license>""" });
        using PackagePlaces places = new(server);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        PackageAnswer[] answers =
        [
            await program.AskAsync(PackageRequest.Text(name, version, source: source)),
            await program.AskAsync(PackageRequest.Text(name, version, "license", source)),
            await program.AskAsync(PackageRequest.Icon(name, version, source)),
        ];

        // Assert
        Assert.All(answers, answer => answer.AssertIs("""{ "kind": "missing" }"""));
        Assert.True(source is not null || server.Requests.Count == 0, "a source was asked that the request does not name");
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-065: the limit counts characters; a text that was cut says so and ends with an ellipsis within the limit.</summary>
    [Theory]
    [InlineData(262_144, false)]
    [InlineData(262_145, true)]
    public async Task ReadText_WhenItIsLong_ShouldCutItAtTheLimit(int length, bool isCut)
    {
        // Arrange
        string text = Clefs(length);
        using PackagePlaces places = new();
        places.Unpack(MadePackage.WithFiles("River", "1.2.0", text));

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Text("River", "1.2.0", source: null));

        // Assert
        answer.AssertKind("read");
        Assert.Equal(isCut, answer.Outcome["isCut"]!.GetValue<bool>());
        Assert.True(answer.Outcome["text"]!.GetValue<string>() == (isCut ? Clefs(262_143) + "…" : text), "the text is another one");
    }

    /// <summary>Covers NUGET-063: the text is as the author wrote it, whatever it holds, and stays one message.</summary>
    [Fact]
    public async Task ReadText_WhenItHoldsUnusualCharacters_ShouldGiveThemAsTheyAre()
    {
        // Arrange
        string text = "one\r\ntwo\u2028three\u0085 \u202Etxt.exe\u2066 \u0007\u001B[31m <script>alert(1)</script> \"quoted\" \\ 𝄞";
        using PackagePlaces places = new();
        places.Unpack(MadePackage.WithFiles("River", "1.2.0", text));

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Text("River", "1.2.0", source: null));

        // Assert
        answer.AssertIs($$"""{ "kind": "read", "text": {{JsonSerializer.Serialize(text)}}, "isCut": false }""");
    }

    /// <summary>Covers NUGET-063: what is no text counts as missing.</summary>
    [Fact]
    public async Task ReadText_WhenTheFileIsNoText_ShouldSayMissing()
    {
        // Arrange
        MadePackage river = MadePackage.WithFiles("River", "1.2.0");
        using PackagePlaces places = new();
        places.Unpack(river with { Files = [("docs/README.md", [0x00, 0xC3, 0x28, 0xFF, 0x80, 0x00, 0xE2, 0x28]), .. river.Files.Skip(1)] });

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Text("River", "1.2.0", source: null));

        // Assert
        answer.AssertIs("""{ "kind": "missing" }""");
    }

    /// <summary>Covers NUGET-052 and NUGET-065: the contents decide, whatever the name says, and a picture that is too large counts as none.</summary>
    [Theory]
    [InlineData("png", null, "png")]
    [InlineData("jpeg", null, "jpeg")]
    [InlineData("png", 1_048_576, "png")]
    [InlineData("png", 1_048_577, null)]
    [InlineData("gif", null, null)]
    [InlineData("svg", null, null)]
    [InlineData("empty", null, null)]
    public async Task ReadIcon_WhenThereIsAFile_ShouldGiveOnlyAPictureWithinTheLimit(string contents, int? size, string? format)
    {
        // Arrange: the name always says that it is a PNG file.
        byte[] file = contents switch
        {
            "png" => MadePackage.Png,
            "jpeg" => MadePackage.Jpeg,
            "gif" => [.. "GIF89a"u8, 1, 0, 1, 0, 0, 0, 0, 0x3B],
            "svg" => Encoding.UTF8.GetBytes("""<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"""),
            _ => [],
        };
        Array.Resize(ref file, size ?? file.Length);
        using PackagePlaces places = new();
        places.Unpack(MadePackage.WithFiles("River", "1.2.0", icon: file));

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Icon("River", "1.2.0", source: null));

        // Assert
        answer.AssertKind(format is null ? "missing" : "read");
        Assert.Equal(format, answer.Outcome["format"]?.GetValue<string>());
        Assert.True(format is null || answer.Outcome["content"]!.GetValue<string>() == Convert.ToBase64String(file), "the picture is another one");
    }

    private static string Clefs(int count) => string.Concat(Enumerable.Repeat("𝄞", count));

    private static PackagePlaces PlacesWith(MadePackage package, Place place, PackageServer server)
    {
        PackagePlaces places = new(server);
        if (place == Place.Here)
        {
            places.Unpack(package);
        }
        else if (place == Place.Folder)
        {
            string feed = places.Solution.PathOf("feed");
            package.WriteTo(feed);
            places.Configure([(PackagePlaces.SourceName, feed)]);
        }
        return places;
    }
}
