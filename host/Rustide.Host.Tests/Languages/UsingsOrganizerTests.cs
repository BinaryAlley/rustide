using Microsoft.CodeAnalysis;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for <see cref="UsingsOrganizer"/>, <see cref="UsingsPlace"/> and <see cref="UnnecessaryUsings"/> with files in memory.</summary>
public sealed class UsingsOrganizerTests
{
    private const string Sort = OrganizeUsingsAction.Sort;
    private const string RemoveAndSort = OrganizeUsingsAction.RemoveAndSort;

    /// <summary>Covers USINGS-020, USINGS-023 and USINGS-025 to USINGS-028: the order, and that nothing else changes.</summary>
    [Theory]
    [InlineData("System first", "using B;\nusing Systemic;\nusing System.Text;\nusing System;\nusing A;\n\nclass C { }\n", "using System;\nusing System.Text;\nusing A;\nusing B;\nusing Systemic;\n\nclass C { }\n")]
    [InlineData("kinds", "extern alias E;\nglobal using Z;\nusing Q = B;\nusing static B.C;\nusing B;\nclass C { }\n", "extern alias E;\nglobal using Z;\nusing B;\nusing static B.C;\nusing Q = B;\nclass C { }\n")]
    [InlineData("case", "using b;\nusing B;\nusing a.C;\nusing a;\nclass C { }\n", "using a;\nusing a.C;\nusing b;\nusing B;\nclass C { }\n")]
    [InlineData("namespaces", "using Z;\nusing Y;\nnamespace N {\n  using D;\n  using C;\n\n  class K { }\n  namespace M {\n    using F;\n    using E;\n  }\n}\n", "using Y;\nusing Z;\nnamespace N {\n  using C;\n  using D;\n\n  class K { }\n  namespace M {\n    using E;\n    using F;\n  }\n}\n")]
    [InlineData("a namespace for the file", "// top\nnamespace N;\n\nusing D;\nusing C;\n\nclass K { }\n", "// top\nnamespace N;\n\nusing C;\nusing D;\n\nclass K { }\n")]
    [InlineData("untidy code", "   // header\nusing   B;\n  using System ;  // why\nusing A;\n\n\nclass C {\n int  a;}\n", "   // header\n  using System ;  // why\nusing A;\nusing   B;\n\n\nclass C {\n int  a;}\n")]
    [InlineData("untidy code in order", "using   A;\n   \n  using B;\nclass C { }\n", "using   A;\n   \n  using B;\nclass C { }\n")]
    [InlineData("comments", "// license\n\nusing B; // behind B\n// about A\nusing A;\nclass C { }\n", "// license\n\n// about A\nusing A;\nusing B; // behind B\nclass C { }\n")]
    [InlineData("a header that touches the first directive", "// license\nusing B;\nusing A;\n", "// license\nusing A;\nusing B;\n")]
    [InlineData("carriage returns", "using B;\r\nusing A;\r\n\r\nclass C { }\r\n", "using A;\r\nusing B;\r\n\r\nclass C { }\r\n")]
    [InlineData("a directive over two lines", "using B = System.Collections\n     .Generic.List<int>;\nusing A;\nclass C { }\n", "using A;\nusing B = System.Collections\n     .Generic.List<int>;\nclass C { }\n")]
    [InlineData("empty lines", "using B;\n\n\nusing A;\n\n\nclass C { }\n", "using A;\nusing B;\n\n\nclass C { }\n")]
    [InlineData("a region around them", "#region u\nusing B;\nusing A;\n#endregion\nclass C { }\n", "#region u\nusing A;\nusing B;\n#endregion\nclass C { }\n")]
    [InlineData("several in one line", "using B; /* b */ using A; // a\n\nclass C { }\n", "using A; // a\nusing B; /* b */\n\nclass C { }\n")]
    [InlineData("several in one line in order", "using A; using B;\n\nclass C { }\n", "using A; using B;\n\nclass C { }\n")]
    [InlineData("no directives", "class C {\n int  a;}\n", "class C {\n int  a;}\n")]
    [InlineData("no text", "", "")]
    public async Task OrganizeAsync_WhenSorting_ShouldPutOnlyTheDirectivesInOrder(string testCase, string before, string after)
    {
        // Act
        (string text, uint removedCount, IReadOnlyList<string> leftUndone) = await new UsingsFile(before).OrganizeAsync(Sort);

        // Assert
        Assert.True(after == text, $"{testCase}: {text}");
        Assert.Equal(0U, removedCount);
        Assert.Empty(leftUndone);
    }

