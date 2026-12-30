using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for how <see cref="HostSession"/> answers requests to organize using directives (USINGS-010 to USINGS-044), written from
/// specs/editor/sort-usings.md alone. Every answer is checked to be one that the frontend takes: see <see cref="OrganizedText.Read"/>.
/// </summary>
public sealed class HostSessionUsingsLimitsTests(UsingsSolution solution) : IClassFixture<UsingsSolution>
{
    /// <summary>Covers USINGS-020, USINGS-021, USINGS-023, USINGS-026 and the edge case of several directives in one line: what sorting gives.</summary>
    [Theory]
    [InlineData("System first", "using Systemic;\nusing System.Text;\nusing Models;\nusing System;\n\nclass Use;\n", "using System;\nusing System.Text;\nusing Models;\nusing Systemic;\n\nclass Use;\n")]
    [InlineData("a namespace before those inside it", "using Models.Deep;\nusing Models;\n\nclass Use;\n", "using Models;\nusing Models.Deep;\n\nclass Use;\n")]
    [InlineData("names that differ in case", "using b;\nusing B;\nusing A;\n\nclass Use;\n", "using A;\nusing b;\nusing B;\n\nclass Use;\n")]
    [InlineData("every kind", "extern alias Zulu;\nextern alias Alpha;\nglobal using System.IO;\nglobal using System;\nusing Same = System.Text.StringBuilder;\nusing First = System.Object;\nusing static System.Math;\nusing Models;\n\nclass Use;\n", "extern alias Alpha;\nextern alias Zulu;\nglobal using System;\nglobal using System.IO;\nusing Models;\nusing static System.Math;\nusing First = System.Object;\nusing Same = System.Text.StringBuilder;\n\nclass Use;\n")]
    [InlineData("empty lines between those that move", "using System.Text;\n\nusing System;\n\nclass Use;\n", "using System;\nusing System.Text;\n\nclass Use;\n")]
    [InlineData("several in one line", "using System.Text;using System;\n\nclass Use;\n", "using System;\nusing System.Text;\n\nclass Use;\n")]
    [InlineData("each namespace by itself", "using System.Text;\nusing System;\n\nnamespace First\n{\n    using Models;\n    using System;\n\n    class Use;\n}\n\nnamespace Second\n{\n    using System.IO;\n    using System;\n\n    class Use;\n}\n", "using System;\nusing System.Text;\n\nnamespace First\n{\n    using System;\n    using Models;\n\n    class Use;\n}\n\nnamespace Second\n{\n    using System;\n    using System.IO;\n\n    class Use;\n}\n")]
    [InlineData("a header that touches the first directive", "// Our own work.\nusing System.Text;\nusing System;\n\nclass Use;\n", "// Our own work.\nusing System;\nusing System.Text;\n\nclass Use;\n")]
    [InlineData("comments above and behind", "using System.Text; // for texts\n// about the basic types\nusing System; // for all\n\nclass Use;\n", "// about the basic types\nusing System; // for all\nusing System.Text; // for texts\n\nclass Use;\n")]
    [InlineData("characters of several units", "// é𝄞🎻\nusing System.Text; // 𝄞\nusing System; // é\n\nclass Use;\n", "// é𝄞🎻\nusing System; // é\nusing System.Text; // 𝄞\n\nclass Use;\n")]
    [InlineData("a region around all of them", "#region Ours\nusing System.Text;\nusing System;\n#endregion\n\nclass Use;\n", "#region Ours\nusing System;\nusing System.Text;\n#endregion\n\nclass Use;\n")]
    public Task RunAsync_WhenDirectivesAreNotInOrder_ShouldSortThem(string testCase, string before, string after) =>
        AssertOrganizedAsync(testCase, solution.UsePath, UsingsSolution.Sort, before, after);

    /// <summary>Covers USINGS-021, USINGS-041 and the edge cases of files without directives: what needs no edit gets none, whatever the action is.</summary>
    [Theory]
    [InlineData("an empty file", "")]
    [InlineData("a file of empty lines", "\n\n\n")]
    [InlineData("a file without directives", "\n\nclass  Use{ }\n")]
    [InlineData("a file without directives and with an error", "class Use\n{\n    Missing gone;\n}\n")]
    [InlineData("in order, with empty lines between", "using System;\n\n\nusing System.Text;\n\nclass Use\n{\n    public Exception? Last { get; set; }\n    public StringBuilder? Text { get; set; }\n}\n")]
    public async Task RunAsync_WhenNothingHasToChange_ShouldAnswerWithoutEdits(string testCase, string text)
    {
        foreach (string action in new[] { UsingsSolution.Sort, UsingsSolution.RemoveAndSort })
        {
            // Act
            OrganizedText organized = await solution.OrganizeAsync(solution.UsePath, text, action);

            // Assert
            Assert.True(organized is { Edits.Count: 0, RemovedCount: 0, LeftUndone.Count: 0 }, $"{testCase}, {action}: {organized}");
        }
    }

    /// <summary>Covers USINGS-020 to USINGS-022 and USINGS-040: the two choices of the request, where no <c>.editorconfig</c> says anything.</summary>
    [Theory]
    [InlineData(true, false, "using System;\nusing System.Text;\nusing Models;\nusing Other.Kind;\nusing static System.Math;\n")]
    [InlineData(false, false, "using Models;\nusing Other.Kind;\nusing System;\nusing System.Text;\nusing static System.Math;\n")]
    [InlineData(true, true, "using System;\nusing System.Text;\n\nusing Models;\n\nusing Other.Kind;\n\nusing static System.Math;\n")]
    [InlineData(false, true, "using Models;\n\nusing Other.Kind;\n\nusing System;\nusing System.Text;\n\nusing static System.Math;\n")]
    public async Task RunAsync_WhenTheRequestNamesTheOrder_ShouldFollowIt(bool systemFirst, bool separateGroups, string expected)
    {
        // Arrange
        const string Before = "using static System.Math;\nusing System.Text;\nusing Other.Kind;\nusing System;\nusing Models;\n\nclass Use;\n";

        // Act
        OrganizedText organized = await solution.OrganizeAsync(solution.UsePath, Before, UsingsSolution.Sort, systemFirst, separateGroups);

        // Assert
        AssertSame($"System first: {systemFirst}, groups: {separateGroups}", $"{expected}\nclass Use;\n", organized.Text);
    }

