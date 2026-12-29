using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for which quick actions <see cref="HostSession"/> offers at a place of a project's document and for the text after each change
/// (QUICKACT-007, QUICKACT-008, QUICKACT-014, QUICKACT-016, QUICKACT-021 and QUICKACT-027). In the code of a test, <c>$</c> stands for the caret.
/// </summary>
public sealed class HostSessionOfferedQuickActionsTests(QuickActionsSolution solution) : IClassFixture<QuickActionsSolution>
{
    private const string MissingList =
        "using System;\nusing System.Text;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    private readonly $List<string> names = new();\n    private readonly string kind = Encoding.UTF8 + Environment.NewLine;\n}\n";

    private const string UnusedVariable = "namespace App;\n\ninternal sealed class Use\n{\n    private void Run()\n    {\n        int $late = 1;\n        Run();\n    }\n}\n";

    /// <summary>Covers QUICKACT-014: the rows for a type whose <c>using</c> directive is missing, all in one group.</summary>
    [Fact]
    public async Task RunAsync_WhenAUsingIsMissing_ShouldOfferTheDirectiveTheFullNameAndANewType()
    {
        // Act
        OfferedActions offered = await OfferedActions.AtAsync(solution, MissingList);

        // Assert
        JsonNode[] fixes = [.. offered.Actions.Take(3)];
        Assert.Equal(["using System.Collections.Generic;", "System.Collections.Generic.List", "Generate type 'List'"], fixes.Select(OfferedActions.TitleOf));
        Assert.All(fixes, fix => Assert.Equal("error", OfferedActions.KindOf(fix)));
        Assert.All(fixes, fix => Assert.Equal("CS0246", fix["diagnostic"]!["id"]!.GetValue<string>()));
        Assert.Single(fixes.Select(fix => fix["group"]!.GetValue<uint>()).Distinct());
        Assert.All(offered.Actions.Skip(3), other => Assert.NotEqual(fixes[0]["group"]!.GetValue<uint>(), other["group"]!.GetValue<uint>()));
    }

    /// <summary>Covers QUICKACT-014 and QUICKACT-016: what the first action of each case makes of the text.</summary>
    [Theory]
    [InlineData(
        "a missing using, in its alphabetical place",
        MissingList,
        "using System.Collections.Generic;",
        "using System;\nusing System.Collections.Generic;\nusing System.Text;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    private readonly List<string> names = new();\n    private readonly string kind = Encoding.UTF8 + Environment.NewLine;\n}\n")]
    [InlineData(
        "the full name",
        MissingList,
        "System.Collections.Generic.List",
        "using System;\nusing System.Text;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    private readonly System.Collections.Generic.List<string> names = new();\n    private readonly string kind = Encoding.UTF8 + Environment.NewLine;\n}\n")]
    [InlineData(
        "a variable that is never read",
        UnusedVariable,
        "Remove unused variable",
        "namespace App;\n\ninternal sealed class Use\n{\n    private void Run()\n    {\n        Run();\n    }\n}\n")]
    [InlineData(
        "usings that are not needed, all of the file",
        "using System;\nusing $System.Text;\nusing Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    private readonly Shelf shelf = new();\n}\n",
        "Remove unnecessary usings",
        "using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    private readonly Shelf shelf = new();\n}\n")]
    [InlineData(
        "an interface that is not implemented",
        "namespace App;\n\ninternal interface IShape\n{\n    int Sides { get; }\n    void Draw();\n}\n\ninternal sealed class Use : $IShape\n{\n}\n",
        "Implement interface",
        "namespace App;\n\ninternal interface IShape\n{\n    int Sides { get; }\n    void Draw();\n}\n\ninternal sealed class Use : IShape\n{\n    public int Sides => throw new System.NotImplementedException();\n\n    public void Draw()\n    {\n        throw new System.NotImplementedException();\n    }\n}\n")]
    [InlineData(
        "a refactoring of a declaration",
        "namespace App;\n\ninternal sealed class Use\n{\n    public int Run()\n    {\n        $int total = 3;\n        return total * 2;\n    }\n}\n",
        "Use implicit type",
        "namespace App;\n\ninternal sealed class Use\n{\n    public int Run()\n    {\n        var total = 3;\n        return total * 2;\n    }\n}\n")]
    [InlineData(
        "a refactoring with variants",
        "namespace App;\n\ninternal sealed class Use\n{\n    public int Run()\n    {\n        return $1000;\n    }\n}\n",
        "Convert number/Convert to hex",
        "namespace App;\n\ninternal sealed class Use\n{\n    public int Run()\n    {\n        return 0x3E8;\n    }\n}\n")]
    public async Task RunAsync_WhenAnActionIsChosen_ShouldTellTheChangesThatMakeTheText(string testCase, string code, string title, string expected)
    {
        // Arrange
        OfferedActions offered = await OfferedActions.AtAsync(solution, code);

        // Act
        IReadOnlyDictionary<string, string> texts = await offered.ApplyAsync(title);

        // Assert
        KeyValuePair<string, string> changed = Assert.Single(texts);
        Assert.Equal(solution.UsePath, changed.Key);
        Assert.True(changed.Value == expected, $"{testCase}: {changed.Value}");
    }