    /// <summary>Covers USINGS-021 and USINGS-022: what the request says about the two settings.</summary>
    [Theory]
    [InlineData(true, false, "using System;\nusing A;\nusing A.X;\nusing B;\nusing static B.C;\nclass C { }\n")]
    [InlineData(false, false, "using A;\nusing A.X;\nusing B;\nusing System;\nusing static B.C;\nclass C { }\n")]
    [InlineData(true, true, "using System;\n\nusing A;\nusing A.X;\n\nusing B;\n\nusing static B.C;\nclass C { }\n")]
    public async Task OrganizeAsync_WhenTheRequestHasSettings_ShouldFollowThem(bool systemFirst, bool separateGroups, string after)
    {
        // Arrange
        UsingsFile file = new("using B;\nusing static B.C;\nusing A.X;\nusing System;\nusing A;\nclass C { }\n");

        // Act
        (string text, _, _) = await file.OrganizeAsync(Sort, systemFirst, separateGroups);

        // Assert
        Assert.Equal(after, text);
    }

    /// <summary>Covers USINGS-022: an <c>.editorconfig</c> file comes before the settings, and what it does not say is theirs.</summary>
    [Fact]
    public async Task OrganizeAsync_WhenAnEditorConfigSaysOneThing_ShouldTakeTheOtherFromTheRequest()
    {
        // Arrange
        string folder = Directory.CreateTempSubdirectory("rustide-host-tests-").FullName;
        await File.WriteAllTextAsync(Path.Combine(folder, ".editorconfig"), "root = true\n[*.cs]\ndotnet_sort_system_directives_first = false\n", TestContext.Current.CancellationToken);
        UsingsFile file = new("using System;\nusing A;\nclass C { }\n") { FilePath = Path.Combine(folder, "Use.cs") };

        // Act
        (string text, _, _) = await file.OrganizeAsync(Sort, systemFirst: true, separateGroups: true);
        Directory.Delete(folder, recursive: true);

        // Assert
        Assert.Equal("using A;\n\nusing System;\nclass C { }\n", text);
    }

    /// <summary>Covers USINGS-024.</summary>
    [Theory]
    [InlineData("#pragma warning disable 1\n", "")]
    [InlineData("#nullable enable\n", "")]
    [InlineData("#if X\nusing Q;\n#endif\n", "")]
    [InlineData("#region r\n", "#endregion\n")]
    public async Task OrganizeAsync_WhenAPreprocessorDirectiveIsBetween_ShouldKeepTheOrderAndSayIt(string between, string behind)
    {
        // Arrange
        string before = $"using B;\n{between}using A;\n{behind}class C {{ }}\n";

        // Act
        (string text, _, IReadOnlyList<string> leftUndone) = await new UsingsFile(before).OrganizeAsync(Sort);

        // Assert
        Assert.Equal(before, text);
        Assert.Equal([UsingsLeftUndone.PreprocessorDirectives], leftUndone);
    }

    /// <summary>Covers USINGS-024: where the directives are in order already, or are once some are removed, nothing stayed undone and nothing is said.</summary>
    [Theory]
    [InlineData(Sort, "using System;\n#region Ours\nusing A;\n#endregion\nclass C { }\n", "using System;\n#region Ours\nusing A;\n#endregion\nclass C { }\n")]
    [InlineData(Sort, "using A; // first\n#if X\nusing Q;\n#endif\n// second\nusing  B;\nclass C { }\n", "using A; // first\n#if X\nusing Q;\n#endif\n// second\nusing  B;\nclass C { }\n")]
    [InlineData(
        RemoveAndSort,
        "using System;\n#region Ours\nusing System.Text;\n#endregion\nusing System.IO;\nclass C { Action a; StringBuilder s; }\n",
        "using System;\n#region Ours\nusing System.Text;\n#endregion\nclass C { Action a; StringBuilder s; }\n")]
    public async Task OrganizeAsync_WhenAPreprocessorDirectiveIsBetweenDirectivesInOrder_ShouldSayNothing(string action, string before, string after)
    {
        // Act
        (string text, _, IReadOnlyList<string> leftUndone) = await new UsingsFile(before).OrganizeAsync(action);

        // Assert
        Assert.Equal(after, text);
        Assert.Empty(leftUndone);
    }