    /// <summary>Covers USINGS-022 and USINGS-040: an <c>.editorconfig</c> file goes before both choices of the request.</summary>
    [Fact]
    public async Task RunAsync_WhenAnEditorConfigNamesTheOrder_ShouldFollowItAgainstTheRequest()
    {
        // Act
        OrganizedText organized = await solution.OrganizeAsync(
            solution.PathOf("App/Styled/Styled.cs"), "using System;\nusing Models;\n\nclass Styled;\n", UsingsSolution.Sort, systemFirst: true, separateGroups: false);

        // Assert
        AssertSame("a file with an order of its own", "using Models;\n\nusing System;\n\nclass Styled;\n", organized.Text);
    }

    /// <summary>Covers USINGS-022: the file counts as it is on the disk now, and what it does not say is what the request says.</summary>
    [Fact]
    public async Task RunAsync_WhenTheEditorConfigChangesOnTheDisk_ShouldFollowTheNewOne()
    {
        // Arrange
        const string Text = "using Models;\nusing System;\n\nclass Later;\n";
        string path = solution.PathOf("App/Later/Later.cs");
        OrganizedText before = await solution.OrganizeAsync(path, Text, UsingsSolution.Sort, systemFirst: false);
        await File.WriteAllTextAsync(
            solution.PathOf("App/Later/.editorconfig"), "[*.cs]\ndotnet_separate_import_directive_groups = true\n", TestContext.Current.CancellationToken);

        // Act
        OrganizedText after = await solution.OrganizeAsync(path, "using System;\nusing Models;\n\nclass Later;\n", UsingsSolution.Sort, systemFirst: false);

        // Assert
        AssertSame("as it was", "using System;\nusing Models;\n\nclass Later;\n", before.Text);
        AssertSame("as it is now", "using Models;\n\nusing System;\n\nclass Later;\n", after.Text);
    }

    /// <summary>Covers USINGS-010, USINGS-011, USINGS-014 and USINGS-024 to USINGS-027: what is removed, and how many directives that are.</summary>
    [Theory]
    [InlineData("one that nothing uses", "using System.Text;\nusing System;\n\nclass Use\n{\n    public Exception? Last { get; set; }\n}\n", "using System;\n\nclass Use\n{\n    public Exception? Last { get; set; }\n}\n", 1u)]
    [InlineData("the second of two equal ones", "using System;\nusing System;\n\nclass Use\n{\n    public Exception? Last { get; set; }\n}\n", "using System;\n\nclass Use\n{\n    public Exception? Last { get; set; }\n}\n", 1u)]
    [InlineData("every kind that nothing uses", "using System;\nusing Models;\nusing static System.Math;\nusing Same = System.Text.StringBuilder;\n\nclass Use\n{\n    public Exception? Last { get; set; }\n}\n", "using System;\n\nclass Use\n{\n    public Exception? Last { get; set; }\n}\n", 3u)]
    [InlineData("all of them, below a header", "// Our own work.\nusing System;\nusing System.Text;\n\n\nclass Use;\n", "// Our own work.\nclass Use;\n", 2u)]
    [InlineData("all of them, without a header", "using System;\n\n\nclass Use;\n", "class Use;\n", 1u)]
    [InlineData("one with a comment behind it", "using System;\nusing System.Text; // for 𝄞\n\nclass Use\n{\n    public Exception? Last { get; set; }\n}\n", "using System;\n\nclass Use\n{\n    public Exception? Last { get; set; }\n}\n", 1u)]
    [InlineData("one whose comment stays above the next", "// Our own work.\n\nusing Models;\n// for texts\nusing System.Text;\nusing System.Threading;\n\nclass Use\n{\n    public Shelf? Own { get; set; }\n    public Thread? Worker { get; set; }\n}\n", "// Our own work.\n\n// for texts\nusing System.Threading;\nusing Models;\n\nclass Use\n{\n    public Shelf? Own { get; set; }\n    public Thread? Worker { get; set; }\n}\n", 1u)]
    [InlineData("one that only a comment of documentation uses", "using Models;\nusing System;\n\n/// <summary>Like <see cref=\"Shelf\"/>.</summary>\npublic class Use;\n", "using Models;\n\n/// <summary>Like <see cref=\"Shelf\"/>.</summary>\npublic class Use;\n", 1u)]
    [InlineData("one that only code that is switched off uses", "using System;\nusing System.Text;\n\nclass Use\n{\n    public Exception? Last { get; set; }\n#if MISSING\n    public StringBuilder? Text { get; set; }\n#endif\n}\n", "using System;\n\nclass Use\n{\n    public Exception? Last { get; set; }\n#if MISSING\n    public StringBuilder? Text { get; set; }\n#endif\n}\n", 1u)]
    [InlineData("in a file with warnings that count as errors", "using System;\nusing System.Text;\n\nclass Use\n{\n#warning not done\n    public Exception? Last { get; set; }\n}\n", "using System;\n\nclass Use\n{\n#warning not done\n    public Exception? Last { get; set; }\n}\n", 1u)]
    [InlineData("in a namespace", "namespace App\n{\n    using System.Text;\n    using System;\n\n    class Use\n    {\n        public Exception? Last { get; set; }\n    }\n}\n", "namespace App\n{\n    using System;\n\n    class Use\n    {\n        public Exception? Last { get; set; }\n    }\n}\n", 1u)]
    public Task RunAsync_WhenDirectivesAreUnnecessary_ShouldRemoveThem(string testCase, string before, string after, uint removedCount) =>
        AssertOrganizedAsync(testCase, solution.UsePath, UsingsSolution.RemoveAndSort, before, after, removedCount);