    /// <summary>Covers QUICKACT-014: the fixes are of the kind of what they fix, and the first of the list for an error or a warning.</summary>
    [Theory]
    [InlineData("a warning", UnusedVariable, "Remove unused variable", "warning", "CS0219")]
    [InlineData("an interface", "namespace App;\n\ninternal sealed class Use : $System.IDisposable\n{\n}\n", "Implement interface", "error", "CS0535")]
    [InlineData("a using", "using $System.Text;\n\nnamespace App;\n\ninternal sealed class Use;\n", "Remove unnecessary usings", "suggestion", "CS8019")]
    public async Task RunAsync_WhenAFixIsOffered_ShouldTellWhatItFixes(string testCase, string code, string title, string kind, string id)
    {
        // Act
        OfferedActions offered = await OfferedActions.AtAsync(solution, code);

        // Assert
        JsonNode first = offered.Actions[0];
        Assert.True(OfferedActions.TitleOf(first) == title, $"{testCase}: {OfferedActions.TitleOf(first)}");
        Assert.Equal(kind, OfferedActions.KindOf(first));
        Assert.Equal(id, first["diagnostic"]!["id"]!.GetValue<string>());
        Assert.False(string.IsNullOrWhiteSpace(first["diagnostic"]!["message"]!.GetValue<string>()));
        Assert.Empty(first["fixAllScopes"]!.AsArray());
    }

