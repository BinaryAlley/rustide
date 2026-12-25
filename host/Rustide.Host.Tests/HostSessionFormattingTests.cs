using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for how <see cref="HostSession"/> answers a request to format a document (FORMAT-004 to FORMAT-011, FORMAT-015 and
/// FORMAT-019 to FORMAT-021). Every edit is checked to be one that the frontend takes: see <see cref="FormattingSolution.EditsOf"/>.
/// </summary>
public sealed class HostSessionFormattingTests(FormattingSolution solution) : IClassFixture<FormattingSolution>
{
    // Where the caret is in marked code, directly behind the typed character.
    private const char Caret = '¦';

    /// <summary>Covers FORMAT-006: what changes in statements.</summary>
    [Theory]
    [InlineData("operators", "int total=first+second*2;", "int total = first + second * 2;")]
    [InlineData("an assignment", "first=1;", "first = 1;")]
    [InlineData("an arrow", "System.Func<int, int> twice = value=>value*2;", "System.Func<int, int> twice = value => value * 2;")]
    [InlineData("several spaces between words", "int   aligned   = 1;", "int aligned = 1;")]
    [InlineData("behind `if`", "if(first > 0) { }", "if (first > 0) { }")]
    [InlineData("behind `for`", "for(int i = 0; i < 3; i++) { }", "for (int i = 0; i < 3; i++) { }")]
    [InlineData("behind `foreach`", "foreach(char letter in \"abc\") { }", "foreach (char letter in \"abc\") { }")]
    [InlineData("behind `switch`", "switch(first)\n        {\n            default:\n                break;\n        }", "switch (first)\n        {\n            default:\n                break;\n        }")]
    [InlineData("inside parentheses", "System.Math.Max( first, second );", "System.Math.Max(first, second);")]
    [InlineData("inside empty parentheses", "System.GC.Collect( );", "System.GC.Collect();")]
    [InlineData("behind a comma", "System.Math.Max(first,second);", "System.Math.Max(first, second);")]
    [InlineData("behind the semicolons of `for`", "for (int i = 0;i < 3;i++) { }", "for (int i = 0; i < 3; i++) { }")]
    [InlineData("before a semicolon", "first = second ;", "first = second;")]
    [InlineData("braces in one line", "int[] values = new int[]{1,2,3};", "int[] values = new int[] { 1, 2, 3 };")]
    [InlineData("at the end of lines", "first = 1;   \n        second = 2;\t", "first = 1;\n        second = 2;")]
    [InlineData("a comment alone in its line", "first = 1;\n  // about the next\n        second = 2;", "first = 1;\n        // about the next\n        second = 2;")]
    [InlineData("statements at any place", "first = 1;\n    second = 2;\n                  count = 3;", "first = 1;\n        second = 2;\n        count = 3;")]
    [InlineData("a brace that ends a line", "if (first > 0) {\n            first--;\n        }", "if (first > 0)\n        {\n            first--;\n        }")]
    [InlineData("the brace of `else`", "if (first > 0)\n        {\n            first--;\n        }\n        else {\n            first++;\n        }", "if (first > 0)\n        {\n            first--;\n        }\n        else\n        {\n            first++;\n        }")]
    [InlineData("`case` sections", "switch (first)\n        {\n        case 1:\n        break;\n        default:\n        return;\n        }", "switch (first)\n        {\n            case 1:\n                break;\n            default:\n                return;\n        }")]
    [InlineData("behind characters of several units", "string text = \"é𝄞\"; first=1;", "string text = \"é𝄞\"; first = 1;")]
    [InlineData("a comment of one line alone in its line", "first = 1;\n  /* about the next */\n        second = 2;", "first = 1;\n        /* about the next */\n        second = 2;")]
    [InlineData("the first line of a comment over several lines", "first = 1;\n  /* one\n  two=2\n                three */\n        second = 2;", "first = 1;\n        /* one\n  two=2\n                three */\n        second = 2;")]
    [InlineData("a statement behind a comment that begins the line", "/* é𝄞 */ first=1;", "/* é𝄞 */\n        first = 1;")]
    public Task RunAsync_WhenStatementsAreNotInStyle_ShouldFormatThem(string testCase, string before, string after) =>
        AssertFormattedAsync(testCase, InBody(before), InBody(after));

    /// <summary>Covers FORMAT-006: what changes in types and members.</summary>
    [Theory]
    [InlineData("a method", "class Use\n{\n    public int Sum( int a,int b ){\n        return a+b ;\n    }\n}\n", "class Use\n{\n    public int Sum(int a, int b)\n    {\n        return a + b;\n    }\n}\n")]
    [InlineData("a property", "class Use\n{\n    public string Name{get;set;}=\"none\";\n}\n", "class Use\n{\n    public string Name { get; set; } = \"none\";\n}\n")]
    [InlineData("a type", "class Use {\n    int first;\n}\n", "class Use\n{\n    int first;\n}\n")]
    [InlineData("members at any place", "class Use\n{\n  int first;\n        int second;\n}\n", "class Use\n{\n    int first;\n    int second;\n}\n")]
    [InlineData("the first line of a comment above a member", "class Use\n{\n  /* one\n  two=2\n         three */\n    int first;\n}\n", "class Use\n{\n    /* one\n  two=2\n         three */\n    int first;\n}\n")]
    public Task RunAsync_WhenDeclarationsAreNotInStyle_ShouldFormatThem(string testCase, string before, string after) => AssertFormattedAsync(testCase, before, after);

    /// <summary>Covers FORMAT-007: what formatting does not touch in statements.</summary>
    [Theory]
    [InlineData("blank lines", "first = 1;\n\n\n\n        second = 2;")]
    [InlineData("a line break inside a statement", "int total = first\n                  + second;")]
    [InlineData("two statements in one line", "int aligned = 1; int other = 2;")]
    [InlineData("a block in one line", "foreach (int i in new int[] { 1 }) { first += i; }")]
    [InlineData("an initializer over several lines", "int[] values = new int[] {\n  1,2,\n                3\n          };")]
    [InlineData("the later lines of a comment", "/* first\n  second=2\n                third */")]
    [InlineData("a comment behind a statement", "first = 1; /* about it */")]
    [InlineData("a comment inside a statement", "first = /* about it */ 1;")]
    [InlineData("a string over several lines", "string text = @\"a  =  b\n  c=d  \n\";")]
    [InlineData("a raw string over several lines", "string text = \"\"\"\n            a=b\n              c  =  d\n            \"\"\";")]
    [InlineData("a string in one line", "string text = \"a=b,c ;\";")]
    [InlineData("braces that are missing", "if (first > 0)\n            first--;")]
    public Task RunAsync_WhenFormattingDoesNotTouchStatements_ShouldAnswerWithoutEdits(string testCase, string statements) =>
        AssertUntouchedAsync(testCase, InBody(statements), FormattingSolution.WholeDocument);

    /// <summary>Covers FORMAT-007 and the edge case of an empty document: what formatting does not touch in a file.</summary>
    [Theory]
    [InlineData("an empty file", "")]
    [InlineData("a file of blank lines", "\n\n\n")]
    [InlineData("directives that are not sorted", "using System.Text;\nusing System;\n\nclass Use\n{\n}\n")]
    [InlineData("members that are not sorted", "class Use\n{\n    private int second;\n    public int First;\n    void run() { }\n}\n")]
    [InlineData("parameters on lines of their own", "class Use\n{\n    void Take(\n          int first,\n              int second)\n    {\n    }\n}\n")]
    [InlineData("a very long line", "class Use\n{\n    string Text = \"a\" + \"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\" + \"cccccccccccccccccccccccccccccccccccccccccccccccccccccccc\";\n}\n")]
    public Task RunAsync_WhenFormattingDoesNotTouchAFile_ShouldAnswerWithoutEdits(string testCase, string text) =>
        AssertUntouchedAsync(testCase, text, FormattingSolution.WholeDocument);

    /// <summary>Covers FORMAT-007: a string whose statement moves keeps its text.</summary>
    [Fact]
    public Task RunAsync_WhenAStatementWithAStringOverSeveralLinesMoves_ShouldKeepTheString() =>
        AssertFormattedAsync("a string", InBody("first = 1;\n  string  text=@\"a  =  b\n  c=d  \n\";"), InBody("first = 1;\n        string text = @\"a  =  b\n  c=d  \n\";"));

    /// <summary>Covers FORMAT-008: around errors the rest is put in order, and no code is lost or added.</summary>
    [Fact]
    public async Task RunAsync_WhenTheCodeHasErrors_ShouldFormatTheRest()
    {
        // Arrange
        string text = InBody("int  before=1;\n        int  half=1+;\n   int  between=2;\n        System.Math.Max(first,second;\n    int  after=3;");

        // Act
        IReadOnlyList<FormattingEdit> edits = await solution.FormatAsync(solution.UsePath, text, FormattingSolution.WholeDocument);

        // Assert
        string[] lines = FormattingSolution.Apply(text, edits).Split('\n');
        Assert.Contains("        int before = 1;", lines);
        Assert.Contains("        int between = 2;", lines);
        Assert.Contains("        int after = 3;", lines);
    }

    /// <summary>Covers FORMAT-008: whatever the text is, the answer has only edits that the frontend takes.</summary>
    [Theory]
    [InlineData("a text that is not C#", "\0é𝄞 <<< }}} \"  \n   (( ;;")]
    [InlineData("a file that ends too early", "class Use {\n  void Read( ){ if(true){ string text=\"")]
    [InlineData("a comment without its end", "class Use {  }\n/* never  closed\n   }")]
    public async Task RunAsync_WhenTheTextIsHardlyCode_ShouldAnswerWithEditsOfWhiteSpaceOnly(string testCase, string text)
    {
        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, await solution.OpenAsync(solution.UsePath, text), FormattingSolution.WholeDocument);

        // Assert
        Assert.True(outcome["kind"]?.GetValue<string>() == "formatted", $"{testCase}: {outcome.ToJsonString()}");
        FormattingSolution.EditsOf(text, outcome);
    }

    /// <summary>
    /// Covers FORMAT-022: characters that are neither a space, a tab, a CR nor an LF stay, wherever they are and whatever else they count as in C#,
    /// and the rest is formatted. Whether the line directly behind such a character is indented is left open, so one in style stands between.
    /// </summary>
    [Theory]
    [InlineData("a space that does not break a line", '\u00A0')]
    [InlineData("a wide space", '\u3000')]
    [InlineData("a vertical tab", '\u000B')]
    [InlineData("a form feed", '\u000C')]
    [InlineData("a next line character", '\u0085')]
    [InlineData("a line separator", '\u2028')]
    [InlineData("a paragraph separator", '\u2029')]
    public async Task RunAsync_WhenAnotherKindOfSpaceIsInTheWay_ShouldKeepItAndFormatTheRest(string testCase, char space)
    {
        // Arrange
        (string Place, string Statement)[] places =
        [
            ("between words", $"int {space} other = 1;"),
            ("in the indentation", $"first = 1;\n  {space}  first = 2;"),
            ("at the end of a line", $"first = 1; {space} "),
            ("in a blank line", $"first = 1;\n {space} "),
        ];

        foreach ((string place, string statement) in places)
        {
            string text = InBody($"{statement}\n        count = 1;\n  second=2;");

            // Act
            IReadOnlyList<FormattingEdit> edits = await solution.FormatAsync(solution.UsePath, text, FormattingSolution.WholeDocument);

            // Assert
            string formatted = FormattingSolution.Apply(text, edits);
            Assert.True(formatted.Count(character => character == space) == 1, $"{testCase} {place}: {formatted}");
            Assert.True(formatted.Contains("\n        second = 2;\n", StringComparison.Ordinal), $"{testCase} {place}: {formatted}");
        }
    }

    /// <summary>Covers FORMAT-005: the edits are where the text differs, and nowhere else.</summary>
    [Fact]
    public async Task RunAsync_WhenOneLineOfALongFileIsNotInStyle_ShouldEditOnlyThatLine()
    {
        // Arrange
        const string Wrong = "    int  wrong=1;";
        string members = string.Concat(Enumerable.Range(0, 1_000).Select(index => $"    int Read{index}(int value)\n    {{\n        return value + {index};\n    }}\n\n"));
        string text = $"class Use\n{{\n{members}{Wrong}\n\n{members.Replace("Read", "Write", StringComparison.Ordinal)}}}\n";
        int start = text.IndexOf(Wrong, StringComparison.Ordinal);

        // Act
        IReadOnlyList<FormattingEdit> edits = await solution.FormatAsync(solution.UsePath, text, FormattingSolution.WholeDocument);

        // Assert
        Assert.NotEmpty(edits);
        Assert.All(edits, edit => Assert.True(start <= edit.Start && edit.End <= start + Wrong.Length, $"{edit} is outside the line"));
    }

    /// <summary>Covers FORMAT-004 and FORMAT-010: a selection and a pasted text are formatted, and what is around them is not.</summary>
    [Theory]
    [InlineData("a whole line", "int  a=1;\n«        int  b=2;»\n        int  c=3;", "int  a=1;\n        int b = 2;\n        int  c=3;")]
    [InlineData("a line at a wrong place", "int  a=1;\n«  int  b=2;»\n        int  c=3;", "int  a=1;\n        int b = 2;\n        int  c=3;")]
    [InlineData("a line with its line break", "int  a=1;\n«  int  b=2;\n»        int  c=3;", "int  a=1;\n        int b = 2;\n        int  c=3;")]
    [InlineData("a part of a line", "int  a=1; «int  b=2;» int  c=3;", "int  a=1; int b = 2; int  c=3;")]
    [InlineData("a block", "int  a=1;\n«  if(first>0){\n first=2;\n     }»\n        int  c=3;", "int  a=1;\n        if (first > 0)\n        {\n            first = 2;\n        }\n        int  c=3;")]
    [InlineData("blank lines", "int  a=1;\n«\n\n»        int  c=3;", "int  a=1;\n\n\n        int  c=3;")]
    [InlineData("behind characters of several units", "/* é𝄞 */ int  a=1;\n«        int  b=2;»\n        int  c=3;", "/* é𝄞 */ int  a=1;\n        int b = 2;\n        int  c=3;")]
    public async Task RunAsync_WhenOnlyAPartIsAskedFor_ShouldLeaveTheLinesAroundIt(string testCase, string marked, string after)
    {
        // Arrange
        string before = InBody(marked);
        int start = before.IndexOf('«', StringComparison.Ordinal);
        int end = before.IndexOf('»', StringComparison.Ordinal) - 1;
        string text = before.Replace("«", "", StringComparison.Ordinal).Replace("»", "", StringComparison.Ordinal);

        foreach (string kind in new[] { "range", "pasted" })
        {
            // Act
            IReadOnlyList<FormattingEdit> edits = await solution.FormatAsync(solution.UsePath, text, FormattingSolution.Range(kind, start, end));

            // Assert
            AssertSame($"{testCase}, {kind}", InBody(after), FormattingSolution.Apply(text, edits));
        }
    }

    /// <summary>Covers FORMAT-010: what a typed character formats, and that the lines around it stay.</summary>
    [Theory]
    [InlineData("the end of a statement", ";", "int  a=1;\n        int  x=1+first ;¦\n        int  b=2;", "int  a=1;\n        int x = 1 + first;\n        int  b=2;")]
    [InlineData("the end of a statement over two lines", ";", "int  a=1;\n        int  x=1+\n                 first;¦\n        int  b=2;", "int  a=1;\n        int x = 1 +\n                 first;\n        int  b=2;")]
    [InlineData("the end of a block", "}", "int  a=1;\n        if(first>1){\n   first=2;\n     }¦\n        int  b=2;", "int  a=1;\n        if (first > 1)\n        {\n            first = 2;\n        }\n        int  b=2;")]
    [InlineData("the beginning of a block", "{", "int  a=1;\n        if(first>1){¦}\n        int  b=2;", "int  a=1;\n        if (first > 1) { }\n        int  b=2;")]
    [InlineData("behind characters of several units", ";", "/* é𝄞 */ int  x=1;¦", "/* é𝄞 */ int x = 1;")]
    public async Task RunAsync_WhenACharacterIsTyped_ShouldFormatWhatBelongsToIt(string testCase, string character, string marked, string after)
    {
        // Act
        string formatted = await FormatTypedAsync(character, InBody(marked));

        // Assert
        AssertSame(testCase, InBody(after), formatted);
    }

    /// <summary>Covers FORMAT-010: each semicolon in the head of a `for` formats what stands before it.</summary>
    [Theory]
    [InlineData("the first", "for(int  i=0;¦)", "        for (int i = 0;")]
    [InlineData("the second", "for(int  i=0;i<3;¦)", "        for (int i = 0; i < 3;")]
    public async Task RunAsync_WhenASemicolonIsTypedInTheHeadOfAFor_ShouldFormatWhatIsBeforeIt(string testCase, string head, string expected)
    {
        // Act
        string formatted = await FormatTypedAsync(";", InBody($"int  a=1;\n        {head}"));

        // Assert
        string[] lines = formatted.Split('\n');
        Assert.True(lines.Any(line => line.StartsWith(expected, StringComparison.Ordinal)), $"{testCase}: {formatted}");
        Assert.Contains("        int  a=1;", lines);
    }

    /// <summary>Covers FORMAT-010: Enter between braces puts both below the head. The line between them has no code, so its white space is not compared.</summary>
    [Fact]
    public async Task RunAsync_WhenEnterIsTypedBetweenBraces_ShouldPutThemOnLinesOfTheirOwn()
    {
        // Act
        string formatted = await FormatTypedAsync("\n", InBody("int  a=1;\n        if (first > 1) {\n¦\n    }\n        int  b=2;"));

        // Assert
        string withoutBlanks = string.Join('\n', formatted.Split('\n').Select(line => string.IsNullOrWhiteSpace(line) ? "" : line));
        AssertSame("Enter", InBody("int  a=1;\n        if (first > 1)\n        {\n\n        }\n        int  b=2;"), withoutBlanks);
    }

    /// <summary>Covers FORMAT-019 and FORMAT-021: for Enter the place is behind the indentation of the new line, so the spaces and tabs there do not count.</summary>
    [Theory]
    [InlineData("spaces", "            ")]
    [InlineData("tabs", "\t\t\t")]
    [InlineData("both", " \t  \t")]
    public async Task RunAsync_WhenEnterIsTypedAndTheLineIsIndented_ShouldPutTheBracesOnLinesOfTheirOwn(string testCase, string indentation)
    {
        // Act
        string formatted = await FormatTypedAsync("\n", InBody($"int  a=1;\n        if (first > 1) {{\n{indentation}¦\n    }}\n        int  b=2;"));

        // Assert
        string withoutBlanks = string.Join('\n', formatted.Split('\n').Select(line => string.IsNullOrWhiteSpace(line) ? "" : line));
        AssertSame(testCase, InBody("int  a=1;\n        if (first > 1)\n        {\n\n        }\n        int  b=2;"), withoutBlanks);
    }

    /// <summary>Covers FORMAT-021: when another character than the named one stands before the place, nothing is formatted, and that is no failure.</summary>
    [Theory]
    [InlineData("a semicolon that is behind the place", ";", "int  x=1¦;")]
    [InlineData("a semicolon with a space behind it", ";", "int  x=1; ¦")]
    [InlineData("a semicolon where a brace is", ";", "if(first>1){ first=2; }¦")]
    [InlineData("a closing brace that is behind the place", "}", "if(first>1){ first=2; ¦}")]
    [InlineData("a closing brace where a semicolon is", "}", "int  x=1;¦")]
    [InlineData("an opening brace that is behind the place", "{", "if(first>1)¦{ }")]
    [InlineData("an opening brace where the closing one is", "{", "if(first>1){ }¦")]
    [InlineData("Enter without a new line", "\n", "if(first>1){ ¦ }")]
    [InlineData("Enter with code behind the indentation", "\n", "if(first>1){\n            first=2;¦\n        }")]
    public Task RunAsync_WhenAnotherCharacterIsBeforeThePlace_ShouldAnswerWithoutEdits(string testCase, string character, string marked)
    {
        string code = InBody(marked);
        return AssertUntouchedAsync(testCase, WithoutCaret(code), FormattingSolution.Typed(character, code.IndexOf(Caret, StringComparison.Ordinal)));
    }

    /// <summary>Covers FORMAT-021: at the very beginning of a text no character stands before the place.</summary>
    [Theory]
    [InlineData(";")]
    [InlineData("}")]
    [InlineData("{")]
    [InlineData("\n")]
    public Task RunAsync_WhenNothingIsBeforeThePlace_ShouldAnswerWithoutEdits(string character) =>
        AssertUntouchedAsync("the beginning", "class  Use{ }\n", FormattingSolution.Typed(character, 0));

    /// <summary>Covers FORMAT-011 and FORMAT-015: where a typed character formats nothing.</summary>
    [Theory]
    [InlineData("Enter behind an unfinished statement", "\n", "if(first>5)\n            ¦\n        int  b=2;")]
    [InlineData("Enter behind a statement", "\n", "int  a=1;\n        ¦\n        int  b=2;")]
    [InlineData("a semicolon in a comment", ";", "// int  x=1;¦\n        int  b=2;")]
    [InlineData("a brace in a comment over several lines", "}", "/* if(first>1){\n   first=2;\n     }¦ */\n        int  b=2;")]
    [InlineData("a semicolon in a string", ";", "string  text=\"int  x=1;¦\";")]
    [InlineData("a brace in a string", "{", "string  text=\"if(first>1){¦\";")]
    [InlineData("a semicolon in code that is switched off", ";", "first=1;\n#if MISSING\n        int  x=1;¦\n#endif")]
    public Task RunAsync_WhenACharacterIsTypedWhereNothingIsFormatted_ShouldAnswerWithoutEdits(string testCase, string character, string marked)
    {
        string code = InBody(marked);
        return AssertUntouchedAsync(testCase, WithoutCaret(code), FormattingSolution.Typed(character, code.IndexOf(Caret, StringComparison.Ordinal)));
    }

    /// <summary>Covers FORMAT-019: the indentation is the one that the request names, up to its limits.</summary>
    [Theory]
    [InlineData(2u, 4u, false, "  ")]
    [InlineData(1u, 1u, false, " ")]
    [InlineData(64u, 64u, false, "                                                                ")]
    [InlineData(4u, 4u, true, "\t")]
    [InlineData(8u, 4u, true, "\t\t")]
    [InlineData(64u, 64u, true, "\t")]
    public async Task RunAsync_WhenTheStyleNamesAnIndentation_ShouldIndentWithIt(uint indentSize, uint tabSize, bool usesTabs, string level)
    {
        // Arrange
        const string Text = "class Use\n{\nvoid Read()\n{\nint first = 1;\n}\n}\n";

        // Act
        IReadOnlyList<FormattingEdit> edits = await solution.FormatAsync(
            solution.UsePath, Text, FormattingSolution.WholeDocument, FormattingSolution.Style(indentSize, tabSize, usesTabs));

        // Assert
        string expected = $"class Use\n{{\n{level}void Read()\n{level}{{\n{level}{level}int first = 1;\n{level}}}\n}}\n";
        AssertSame($"{indentSize} in {tabSize}, tabs: {usesTabs}", expected, FormattingSolution.Apply(Text, edits));
    }

    /// <summary>Covers FORMAT-009 and FORMAT-019: a new line ends as the request says.</summary>
    [Theory]
    [InlineData("\n")]
    [InlineData("\r\n")]
    [InlineData("\r")]
    public async Task RunAsync_WhenTheStyleNamesALineEnding_ShouldEndNewLinesWithIt(string lineEnding)
    {
        // Arrange
        string text = "class Use {\n    void Read() {\n        int first = 1;\n    }\n}\n".Replace("\n", lineEnding, StringComparison.Ordinal);
        string expected = "class Use\n{\n    void Read()\n    {\n        int first = 1;\n    }\n}\n".Replace("\n", lineEnding, StringComparison.Ordinal);

        // Act
        IReadOnlyList<FormattingEdit> edits = await solution.FormatAsync(
            solution.UsePath, text, FormattingSolution.WholeDocument, FormattingSolution.Style(lineEnding: lineEnding));

        // Assert
        AssertSame(JsonSerializer.Serialize(lineEnding), expected, FormattingSolution.Apply(text, edits));
    }

    /// <summary>Covers FORMAT-009 and FORMAT-019: what an <c>.editorconfig</c> file says about spaces counts for the files that it names.</summary>
    [Fact]
    public async Task RunAsync_WhenAnEditorConfigHasAStyle_ShouldFollowIt()
    {
        // Arrange
        string text = InBody("if (first>0) { }");

        // Act
        IReadOnlyList<FormattingEdit> edits = await solution.FormatAsync(solution.PathOf("App/Styled.cs"), text, FormattingSolution.WholeDocument);

        // Assert
        AssertSame("a file with a style of its own", InBody("if(first > 0) { }"), FormattingSolution.Apply(text, edits));
    }

    /// <summary>Covers FORMAT-019: a document outside every project is formatted too.</summary>
    [Fact]
    public async Task RunAsync_WhenTheFileIsInNoProject_ShouldFormatIt()
    {
        // Arrange
        string text = InBody("first=1;");

        // Act
        IReadOnlyList<FormattingEdit> edits = await solution.FormatAsync(SampleCode.LoosePath, text, FormattingSolution.WholeDocument);

        // Assert
        AssertSame("a loose file", InBody("first = 1;"), FormattingSolution.Apply(text, edits));
    }

    /// <summary>
    /// Covers FORMAT-021: a scope or a style that makes no sense for the text, whose length is 21 units and which has a character of two
    /// units at 2, is answered as failed, and the host goes on.
    /// </summary>
    [Theory]
    [InlineData("a selection that ends before it starts", """{"kind":"range","start":8,"end":7}""")]
    [InlineData("a selection that ends behind the text", """{"kind":"range","start":7,"end":22}""")]
    [InlineData("a selection behind the text", """{"kind":"range","start":22,"end":22}""")]
    [InlineData("a selection at the largest offsets", """{"kind":"range","start":4294967295,"end":4294967295}""")]
    [InlineData("a selection from inside a character", """{"kind":"range","start":3,"end":7}""")]
    [InlineData("a selection into a character", """{"kind":"range","start":0,"end":3}""")]
    [InlineData("a pasted text that ends before it starts", """{"kind":"pasted","start":8,"end":7}""")]
    [InlineData("a pasted text that ends behind the text", """{"kind":"pasted","start":7,"end":22}""")]
    [InlineData("a pasted text from inside a character", """{"kind":"pasted","start":3,"end":7}""")]
    [InlineData("a pasted text into a character", """{"kind":"pasted","start":0,"end":3}""")]
    [InlineData("a character typed behind the text", """{"kind":"typed","character":";","end":22}""")]
    [InlineData("a character typed at the largest offset", """{"kind":"typed","character":";","end":4294967295}""")]
    [InlineData("a character typed inside another", """{"kind":"typed","character":"}","end":3}""")]
    [InlineData("a character that formats nothing", """{"kind":"typed","character":"x","end":7}""")]
    [InlineData("a character of two units", """{"kind":"typed","character":"𝄞","end":4}""")]
    [InlineData("a carriage return", """{"kind":"typed","character":"\r","end":7}""")]
    [InlineData("no indentation", """{"kind":"document"}""", 0u, 4u)]
    [InlineData("an indentation past the limit", """{"kind":"document"}""", 65u, 4u)]
    [InlineData("the largest indentation", """{"kind":"document"}""", uint.MaxValue, 4u)]
    [InlineData("tabs without a width", """{"kind":"document"}""", 4u, 0u)]
    [InlineData("tabs past the limit", """{"kind":"document"}""", 4u, 65u)]
    [InlineData("the widest tabs", """{"kind":"document"}""", 4u, uint.MaxValue)]
    public async Task RunAsync_WhenTheRequestMakesNoSense_ShouldAnswerFailedAndGoOn(string testCase, string scope, uint indentSize = 4, uint tabSize = 4)
    {
        // Arrange
        const string Text = "/*𝄞*/ class Use { }\n";
        Assert.Equal(21, Text.Length);
        ulong version = await solution.OpenAsync(solution.UsePath, Text);

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, version, scope, FormattingSolution.Style(indentSize, tabSize));

        // Assert
        Assert.True(outcome["kind"]?.GetValue<string>() == "failed", $"{testCase}: {outcome.ToJsonString()}");
        Assert.Equal(["kind", "message"], outcome.AsObject().Select(property => property.Key));
        Assert.False(string.IsNullOrWhiteSpace(outcome["message"]?.GetValue<string>()), testCase);
        FormattingSolution.EditsOf(Text, await solution.AskAsync(solution.UsePath, version, FormattingSolution.WholeDocument));
    }

    /// <summary>Covers FORMAT-021: a line ending that is none of the three is answered as failed, whatever the scope is, and the host goes on.</summary>
    [Theory]
    [InlineData("nothing", "")]
    [InlineData("the two characters the other way round", "\n\r")]
    [InlineData("two line feeds", "\n\n")]
    [InlineData("one of the three and a space", "\r\n ")]
    [InlineData("a next line character", "\u0085")]
    [InlineData("a line separator", "\u2028")]
    [InlineData("code", "x")]
    public async Task RunAsync_WhenTheLineEndingIsNoneOfTheThree_ShouldAnswerFailedAndGoOn(string testCase, string lineEnding)
    {
        // Arrange
        const string Text = "class  Use{ };\n";
        string[] scopes =
        [
            FormattingSolution.WholeDocument,
            FormattingSolution.Range("range", 0, 5),
            FormattingSolution.Range("pasted", 0, 5),
            FormattingSolution.Typed(";", 14),
        ];
        ulong version = await solution.OpenAsync(solution.UsePath, Text);

        foreach (string scope in scopes)
        {
            // Act
            JsonNode outcome = await solution.AskAsync(solution.UsePath, version, scope, FormattingSolution.Style(lineEnding: lineEnding));

            // Assert
            Assert.True(outcome["kind"]?.GetValue<string>() == "failed", $"{testCase}, {scope}: {outcome.ToJsonString()}");
            Assert.False(string.IsNullOrWhiteSpace(outcome["message"]?.GetValue<string>()), $"{testCase}, {scope}");
        }

        Assert.NotEmpty(FormattingSolution.EditsOf(Text, await solution.AskAsync(solution.UsePath, version, FormattingSolution.WholeDocument)));
    }

    /// <summary>Covers FORMAT-021: the last places that a scope may name are inside the text.</summary>
    [Theory]
    [InlineData("""{"kind":"range","start":0,"end":21}""")]
    [InlineData("""{"kind":"range","start":21,"end":21}""")]
    [InlineData("""{"kind":"pasted","start":2,"end":4}""")]
    [InlineData("""{"kind":"typed","character":"\n","end":21}""")]
    public async Task RunAsync_WhenTheScopeReachesTheEdgeOfTheText_ShouldNotFail(string scope)
    {
        // Arrange
        const string Text = "/*𝄞*/ class Use { }\n";

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, await solution.OpenAsync(solution.UsePath, Text), scope);

        // Assert
        FormattingSolution.EditsOf(Text, outcome);
    }

    /// <summary>Covers FORMAT-020: a version the language host does not have, older or newer, is answered as cancelled.</summary>
    [Theory]
    [InlineData("the version before", -1)]
    [InlineData("a version that is still to come", 1)]
    public async Task RunAsync_WhenTheVersionToFormatIsAnother_ShouldAnswerCancelled(string testCase, int difference)
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, "class  Use;\n");

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, difference < 0 ? version - 1 : version + 1, FormattingSolution.WholeDocument);

        // Assert
        Assert.True(outcome.ToJsonString() == """{"kind":"cancelled"}""", $"{testCase}: {outcome.ToJsonString()}");
    }

    /// <summary>Covers FORMAT-020: a document that is not open is answered as cancelled.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentToFormatIsNotOpen_ShouldAnswerCancelled()
    {
        // Act
        JsonNode outcome = await solution.AskAsync(Path.ChangeExtension(solution.UsePath, ".missing.cs"), 1, FormattingSolution.WholeDocument);

        // Assert
        Assert.Equal("""{"kind":"cancelled"}""", outcome.ToJsonString());
    }

    /// <summary>Covers FORMAT-019 and FORMAT-020: the text that counts is the frontend's, in the version that the request names, after its changes.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentWasChanged_ShouldFormatTheNewText()
    {
        // Arrange
        string text = InBody("first = 1;");
        await solution.OpenAsync(solution.UsePath, text);
        int start = text.IndexOf("first = 1;", StringComparison.Ordinal);
        ulong version = solution.NextNumber();
        await solution.Host.SendAsync(JsonSerializer.Serialize(new
        {
            type = "documentChangedNotification",
            body = new { path = solution.UsePath, version, changes = new[] { new { start, end = start, text = "second=2; " } } },
        }));

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, version, FormattingSolution.WholeDocument);

        // Assert
        string changed = InBody("second=2; first = 1;");
        AssertSame("a changed document", InBody("second = 2; first = 1;"), FormattingSolution.Apply(changed, FormattingSolution.EditsOf(changed, outcome)));
    }

    /// <summary>Covers FORMAT-020: the formatting of a long document can be cancelled, and is answered once.</summary>
    [Fact]
    public async Task RunAsync_WhenALongFormattingIsCancelled_ShouldAnswerCancelledOnce()
    {
        // Arrange: the lines go to the host together, so that it reads the cancellation while it works on the request.
        solution.AssertRequestIsKnown();
        string text = string.Concat(Enumerable.Range(0, 20_000).Select(index => $"class Use{index}{{int  count;int Read( int value ){{return value+count;}}}}\n"));
        ulong version = await solution.OpenAsync(solution.UsePath, text);
        ulong requestId = solution.NextNumber();
        string cancellation = JsonSerializer.Serialize(new { type = "cancelRequestNotification", body = new { requestId } });

        // Act
        await solution.Host.SendAsync($"{FormattingSolution.RequestLine(requestId, solution.UsePath, version, FormattingSolution.WholeDocument)}\n{cancellation}\n{cancellation}");
        JsonNode outcome = await solution.ReceiveOutcomeAsync(requestId);

        // Assert: the next answer is the one to the next request, so the first was answered once.
        Assert.Equal("""{"kind":"cancelled"}""", outcome.ToJsonString());
        Assert.Equal("cancelled", (await solution.AskAsync(solution.UsePath, version + 1_000_000, FormattingSolution.WholeDocument))["kind"]?.GetValue<string>());
    }

    // Returns a file whose class `Use` has a method with `statements`, the first of which is indented already.
    private static string InBody(string statements) =>
        $"namespace App;\n\ninternal sealed class Use\n{{\n    private int count;\n\n    private void Read(int first, int second)\n    {{\n        {statements}\n    }}\n}}\n";

    private static string WithoutCaret(string marked) => marked.Replace($"{Caret}", "", StringComparison.Ordinal);

    private static void AssertSame(string testCase, string expected, string actual) =>
        Assert.True(expected == actual, $"{testCase}: expected\n{expected}\nbut got\n{actual}");

    // Checks that formatting all of `before` gives `after`, in which nothing is left to do.
    private async Task AssertFormattedAsync(string testCase, string before, string after)
    {
        // Act
        IReadOnlyList<FormattingEdit> edits = await solution.FormatAsync(solution.UsePath, before, FormattingSolution.WholeDocument);

        // Assert
        AssertSame(testCase, after, FormattingSolution.Apply(before, edits));
        await AssertUntouchedAsync($"{testCase}, again", after, FormattingSolution.WholeDocument);
    }

    // Checks that the host has no edits for `scope` of `text`.
    private async Task AssertUntouchedAsync(string testCase, string text, string scope)
    {
        // Act
        IReadOnlyList<FormattingEdit> edits = await solution.FormatAsync(solution.UsePath, text, scope);

        // Assert
        Assert.True(edits.Count == 0, $"{testCase}: {string.Join(", ", edits)}");
    }

    // Formats what belongs to `character`, which was typed before the caret of `marked`, and returns the whole text.
    private async Task<string> FormatTypedAsync(string character, string marked)
    {
        string text = WithoutCaret(marked);
        string scope = FormattingSolution.Typed(character, marked.IndexOf(Caret, StringComparison.Ordinal));
        return FormattingSolution.Apply(text, await solution.FormatAsync(solution.UsePath, text, scope));
    }
}