    /// <summary>Covers USINGS-041: sorting removes nothing, also where something is unnecessary or there twice, and says so.</summary>
    [Fact]
    public Task RunAsync_WhenOnlySortingIsAskedFor_ShouldRemoveNothing() =>
        AssertOrganizedAsync("sort", solution.UsePath, UsingsSolution.Sort, "using System.Text;\nusing System;\nusing System;\n\nclass Use;\n", "using System;\nusing System;\nusing System.Text;\n\nclass Use;\n");

    /// <summary>Covers USINGS-010: a <c>global using</c> that only another file of the project uses is needed.</summary>
    [Fact]
    public Task RunAsync_WhenAnotherFileUsesAGlobalUsing_ShouldKeepIt() =>
        AssertOrganizedAsync("a global using", solution.UsePath, UsingsSolution.RemoveAndSort, "global using System.Text;\n\nclass Use;\n", "global using System.Text;\n\nclass Use;\n");

    /// <summary>Covers USINGS-011: a <c>global using</c> that nothing in its project uses goes, whatever errors the other files of the project have.</summary>
    [Fact]
    public async Task RunAsync_WhenAnotherFileHasAnError_ShouldStillRemoveAGlobalUsing()
    {
        // Arrange
        const string Text = "global using System.IO;\n\nnamespace Models;\n\npublic class Shelf;\n";
        string shelf = solution.PathOf("Models/Shelf.cs");
        string other = solution.PathOf("Models/Case.cs");
        await solution.OpenAsync(other, "namespace Models.Deep;\n\npublic class Case\n{\n    public Missing? Gone;\n}\n");

        // Act
        OrganizedText withError = await solution.OrganizeAsync(shelf, Text, UsingsSolution.RemoveAndSort);
        await solution.OpenAsync(other, "namespace Models.Deep;\n\npublic class Case;\n");
        OrganizedText withoutError = await solution.OrganizeAsync(shelf, Text, UsingsSolution.RemoveAndSort);
        await solution.OpenAsync(shelf, "namespace Models;\n\npublic class Shelf;\n");

        // Assert
        Assert.Equal(("namespace Models;\n\npublic class Shelf;\n", 1u, ""), (withError.Text, withError.RemovedCount, string.Join(",", withError.LeftUndone)));
        Assert.Equal(("namespace Models;\n\npublic class Shelf;\n", 1u, ""), (withoutError.Text, withoutError.RemovedCount, string.Join(",", withoutError.LeftUndone)));
    }

    /// <summary>Covers USINGS-011: errors that have nothing to do with the directives keep none of them, and nothing is said to be left undone.</summary>
    [Theory]
    [InlineData("a name that is not found", "class Use\n{\n    Missing gone;\n    Exception last;\n}\n")]
    [InlineData("an error of syntax below the directives", "class Use\n{\n    int first = ;\n    Exception last;\n}\n")]
    [InlineData("a text as a number", "class Use\n{\n    int first = \"\";\n    Exception last;\n}\n")]
    public Task RunAsync_WhenTheCodeHasErrors_ShouldStillRemoveWhatIsUnnecessary(string testCase, string code) =>
        AssertOrganizedAsync(testCase, solution.UsePath, UsingsSolution.RemoveAndSort, $"using System.Text;\nusing System;\n\n{code}", $"using System;\n\n{code}", 1);

    /// <summary>Covers USINGS-011 and USINGS-042: a directive that is marked with an error itself stays, though nothing uses it. The others are removed and sorted.</summary>
    [Theory]
    [InlineData("a namespace that is not found", "using Absent;\nusing System.Text;\nusing System;\n", "using System;\nusing Absent;\n", 1u)]
    [InlineData("a part of a namespace that is not found", "using System.Absent;\nusing System.Text;\nusing System;\n", "using System;\nusing System.Absent;\n", 1u)]
    [InlineData("a type that is not found", "using static Absent.Kind;\nusing System.Text;\nusing System;\n", "using System;\nusing static Absent.Kind;\n", 1u)]
    [InlineData("an alias of a type that is not found", "using Same = Absent.Kind;\nusing System.Text;\nusing System;\n", "using System;\nusing Same = Absent.Kind;\n", 1u)]
    [InlineData("several that are not found", "using Missing;\nusing System.Text;\nusing Absent;\nusing System;\nusing System.IO;\n", "using System;\nusing Absent;\nusing Missing;\n", 2u)]
    [InlineData("with its comments", "using System.Text;\n// for the package\nusing Absent; // not restored\nusing System;\n", "using System;\n// for the package\nusing Absent; // not restored\n", 1u)]
    public Task RunAsync_WhenADirectiveIsMarkedWithAnError_ShouldKeepIt(string testCase, string before, string after, uint removedCount)
    {
        const string Code = "\nclass Use\n{\n    public Exception? Last { get; set; }\n}\n";
        return AssertOrganizedAsync(testCase, solution.UsePath, UsingsSolution.RemoveAndSort, before + Code, after + Code, removedCount, "errors");
    }