    /// <summary>Covers USINGS-029.</summary>
    [Theory]
    [InlineData("using B\nusing A;\nclass C { }\n")]
    [InlineData("using B;\n) \nusing A;\nclass C { }\n")]
    [InlineData("using ;\nusing A;\nclass C { }\n")]
    public async Task OrganizeAsync_WhenADirectiveIsBroken_ShouldFail(string text)
    {
        foreach (string action in (string[])[Sort, RemoveAndSort])
        {
            // Act
            OrganizeUsingsOutcome outcome = await new UsingsFile(text).AskAsync(action, cancellationToken: TestContext.Current.CancellationToken);

            // Assert
            Assert.False(string.IsNullOrWhiteSpace(Assert.IsType<OrganizeUsingsOutcome.Failed>(outcome).Message));
        }
    }

    /// <summary>Covers USINGS-010, USINGS-014, USINGS-026 and USINGS-027.</summary>
    [Theory]
    [InlineData("all, below a header", "// header\n\nusing System.IO;\nusing System.Text;\n\nclass C { }\n", 2, "// header\n\nclass C { }\n")]
    [InlineData("all, with empty lines", "using System.IO;\n\n\nclass C { }\n", 1, "class C { }\n")]
    [InlineData("all, between a comment above and one below", "// header\n\nusing System.IO;\n// about it\nusing System.Text;\n\n\n// of the class\n\nclass C { }\n", 2, "// header\n\n// about it\n// of the class\n\nclass C { }\n")]
    [InlineData("all in a namespace, with empty lines", "namespace N {\n\n    using System.Text;\n\n\n    class C { }\n}\n", 1, "namespace N {\n\n    class C { }\n}\n")]
    [InlineData("some", "using System.Text;\nusing System.Linq; // gone\nusing System;\n\nclass C { StringBuilder s; Action a;}\n", 1, "using System;\nusing System.Text;\n\nclass C { StringBuilder s; Action a;}\n")]
    [InlineData("the one above a comment", "// header\nusing System.IO;\n// about texts\nusing System.Text;\nusing System;\n\nclass C { StringBuilder s; Action a;}\n", 1, "// header\nusing System;\n// about texts\nusing System.Text;\n\nclass C { StringBuilder s; Action a;}\n")]
    [InlineData("the comment above one", "using System;\n// about it\nusing System.IO;\n\nclass C { Action  a; }\n", 1, "using System;\n// about it\n\nclass C { Action  a; }\n")]
    [InlineData("in a namespace whose brace is not in style", "namespace N {\r\n    using System.Text;\r\n    class C { }\r\n}\r\n", 1, "namespace N {\r\n    class C { }\r\n}\r\n")]
    [InlineData("the second of two", "using System.Text;\nusing System.Text;\nclass C { StringBuilder s; }\n", 1, "using System.Text;\nclass C { StringBuilder s; }\n")]
    [InlineData("a static one and an alias", "using static System.Math;\nusing T = System.Text.StringBuilder;\nclass C { }\n", 2, "class C { }\n")]
    [InlineData("one for the comment of a type", "using System.Text;\n/// <summary><see cref=\"StringBuilder\"/></summary>\npublic class C { }\n", 0, "using System.Text;\n/// <summary><see cref=\"StringBuilder\"/></summary>\npublic class C { }\n")]
    [InlineData("around lines with a number sign", "#if X\nusing System.IO;\n#endif\n#region a\nusing System.Linq;\n#endregion\nclass C { }\n", 1, "#if X\nusing System.IO;\n#endif\n#region a\n#endregion\nclass C { }\n")]
    public async Task OrganizeAsync_WhenRemoving_ShouldRemoveWhatNothingNeeds(string testCase, string before, uint expectedCount, string after)
    {
        // Act
        (string text, uint removedCount, IReadOnlyList<string> leftUndone) = await new UsingsFile(before).OrganizeAsync(RemoveAndSort);

        // Assert
        Assert.True(after == text, $"{testCase}: {text}");
        Assert.Equal(expectedCount, removedCount);
        Assert.Empty(leftUndone);
    }

