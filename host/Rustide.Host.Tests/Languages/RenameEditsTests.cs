using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for <see cref="RenameEdits"/>, <see cref="RenamedName"/> and <see cref="RenamedPositions"/>.</summary>
public sealed class RenameEditsTests
{
    /// <summary>Covers RENAME-017 and RENAME-029: one edit for each name, with what is written directly beside it, and others for other names that are written in full.</summary>
    [Theory]
    [InlineData("nothing", "Basket a;", "Basket a;", "")]
    [InlineData("names side by side", "Basket Basket,Basket", "Crate Crate,Crate", "0-6 Crate|7-13 Crate|14-20 Crate")]
    [InlineData("a name that stays", "Basket(1); Basket(2);", "Basket(1); Crate(2);", "11-17 Crate")]
    [InlineData("a line whose new text is the next line", "class Basket { }\nclass Crate { }\n", "class Crate { }\nclass Crate { }\n", "6-12 Crate")]
    [InlineData("a name with its sign", "int @Basket;", "int Crate;", "4-11 Crate")]
    [InlineData("a name that gets its sign", "int Basket;", "int @Crate;", "4-10 @Crate")]
    [InlineData("a name written in full", "{ Basket = 1; }", "{ this.Crate = 1; }", "2-8 this.Crate")]
    [InlineData("a name in brackets", "x + Basket;", "x + (a.Crate);", "4-10 (a.Crate)")]
    [InlineData("another name written in full", "Crate = Basket;", "this.Crate = Crate;", "0-0 this.|8-14 Crate")]
    [InlineData("a call written in another form", "a.Basket(1);", "E.Crate(a, 1);", "0-1 E|2-8 Crate|9-9 a, ")]
    [InlineData("at the end", "Basket", "Crate", "0-6 Crate")]
    [InlineData("characters of two units", "\uD834\uDD1E Basket", "\uD834\uDD1E Crate", "3-9 Crate")]
    public void Of_WhenNamesChange_ShouldMakeAnEditForEach(string testCase, string before, string after, string expected)
    {
        // Act
        IReadOnlyList<RenameEdit> edits = RenameEdits.Of(before, after, new RenamedName("Basket"), new RenamedName("Crate"), _ => RenamePlaceKind.Code);

        // Assert
        string described = string.Join("|", edits.Select(edit => $"{edit.Span.Start}-{edit.Span.End} {edit.Text}"));
        Assert.True(described == expected, $"{testCase}: {described}");
        Assert.Equal(after, Applied(before, edits));
        Assert.All(edits, edit => Assert.True(edit.NameOffset is not { } offset || edit.Text[offset..].TrimStart('@').StartsWith("Crate", StringComparison.Ordinal), testCase));
    }

    /// <summary>Covers RENAME-029: two texts with little in common still give edits that make the one of the other.</summary>
    [Fact]
    public void Of_WhenTheTextsHaveLittleInCommon_ShouldStillMakeTheOther()
    {
        // Arrange
        string before = "Basket " + string.Concat(Enumerable.Range(0, 2_000).Select(index => $"a{index} "));
        string after = "Crate " + string.Concat(Enumerable.Range(0, 2_000).Select(index => $"b{index} "));

        // Act
        IReadOnlyList<RenameEdit> edits = RenameEdits.Of(before, after, new RenamedName("Basket"), new RenamedName("Crate"), _ => RenamePlaceKind.Code);

        // Assert
        Assert.Equal(after, Applied(before, edits));
        Assert.NotEmpty(edits);
    }

    /// <summary>Covers RENAME-027: the ways to write the name of an attribute, and no others.</summary>
    [Theory]
    [InlineData("MarkAttribute", "MarkAttribute", true)]
    [InlineData("MarkAttribute", "Mark", true)]
    [InlineData("MarkAttribute", "@Mark", true)]
    [InlineData("Mark", "MarkAttribute", false)]
    [InlineData("Attribute", "", false)]
    [InlineData("Attribute", "Attribute", true)]
    [InlineData("Mark", "mark", false)]
    public void IsWrittenAs_WhenAskedAboutAWord_ShouldKnowTheFormsOfTheName(string name, string word, bool expected) =>
        Assert.Equal(expected, new RenamedName(name).IsWrittenAs(word));

    /// <summary>Covers RENAME-031: positions are mapped over edits in both directions, and one in a new name is that name's old place.</summary>
    [Fact]
    public void Positions_WhenEditsChangeLengths_ShouldMapBothWays()
    {
        // Arrange
        const string Before = "Crate = Basket; end";
        const string After = "this.Crate = Crate; end";
        RenamedPositions positions = new(RenameEdits.Of(Before, After, new RenamedName("Basket"), new RenamedName("Crate"), _ => RenamePlaceKind.Code));

        // Act
        int name = positions.After(0);
        int end = positions.After(Before.IndexOf("end", StringComparison.Ordinal));
        TextSpan renamed = positions.Before(TextSpan.FromBounds(13, 18));
        TextSpan unchanged = positions.Before(TextSpan.FromBounds(5, 10));
        TextSpan last = positions.Before(TextSpan.FromBounds(20, 23));

        // Assert
        Assert.Equal(5, name);
        Assert.Equal(After.IndexOf("end", StringComparison.Ordinal), end);
        Assert.Equal(TextSpan.FromBounds(8, 14), renamed);
        Assert.Equal(TextSpan.FromBounds(0, 5), unchanged);
        Assert.Equal(TextSpan.FromBounds(16, 19), last);
        Assert.True(positions.HasNameAt(13));
        Assert.False(positions.HasNameAt(5));
    }

    private static string Applied(string text, IEnumerable<RenameEdit> edits) =>
        SourceText.From(text).WithChanges(edits.Select(edit => new TextChange(edit.Span, edit.Text))).ToString();
}