    /// <summary>Covers USINGS-011 and USINGS-041: where only directives with errors are left, nothing changes, and that some stayed is said.</summary>
    [Fact]
    public Task RunAsync_WhenAllDirectivesAreMarkedWithAnError_ShouldChangeNothingAndSaySo() =>
        AssertOrganizedAsync("only such", solution.UsePath, UsingsSolution.RemoveAndSort, "using Absent;\nusing Missing;\n\nclass Use;\n", "using Absent;\nusing Missing;\n\nclass Use;\n", 0, "errors");

    /// <summary>Covers USINGS-011: a <c>global using</c> that is marked with an error itself stays, and the one beside it goes.</summary>
    [Fact]
    public Task RunAsync_WhenAGlobalUsingIsMarkedWithAnError_ShouldKeepIt() =>
        AssertOrganizedAsync("a global using", solution.UsePath, UsingsSolution.RemoveAndSort, "global using System.IO;\nglobal using Absent;\n\nclass Use;\n", "global using Absent;\n\nclass Use;\n", 1, "errors");

    /// <summary>Covers USINGS-042: sorting removes nothing in any case, so it does not speak of directives with errors.</summary>
    [Fact]
    public Task RunAsync_WhenADirectiveIsMarkedWithAnErrorAndOnlySortingIsAskedFor_ShouldNotNameErrors() =>
        AssertOrganizedAsync("sort", solution.UsePath, UsingsSolution.Sort, "using Absent;\nusing System;\n\nclass Use;\n", "using System;\nusing Absent;\n\nclass Use;\n");

    /// <summary>Covers USINGS-012 and USINGS-042: why nothing is removed, also beside a directive with an error. The directives are sorted all the same.</summary>
    [Theory]
    [InlineData("a project without the basic types", "Bare/Thing.cs", "missingReferences", "class Thing;\n")]
    [InlineData("no project", null, "noProject", "class Use;\n")]
    [InlineData("a project without the basic types, and an error", "Bare/Thing.cs", "missingReferences", "class Thing\n{\n    Missing gone;\n}\n")]
    public async Task RunAsync_WhenItCannotBeKnownWhatIsUnnecessary_ShouldSortAndSayWhy(string testCase, string? relativePath, string reason, string code)
    {
        // Arrange
        string path = relativePath is null ? SampleCode.LoosePath : solution.PathOf(relativePath);

        // Act and assert
        await AssertOrganizedAsync(testCase, path, UsingsSolution.RemoveAndSort, $"using System.Text;\nusing System;\n\n{code}", $"using System;\nusing System.Text;\n\n{code}", 0, reason);
        await AssertOrganizedAsync($"{testCase}, sort", path, UsingsSolution.Sort, $"using System.Text;\nusing System;\n\n{code}", $"using System;\nusing System.Text;\n\n{code}");
    }

    /// <summary>Covers USINGS-042: a file without directives has nothing left undone, whatever is wrong with it.</summary>
    [Theory]
    [InlineData("App/Use.cs")]
    [InlineData("Bare/Thing.cs")]
    [InlineData(null)]
    public async Task RunAsync_WhenThereAreNoDirectives_ShouldLeaveNothingUndone(string? relativePath)
    {
        // Arrange
        string path = relativePath is null ? SampleCode.LoosePath : solution.PathOf(relativePath);

        // Act
        OrganizedText organized = await solution.OrganizeAsync(path, "class Use\n{\n    Missing gone;\n#if MISSING\n#endif\n}\n", UsingsSolution.RemoveAndSort);

        // Assert
        Assert.True(organized is { Edits.Count: 0, RemovedCount: 0, LeftUndone.Count: 0 }, $"{relativePath}: {organized}");
    }

    /// <summary>
    /// Covers USINGS-013, USINGS-014 and USINGS-042: in a file of several projects a directive goes only when all of them can do without it, and nothing goes
    /// when none of their lists is a part of all the others. <c>MANY</c> is defined in one of the two projects.
    /// </summary>
    [Theory]
    [InlineData("each needs another", "using System;\nusing System.Text;\n\nclass Token\n{\n#if MANY\n    public StringBuilder? Text { get; set; }\n#else\n    public Exception? Last { get; set; }\n#endif\n}\n", null, 0u, "otherProjects")]
    [InlineData("one needs more than the other", "using System;\nusing System.IO;\nusing System.Text;\n\nclass Token\n{\n    public Exception? Last { get; set; }\n#if MANY\n    public StringBuilder? Text { get; set; }\n#endif\n}\n", "using System;\nusing System.Text;\n\nclass Token\n{\n    public Exception? Last { get; set; }\n#if MANY\n    public StringBuilder? Text { get; set; }\n#endif\n}\n", 1u, "")]
    [InlineData("one needs all of them", "using System;\nusing System.Text;\n\nclass Token\n{\n    public Exception? Last { get; set; }\n#if MANY\n    public StringBuilder? Text { get; set; }\n#endif\n}\n", null, 0u, "")]
    [InlineData("an error in the code of one of them", "using System;\nusing System.Text;\n\nclass Token\n{\n#if MANY\n    public Missing? Gone;\n#endif\n}\n", "class Token\n{\n#if MANY\n    public Missing? Gone;\n#endif\n}\n", 2u, "")]
    [InlineData("a directive with an error in all of them", "using System;\nusing Absent;\n\nclass Token;\n", "using Absent;\n\nclass Token;\n", 1u, "errors")]
    [InlineData("a directive with an error in one of them", "using System;\nusing Models;\n\nclass Token;\n", "using Models;\n\nclass Token;\n", 1u, "errors")]
    [InlineData("each needs another, beside a directive with an error", "using System;\nusing System.Text;\nusing Absent;\n\nclass Token\n{\n#if MANY\n    public StringBuilder? Text { get; set; }\n#else\n    public Exception? Last { get; set; }\n#endif\n}\n", null, 0u, "otherProjects")]
    public Task RunAsync_WhenTheFileIsInSeveralProjects_ShouldRemoveOnlyWhatNoneNeeds(string testCase, string before, string? after, uint removedCount, string reason) =>
        AssertOrganizedAsync(testCase, solution.SharedPath, UsingsSolution.RemoveAndSort, before, after ?? before, removedCount, reason);