    /// <summary>Covers USINGS-011: a directive with an error of its own stays, whatever stands around it, and the others go.</summary>
    [Theory]
    [InlineData("alone", "using Missing;\nusing System;\nclass C { }\n", "using Missing;\nclass C { }\n", 1U)]
    [InlineData("between two", "using System.IO;\nusing Missing;\nusing System.Text;\nclass C { }\n", "using Missing;\nclass C { }\n", 2U)]
    [InlineData("beside one that is needed", "using Missing;\nusing System.IO;\nusing System.Text;\nclass C { Stream s; }\n", "using System.IO;\nusing Missing;\nclass C { Stream s; }\n", 1U)]
    [InlineData("in one line", "using System.IO; using Missing;\nclass C { }\n", "using Missing;\nclass C { }\n", 1U)]
    [InlineData("comments", "// Header\n\nusing Missing;\n// Why\nusing System.IO; // gone\nclass C { }\n", "// Header\n\nusing Missing;\n// Why\nclass C { }\n", 1U)]
    [InlineData("a global one", "global using Missing;\nglobal using System.IO;\n", "global using Missing;\n", 1U)]
    public async Task OrganizeAsync_WhenADirectiveHasAnError_ShouldKeepItAndRemoveTheOthers(string testCase, string before, string after, uint expectedCount)
    {
        // Act
        (string text, uint removedCount, IReadOnlyList<string> leftUndone) = await new UsingsFile(before).OrganizeAsync(RemoveAndSort);

        // Assert
        Assert.True(after == text, $"{testCase}: {text}");
        Assert.Equal(expectedCount, removedCount);
        Assert.Equal([UsingsLeftUndone.Errors], leftUndone);
    }

    /// <summary>Covers USINGS-011: errors that have nothing to do with the directives keep none of them.</summary>
    [Theory]
    [InlineData("class C { int number = \"text\"; }\n")]
    [InlineData("class C { Missing field; }\n")]
    [InlineData("class C { int first = ; }\n")]
    public async Task OrganizeAsync_WhenTheCodeHasOtherErrors_ShouldRemove(string code)
    {
        // Act
        (string text, uint removedCount, IReadOnlyList<string> leftUndone) = await new UsingsFile($"using System.IO;\n{code}").OrganizeAsync(RemoveAndSort);

        // Assert
        Assert.Equal((code, 1U), (text, removedCount));
        Assert.Empty(leftUndone);
    }

    /// <summary>Covers USINGS-011 and USINGS-012: nothing is removed when it cannot be known what is needed, but the rest is sorted.</summary>
    [Theory]
    [InlineData(UsingsLeftUndone.NoProject)]
    [InlineData(UsingsLeftUndone.MissingReferences)]
    public async Task OrganizeAsync_WhenTheNeedIsNotKnown_ShouldOnlySort(string reason)
    {
        // Arrange
        UsingsFile file = new("using System.IO;\nusing System;\nclass C { }\n") { IsLoose = reason == UsingsLeftUndone.NoProject, HasReferences = reason != UsingsLeftUndone.MissingReferences };

        // Act
        (string text, uint removedCount, IReadOnlyList<string> leftUndone) = await file.OrganizeAsync(RemoveAndSort);

        // Assert
        Assert.Equal("using System;\nusing System.IO;\nclass C { }\n", text);
        Assert.Equal(0U, removedCount);
        Assert.Equal([reason], leftUndone);
    }

    /// <summary>Covers USINGS-011: warnings that the project treats as errors do not count, and neither do errors of another file.</summary>
    [Fact]
    public async Task OrganizeAsync_WhenOnlyWarningsOrOtherFilesAreWrong_ShouldRemove()
    {
        // Arrange
        UsingsFile file = new("using System.IO;\nclass C { int unused; }\n") { Warnings = ReportDiagnostic.Error, OtherText = "class D { Missing field; }" };

        // Act
        (string text, _, IReadOnlyList<string> leftUndone) = await file.OrganizeAsync(RemoveAndSort);

        // Assert
        Assert.Equal("class C { int unused; }\n", text);
        Assert.Empty(leftUndone);
    }

