using System.Text;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for which files <see cref="HostSession"/> tells for a rename, and which text of each it means: open documents, files on disk, files
/// that changed there, and files of several projects (RENAME-002, RENAME-027, RENAME-029, RENAME-030 and RENAME-031).
/// </summary>
public sealed class HostSessionRenamedFilesTests(RenameSolution solution) : IClassFixture<RenameSolution>, IAsyncLifetime
{
    private static readonly MarkedRename Use = MarkedRename.Parse("using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    private «Bas$ket» basket = new «Basket»();\n}\n");

    // Imports Models, which has a Basket, but means the one in its own namespace or in none, when there is one.
    private static readonly MarkedRename UseOfNearer = MarkedRename.Parse("using Models;\n\nnamespace App;\n\ninternal sealed class Other\n{\n    private «Basket» basket = new «Basket»();\n}\n");

    private static readonly UTF8Encoding WithoutSignature = new(encoderShouldEmitUTF8Identifier: false);

    private string BasketPath => solution.PathOf("Models/Basket.cs");

    private string WindowsPath => solution.PathOf("App/Windows.cs");

    public ValueTask InitializeAsync() => new(solution.CloseAllAsync());

    public ValueTask DisposeAsync() => ValueTask.CompletedTask;

    /// <summary>
    /// Covers RENAME-027, RENAME-029 and RENAME-030: a class of another project that files use which are not open, one of them with a signature
    /// and line ends of two characters. Neither request writes a file.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenFilesAreNotOpen_ShouldTellThemWithTheHashOfTheirText()
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, Use.Text);
        IReadOnlyList<string> before = FolderContents.Describe(solution.Folder);

        // Act
        JsonNode found = await solution.AskForPlacesAsync(solution.UsePath, version, Use.Position);
        JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, Use.Position, "Zucchini");

        // Assert
        IReadOnlyDictionary<string, JsonNode> places = RenameSolution.FoundFilesOf(found);
        IReadOnlyDictionary<string, JsonNode> edits = RenameSolution.RenamedFilesOf(renamed);
        Assert.Equal(new[] { solution.UsePath, BasketPath, WindowsPath }.Order(StringComparer.Ordinal), places.Keys.Order(StringComparer.Ordinal));
        Assert.Equal(places.Keys.Order(StringComparer.Ordinal), edits.Keys.Order(StringComparer.Ordinal));
        foreach (IReadOnlyDictionary<string, JsonNode> files in new[] { places, edits })
        {
            RenameSolution.AssertIsOpen(files[solution.UsePath], version);
            RenameSolution.AssertIsClosed(files[BasketPath], RenameSolution.Basket.Text);
            RenameSolution.AssertIsClosed(files[WindowsPath], RenameSolution.Windows.Text);
        }
        RenameSolution.AssertRenames("open", Use, places[solution.UsePath], edits[solution.UsePath], Use.WithName("Zucchini"));
        RenameSolution.AssertRenames("closed", RenameSolution.Basket, places[BasketPath], edits[BasketPath], RenameSolution.Basket.WithName("Zucchini"));
        RenameSolution.AssertRenames("with a signature", RenameSolution.Windows, places[WindowsPath], edits[WindowsPath], RenameSolution.Windows.WithName("Zucchini"));
        Assert.Empty(RenameSolution.ConflictsOf(renamed));
        Assert.Equal(before, FolderContents.Describe(solution.Folder));
    }

    /// <summary>Covers RENAME-002, RENAME-027 and RENAME-030: symbols of two open documents, each told with its own version and the text the frontend has.</summary>
    [Theory]
    [InlineData("a partial type", "namespace App;\n\npartial class «Bas$ket» { }\n", "namespace App;\n\npartial class «Basket» { «Basket» next; }\n")]
    [InlineData("a namespace", "namespace App.«Sto$re»;\n\nclass Use { }\n", "using App.«Store»;\n\nnamespace App.«Store» { class Other { } }\n")]
    [InlineData("an override", "namespace App;\n\nclass Use { public virtual void «Dr$aw»() { } }\n", "namespace App;\n\nclass Other : Use { public override void «Draw»() => base.«Draw»(); }\n")]
    [InlineData("an implementation", "namespace App;\n\nclass Use : IShape { public void «Dr$aw»() { } }\n", "namespace App;\n\ninterface IShape { void «Draw»(); }\n")]
    public async Task RunAsync_WhenTwoDocumentsAreOpen_ShouldTellEachWithItsVersion(string testCase, string markedUse, string markedOther)
    {
        // Arrange
        MarkedRename use = MarkedRename.Parse(markedUse);
        MarkedRename other = MarkedRename.Parse(markedOther);
        ulong otherVersion = await solution.OpenAsync(solution.OtherPath, other.Text);
        ulong version = await solution.OpenAsync(solution.UsePath, use.Text);

        // Act
        JsonNode found = await solution.AskForPlacesAsync(solution.UsePath, version, use.Position);
        JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, use.Position, "Zucchini");

        // Assert
        IReadOnlyDictionary<string, JsonNode> places = RenameSolution.FoundFilesOf(found);
        IReadOnlyDictionary<string, JsonNode> edits = RenameSolution.RenamedFilesOf(renamed);
        Assert.True(places.Count == 2 && edits.Count == 2, $"{testCase}: {found.ToJsonString()}");
        RenameSolution.AssertIsOpen(places[solution.UsePath], version);
        RenameSolution.AssertIsOpen(edits[solution.UsePath], version);
        RenameSolution.AssertIsOpen(places[solution.OtherPath], otherVersion);
        RenameSolution.AssertIsOpen(edits[solution.OtherPath], otherVersion);
        RenameSolution.AssertRenames(testCase, use, places[solution.UsePath], edits[solution.UsePath], use.WithName("Zucchini"));
        RenameSolution.AssertRenames(testCase, other, places[solution.OtherPath], edits[solution.OtherPath], other.WithName("Zucchini"));
    }

    /// <summary>
    /// Covers RENAME-027: a class in no namespace, or in the namespace of a file, comes before the class of the same name that the file's
    /// <c>using</c> brings in. The file has places of the first class and none of the second.
    /// </summary>
    [Theory]
    [InlineData("in no namespace", "class «Bas$ket» { }\n")]
    [InlineData("in the namespace of the file", "namespace App;\n\nclass «Bas$ket» { }\n")]
    public async Task RunAsync_WhenANearerClassHasTheNameOfAnImportedOne_ShouldTellThePlacesOfTheClassThatIsMeant(string testCase, string markedNearer)
    {
        // Arrange
        MarkedRename nearer = MarkedRename.Parse(markedNearer);
        ulong version = await solution.OpenAsync(solution.UsePath, nearer.Text);
        await solution.OpenAsync(solution.OtherPath, UseOfNearer.Text);
        ulong importedVersion = await solution.OpenAsync(BasketPath, RenameSolution.Basket.Text);

        // Act
        JsonNode ofNearer = await solution.AskForPlacesAsync(solution.UsePath, version, nearer.Position);
        JsonNode ofImported = await solution.AskForPlacesAsync(BasketPath, importedVersion, RenameSolution.Basket.Places[0].Start);

        // Assert
        IReadOnlyDictionary<string, JsonNode> places = RenameSolution.FoundFilesOf(ofNearer);
        AssertFiles(testCase, [solution.UsePath, solution.OtherPath], places);
        Assert.Equal(nearer.Places, RenameSolution.PlacesOf(places[solution.UsePath]));
        Assert.Equal(UseOfNearer.Places, RenameSolution.PlacesOf(places[solution.OtherPath]));
        IReadOnlyDictionary<string, JsonNode> importedPlaces = RenameSolution.FoundFilesOf(ofImported);
        AssertFiles(testCase, [BasketPath, WindowsPath], importedPlaces);
        Assert.Equal(RenameSolution.Basket.Places, RenameSolution.PlacesOf(importedPlaces[BasketPath]));
        Assert.Equal(RenameSolution.Windows.Places, RenameSolution.PlacesOf(importedPlaces[WindowsPath]));
    }

    /// <summary>
    /// Covers RENAME-029: the edits of a class in no namespace, or in the namespace of a file, change that file too, though its <c>using</c>
    /// brings in a class of the same name. The edits of the class that is brought in leave the file alone. Neither is a conflict.
    /// </summary>
    [Theory]
    [InlineData("in no namespace", "class «Bas$ket» { }\n")]
    [InlineData("in the namespace of the file", "namespace App;\n\nclass «Bas$ket» { }\n")]
    public async Task RunAsync_WhenANearerClassHasTheNameOfAnImportedOne_ShouldTellTheEditsOfTheClassThatIsMeant(string testCase, string markedNearer)
    {
        // Arrange
        MarkedRename nearer = MarkedRename.Parse(markedNearer);
        ulong version = await solution.OpenAsync(solution.UsePath, nearer.Text);
        await solution.OpenAsync(solution.OtherPath, UseOfNearer.Text);
        ulong importedVersion = await solution.OpenAsync(BasketPath, RenameSolution.Basket.Text);

        // Act
        JsonNode ofNearer = await solution.AskForEditsAsync(solution.UsePath, version, nearer.Position, "Zucchini");
        JsonNode ofImported = await solution.AskForEditsAsync(BasketPath, importedVersion, RenameSolution.Basket.Places[0].Start, "Zucchini");

        // Assert
        IReadOnlyDictionary<string, JsonNode> edits = RenameSolution.RenamedFilesOf(ofNearer);
        AssertFiles(testCase, [solution.UsePath, solution.OtherPath], edits);
        Assert.Equal(nearer.WithName("Zucchini"), OfferedActions.Apply(nearer.Text, edits[solution.UsePath]["edits"]!));
        Assert.Equal(UseOfNearer.WithName("Zucchini"), OfferedActions.Apply(UseOfNearer.Text, edits[solution.OtherPath]["edits"]!));
        Assert.Empty(RenameSolution.ConflictsOf(ofNearer));
        IReadOnlyDictionary<string, JsonNode> importedEdits = RenameSolution.RenamedFilesOf(ofImported);
        AssertFiles(testCase, [BasketPath, WindowsPath], importedEdits);
        Assert.Equal(RenameSolution.Basket.WithName("Zucchini"), OfferedActions.Apply(RenameSolution.Basket.Text, importedEdits[BasketPath]["edits"]!));
        Assert.Equal(RenameSolution.Windows.WithName("Zucchini"), OfferedActions.Apply(RenameSolution.Windows.Text, importedEdits[WindowsPath]["edits"]!));
        Assert.Empty(RenameSolution.ConflictsOf(ofImported));
    }

    /// <summary>Covers RENAME-030: a document that was closed without saving counts with its file again, and not with the text that was thrown away.</summary>
    [Fact]
    public async Task RunAsync_WhenADocumentWasClosedWithoutSaving_ShouldTellTheTextOnDisk()
    {
        // Arrange
        MarkedRename edited = MarkedRename.Parse("// thrown away\nnamespace Models;\n\npublic class «Basket» { «Basket» more; }\n");
        ulong editedVersion = await solution.OpenAsync(BasketPath, edited.Text);
        ulong version = await solution.OpenAsync(solution.UsePath, Use.Text);

        // Act
        JsonNode open = await solution.AskForPlacesAsync(solution.UsePath, version, Use.Position);
        await solution.CloseAsync(BasketPath);
        JsonNode closed = await solution.AskForPlacesAsync(solution.UsePath, version, Use.Position);
        JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, Use.Position, "Zucchini");

        // Assert
        JsonNode openFile = RenameSolution.FoundFilesOf(open)[BasketPath];
        RenameSolution.AssertIsOpen(openFile, editedVersion);
        Assert.Equal(edited.Places, RenameSolution.PlacesOf(openFile));
        JsonNode closedFile = RenameSolution.FoundFilesOf(closed)[BasketPath];
        JsonNode edits = RenameSolution.RenamedFilesOf(renamed)[BasketPath];
        RenameSolution.AssertIsClosed(closedFile, RenameSolution.Basket.Text);
        RenameSolution.AssertIsClosed(edits, RenameSolution.Basket.Text);
        RenameSolution.AssertRenames("closed", RenameSolution.Basket, closedFile, edits, RenameSolution.Basket.WithName("Zucchini"));
    }

    /// <summary>
    /// Covers RENAME-030: a request right behind the message that a file changed on disk is answered for its new text, whatever encoding the
    /// file has. The hash is that of the text in UTF-8 without a signature.
    /// </summary>
    [Theory]
    [InlineData("UTF-8")]
    [InlineData("UTF-8 with a signature")]
    [InlineData("UTF-16")]
    public async Task RunAsync_WhenAFileChangedOnDisk_ShouldTellItsNewText(string encodingName)
    {
        // Arrange
        MarkedRename changed = MarkedRename.Parse(
            $"// {encodingName}: é𝄞\r\nusing Models;\n\nnamespace App;\n\ninternal static class Windows\r\n{{\n    public static «Basket» Held;\n}}");
        Encoding encoding = encodingName switch { "UTF-16" => Encoding.Unicode, "UTF-8" => WithoutSignature, _ => Encoding.UTF8 };
        ulong version = await solution.OpenAsync(solution.UsePath, Use.Text);

        try
        {
            // Act
            await solution.WriteAsync(WindowsPath, changed.Text, encoding);
            JsonNode found = await solution.AskForPlacesAsync(solution.UsePath, version, Use.Position);
            JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, Use.Position, "Zucchini");

            // Assert
            JsonNode places = RenameSolution.FoundFilesOf(found)[WindowsPath];
            JsonNode edits = RenameSolution.RenamedFilesOf(renamed)[WindowsPath];
            RenameSolution.AssertIsClosed(places, changed.Text);
            RenameSolution.AssertIsClosed(edits, changed.Text);
            RenameSolution.AssertRenames(encodingName, changed, places, edits, changed.WithName("Zucchini"));
        }
        finally
        {
            await solution.WriteAsync(WindowsPath, RenameSolution.Windows.Text, Encoding.UTF8);
        }
    }

    /// <summary>Covers RENAME-031: a file that two projects compile is told once, and what uses its class in either project is told too.</summary>
    [Fact]
    public async Task RunAsync_WhenAFileIsInTwoProjects_ShouldTellItOnce()
    {
        // Arrange
        MarkedRename shared = RenameSolution.Shared;
        string sharedPath = solution.PathOf("First/Shared.cs");
        string[] usePaths = [solution.PathOf("First/Use.cs"), solution.PathOf("Second/Use.cs")];
        ulong version = await solution.OpenAsync(sharedPath, shared.Text);

        // Act
        JsonNode found = await solution.AskForPlacesAsync(sharedPath, version, shared.Position);
        JsonNode renamed = await solution.AskForEditsAsync(sharedPath, version, shared.Position, "Zucchini");

        // Assert
        IReadOnlyDictionary<string, JsonNode> places = RenameSolution.FoundFilesOf(found);
        IReadOnlyDictionary<string, JsonNode> edits = RenameSolution.RenamedFilesOf(renamed);
        Assert.Equal(usePaths.Append(sharedPath).Order(StringComparer.Ordinal), places.Keys.Order(StringComparer.Ordinal));
        Assert.Equal(places.Keys.Order(StringComparer.Ordinal), edits.Keys.Order(StringComparer.Ordinal));
        RenameSolution.AssertRenames("shared", shared, places[sharedPath], edits[sharedPath], shared.WithName("Zucchini"));
        MarkedRename use = RenameSolution.UseOfShared;
        Assert.All(usePaths, path => RenameSolution.AssertRenames(path, use, places[path], edits[path], use.WithName("Zucchini")));
        Assert.Empty(RenameSolution.ConflictsOf(renamed));
    }

    /// <summary>
    /// Covers RENAME-027, RENAME-029 and RENAME-031: a file of two projects uses a class that each of them declares for itself. Renaming one of the two would change
    /// the file for the other project too, so both requests are refused with the reason.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenAFileMeansDifferentThingsInTwoProjects_ShouldAnswerFailed()
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse("internal class Bas$ket;\n");
        string path = solution.PathOf("First/Basket.cs");
        ulong version = await solution.OpenAsync(path, code.Text);

        // Act
        JsonNode places = await solution.AskForPlacesAsync(path, version, code.Position);
        JsonNode edits = await solution.AskForEditsAsync(path, version, code.Position, "Zucchini");

        // Assert
        const string Expected = """{"kind":"failed","message":"This file means different things in two projects."}""";
        Assert.Equal(Expected, places.ToJsonString());
        Assert.Equal(Expected, edits.ToJsonString());
    }

    /// <summary>Covers RENAME-031: a method whose body a source generator writes is told only in the file that a person wrote.</summary>
    [Fact]
    public async Task RunAsync_WhenAGeneratedFileHasTheName_ShouldNotTellIt()
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse(
            "using System.Text.RegularExpressions;\n\nnamespace App;\n\ninternal static partial class Use\n{\n    [GeneratedRegex(\"a+\")]\n    private static partial Regex «Let$ters»();\n\n"
            + "    public static bool Has(string text) => «Letters»().IsMatch(text);\n}\n");
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode found = await solution.AskForPlacesAsync(solution.UsePath, version, code.Position);
        JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, "Zucchini");

        // Assert
        (string path, JsonNode places) = Assert.Single(RenameSolution.FoundFilesOf(found));
        (string editedPath, JsonNode edits) = Assert.Single(RenameSolution.RenamedFilesOf(renamed));
        Assert.Equal(solution.UsePath, path);
        Assert.Equal(solution.UsePath, editedPath);
        RenameSolution.AssertRenames("generated", code, places, edits, code.WithName("Zucchini"));
        Assert.Empty(RenameSolution.ConflictsOf(renamed));
    }

    // Checks that an outcome tells just these files.
    private static void AssertFiles(string testCase, string[] expected, IReadOnlyDictionary<string, JsonNode> files) => Assert.True(
        expected.Order(StringComparer.Ordinal).SequenceEqual(files.Keys.Order(StringComparer.Ordinal)),
        $"{testCase}: the files are {string.Join(", ", files.Keys)}");
}