    /// <summary>Covers USINGS-024 and USINGS-042: with preprocessor directives between them the directives keep their order, and that is said.</summary>
    [Theory]
    [InlineData("a condition", "using System.Text;\n#if MISSING\nusing Models;\n#endif\nusing System;\n\nclass Use;\n")]
    [InlineData("a region", "using System.Text;\n#region Ours\nusing Models;\n#endregion\nusing System;\n\nclass Use;\n")]
    public Task RunAsync_WhenPreprocessorDirectivesStandBetween_ShouldKeepTheOrderAndSaySo(string testCase, string text) =>
        AssertOrganizedAsync(testCase, solution.UsePath, UsingsSolution.Sort, text, text, 0, "preprocessorDirectives");

    /// <summary>
    /// Covers USINGS-024 and USINGS-042: what is unnecessary goes all the same, and every line with <c>#</c> stays. Something stayed undone only when the
    /// directives that are left would be in another order without those lines.
    /// </summary>
    [Theory]
    [InlineData("what is left is in order", "using System.Text;\n#region Ours\nusing Models;\n#endregion\n", "")]
    [InlineData("what is left is not in order", "using Models;\n#region Ours\nusing System.Text;\n#endregion\n", "preprocessorDirectives")]
    public Task RunAsync_WhenPreprocessorDirectivesStandBetween_ShouldStillRemove(string testCase, string left, string reason)
    {
        const string Code = "class Use\n{\n    public Shelf? Own { get; set; }\n    public StringBuilder? Text { get; set; }\n}\n";
        return AssertOrganizedAsync(testCase, solution.UsePath, UsingsSolution.RemoveAndSort, $"{left}using System;\n\n{Code}", $"{left}\n{Code}", 1, reason);
    }

    /// <summary>Covers USINGS-042: two things left undone are named in the order of the specification, each once, also when several places have them.</summary>
    [Fact]
    public async Task RunAsync_WhenTwoThingsAreLeftUndone_ShouldNameEachOnceInOrder()
    {
        // Arrange
        const string Between = "using System.Text;\n#region Ours\nusing Models;\n#endregion\nusing System;\n";
        string text = $"{Between}\nnamespace First\n{{\n{Between}\n    class Use\n    {{\n        Missing gone;\n        Missing lost;\n    }}\n}}\n\nnamespace Second\n{{\n{Between}\n}}\n";
        (string Path, string Reason)[] cases = [(solution.PathOf("Bare/Thing.cs"), "missingReferences"), (SampleCode.LoosePath, "noProject")];

        foreach ((string path, string reason) in cases)
        {
            // Act
            OrganizedText organized = await solution.OrganizeAsync(path, text, UsingsSolution.RemoveAndSort);

            // Assert
            Assert.Equal([reason, "preprocessorDirectives"], organized.LeftUndone);
            Assert.Equal((text, 0u), (organized.Text, organized.RemovedCount));
        }
    }

    /// <summary>Covers USINGS-011, USINGS-024 and USINGS-042: directives with errors and an order that stays are named each once, in the order of the specification.</summary>
    [Fact]
    public Task RunAsync_WhenDirectivesWithErrorsStandBetweenPreprocessorDirectives_ShouldNameBothOnceInOrder()
    {
        const string Body = "{\n    using System.Text;\n    #region Ours\n    using Absent;\n    #endregion\n    using System;\n\n    class Use\n    {\n        public Exception? Last { get; set; }\n        public StringBuilder? Text { get; set; }\n    }\n}\n";
        const string Text = $"namespace First\n{Body}\nnamespace Second\n{Body}";
        return AssertOrganizedAsync("both", solution.UsePath, UsingsSolution.RemoveAndSort, Text, Text, 0, "errors,preprocessorDirectives");
    }

    /// <summary>Covers USINGS-028: new line ends are those of the first line of the document.</summary>
    [Theory]
    [InlineData("\n")]
    [InlineData("\r\n")]
    [InlineData("\r")]
    public async Task RunAsync_WhenTheDocumentHasItsLineEnds_ShouldWriteTheSame(string lineEnd)
    {
        // Arrange
        string before = "// é𝄞\nusing Models;using System.Text;\nusing System;\n\nclass Use;\n".Replace("\n", lineEnd, StringComparison.Ordinal);
        string after = "// é𝄞\nusing System;\nusing System.Text;\n\nusing Models;\n\nclass Use;\n".Replace("\n", lineEnd, StringComparison.Ordinal);

        // Act
        OrganizedText organized = await solution.OrganizeAsync(solution.UsePath, before, UsingsSolution.Sort, separateGroups: true);

        // Assert
        AssertSame(JsonSerializer.Serialize(lineEnd), after, organized.Text);
    }

    /// <summary>Covers USINGS-028: where the line ends are mixed, the first line decides, and the code below keeps its own.</summary>
    [Fact]
    public async Task RunAsync_WhenLineEndsAreMixed_ShouldFollowTheFirstLineAndLeaveTheCode()
    {
        // Arrange
        const string Code = "class Use\n{\r\n    int  first;\r}\n";

        // Act
        OrganizedText organized = await solution.OrganizeAsync(solution.UsePath, $"// Ours\r\nusing System.Text;using System;\r\n\r\n{Code}", UsingsSolution.Sort);

        // Assert
        AssertSame("mixed", $"// Ours\r\nusing System;\r\nusing System.Text;\r\n\r\n{Code}", organized.Text);
    }