    /// <summary>Covers USINGS-010 and USINGS-011: a global directive is needed when another file uses it, also when that file has an error.</summary>
    [Theory]
    [InlineData("class D { StringBuilder s; }")]
    [InlineData("class D { StringBuilder s; Missing field; }")]
    public async Task OrganizeAsync_WhenTheDirectiveIsGlobal_ShouldLookAtTheWholeProject(string other)
    {
        // Arrange
        UsingsFile file = new("global using System.Text;\nglobal using System.IO;\n") { OtherText = other };

        // Act
        (string text, uint removedCount, IReadOnlyList<string> leftUndone) = await file.OrganizeAsync(RemoveAndSort);

        // Assert
        Assert.Equal("global using System.Text;\n", text);
        Assert.Equal(1U, removedCount);
        Assert.Empty(leftUndone);
    }

    /// <summary>Covers USINGS-013: with two projects a directive goes only when neither needs it.</summary>
    [Fact]
    public async Task OrganizeAsync_WhenAnotherProjectNeedsADirective_ShouldKeepIt()
    {
        // Arrange
        UsingsFile file = new("using System.IO;\nusing System.Text;\nclass C {\n#if X\n    StringBuilder s;\n#endif\n}\n") { SymbolsOfProjects = [[], ["X"]] };

        // Act
        (string text, uint removedCount, IReadOnlyList<string> leftUndone) = await file.OrganizeAsync(RemoveAndSort);

        // Assert
        Assert.Equal("using System.Text;\nclass C {\n#if X\n    StringBuilder s;\n#endif\n}\n", text);
        Assert.Equal(1U, removedCount);
        Assert.Empty(leftUndone);
    }

    /// <summary>Covers USINGS-013: what each of the projects does not need is needed by the other one.</summary>
    [Fact]
    public async Task OrganizeAsync_WhenEachProjectNeedsAnotherDirective_ShouldRemoveNone()
    {
        // Arrange
        string before = "using System.IO;\nusing System.Text;\nclass C {\n#if X\n    StringBuilder s;\n#else\n    Stream s;\n#endif\n}\n";
        UsingsFile file = new(before) { SymbolsOfProjects = [[], ["X"]] };

        // Act
        (string text, _, IReadOnlyList<string> leftUndone) = await file.OrganizeAsync(RemoveAndSort);

        // Assert
        Assert.Equal(before, text);
        Assert.Equal([UsingsLeftUndone.OtherProjects], leftUndone);
    }

    /// <summary>Covers USINGS-010: without the quick action that removes directives nothing is guessed.</summary>
    [Fact]
    public async Task OrganizeAsync_WhenThereIsNoQuickActionToRemove_ShouldThrow()
    {
        // Act
        Task Act() => new UsingsFile("using System.IO;\nclass C { }\n").AskAsync(RemoveAndSort, providers: new QuickActionProviders([], []), cancellationToken: TestContext.Current.CancellationToken);

        // Assert
        await Assert.ThrowsAsync<InvalidOperationException>(Act);
    }

    /// <summary>Covers USINGS-044.</summary>
    [Fact]
    public async Task OrganizeAsync_WhenItIsCancelled_ShouldThrow()
    {
        // Act
        Task Act() => new UsingsFile("using B;\nusing A;\n").AskAsync(Sort, cancellationToken: new CancellationToken(canceled: true));

        // Assert
        await Assert.ThrowsAnyAsync<OperationCanceledException>(Act);
    }

    /// <summary>Covers USINGS-044: 1,000 directives above many lines.</summary>
    [Fact]
    public async Task OrganizeAsync_WhenThereAreManyDirectives_ShouldSortThemAll()
    {
        // Arrange
        string[] sorted = [.. Enumerable.Range(1_000, 1_000).Select(number => $"using N{number};\n")];
        string code = "class C\n{\n" + string.Concat(Enumerable.Range(0, 20_000).Select(number => $"  int f{number};\n")) + "}\n";

        // Act
        (string text, _, _) = await new UsingsFile(string.Concat(sorted.Reverse()) + code).OrganizeAsync(Sort);

        // Assert
        Assert.Equal(string.Concat(sorted) + code, text);
    }
}
