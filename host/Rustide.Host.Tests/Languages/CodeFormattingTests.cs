using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for <see cref="CodeFormatting"/>, through <see cref="LanguageWorkspace.FormatAsync"/> with a document in no project.</summary>
public sealed class CodeFormattingTests
{
    // Where the caret is in marked code, directly behind what was typed.
    private const char Caret = '¦';

    /// <summary>Covers FORMAT-010: a brace or a semicolon formats the whole statement that it ends, also one around it without braces.</summary>
    [Theory]
    [InlineData("a statement below an `if`", ";", "int  a=1;\n        if(first>1)\n            first=2;¦", "int  a=1;\n        if (first > 1)\n            first = 2;")]
    [InlineData("a statement below an `else`", ";", "if(first>1)\n            first=2;\n        else\n            first=3;¦", "if (first > 1)\n            first = 2;\n        else\n            first = 3;")]
    [InlineData("the block of an `else`", "}", "int  a=1;\n        if(first>1) { }\n        else {\n first=3;\n }¦", "int  a=1;\n        if (first > 1) { }\n        else\n        {\n            first = 3;\n        }")]
    [InlineData("a statement in a block", ";", "if(first>1) {\n            first=2;¦\n        }", "if(first>1) {\n            first = 2;\n        }")]
    public async Task FormatAsync_WhenACharacterEndsAStatement_ShouldFormatAllOfIt(string testCase, string character, string marked, string after)
    {
        // Act
        string formatted = await FormatTypedAsync(character, InBody(marked));

        // Assert
        Assert.True(InBody(after) == formatted, $"{testCase}: {formatted}");
    }

    /// <summary>Covers FORMAT-010: the line of the caret keeps the indentation that the editor gave it.</summary>
    [Fact]
    public async Task FormatAsync_WhenEnterIsTypedBetweenBraces_ShouldLeaveTheLineOfTheCaret()
    {
        // Act
        string formatted = await FormatTypedAsync("\n", InBody("if (first > 1) {\n            ¦\n        }"));

        // Assert
        Assert.Equal(InBody("if (first > 1)\n        {\n            \n        }"), formatted);
    }

    /// <summary>Covers FORMAT-021: another character before the place formats nothing.</summary>
    [Theory]
    [InlineData(";", "first=1¦;")]
    [InlineData("}", "first=1;¦")]
    [InlineData("{", "if(first>1) { }¦")]
    [InlineData("\n", "if(first>1) { ¦ }")]
    public async Task FormatAsync_WhenAnotherCharacterIsBeforeThePlace_ShouldReturnNoEdits(string character, string marked)
    {
        // Act
        string formatted = await FormatTypedAsync(character, InBody(marked));

        // Assert
        Assert.Equal(InBody(marked).Replace($"{Caret}", "", StringComparison.Ordinal), formatted);
    }

    /// <summary>Covers FORMAT-021: a character at the very beginning of the text is another one as well.</summary>
    [Fact]
    public async Task FormatAsync_WhenNothingIsBeforeThePlace_ShouldReturnNoEdits()
    {
        // Act
        string[] formatted = [await FormatTypedAsync(";", "¦class  Use;"), await FormatTypedAsync("\n", "  ¦class  Use;")];

        // Assert
        Assert.Equal(["class  Use;", "  class  Use;"], formatted);
    }

    /// <summary>Covers FORMAT-021.</summary>
    [Fact]
    public async Task FormatAsync_WhenTheLineEndingIsNoneOfTheThree_ShouldFail()
    {
        // Act
        FormatOutcome outcome = await FormatAsync(SampleCode.LoosePath, "class  Use;\n", new FormatScope.Document(), "\n\r");

        // Assert
        Assert.False(string.IsNullOrWhiteSpace(Assert.IsType<FormatOutcome.Failed>(outcome).Message));
    }

    /// <summary>Covers FORMAT-007: only the first line of a comment over several lines moves, and nothing in a string.</summary>
    [Theory]
    [InlineData("a comment", "/* one\n  two=2\n */\n        first = 1;", "    /* one\n  two=2\n */\n        first = 1;")]
    [InlineData("a raw string", "string  text = \"\"\"\n      a  =b\n      \"\"\";", "    string text = \"\"\"\n      a  =b\n      \"\"\";")]
    [InlineData("a string with a place for code", "string  text = $\"a  {first}  b\";", "    string text = $\"a  {first}  b\";")]
    public async Task FormatAsync_WhenTextOverSeveralLinesMoves_ShouldKeepItsOtherLines(string testCase, string before, string after)
    {
        // Arrange
        string text = $"class Use\n{{\n    void Read(int first)\n    {{\n    {before}\n    }}\n}}\n";
        string expected = $"class Use\n{{\n    void Read(int first)\n    {{\n    {after}\n    }}\n}}\n";

        // Act
        FormatOutcome outcome = await FormatAsync(SampleCode.LoosePath, text, new FormatScope.Document());

        // Assert
        string formatted = Applied(text, outcome);
        Assert.True(expected == formatted, $"{testCase}: {formatted}");
    }