    /// <summary>Covers USINGS-025 and USINGS-041: the edits lie between the first directive and the code, though nothing around them is in style.</summary>
    [Theory]
    [InlineData(UsingsSolution.Sort)]
    [InlineData(UsingsSolution.RemoveAndSort)]
    public async Task RunAsync_WhenTheRestIsNotInStyle_ShouldTouchOnlyTheDirectives(string action)
    {
        // Arrange
        const string Header = "/* é𝄞\n   Our own work.   \n */  \n\n\n";
        const string Directives = "using   System.Text ;\nusing  System;\n\n\n";
        const string Code = "class  Use{   \n\tpublic Exception?  Last ;public StringBuilder?  Text;\n\n\n\n  }  \n\n// using System;\n\n";

        // Act
        OrganizedText organized = await solution.OrganizeAsync(solution.UsePath, Header + Directives + Code, action);

        // Assert
        Assert.NotEmpty(organized.Edits);
        Assert.All(organized.Edits, edit => Assert.True(Header.Length <= edit.Start && edit.End <= Header.Length + Directives.Length, $"{edit} is outside the directives"));
        Assert.StartsWith($"{Header}using  System;\nusing   System.Text ;\n", organized.Text, StringComparison.Ordinal);
        Assert.EndsWith(Code, organized.Text, StringComparison.Ordinal);
        Assert.Equal(0u, organized.RemovedCount);
    }

    /// <summary>Covers USINGS-029 and USINGS-041: a directive that cannot be read is answered as failed, with a message, and the host goes on.</summary>
    [Theory]
    [InlineData("no semicolon", "using System.Text\nusing System;\n\nclass Use;\n")]
    [InlineData("no name", "using System.Text;\nusing ;\n\nclass Use;\n")]
    [InlineData("half a name", "using System.;\nusing System;\n\nclass Use;\n")]
    [InlineData("an alias of nothing", "using Same = ;\nusing System;\n\nclass Use;\n")]
    [InlineData("the end of the file", "using System.Text;\nusing System")]
    [InlineData("in a namespace", "using System;\n\nnamespace App\n{\n    using System.Text\n\n    class Use;\n}\n")]
    public async Task RunAsync_WhenADirectiveCannotBeRead_ShouldAnswerFailedAndGoOn(string testCase, string text)
    {
        foreach (string action in new[] { UsingsSolution.Sort, UsingsSolution.RemoveAndSort })
        {
            // Act
            JsonNode outcome = await solution.AskAsync(solution.UsePath, await solution.OpenAsync(solution.UsePath, text), action);

            // Assert
            Assert.True(outcome["kind"]?.GetValue<string>() == "failed", $"{testCase}, {action}: {outcome.ToJsonString()}");
            Assert.Equal(["kind", "message"], outcome.AsObject().Select(property => property.Key));
            Assert.False(string.IsNullOrWhiteSpace(outcome["message"]?.GetValue<string>()), $"{testCase}, {action}");
            await AssertGoesOnAsync();
        }
    }