    /// <summary>
    /// Covers QUICKACT-014, RENAME-030 and QUICKACT-012: a method that is made in another file. That file is told with its hash while it is closed, and with its
    /// version once it is open, and no file is written.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenAMethodIsMadeInAnotherFile_ShouldTellTheChangesOfThatFileAndWriteNothing()
    {
        // Arrange
        const string Code = "namespace App;\n\ninternal sealed class Use\n{\n    private void Run(Other basket, int limit)\n    {\n        basket.$Empty(limit, \"now\");\n    }\n}\n";
        await solution.OpenAsync(solution.OtherPath, "");
        await solution.CloseAsync(solution.OtherPath);
        string folder = Path.GetDirectoryName(solution.UsePath)!;
        IReadOnlyList<string> before = FolderContents.Describe(folder);

        // Act
        OfferedActions offered = await OfferedActions.AtAsync(solution, Code);
        JsonNode closed = Assert.Single((await offered.ChangesOfAsync("Generate method 'Empty'"))["files"]!.AsArray())!;
        ulong version = await solution.OpenAsync(solution.OtherPath, "using System;\n\nnamespace App;\n\ninternal sealed class Other\n{\n    private readonly string kind = Environment.NewLine;\n}\n");
        OfferedActions offeredAgain = await OfferedActions.AtAsync(solution, Code);
        JsonNode open = Assert.Single((await offeredAgain.ChangesOfAsync("Generate method 'Empty'"))["files"]!.AsArray())!;
        await solution.CloseAsync(solution.OtherPath);

        // Assert
        Assert.Equal(solution.OtherPath, closed["path"]!.GetValue<string>());
        Assert.Null(closed["version"]);
        string closedText = File.ReadAllText(solution.OtherPath);
        Assert.Equal(Convert.ToHexStringLower(System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(closedText))), closed["textHash"]!.GetValue<string>());
        string made = OfferedActions.Apply(closedText, closed["edits"]!);
        Assert.StartsWith("using System;\n\nnamespace App;", made, StringComparison.Ordinal);
        Assert.Contains("    internal void Empty(int limit, string v)\n    {\n        throw new NotImplementedException();\n    }\n", made, StringComparison.Ordinal);
        Assert.Equal(solution.OtherPath, open["path"]!.GetValue<string>());
        Assert.Equal(version, open["version"]!.GetValue<ulong>());
        Assert.Null(open["textHash"]);
        Assert.Equal(before, FolderContents.Describe(folder));
    }

    /// <summary>Covers QUICKACT-021 and QUICKACT-027: a new type is offered in this file only, since making files and dialogs come later.</summary>
    [Fact]
    public async Task RunAsync_WhenATypeCanBeGenerated_ShouldLeaveOutTheNewFileAndTheDialog()
    {
        // Arrange
        OfferedActions offered = await OfferedActions.AtAsync(solution, MissingList);
        JsonNode generate = offered.Find("Generate type 'List'");

        // Act
        IReadOnlyDictionary<string, string> texts = await offered.ApplyAsync("Generate type 'List'/Generate class 'List'");

        // Assert
        Assert.Equal(["Generate class 'List'", "Generate nested class 'List'"], generate["children"]!.AsArray().Select(child => OfferedActions.TitleOf(child!)));
        Assert.Contains("\ninternal class List<T>\n{\n}", Assert.Single(texts).Value, StringComparison.Ordinal);
    }

    /// <summary>Covers QUICKACT-016 and QUICKACT-027: actions that need a dialog, rename a file, change a project or do something besides changing texts.</summary>
    [Theory]
    [InlineData("a type in a file of another name", "namespace App;\n\ninternal sealed class $Second\n{\n    private int count = 1;\n    public int Count => count;\n}\n", "Rename type to Use")]
    [InlineData("unsafe code", "namespace App;\n\ninternal sealed class Use\n{\n    private int count = 1;\n    unsafe void $Run() { count++; }\n}\n", null)]
    [InlineData("the arguments of a call", "namespace App;\n\ninternal sealed class Use\n{\n    private void Run(int first, int second)\n    {\n        Run($first, second);\n    }\n}\n", null)]
    public async Task RunAsync_WhenAnActionDoesMoreThanChangeTexts_ShouldLeaveItOut(string testCase, string code, string? kept)
    {
        // Act
        OfferedActions offered = await OfferedActions.AtAsync(solution, code);

        // Assert
        string[] titles = [.. QuickActionsSolution.AllActionsOf(offered.Outcome).Select(OfferedActions.TitleOf)];
        Assert.DoesNotContain(titles, title => title.EndsWith("...", StringComparison.Ordinal) && !title.EndsWith("(...)", StringComparison.Ordinal));
        Assert.DoesNotContain(titles, title => title.Contains("file", StringComparison.OrdinalIgnoreCase) || title.Contains("project", StringComparison.OrdinalIgnoreCase));
        Assert.True(kept is null || titles.Contains(kept), $"{testCase}: {string.Join(", ", titles)}");
        foreach (JsonNode action in QuickActionsSolution.AllActionsOf(offered.Outcome).Where(action => action["children"]!.AsArray().Count == 0))
        {
            JsonNode outcome = await offered.OutcomeOfAsync(action);
            Assert.True(QuickActionsSolution.KindOf(outcome) is "changes" or "nothing", $"{testCase}: {OfferedActions.TitleOf(action)}: {outcome.ToJsonString()}");
        }
    }

    /// <summary>Covers QUICKACT-007: fixes for errors and warnings, then refactorings, then fixes for suggestions.</summary>
    [Fact]
    public async Task RunAsync_WhenThereAreActionsOfEveryKind_ShouldListThemInTheOrderOfTheMenu()
    {
        // Arrange: one line has an unneeded directive, a missing type and a declaration that can be rewritten.
        const string Code = "using System.Text; namespace App { internal sealed class Use { private Missing gone; private int $count = 3; } }\n";

        // Act
        OfferedActions offered = await OfferedActions.AtAsync(solution, Code);

        // Assert
        string[] kinds = [.. offered.Actions.Select(OfferedActions.KindOf)];
        Assert.Equal(["error", "refactoring", "suggestion"], kinds.Distinct());
        Assert.Equal(2, kinds.Zip(kinds.Skip(1)).Count(pair => pair.First != pair.Second));
    }

    /// <summary>Covers QUICKACT-007: the refactorings of one place come in the order that was observed, whatever else lies between them.</summary>
    [Theory]
    [InlineData(
        "a declaration that is used later",
        "namespace App;\n\ninternal sealed class Use\n{\n    public int Run()\n    {\n        int other = 3;\n        Sy$stem.Text.StringBuilder names = new System.Text.StringBuilder();\n        System.Console.WriteLine(other);\n        return names.Length;\n    }\n}\n",
        new[] { "Use implicit type", "Move declaration near reference", "Inline temporary variable" })]
    [InlineData(
        "a local with a number",
        "namespace App;\n\ninternal sealed class Use\n{\n    private void Run()\n    {\n        int late = 1$;\n    }\n}\n",
        new[] { "Remove unused variable", "Introduce constant", "Introduce parameter for '1'", "Use implicit type", "Convert number" })]
    [InlineData(
        "a field",
        "namespace App;\n\ninternal class Use\n{\n    private int limit$ = 5;\n    public int Run() => limit;\n}\n",
        new[] { "Introduce constant", "Generate constructor 'Use(int limit)'", "Generate Equals and GetHashCode", "Encapsulate field: 'limit' (and use property)", "Convert number" })]
    [InlineData(
        "a type of several namespaces",
        "namespace App\n{\n    internal sealed class Use\n    {\n        private void Run()\n        {\n            $ZipFile? file = null;\n        }\n    }\n    namespace Wet { internal class ZipFile; }\n    namespace Dry { internal class ZipFile; }\n}\n",
        new[] { "using System.IO.Compression;", "using App.Dry;", "using App.Wet;", "Fully qualify 'ZipFile'", "Generate type 'ZipFile'", "Remove unused variable" })]
    public async Task RunAsync_WhenSeveralActionsAreForOnePlace_ShouldListThemInTheObservedOrder(string testCase, string code, string[] expected)
    {
        // Act
        OfferedActions offered = await OfferedActions.AtAsync(solution, code);

        // Assert
        string[] titles = [.. offered.Actions.Select(OfferedActions.TitleOf)];
        Assert.True(expected.SequenceEqual(titles.Where(expected.Contains)), $"{testCase}: {string.Join("; ", titles)}");
    }

    /// <summary>Covers QUICKACT-007: one fix for several errors at one place has one row, and the same fix for something else on the line has its own.</summary>
    [Theory]
    [InlineData("two members", "internal interface IShelf { void First(); void Second(); } internal class Use : $IShelf;", 1)]
    [InlineData("two interfaces", "internal interface IShelf { void First(); } internal interface IBox { void Second(); } internal class Use : $IShelf, IBox;", 2)]
    public async Task RunAsync_WhenSeveralMembersOfAnInterfaceAreMissing_ShouldListEachFixOnceForThePlace(string testCase, string code, int expected)
    {
        // Act
        OfferedActions offered = await OfferedActions.AtAsync(solution, $"namespace App;\n\n{code}\n");

        // Assert
        string[] titles = [.. offered.Actions.Select(OfferedActions.TitleOf)];
        Assert.All(
            ["Implement interface", "Implement all members explicitly"],
            fix => Assert.True(titles.Count(title => title == fix) == expected, $"{testCase}: {string.Join("; ", titles)}"));
    }

    /// <summary>Covers QUICKACT-007: the full names of a type of several namespaces are in a submenu, in the order of the namespaces.</summary>
    [Fact]
    public async Task RunAsync_WhenATypeIsInSeveralNamespaces_ShouldOfferTheFullNamesInASubmenu()
    {
        // Arrange
        const string Code = "namespace App\n{\n    internal sealed class Use\n    {\n        private readonly $ZipFile? file = null;\n    }\n    namespace Wet { internal class ZipFile; }\n    namespace Dry { internal class ZipFile; }\n}\n";

        // Act
        OfferedActions offered = await OfferedActions.AtAsync(solution, Code);

        // Assert
        JsonNode qualify = offered.Find("Fully qualify 'ZipFile'");
        Assert.Equal(["System.IO.Compression.ZipFile", "Dry.ZipFile", "Wet.ZipFile"], qualify["children"]!.AsArray().Select(child => OfferedActions.TitleOf(child!)));
    }

    /// <summary>Covers QUICKACT-008: fixes are for the whole line, those at the caret first, and refactorings for the code at the caret.</summary>
    [Fact]
    public async Task RunAsync_WhenTheCaretIsElsewhereOnTheLine_ShouldOfferTheFixesOfTheLineAndOtherRefactorings()
    {
        // Arrange
        const string AtTheStart = "namespace App;\n\ninternal sealed class Use\n{\n$    public MissingA first = null; public MissingB second = null;\n}\n";
        string atTheSecond = AtTheStart.Replace("$", "", StringComparison.Ordinal).Replace("MissingB", "Missing$B", StringComparison.Ordinal);
        string atTheName = AtTheStart.Replace("$", "", StringComparison.Ordinal).Replace("first =", "fir$st =", StringComparison.Ordinal);

        // Act
        OfferedActions name = await OfferedActions.AtAsync(solution, atTheName);
        OfferedActions start = await OfferedActions.AtAsync(solution, AtTheStart);
        OfferedActions second = await OfferedActions.AtAsync(solution, atTheSecond);

        // Assert
        Assert.Equal(["Generate type 'MissingA'", "Generate type 'MissingB'"], start.Actions.Select(OfferedActions.TitleOf).Where(title => title.StartsWith("Generate type", StringComparison.Ordinal)));
        Assert.Equal(["Generate type 'MissingB'", "Generate type 'MissingA'"], second.Actions.Select(OfferedActions.TitleOf).Where(title => title.StartsWith("Generate type", StringComparison.Ordinal)));
        Assert.True(start.Actions.Count(IsRefactoring) < name.Actions.Count(IsRefactoring), "the start of the line has as many refactorings as the name");
    }

    /// <summary>Covers QUICKACT-008: with a selection the refactorings are those for the selected code.</summary>
    [Fact]
    public async Task RunAsync_WhenCodeIsSelected_ShouldOfferRefactoringsForIt()
    {
        // Arrange
        const string Code = "namespace App;\n\ninternal sealed class Use\n{\n    public int Run(int first)\n    {\n        first += 2;\n        return first;\n    }\n}\n";
        uint start = (uint)Code.IndexOf("first += 2;", StringComparison.Ordinal);

        // Act
        OfferedActions offered = await OfferedActions.AtAsync(solution, Code, start, start + (uint)"first += 2;".Length);

        // Assert
        Assert.Contains("Extract method", offered.Actions.Select(OfferedActions.TitleOf));
    }

    /// <summary>Covers QUICKACT-028: an action that makes a method tells where its name is called in the new text, and one that makes no name tells none.</summary>
    [Fact]
    public async Task RunAsync_WhenAnActionMakesAName_ShouldTellWhereItIsInTheNewText()
    {
        // Arrange
        const string Code = "namespace App;\r\n\r\ninternal sealed class Use\r\n{\r\n    public int Run(int first)\r\n    {\r\n        first += 2;\r\n        return first;\r\n    }\r\n}\r\n";
        uint start = (uint)Code.IndexOf("first += 2;", StringComparison.Ordinal);
        OfferedActions offered = await OfferedActions.AtAsync(solution, Code, start, start + (uint)"first += 2;".Length);

        // Act
        JsonNode changes = await offered.ChangesOfAsync("Extract method");
        JsonNode nameless = await (await OfferedActions.AtAsync(solution, UnusedVariable)).ChangesOfAsync("Remove unused variable");

        // Assert
        JsonNode place = changes["newName"]!;
        string text = OfferedActions.Apply(Code, Assert.Single(changes["files"]!.AsArray())!["edits"]!);
        Assert.Equal(solution.UsePath, place["path"]!.GetValue<string>());
        Assert.StartsWith("NewMethod(first)", text[(int)place["position"]!.GetValue<uint>()..], StringComparison.Ordinal);
        Assert.Null(nameless["newName"]);
    }

    /// <summary>Covers QUICKACT-001 and QUICKACT-023: nothing is offered on a blank line.</summary>
    [Fact]
    public async Task RunAsync_WhenTheLineIsBlank_ShouldListNothing()
    {
        // Act
        OfferedActions offered = await OfferedActions.AtAsync(solution, "namespace App;\n$\ninternal sealed class Use;\n");

        // Assert
        Assert.Equal([], offered.Actions.Select(OfferedActions.TitleOf));
    }

    /// <summary>Covers QUICKACT-012 and FORMAT-009: new lines end as those of the document.</summary>
    [Theory]
    [InlineData("\n")]
    [InlineData("\r\n")]
    public async Task RunAsync_WhenAnActionMakesLines_ShouldEndThemAsTheDocumentDoes(string lineEnding)
    {
        // Arrange
        string code = "namespace App;\n\ninternal sealed class Use : $System.IDisposable\n{\n}\n".Replace("\n", lineEnding, StringComparison.Ordinal);
        OfferedActions offered = await OfferedActions.AtAsync(solution, code);

        // Act
        IReadOnlyDictionary<string, string> texts = await offered.ApplyAsync("Implement interface");

        // Assert
        string text = Assert.Single(texts).Value;
        Assert.Contains($"    public void Dispose(){lineEnding}    {{{lineEnding}", text, StringComparison.Ordinal);
        Assert.Equal(text, text.ReplaceLineEndings(lineEnding));
    }

    /// <summary>Covers QUICKACT-025: an action that only opens its submenu, and a scope that is not offered.</summary>
    [Fact]
    public async Task RunAsync_WhenTheActionHasChildrenOrTheScopeIsNotOffered_ShouldAnswerFailed()
    {
        // Arrange
        OfferedActions offered = await OfferedActions.AtAsync(solution, MissingList);

        // Act
        JsonNode parent = await offered.OutcomeOfAsync(offered.Find("Generate type 'List'"));
        JsonNode everywhere = await offered.OutcomeOfAsync(offered.Actions[0], "document");

        // Assert
        Assert.Equal("failed", QuickActionsSolution.KindOf(parent));
        Assert.Equal("failed", QuickActionsSolution.KindOf(everywhere));
    }

    /// <summary>Covers QUICKACT-025: the list of one document is not that of another.</summary>
    [Fact]
    public async Task RunAsync_WhenTheListIsUsedWithAnotherDocument_ShouldAnswerExpired()
    {
        // Arrange
        ulong otherVersion = await solution.OpenAsync(solution.OtherPath, "namespace App;\n\ninternal sealed class Other;\n");
        OfferedActions offered = await OfferedActions.AtAsync(solution, MissingList);

        // Act
        JsonNode outcome = await solution.AskForChangesAsync(solution.OtherPath, otherVersion, QuickActionsSolution.ListOf(offered.Outcome), 0);

        // Assert
        Assert.Equal("expired", QuickActionsSolution.KindOf(outcome));
    }

    private static bool IsRefactoring(JsonNode action) => OfferedActions.KindOf(action) == "refactoring";
}