    /// <summary>Covers FORMAT-022: a space that does not break a line stays, and the rest is formatted.</summary>
    [Fact]
    public async Task FormatAsync_WhenASpaceDoesNotBreakALine_ShouldKeepItAndFormatTheRest()
    {
        // Arrange
        string text = InBody("int\u00a0 a = 1;\n        first=2;");

        // Act
        FormatOutcome outcome = await FormatAsync(SampleCode.LoosePath, text, new FormatScope.Document());

        // Assert
        string formatted = Applied(text, outcome);
        Assert.Contains('\u00a0', formatted);
        Assert.Contains("        first = 2;\n", formatted, StringComparison.Ordinal);
    }

    /// <summary>Covers FORMAT-010: the first line that was pasted gets its indentation although the spaces before it were there already.</summary>
    [Fact]
    public async Task FormatAsync_WhenCodeIsPastedBehindTooMuchIndentation_ShouldIndentItsFirstLine()
    {
        // Arrange
        string text = InBody("first = 1;\n                first=2;\n        first = 3;");
        int start = text.IndexOf("first=2;", StringComparison.Ordinal);

        // Act
        FormatOutcome outcome = await FormatAsync(SampleCode.LoosePath, text, new FormatScope.Pasted((uint)start, (uint)start + 8));

        // Assert
        Assert.Equal(InBody("first = 1;\n        first = 2;\n        first = 3;"), Applied(text, outcome));
    }

    /// <summary>Covers FORMAT-009: the <c>.editorconfig</c> files count as they are now, also for a file in no project, up to one that ends the search.</summary>
    [Fact]
    public async Task FormatAsync_WhenAnEditorConfigChanges_ShouldFollowItAsItIsNow()
    {
        // Arrange
        DirectoryInfo folder = Directory.CreateTempSubdirectory("rustide-formatting-");
        try
        {
            string file = Path.Combine(folder.FullName, ".editorconfig");
            string path = Path.Combine(folder.FullName, "Use.cs");
            string text = InBody("if (first>0) { }");
            await File.WriteAllTextAsync(file, "root = true\n[*.cs]\nindent_size = 2\ncsharp_space_after_keywords_in_control_flow_statements = false\n", TestContext.Current.CancellationToken);
            string first = Applied(text, await FormatAsync(path, text, new FormatScope.Document()));
            await File.WriteAllTextAsync(file, "root = true\n", TestContext.Current.CancellationToken);

            // Act
            string second = Applied(text, await FormatAsync(path, text, new FormatScope.Document()));

            // Assert
            Assert.Equal(InBody("if(first > 0) { }"), first);
            Assert.Equal(InBody("if (first > 0) { }"), second);
        }
        finally
        {
            folder.Delete(recursive: true);
        }
    }

    private static string InBody(string statements) => $"class Use\n{{\n    void Read(int first)\n    {{\n        {statements}\n    }}\n}}\n";

    // Formats what belongs to `character`, which was typed before the caret of `marked`, and returns the whole text.
    private static async Task<string> FormatTypedAsync(string character, string marked)
    {
        string text = marked.Replace($"{Caret}", "", StringComparison.Ordinal);
        FormatScope scope = new FormatScope.Typed(character, (uint)marked.IndexOf(Caret, StringComparison.Ordinal));
        return Applied(text, await FormatAsync(SampleCode.LoosePath, text, scope));
    }

    private static async Task<FormatOutcome> FormatAsync(string path, string text, FormatScope scope, string lineEnding = "\n")
    {
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(path, 1, text);
        return await workspace.FormatAsync(path, 1, scope, new FormatStyle(4, 4, false, lineEnding), TestContext.Current.CancellationToken);
    }

    private static string Applied(string text, FormatOutcome outcome)
    {
        IReadOnlyList<DocumentChange> edits = Assert.IsType<FormatOutcome.Formatted>(outcome).Edits;
        return SourceText.From(text).WithChanges(edits.Select(edit => new TextChange(TextSpan.FromBounds((int)edit.Start, (int)edit.End), edit.Text))).ToString();
    }
}