    /// <summary>Covers USINGS-041: a version that the host does not have, older or newer, is answered as cancelled.</summary>
    [Theory]
    [InlineData("the version before", -1)]
    [InlineData("a version that is still to come", 1)]
    public async Task RunAsync_WhenTheVersionToOrganizeIsAnother_ShouldAnswerCancelled(string testCase, int difference)
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, "using System.Text;\nusing System;\n");

        foreach (string action in new[] { UsingsSolution.Sort, UsingsSolution.RemoveAndSort })
        {
            // Act
            JsonNode outcome = await solution.AskAsync(solution.UsePath, difference < 0 ? version - 1 : version + 1_000_000, action);

            // Assert
            Assert.True(outcome.ToJsonString() == UsingsSolution.Cancelled, $"{testCase}, {action}: {outcome.ToJsonString()}");
        }
    }

    /// <summary>Covers USINGS-041: a document that was never opened is answered as cancelled, also when a project has its file.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentToOrganizeWasNeverOpened_ShouldAnswerCancelled()
    {
        foreach (string path in new[] { Path.ChangeExtension(solution.UsePath, ".missing.cs"), solution.PathOf("App/Reader.cs") })
        {
            // Act
            JsonNode outcome = await solution.AskAsync(path, 1, UsingsSolution.RemoveAndSort);

            // Assert
            Assert.True(outcome.ToJsonString() == UsingsSolution.Cancelled, $"{JsonSerializer.Serialize(path)}: {outcome.ToJsonString()}");
        }
    }

    /// <summary>Covers USINGS-041: a path that no file can have is that of a document that is not open. The session is one of its own, in case it ends.</summary>
    [Theory]
    [InlineData("")]
    [InlineData("\0")]
    [InlineData("Use.cs")]
    [InlineData("C:/<é𝄞>|?*.cs")]
    public async Task RunAsync_WhenThePathToOrganizeIsNone_ShouldAnswerCancelled(string path)
    {
        // Arrange
        solution.AssertRequestIsKnown();
        HostOutput output = new();
        string lines = $"{UsingsSolution.RequestLine(1, path, 1, UsingsSolution.RemoveAndSort)}\n{UsingsSolution.RequestLine(2, path, 1, UsingsSolution.Sort)}\n";

        // Act
        await new HostSession(new StringReader(lines), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        IEnumerable<string> answers = output.Lines.Where(line => line.Contains("organizeUsingsResponse", StringComparison.Ordinal)).Order(StringComparer.Ordinal);
        Assert.Equal(
            new[] { 1, 2 }.Select(number => $$$"""{"type":"organizeUsingsResponse","body":{"requestId":{{{number}}},"outcome":{{{UsingsSolution.Cancelled}}}}}"""),
            answers);
    }

    /// <summary>Covers USINGS-041: a document that was closed is answered as cancelled, in a project and in none, until it is opened again.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentToOrganizeWasClosed_ShouldAnswerCancelled()
    {
        foreach (string path in new[] { solution.UsePath, SampleCode.LoosePath })
        {
            // Arrange
            ulong version = await solution.OpenAsync(path, "using System.Text;\nusing System;\n");
            await solution.Host.SendAsync(JsonSerializer.Serialize(new { type = "documentClosedNotification", body = new { path } }));

            // Act
            JsonNode outcome = await solution.AskAsync(path, version, UsingsSolution.Sort);

            // Assert
            Assert.True(outcome.ToJsonString() == UsingsSolution.Cancelled, $"{path}: {outcome.ToJsonString()}");
            Assert.NotEmpty((await solution.OrganizeAsync(path, "using System.Text;\nusing System;\n\nclass Use;\n", UsingsSolution.Sort)).Edits);
        }
    }

    /// <summary>Covers USINGS-040 and USINGS-041: the text that counts is the frontend's after its changes, in the version that the request names.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentWasChanged_ShouldOrganizeTheNewText()
    {
        // Arrange
        const string Text = "// 𝄞\nusing System;\n\nclass Use;\n";
        await solution.OpenAsync(solution.UsePath, Text);
        ulong version = solution.NextNumber();
        int start = Text.IndexOf("using", StringComparison.Ordinal);
        await solution.Host.SendAsync(JsonSerializer.Serialize(new
        {
            type = "documentChangedNotification",
            body = new { path = solution.UsePath, version, changes = new[] { new { start, end = start, text = "using System.Text;\n" } } },
        }));

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, version, UsingsSolution.Sort);

        // Assert
        OrganizedText organized = OrganizedText.Read(Text.Insert(start, "using System.Text;\n"), outcome);
        AssertSame("a changed document", "// 𝄞\nusing System;\nusing System.Text;\n\nclass Use;\n", organized.Text);
    }

    /// <summary>
    /// Covers USINGS-040: an action that the protocol does not define organizes nothing, and the host goes on. The specification does not say whether it is
    /// answered as failed or not at all, so both are taken.
    /// </summary>
    [Theory]
    [InlineData("remove")]
    [InlineData("Sort")]
    [InlineData("")]
    [InlineData("sort ")]
    public async Task RunAsync_WhenTheActionIsUnknown_ShouldOrganizeNothingAndGoOn(string action)
    {
        // Arrange
        solution.AssertRequestIsKnown();
        const string Text = "using System.Text;\nusing System;\n\nclass Use;\n";
        ulong version = await solution.OpenAsync(solution.UsePath, Text);
        ulong unknown = solution.NextNumber();
        ulong known = solution.NextNumber();

        // Act
        await solution.Host.SendAsync(UsingsSolution.RequestLine(unknown, solution.UsePath, version, action));
        await solution.Host.SendAsync(UsingsSolution.RequestLine(known, solution.UsePath, version, UsingsSolution.Sort));

        // Assert
        (ulong requestId, JsonNode outcome) = await solution.ReceiveAnswerAsync();
        if (requestId == unknown)
        {
            Assert.True(outcome["kind"]?.GetValue<string>() == "failed", $"{action}: {outcome.ToJsonString()}");
            (requestId, outcome) = await solution.ReceiveAnswerAsync();
        }

        Assert.Equal(known, requestId);
        Assert.NotEmpty(OrganizedText.Read(Text, outcome).Edits);
    }

    /// <summary>Covers USINGS-040 and USINGS-041: requests that are under way together are each answered once, with what belongs to them.</summary>
    [Fact]
    public async Task RunAsync_WhenRequestsAreUnderWayTogether_ShouldAnswerEachWithItsOwnEdits()
    {
        // Arrange
        solution.AssertRequestIsKnown();
        const string Use = "using System.Text;\nusing System;\n\nclass Use;\n";
        const string Loose = "// 𝄞\nusing Zulu;\nusing Alpha;\n\nclass Loose;\n";
        ulong useVersion = await solution.OpenAsync(solution.UsePath, Use);
        ulong looseVersion = await solution.OpenAsync(SampleCode.LoosePath, Loose);
        (ulong RequestId, string Path, ulong Version, string Action, string Text, string Expected, uint RemovedCount)[] requests =
        [
            (solution.NextNumber(), solution.UsePath, useVersion, UsingsSolution.RemoveAndSort, Use, "class Use;\n", 2),
            (solution.NextNumber(), SampleCode.LoosePath, looseVersion, UsingsSolution.Sort, Loose, "// 𝄞\nusing Alpha;\nusing Zulu;\n\nclass Loose;\n", 0),
            (solution.NextNumber(), solution.UsePath, useVersion, UsingsSolution.Sort, Use, "using System;\nusing System.Text;\n\nclass Use;\n", 0),
        ];

        // Act
        await solution.Host.SendAsync(string.Join('\n', requests.Select(request => UsingsSolution.RequestLine(request.RequestId, request.Path, request.Version, request.Action))));
        Dictionary<ulong, JsonNode> answers = [];
        foreach (var _ in requests)
        {
            (ulong requestId, JsonNode outcome) = await solution.ReceiveAnswerAsync();
            Assert.True(answers.TryAdd(requestId, outcome), $"request {requestId} was answered twice");
        }

        // Assert
        foreach (var request in requests)
        {
            Assert.True(answers.ContainsKey(request.RequestId), $"request {request.RequestId} was not answered");
            OrganizedText organized = OrganizedText.Read(request.Text, answers[request.RequestId]);
            Assert.Equal((request.Expected, request.RemovedCount), (organized.Text, organized.RemovedCount));
        }
    }

    /// <summary>Covers USINGS-041 and USINGS-044: a request that is cancelled right away or while it is worked on is answered as cancelled, once.</summary>
    [Theory]
    [InlineData(UsingsSolution.Sort)]
    [InlineData(UsingsSolution.RemoveAndSort)]
    public async Task RunAsync_WhenALongRequestIsCancelled_ShouldAnswerCancelledOnce(string action)
    {
        // Arrange: the lines go to the host together, so that it reads the cancellation while it works on the request.
        solution.AssertRequestIsKnown();
        ulong version = await solution.OpenAsync(solution.UsePath, LongText(1_000, 100_000));
        ulong requestId = solution.NextNumber();
        string cancellation = UsingsSolution.CancellationLine(requestId);

        // Act
        await solution.Host.SendAsync($"{UsingsSolution.RequestLine(requestId, solution.UsePath, version, action)}\n{cancellation}\n{cancellation}");
        (ulong answered, JsonNode outcome) = await solution.ReceiveAnswerAsync();

        // Assert: the next answer is the one to the next request, so the first was answered once.
        Assert.Equal((requestId, UsingsSolution.Cancelled), (answered, outcome.ToJsonString()));
        await AssertGoesOnAsync();
    }

    /// <summary>Covers USINGS-041: cancelling one of two requests for the same document leaves the other alone.</summary>
    [Fact]
    public async Task RunAsync_WhenOneOfTwoRequestsIsCancelled_ShouldAnswerTheOther()
    {
        // Arrange
        solution.AssertRequestIsKnown();
        string text = LongText(1_000, 100_000);
        ulong version = await solution.OpenAsync(solution.UsePath, text);
        ulong kept = solution.NextNumber();
        ulong cancelled = solution.NextNumber();

        // Act
        await solution.Host.SendAsync(string.Join(
            '\n',
            UsingsSolution.RequestLine(kept, solution.UsePath, version, UsingsSolution.Sort),
            UsingsSolution.RequestLine(cancelled, solution.UsePath, version, UsingsSolution.Sort),
            UsingsSolution.CancellationLine(cancelled)));
        Dictionary<ulong, JsonNode> answers = [];
        for (int count = 0; count < 2; count++)
        {
            (ulong requestId, JsonNode outcome) = await solution.ReceiveAnswerAsync();
            answers.Add(requestId, outcome);
        }

        // Assert
        Assert.Equal(UsingsSolution.Cancelled, answers[cancelled].ToJsonString());
        Assert.NotEmpty(OrganizedText.Read(text, answers[kept]).Edits);
    }

    /// <summary>Covers USINGS-044: a file of 100,000 lines with 1,000 directives is answered as any other.</summary>
    [Fact]
    public async Task RunAsync_WhenTheFileIsLarge_ShouldOrganizeIt()
    {
        // Arrange
        string text = LongText(1_000, 100_000);

        // Act
        OrganizedText sorted = await solution.OrganizeAsync(solution.UsePath, text, UsingsSolution.Sort);
        OrganizedText removed = await solution.OrganizeAsync(solution.UsePath, text, UsingsSolution.RemoveAndSort);

        // Assert
        string[] directives = [.. sorted.Text.Split('\n').TakeWhile(line => line.StartsWith("using ", StringComparison.Ordinal))];
        Assert.Equal(Enumerable.Range(0, 1_000).Select(index => $"using Alias{index:0000} = System.Object;"), directives);
        Assert.Equal((0u, 1_000u), (sorted.RemovedCount, removed.RemovedCount));
        Assert.StartsWith("class Use", removed.Text, StringComparison.Ordinal);
    }

    // Returns a file with `directiveCount` aliases that nothing uses, the last first, and classes in `lineCount` lines.
    private static string LongText(int directiveCount, int lineCount) =>
        string.Concat(Enumerable.Range(0, directiveCount).Reverse().Select(index => $"using Alias{index:0000} = System.Object;\n"))
        + "\n"
        + string.Concat(Enumerable.Range(0, lineCount).Select(index => index % 5 == 0 ? $"class Use{index} {{ int Read(int value) => value + {index}; }}\n" : "// é𝄞\n"));

    private static void AssertSame(string testCase, string expected, string actual) =>
        Assert.True(expected == actual, $"{testCase}: expected\n{expected}\nbut got\n{actual}");

    // Checks that the host still organizes a document.
    private async Task AssertGoesOnAsync() =>
        Assert.NotEmpty((await solution.OrganizeAsync(solution.UsePath, "using System.Text;\nusing System;\n\nclass Use;\n", UsingsSolution.Sort)).Edits);

    // Checks that `action` makes `after` of `before` with `reason`, or none, left undone, and that nothing is left to do then.
    private async Task AssertOrganizedAsync(string testCase, string path, string action, string before, string after, uint removedCount = 0, string reason = "")
    {
        // Act
        OrganizedText organized = await solution.OrganizeAsync(path, before, action);
        OrganizedText again = await solution.OrganizeAsync(path, after, action);

        // Assert
        AssertSame(testCase, after, organized.Text);
        Assert.True(organized.RemovedCount == removedCount, $"{testCase}: {organized.RemovedCount} were removed");
        Assert.True(string.Join(",", organized.LeftUndone) == reason, $"{testCase}: left undone is {string.Join(",", organized.LeftUndone)}");
        Assert.True(before != after || organized.Edits.Count == 0, $"{testCase}: there are edits that change nothing");
        Assert.True(again is { Edits.Count: 0, RemovedCount: 0 }, $"{testCase}, again: {again}");
    }
}
