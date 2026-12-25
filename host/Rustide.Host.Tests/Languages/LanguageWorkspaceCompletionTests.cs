using System.Text.RegularExpressions;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="LanguageWorkspace.CompleteAsync"/>, <see cref="LanguageWorkspace.DescribeCompletionAsync"/> and
/// <see cref="LanguageWorkspace.CommitCompletionAsync"/>: the host's part of specs/editor/completion-list.md, in a
/// document of a solution that references the framework. The host decides when a list opens and what it holds; the
/// frontend filters, sorts and selects, so these tests check membership and relations, not the order of entries.
/// </summary>
public sealed class LanguageWorkspaceCompletionTests(CompletionSolution solution) : IClassFixture<CompletionSolution>
{
    private static readonly CompletionTrigger Invoked = new CompletionTrigger.Invoked();

    public static TheoryData<string, string, string> TypedCharactersThatOpenTheList => new()
    {
        { "COMPLETION-001 first letter at the start of a statement", CompletionCode.InBody("        w$$"), "w" },
        { "COMPLETION-001 first letter on the right of an assignment", CompletionCode.InBody("        amount = w$$"), "w" },
        { "COMPLETION-001 first letter of an argument", CompletionCode.InBody("        Water(a$$);"), "a" },
        { "COMPLETION-002 dot after a local", CompletionCode.InBody("        Bed other = new Bed();\n        other.$$"), "." },
        { "COMPLETION-002 dot after a class name", CompletionCode.InBody("        Bed.$$"), "." },
        { "COMPLETION-002 dot after a string local", CompletionCode.InBody("        string text = \"\";\n        text.$$"), "." },
        { "COMPLETION-002 dot after an enum name", CompletionCode.InBody("        Season.$$"), "." },
        { "COMPLETION-002 dot after a keyword", CompletionCode.InBody("        int.$$"), "." },
        { "COMPLETION-003 space after new", CompletionCode.InBody("        Bed other = new $$"), " " },
        { "COMPLETION-004 space after = to an enum variable", CompletionCode.InBody("        Season next = $$"), " " },
        { "COMPLETION-005 open parenthesis after a method name", CompletionCode.InBody("        Water($$);"), "(" },
        { "COMPLETION-005 open bracket after an expression", CompletionCode.InBody("        int first = counts[$$];"), "[" },
        { "COMPLETION-006 first letter of an attribute name", CompletionCode.AmongMembers("    [M$$"), "M" },
        { "COMPLETION-007 first letter of a namespace after using", CompletionCode.BeforeUsings("using S$$"), "S" },
    };

    public static TheoryData<string, string, string> TypedCharactersThatDoNotOpenTheList => new()
    {
        { "COMPLETION-006 open bracket of an attribute list", CompletionCode.AmongMembers("    [$$"), "[" },
        { "COMPLETION-007 space after using", CompletionCode.BeforeUsings("using $$"), " " },
        { "COMPLETION-008 letter in a comment", CompletionCode.InBody("        // w$$"), "w" },
        { "COMPLETION-008 letter in a string", CompletionCode.InBody("        string text = \"w$$\";"), "w" },
        { "COMPLETION-008 digit in a number", CompletionCode.InBody("        amount = 3$$"), "3" },
        { "COMPLETION-008 name of a new local of a built-in type", CompletionCode.InBody("        int c$$"), "c" },
    };

    public static TheoryData<string, string> PlacesWhereCodeCanGo => new()
    {
        { "the start of a statement", CompletionCode.InBody("        $$") },
        { "inside an expression", CompletionCode.InBody("        int total = amount + $$;") },
        { "among the members of a class", CompletionCode.AmongMembers("    $$") },
        { "before the usings", CompletionCode.BeforeUsings("$$") },
    };

    [Theory]
    [MemberData(nameof(TypedCharactersThatOpenTheList))]
    public async Task CompleteAsync_WhenTheTypedCharacterOpensTheList_ShouldOfferEntries(string requirement, string marked, string character)
    {
        // Arrange
        OpenedText opened = solution.Open(marked);

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed(character));

        // Assert
        Assert.True(outcome is CompletionOutcome.Completed { Entries.Count: > 0 }, $"{requirement}: expected entries, got {Summary(outcome)}");
    }

    [Theory]
    [MemberData(nameof(TypedCharactersThatDoNotOpenTheList))]
    public async Task CompleteAsync_WhenTheTypedCharacterDoesNotOpenTheList_ShouldAnswerWithNoEntries(string requirement, string marked, string character)
    {
        // Arrange
        OpenedText opened = solution.Open(marked);

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed(character));

        // Assert
        Assert.True(outcome is CompletionOutcome.Completed { Entries.Count: 0 }, $"{requirement}: expected a list with no entries, got {Summary(outcome)}");
    }

    [Theory]
    [MemberData(nameof(PlacesWhereCodeCanGo))]
    public async Task CompleteAsync_WhenTheUserAsksForTheListWhereCodeCanGo_ShouldOfferEntries(string place, string marked)
    {
        // Arrange
        OpenedText opened = solution.Open(marked);

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, Invoked);

        // Assert
        Assert.True(outcome is CompletionOutcome.Completed { Entries.Count: > 0 }, $"{place}: expected entries, got {Summary(outcome)}");
    }

    /// <summary>Covers COMPLETION-009.</summary>
    [Fact]
    public async Task CompleteAsync_WhenTheUserNamesANewLocalOfAClassType_ShouldRequireSuggestionModeAndSuggestANameFromTheType()
    {
        // Arrange (COMPLETION-009)
        OpenedText opened = solution.Open(CompletionCode.InBody("        Bed b$$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed("b"));

        // Assert
        CompletionOutcome.Completed completed = CompletionResults.Completed(outcome);
        Assert.True(completed.IsSuggestionModeRequired);
        Assert.Contains("bed", completed.Entries.Select(entry => entry.DisplayText));
    }

    /// <summary>Covers COMPLETION-009.</summary>
    [Fact]
    public async Task CompleteAsync_WhenTheNameSuggestedForANewLocalIsTaken_ShouldSuggestAUniqueName()
    {
        // Arrange (COMPLETION-009)
        OpenedText opened = solution.Open(CompletionCode.InBody("        Bed bed = new Bed();\n        Bed b$$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed("b"));

        // Assert
        CompletionOutcome.Completed completed = CompletionResults.Completed(outcome);
        Assert.True(completed.IsSuggestionModeRequired);
        Assert.Contains("bed1", completed.Entries.Select(entry => entry.DisplayText));
    }

    /// <summary>Covers COMPLETION-080.</summary>
    [Fact]
    public async Task CompleteAsync_WhenTheUserStartsAStatement_ShouldNotRequireSuggestionMode()
    {
        // Arrange (COMPLETION-080: completion mode is the default)
        OpenedText opened = solution.Open(CompletionCode.InBody("        w$$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed("w"));

        // Assert
        Assert.False(CompletionResults.Completed(outcome).IsSuggestionModeRequired);
    }

    /// <summary>Covers COMPLETION-020.</summary>
    [Theory]
    [InlineData("parameter", "amount", "localOrParameter")]
    [InlineData("field", "_width", "field")]
    [InlineData("constant", "Depth", "constant")]
    [InlineData("property", "Width", "property")]
    [InlineData("event", "Soaked", "event")]
    [InlineData("method", "Water", "method")]
    [InlineData("class", "Bed", "class")]
    [InlineData("record class", "Crop", "class")]
    [InlineData("structure", "Spot", "structure")]
    [InlineData("record structure", "Pair", "structure")]
    [InlineData("interface", "IBed", "interface")]
    [InlineData("enum", "Season", "enum")]
    [InlineData("delegate", "Watered", "delegate")]
    [InlineData("namespace", "System", "namespace")]
    [InlineData("keyword", "goto", "keyword")]
    [InlineData("snippet", "cw", "snippet")]
    public async Task CompleteAsync_WhenAskedAtTheStartOfAStatement_ShouldOfferEachKindOfName(string kindName, string displayText, string kind)
    {
        // Arrange (COMPLETION-020)
        OpenedText opened = solution.Open(CompletionCode.InBody("        $$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, Invoked);

        // Assert
        Assert.True(
            CompletionResults.EntriesNamed(outcome, displayText).Any(entry => entry.Kind == kind),
            $"COMPLETION-020 {kindName}: expected a {kind} entry `{displayText}`, found {string.Join("; ", CompletionResults.EntriesNamed(outcome, displayText))}");
    }

    /// <summary>Covers COMPLETION-020.</summary>
    [Fact]
    public async Task CompleteAsync_WhenAskedForALocal_ShouldOfferItAsALocalOrParameter()
    {
        // Arrange (COMPLETION-020)
        OpenedText opened = solution.Open(CompletionCode.InBody("        int planted = 1;\n        $$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, Invoked);

        // Assert
        CompletionResults.EntryOf(outcome, "planted", "localOrParameter");
    }

    /// <summary>Covers COMPLETION-020.</summary>
    [Fact]
    public async Task CompleteAsync_WhenAMemberIsAccessed_ShouldOfferExtensionMethodsAndInheritedMembers()
    {
        // Arrange (COMPLETION-020)
        OpenedText opened = solution.Open(CompletionCode.InBody("        this.$$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed("."));

        // Assert
        CompletionResults.EntryOf(outcome, "Area", "extensionMethod");
        foreach (string inherited in new[] { "Equals", "GetHashCode", "GetType", "ToString" })
        {
            Assert.Contains(CompletionResults.EntriesNamed(outcome, inherited), entry => entry.Kind == "method");
        }
    }

    [Fact]
    public async Task CompleteAsync_WhenAnyListIsMade_ShouldNameEveryKindAndAccessibilityAsTheProtocolDoes()
    {
        // Arrange
        OpenedText opened = solution.Open(CompletionCode.InBody("        $$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, Invoked);

        // Assert
        IReadOnlyList<CompletionEntry> entries = CompletionResults.Completed(outcome).Entries;
        Assert.NotEmpty(entries);
        Assert.All(entries, entry => Assert.Contains(entry.Kind, CompletionEntryKinds.All));
        Assert.All(entries, entry => Assert.Contains(entry.Accessibility, CompletionResults.AccessibilityNames));
        Assert.All(entries, entry => Assert.False(string.IsNullOrEmpty(entry.DisplayText), entry.ToString()));
        Assert.All(entries, entry => Assert.False(string.IsNullOrEmpty(entry.FilterText), entry.ToString()));
    }

    /// <summary>Covers COMPLETION-021.</summary>
    [Fact]
    public async Task CompleteAsync_WhenAMethodHasOverloads_ShouldOfferItOnce()
    {
        // Arrange (COMPLETION-021)
        OpenedText opened = solution.Open(CompletionCode.InBody("        this.$$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed("."));

        // Assert
        CompletionEntry water = Assert.Single(CompletionResults.EntriesNamed(outcome, "Water"));
        Assert.Equal("method", water.Kind);
    }

    /// <summary>Covers COMPLETION-022.</summary>
    [Fact]
    public async Task CompleteAsync_WhenATypeIsGeneric_ShouldShowAngleBracketsAfterItsNameWithoutInsertingThem()
    {
        // Arrange (COMPLETION-022)
        OpenedText opened = solution.Open(CompletionCode.InBody("        $$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, Invoked);

        // Assert
        CompletionEntry list = CompletionResults.EntryOf(outcome, "List", "class");
        Assert.Equal("<>", list.DisplaySuffix);
        Assert.Equal("List", list.InsertionText);
        Assert.Equal("", CompletionResults.EntryOf(outcome, "Bed", "class").DisplaySuffix);
    }

    [Theory]
    [InlineData("COMPLETION-023 framework type", "StrBu", "StringBuilder", "System.Text")]
    [InlineData("COMPLETION-023 type of a referenced project", "Shel", "Shelf", "Models")]
    public async Task CompleteAsync_WhenATypeIsInANamespaceTheDocumentDoesNotImport_ShouldOfferItWithItsNamespace(
        string requirement,
        string word,
        string displayText,
        string namespaceName)
    {
        // Arrange
        OpenedText opened = solution.Open(CompletionCode.InBody($"        {word}$$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, Invoked);

        // Assert
        CompletionEntry entry = CompletionResults.EntryOf(outcome, displayText, "class");
        Assert.True(entry.IsFromUnimportedNamespace, requirement);
        Assert.Equal(namespaceName, entry.SecondaryText);
        Assert.Null(entry.InsertionText);
    }

    /// <summary>Covers COMPLETION-023.</summary>
    [Fact]
    public async Task CompleteAsync_WhenATypeIsInAnImportedNamespace_ShouldOfferItWithoutSecondaryText()
    {
        // Arrange (COMPLETION-023)
        OpenedText opened = solution.Open(CompletionCode.InBody("        Li$$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, Invoked);

        // Assert
        CompletionEntry list = CompletionResults.EntryOf(outcome, "List", "class");
        Assert.False(list.IsFromUnimportedNamespace);
        Assert.Equal("", list.SecondaryText);
    }

    /// <summary>Covers COMPLETION-024.</summary>
    [Fact]
    public async Task CompleteAsync_WhenASnippetIsOffered_ShouldShowItsTitleAsSecondaryText()
    {
        // Arrange (COMPLETION-024)
        OpenedText opened = solution.Open(CompletionCode.InBody("        $$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, Invoked);

        // Assert
        CompletionEntry snippet = CompletionResults.EntryOf(outcome, "cw", "snippet");
        Assert.Equal("Console.WriteLine", snippet.SecondaryText);
        Assert.Null(snippet.InsertionText);
    }

    /// <summary>Covers COMPLETION-025 and COMPLETION-121.</summary>
    [Theory]
    [InlineData("private method", "Secret", "method", "private")]
    [InlineData("private field", "_width", "field", "private")]
    [InlineData("protected field", "Guard", "field", "protected")]
    [InlineData("internal field", "Row", "field", "internal")]
    [InlineData("public method", "Water", "method", "public")]
    [InlineData("public class", "Bed", "class", "public")]
    public async Task CompleteAsync_WhenAMemberIsNotPublic_ShouldGiveItsAccessibility(string member, string displayText, string kind, string accessibility)
    {
        // Arrange (COMPLETION-025, COMPLETION-121)
        OpenedText opened = solution.Open(CompletionCode.InBody("        $$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, Invoked);

        // Assert
        Assert.True(accessibility == CompletionResults.EntryOf(outcome, displayText, kind).Accessibility, $"{member} `{displayText}` should be {accessibility}");
    }

    /// <summary>Covers COMPLETION-026.</summary>
    [Fact]
    public async Task CompleteAsync_WhenAnEnumNameIsFollowedByADot_ShouldOfferItsMembersByTheirOwnNames()
    {
        // Arrange (COMPLETION-026)
        OpenedText opened = solution.Open(CompletionCode.InBody("        Season.$$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed("."));

        // Assert
        IReadOnlyList<CompletionEntry> entries = CompletionResults.Completed(outcome).Entries;
        Assert.Equal(["Autumn", "Spring", "Summer", "Winter"], entries.Select(entry => entry.DisplayText).Order(StringComparer.Ordinal));
        Assert.All(entries, entry => Assert.Equal("enumMember", entry.Kind));
    }

    /// <summary>Covers COMPLETION-006.</summary>
    [Fact]
    public async Task CompleteAsync_WhenAnAttributeIsNamed_ShouldOfferTheAttributeClassWithoutItsSuffix()
    {
        // Arrange (COMPLETION-006)
        // The attribute list is on a nested class, as MarkerAttribute may only be applied to classes.
        OpenedText opened = solution.Open(CompletionCode.AmongMembers("    [M$$\n    private sealed class Nested;"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed("M"));

        // Assert
        CompletionEntry marker = CompletionResults.EntryOf(outcome, "Marker", "class");
        Assert.Equal("Marker", marker.InsertionText);
        Assert.Empty(CompletionResults.EntriesNamed(outcome, "MarkerAttribute"));
    }

    [Theory]
    [InlineData("COMPLETION-003 class of a local", "        Bed other = new $$", "Bed")]
    [InlineData("COMPLETION-003 record of a local", "        Crop crop = new $$", "Crop")]
    public async Task CompleteAsync_WhenASpaceFollowsNew_ShouldPreselectTheExpectedType(string requirement, string statement, string expectedType)
    {
        // Arrange
        OpenedText opened = solution.Open(CompletionCode.InBody(statement));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed(" "));

        // Assert
        CompletionEntry preselected = Assert.Single(CompletionResults.Completed(outcome).Entries, entry => entry.IsPreselected);
        Assert.True(expectedType == preselected.DisplayText, $"{requirement}: preselected {preselected}");
    }

    /// <summary>Covers COMPLETION-003.</summary>
    [Fact]
    public async Task CompleteAsync_WhenASpaceFollowsNewInAReturnStatement_ShouldPreselectTheReturnType()
    {
        // Arrange (COMPLETION-003)
        OpenedText opened = solution.Open(CompletionCode.InLocate("        return new $$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed(" "));

        // Assert
        Assert.Equal("Spot", Assert.Single(CompletionResults.Completed(outcome).Entries, entry => entry.IsPreselected).DisplayText);
    }

    /// <summary>Covers COMPLETION-004.</summary>
    [Fact]
    public async Task CompleteAsync_WhenASpaceFollowsTheAssignmentOfAnEnumVariable_ShouldPreselectTheEnumAndOfferItsQualifiedMembers()
    {
        // Arrange (COMPLETION-004)
        OpenedText opened = solution.Open(CompletionCode.InBody("        Season next = $$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed(" "));

        // Assert
        IReadOnlyList<CompletionEntry> entries = CompletionResults.Completed(outcome).Entries;
        Assert.Contains(entries, entry => entry.DisplayText == "Season" && entry.IsPreselected);
        foreach (string member in new[] { "Season.Spring", "Season.Summer", "Season.Autumn", "Season.Winter" })
        {
            Assert.Contains(entries, entry => entry.DisplayText == member);
        }
        Assert.Contains(entries, entry => entry.DisplayText == "amount");
    }

    /// <summary>Covers COMPLETION-030: the sort texts put the members in the order of their declaration, which is not the alphabetical one.</summary>
    [Fact]
    public async Task CompleteAsync_WhenAnEnumIsExpected_ShouldSortItsQualifiedMembersAsTheyAreDeclared()
    {
        // Arrange (COMPLETION-030)
        OpenedText opened = solution.Open(CompletionCode.InBody("        Season next = $$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed(" "));

        // Assert
        IEnumerable<string> members = CompletionResults.Completed(outcome).Entries
            .Where(entry => entry.DisplayText.StartsWith("Season.", StringComparison.Ordinal))
            .OrderBy(entry => entry.SortText, StringComparer.OrdinalIgnoreCase)
            .Select(entry => entry.DisplayText);
        Assert.Equal(["Season.Spring", "Season.Summer", "Season.Autumn", "Season.Winter"], members);
    }

    [Fact]
    public async Task CompleteAsync_WhenTextBeforeTheWordIsNotAscii_ShouldGiveTheWordInUtf16CodeUnits()
    {
        // Arrange
        OpenedText opened = solution.Open(CompletionCode.InBody("        // é𝄞 𝄞𝄞 ü\n        Wid$$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, Invoked);

        // Assert
        CompletionOutcome.Completed completed = CompletionResults.Completed(outcome);
        Assert.Equal(opened.Position - 3, completed.Start);
        Assert.Equal(opened.Position, completed.End);
        Assert.Equal("Wid", opened.Text[(int)completed.Start..(int)completed.End]);
    }

    /// <summary>Covers COMPLETION-065.</summary>
    [Fact]
    public async Task CompleteAsync_WhenTheCaretIsInsideAWord_ShouldGiveTheWholeWord()
    {
        // Arrange (the word around the caret, as the spec defines it; COMPLETION-065 replaces it whole)
        OpenedText opened = solution.Open(CompletionCode.InBody("        int size = Wi$$dth;"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, Invoked);

        // Assert
        CompletionOutcome.Completed completed = CompletionResults.Completed(outcome);
        Assert.Equal("Width", opened.Text[(int)completed.Start..(int)completed.End]);
    }

    [Fact]
    public async Task CompleteAsync_WhenADotWasJustTyped_ShouldGiveAnEmptyWordAtTheCaret()
    {
        // Arrange
        OpenedText opened = solution.Open(CompletionCode.InBody("        this.$$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, new CompletionTrigger.Typed("."));

        // Assert
        CompletionOutcome.Completed completed = CompletionResults.Completed(outcome);
        Assert.Equal(opened.Position, completed.Start);
        Assert.Equal(opened.Position, completed.End);
    }

    /// <summary>Covers COMPLETION-065.</summary>
    [Theory]
    [InlineData("type", "Bed")]
    [InlineData("method", "Water")]
    [InlineData("parameter", "amount")]
    [InlineData("generic type", "List")]
    [InlineData("keyword", "goto")]
    public async Task CompleteAsync_WhenAnEntryIsPlainText_ShouldGiveItsInsertionTextWithoutParentheses(string kindName, string displayText)
    {
        // Arrange (COMPLETION-065: committed locally, a method by its name only)
        OpenedText opened = solution.Open(CompletionCode.InBody("        $$"));

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, Invoked);

        // Assert
        IReadOnlyList<CompletionEntry> entries = CompletionResults.EntriesNamed(outcome, displayText);
        Assert.True(entries.Any(entry => entry.InsertionText == displayText), $"{kindName} `{displayText}`: {string.Join("; ", entries)}");
    }

    [Fact]
    public async Task CompleteAsync_WhenListsAreMadeOneAfterAnother_ShouldGiveEveryEntryAnIdUnusedInTheDocument()
    {
        // Arrange
        OpenedText opened = solution.Open(CompletionCode.InBody("        $$"));

        // Act
        CompletionOutcome first = await CompleteAsync(opened, Invoked);
        CompletionOutcome second = await CompleteAsync(opened, Invoked);

        // Assert
        uint[] firstIds = [.. CompletionResults.Completed(first).Entries.Select(entry => entry.Id)];
        uint[] secondIds = [.. CompletionResults.Completed(second).Entries.Select(entry => entry.Id)];
        Assert.Equal(firstIds.Length, firstIds.Distinct().Count());
        Assert.Equal(secondIds.Length, secondIds.Distinct().Count());
        Assert.Empty(firstIds.Intersect(secondIds));
    }

    [Fact]
    public async Task CompleteAsync_WhenTheDocumentIsNotOpen_ShouldAnswerCancelled()
    {
        // Arrange
        string path = Path.Combine(Path.GetTempPath(), "rustide-host-tests-never-opened", "Never.cs");

        // Act
        CompletionOutcome outcome = await solution.Workspace.CompleteAsync(path, 1, 0, Invoked, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<CompletionOutcome.Cancelled>(outcome);
    }

    [Fact]
    public async Task CompleteAsync_WhenTheVersionIsNotTheDocumentsVersion_ShouldAnswerCancelled()
    {
        // Arrange
        OpenedText opened = solution.Open(CompletionCode.InBody("        $$"));

        // Act
        CompletionOutcome outcome = await solution.Workspace.CompleteAsync(
            solution.DocumentPath,
            opened.Version + 1,
            opened.Position,
            Invoked,
            TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<CompletionOutcome.Cancelled>(outcome);
    }

    [Fact]
    public async Task CompleteAsync_WhenThePositionIsAfterTheText_ShouldAnswerFailed()
    {
        // Arrange
        OpenedText opened = solution.Open(CompletionCode.InBody("        $$"));

        // Act
        CompletionOutcome outcome = await solution.Workspace.CompleteAsync(
            solution.DocumentPath,
            opened.Version,
            (uint)opened.Text.Length + 1,
            Invoked,
            TestContext.Current.CancellationToken);

        // Assert
        CompletionOutcome.Failed failed = Assert.IsType<CompletionOutcome.Failed>(outcome);
        Assert.False(string.IsNullOrWhiteSpace(failed.Message));
    }

    [Fact]
    public async Task CompleteAsync_WhenThePositionIsTheEndOfTheText_ShouldAnswerWithAList()
    {
        // Arrange: the boundary of the position, which may be the text's length.
        OpenedText opened = solution.Open(CompletionCode.Garden + "$$");

        // Act
        CompletionOutcome outcome = await CompleteAsync(opened, Invoked);

        // Assert
        Assert.IsType<CompletionOutcome.Completed>(outcome);
    }

    [Fact]
    public async Task CompleteAsync_WhenCancelledBeforeItStarts_ShouldAnswerCancelled()
    {
        // Arrange
        OpenedText opened = solution.Open(CompletionCode.InBody("        $$"));
        using CancellationTokenSource cancellation = new();
        await cancellation.CancelAsync();

        // Act
        CompletionOutcome outcome = await solution.Workspace.CompleteAsync(solution.DocumentPath, opened.Version, opened.Position, Invoked, cancellation.Token);

        // Assert
        Assert.IsType<CompletionOutcome.Cancelled>(outcome);
    }

    /// <summary>Covers COMPLETION-143.</summary>
    [Theory]
    [InlineData("return type", "Bed", "type.class")]
    [InlineData("method name", "Plant", "method")]
    [InlineData("keyword type", "int", "keyword")]
    [InlineData("parameter", "width", "variable.parameter")]
    [InlineData("enum type", "Season", "type.enum")]
    [InlineData("other parameter", "season", "variable.parameter")]
    public async Task DescribeCompletionAsync_WhenTheEntryIsAMethod_ShouldColorEachPieceOfItsSignatureAsCode(string piece, string text, string classification)
    {
        // Arrange (COMPLETION-143): Bed Bed.Plant(int width, Season season)
        CompletionEntry plant = await EntryAtStatementStartAsync("Plant", "method");

        // Act
        CompletionDescriptionOutcome outcome = await solution.Workspace.DescribeCompletionAsync(solution.DocumentPath, plant.Id, TestContext.Current.CancellationToken);

        // Assert
        Assert.Contains("Plant", CompletionResults.LinesOf(outcome)[0], StringComparison.Ordinal);
        IReadOnlyList<string?> classifications = CompletionResults.ClassificationsInFirstLine(outcome, text);
        Assert.True(classifications.All(found => found == classification), $"COMPLETION-143 {piece}: `{text}` should be {classification}, not {string.Join(", ", classifications)}");
    }

    /// <summary>Covers COMPLETION-143.</summary>
    [Fact]
    public async Task DescribeCompletionAsync_WhenAnyEntryIsDescribed_ShouldUseOnlySharedClassificationNames()
    {
        // Arrange (COMPLETION-143)
        CompletionEntry plant = await EntryAtStatementStartAsync("Plant", "method");

        // Act
        CompletionDescriptionOutcome outcome = await solution.Workspace.DescribeCompletionAsync(solution.DocumentPath, plant.Id, TestContext.Current.CancellationToken);

        // Assert
        IReadOnlyList<DescriptionPart> parts = CompletionResults.PartsOf(outcome);
        Assert.NotEmpty(parts);
        Assert.All(parts.Select(part => part.Classification).OfType<string>(), classification => Assert.Contains(classification, SharedClassificationNames.All));
        Assert.Contains(parts, part => part.Classification is null || part.Classification == "punctuation");
    }

    /// <summary>Covers COMPLETION-143.</summary>
    [Fact]
    public async Task DescribeCompletionAsync_WhenAMethodHasOverloadsAndASummary_ShouldCountTheOthersAndGiveTheSummaryOnItsOwnLine()
    {
        // Arrange (COMPLETION-143)
        CompletionEntry water = await EntryAtStatementStartAsync("Water", "method");

        // Act
        CompletionDescriptionOutcome outcome = await solution.Workspace.DescribeCompletionAsync(solution.DocumentPath, water.Id, TestContext.Current.CancellationToken);

        // Assert
        string[] lines = CompletionResults.LinesOf(outcome);
        Assert.Contains("Water", lines[0], StringComparison.Ordinal);
        Assert.Matches(new Regex(@"\+\s*2\s+overloads"), lines[0]);
        Assert.Contains("Gives the bed water.", lines.Skip(1).Select(line => line.Trim()));
        DescriptionPart summary = Assert.Single(CompletionResults.PartsOf(outcome), part => part.Text.Contains("Gives the bed water.", StringComparison.Ordinal));
        Assert.Null(summary.Classification);
    }

    [Theory]
    [InlineData("COMPLETION-144 local", "        Bed planted = null;\n        $$", "planted", "localOrParameter", "(local variable)", "planted")]
    [InlineData("COMPLETION-144 type", "        $$", "Bed", "class", "class", "App.Bed")]
    [InlineData("COMPLETION-144 enum", "        $$", "Season", "enum", "enum", "App.Season")]
    [InlineData("COMPLETION-144 namespace", "        $$", "System", "namespace", "namespace", "System")]
    [InlineData("COMPLETION-144 keyword", "        $$", "goto", "keyword", "goto", "Keyword")]
    public async Task DescribeCompletionAsync_WhenTheEntryIsOfAKindWithAPrefix_ShouldStartWithItsPrefix(
        string requirement,
        string statements,
        string displayText,
        string kind,
        string prefix,
        string name)
    {
        // Arrange
        OpenedText opened = solution.Open(CompletionCode.InBody(statements));
        CompletionEntry entry = CompletionResults.EntryOf(await CompleteAsync(opened, Invoked), displayText, kind);

        // Act
        CompletionDescriptionOutcome outcome = await solution.Workspace.DescribeCompletionAsync(solution.DocumentPath, entry.Id, TestContext.Current.CancellationToken);

        // Assert
        string firstLine = CompletionResults.LinesOf(outcome)[0];
        Assert.True(firstLine.StartsWith(prefix, StringComparison.Ordinal), $"{requirement}: `{firstLine}` should start with `{prefix}`");
        Assert.True(firstLine.Contains(name, StringComparison.OrdinalIgnoreCase), $"{requirement}: `{firstLine}` should name `{name}`");
    }

    /// <summary>Covers COMPLETION-144.</summary>
    [Fact]
    public async Task DescribeCompletionAsync_WhenTheEntryIsAnExtensionMethod_ShouldSayItIsAnExtension()
    {
        // Arrange (COMPLETION-144)
        OpenedText opened = solution.Open(CompletionCode.InBody("        this.$$"));
        CompletionEntry area = CompletionResults.EntryOf(await CompleteAsync(opened, new CompletionTrigger.Typed(".")), "Area", "extensionMethod");

        // Act
        CompletionDescriptionOutcome outcome = await solution.Workspace.DescribeCompletionAsync(solution.DocumentPath, area.Id, TestContext.Current.CancellationToken);

        // Assert
        string firstLine = CompletionResults.LinesOf(outcome)[0];
        Assert.StartsWith("(extension)", firstLine, StringComparison.Ordinal);
        Assert.Equal(["method.extension"], CompletionResults.ClassificationsInFirstLine(outcome, "Area"));
    }

    /// <summary>Covers COMPLETION-144.</summary>
    [Fact]
    public async Task DescribeCompletionAsync_WhenTheEntryIsAnEnumMember_ShouldGiveItsValue()
    {
        // Arrange (COMPLETION-144)
        OpenedText opened = solution.Open(CompletionCode.InBody("        Season.$$"));
        CompletionEntry autumn = CompletionResults.EntryOf(await CompleteAsync(opened, new CompletionTrigger.Typed(".")), "Autumn", "enumMember");

        // Act
        CompletionDescriptionOutcome outcome = await solution.Workspace.DescribeCompletionAsync(solution.DocumentPath, autumn.Id, TestContext.Current.CancellationToken);

        // Assert
        string firstLine = CompletionResults.LinesOf(outcome)[0];
        Assert.Matches(new Regex(@"Season\.Autumn\s*=\s*2"), firstLine);
        Assert.Equal(["enum-member"], CompletionResults.ClassificationsInFirstLine(outcome, "Autumn"));
    }

    /// <summary>Covers COMPLETION-145.</summary>
    [Fact]
    public async Task DescribeCompletionAsync_WhenTheEntryIsASnippet_ShouldGiveItsTitleAndALineAboutTheSnippet()
    {
        // Arrange (COMPLETION-145)
        CompletionEntry snippet = await EntryAtStatementStartAsync("cw", "snippet");

        // Act
        CompletionDescriptionOutcome outcome = await solution.Workspace.DescribeCompletionAsync(solution.DocumentPath, snippet.Id, TestContext.Current.CancellationToken);

        // Assert
        string[] lines = [.. CompletionResults.LinesOf(outcome).Where(line => line.Trim().Length > 0)];
        Assert.Equal("Console.WriteLine", lines[0].Trim());
        Assert.True(lines.Length >= 2, $"expected a line about the snippet after its title: {string.Join(" | ", lines)}");
    }

    [Fact]
    public async Task DescribeCompletionAsync_WhenTheEntryIsFromAListThatWasReplaced_ShouldAnswerCancelled()
    {
        // Arrange
        CompletionEntry stale = await EntryAtStatementStartAsync("Water", "method");
        await EntryAtStatementStartAsync("Water", "method");

        // Act
        CompletionDescriptionOutcome outcome = await solution.Workspace.DescribeCompletionAsync(solution.DocumentPath, stale.Id, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<CompletionDescriptionOutcome.Cancelled>(outcome);
    }

    [Fact]
    public async Task DescribeCompletionAsync_WhenTheDocumentIsNotOpen_ShouldAnswerCancelled()
    {
        // Arrange
        string path = Path.Combine(Path.GetTempPath(), "rustide-host-tests-never-opened", "Never.cs");

        // Act
        CompletionDescriptionOutcome outcome = await solution.Workspace.DescribeCompletionAsync(path, 1, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<CompletionDescriptionOutcome.Cancelled>(outcome);
    }

    /// <summary>Covers COMPLETION-023.</summary>
    [Fact]
    public async Task CommitCompletionAsync_WhenTheTypeIsFromANamespaceNotImported_ShouldInsertItsNameAndAddTheUsingInSortedPosition()
    {
        // Arrange (COMPLETION-023)
        OpenedText opened = solution.Open(CompletionCode.InBody("        StrBu$$"));
        CompletionEntry builder = CompletionResults.EntryOf(await CompleteAsync(opened, Invoked), "StringBuilder", "class");

        // Act
        CompletionCommitOutcome outcome = await solution.Workspace.CommitCompletionAsync(solution.DocumentPath, opened.Version, builder.Id, null, TestContext.Current.CancellationToken);

        // Assert
        CompletionCommitOutcome.Committed committed = Assert.IsType<CompletionCommitOutcome.Committed>(outcome);
        string edited = CompletionResults.Apply(opened.Text, committed.Edits);
        string[] lines = edited.Split('\n');
        int generic = Array.IndexOf(lines, "using System.Collections.Generic;");
        int text = Array.IndexOf(lines, "using System.Text;");
        int threading = Array.IndexOf(lines, "using System.Threading;");
        Assert.True(generic >= 0 && generic < text && text < threading, $"the using should be added between the others, in sorted order:\n{edited}");
        Assert.Single(lines, line => line == "using System.Text;");
        Assert.Contains("        StringBuilder\n", edited, StringComparison.Ordinal);
        Assert.DoesNotContain("StrBu\n", edited, StringComparison.Ordinal);
        int caret = CompletionResults.CaretAfter(committed.Edits, committed.Caret);
        Assert.Equal("StringBuilder", edited[(caret - "StringBuilder".Length)..caret]);
    }

    /// <summary>Covers COMPLETION-023: Roslyn shares its items for types that are not imported between all lists of the process.</summary>
    [Fact]
    public async Task CommitCompletionAsync_WhenAListWasMadeElsewhereMeanwhile_ShouldStillReplaceTheWordAtTheCaret()
    {
        // Arrange (COMPLETION-023)
        OpenedText opened = solution.Open(CompletionCode.InBody("        StrBu$$"));
        CompletionEntry builder = CompletionResults.EntryOf(await CompleteAsync(opened, Invoked), "StringBuilder", "class");
        (string otherText, uint otherPosition) = CompletionCode.WithoutCaret("namespace Models;\n\npublic class Shelf\n{\n    void Fill()\n    {\n        $$\n    }\n}\n");
        solution.Workspace.OpenDocument(solution.OtherDocumentPath, 1, otherText);
        CompletionOutcome elsewhere = await solution.Workspace.CompleteAsync(solution.OtherDocumentPath, 1, otherPosition, Invoked, TestContext.Current.CancellationToken);
        CompletionResults.EntryOf(elsewhere, "StringBuilder", "class");

        // Act
        CompletionCommitOutcome outcome = await solution.Workspace.CommitCompletionAsync(solution.DocumentPath, opened.Version, builder.Id, null, TestContext.Current.CancellationToken);

        // Assert
        CompletionCommitOutcome.Committed committed = Assert.IsType<CompletionCommitOutcome.Committed>(outcome);
        string edited = CompletionResults.Apply(opened.Text, committed.Edits);
        Assert.Contains("        StringBuilder\n", edited, StringComparison.Ordinal);
        Assert.DoesNotContain("StrBu\n", edited, StringComparison.Ordinal);
    }

    /// <summary>Covers COMPLETION-068.</summary>
    [Fact]
    public async Task CommitCompletionAsync_WhenTheEntryIsASnippet_ShouldExpandItWithTheCaretInside()
    {
        // Arrange (COMPLETION-068)
        OpenedText opened = solution.Open(CompletionCode.InBody("        cw$$"));
        CompletionEntry snippet = CompletionResults.EntryOf(await CompleteAsync(opened, Invoked), "cw", "snippet");

        // Act
        CompletionCommitOutcome outcome = await solution.Workspace.CommitCompletionAsync(solution.DocumentPath, opened.Version, snippet.Id, null, TestContext.Current.CancellationToken);

        // Assert
        CompletionCommitOutcome.Committed committed = Assert.IsType<CompletionCommitOutcome.Committed>(outcome);
        string edited = CompletionResults.Apply(opened.Text, committed.Edits);
        Assert.Contains("Console.WriteLine(", edited, StringComparison.Ordinal);
        Assert.DoesNotContain("        cw\n", edited, StringComparison.Ordinal);
        int caret = CompletionResults.CaretAfter(committed.Edits, committed.Caret);
        Assert.Equal("Console.WriteLine(", edited[(caret - "Console.WriteLine(".Length)..caret]);
    }

    [Fact]
    public async Task CommitCompletionAsync_WhenTheEntryIsFromAListThatWasReplaced_ShouldAnswerCancelled()
    {
        // Arrange
        OpenedText opened = solution.Open(CompletionCode.InBody("        StrBu$$"));
        CompletionEntry stale = CompletionResults.EntryOf(await CompleteAsync(opened, Invoked), "StringBuilder", "class");
        CompletionEntry latest = CompletionResults.EntryOf(await CompleteAsync(opened, Invoked), "StringBuilder", "class");

        // Act
        CompletionCommitOutcome staleOutcome = await solution.Workspace.CommitCompletionAsync(solution.DocumentPath, opened.Version, stale.Id, null, TestContext.Current.CancellationToken);
        CompletionCommitOutcome latestOutcome = await solution.Workspace.CommitCompletionAsync(solution.DocumentPath, opened.Version, latest.Id, null, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<CompletionCommitOutcome.Cancelled>(staleOutcome);
        Assert.IsType<CompletionCommitOutcome.Committed>(latestOutcome);
    }

    /// <summary>Covers COMPLETION-183.</summary>
    [Fact]
    public async Task CommitCompletionAsync_WhenTheDocumentHasChangedSinceTheListAndItsVersionIsNamed_ShouldAnswerWithTheEdits()
    {
        // Arrange (COMPLETION-183)
        OpenedText opened = solution.Open(CompletionCode.InBody("        StrBu$$"));
        CompletionEntry builder = CompletionResults.EntryOf(await CompleteAsync(opened, Invoked), "StringBuilder", "class");
        uint end = (uint)opened.Text.Length;
        solution.Change(new DocumentChange(end, end, "\n"));

        // Act
        CompletionCommitOutcome outcome = await solution.Workspace.CommitCompletionAsync(solution.DocumentPath, opened.Version, builder.Id, null, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<CompletionCommitOutcome.Committed>(outcome);
    }

    [Fact]
    public async Task CommitCompletionAsync_WhenTheDocumentIsNotOpen_ShouldAnswerCancelled()
    {
        // Arrange
        string path = Path.Combine(Path.GetTempPath(), "rustide-host-tests-never-opened", "Never.cs");

        // Act
        CompletionCommitOutcome outcome = await solution.Workspace.CommitCompletionAsync(path, 1, 1, null, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<CompletionCommitOutcome.Cancelled>(outcome);
    }

    [Fact]
    public async Task CommitCompletionAsync_WhenTheEntryIdIsInNoList_ShouldAnswerCancelled()
    {
        // Arrange
        OpenedText opened = solution.Open(CompletionCode.InBody("        StrBu$$"));
        IReadOnlyList<CompletionEntry> entries = CompletionResults.Completed(await CompleteAsync(opened, Invoked)).Entries;
        uint unused = entries.Max(entry => entry.Id) + 1_000_000;

        // Act
        CompletionCommitOutcome outcome = await solution.Workspace.CommitCompletionAsync(solution.DocumentPath, opened.Version, unused, null, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<CompletionCommitOutcome.Cancelled>(outcome);
    }

    private static string Summary(CompletionOutcome outcome) => outcome switch
    {
        CompletionOutcome.Completed completed => $"{completed.Entries.Count} entries: {string.Join(", ", completed.Entries.Take(10).Select(entry => entry.DisplayText))}",
        _ => outcome.ToString(),
    };

    private Task<CompletionOutcome> CompleteAsync(OpenedText opened, CompletionTrigger trigger) =>
        solution.Workspace.CompleteAsync(solution.DocumentPath, opened.Version, opened.Position, trigger, TestContext.Current.CancellationToken);

    private async Task<CompletionEntry> EntryAtStatementStartAsync(string displayText, string kind)
    {
        OpenedText opened = solution.Open(CompletionCode.InBody("        $$"));
        return CompletionResults.EntryOf(await CompleteAsync(opened, Invoked), displayText, kind);
    }
}
