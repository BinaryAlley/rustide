using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for how <see cref="HostSession"/> answers a request for unnecessary code (SYNTAX-085, SYNTAX-086 and SYNTAX-092). What
/// is expected is marked in the code itself: see <see cref="MarkedCode"/>.
/// </summary>
public sealed class HostSessionUnnecessaryCodeTests(UnnecessaryCodeSolution solution) : IClassFixture<UnnecessaryCodeSolution>
{
    /// <summary>Covers SYNTAX-085 and SYNTAX-086: a directive that nothing in the file needs, from <c>using</c> to its <c>;</c>.</summary>
    [Theory]
    [InlineData("a namespace", "«using|using System.Text;»\n\nnamespace App;\n\ninternal sealed class Use;\n")]
    [InlineData("a comment around it", "// before\n«using|using System.Text;» // after\n\nnamespace App;\n\ninternal sealed class Use;\n")]
    [InlineData("a name for a type", "«using|using Builder = System.Text.StringBuilder;»\n\nnamespace App;\n\ninternal sealed class Use;\n")]
    [InlineData("a name for a namespace", "«using|using Words = System.Text;»\n\nnamespace App;\n\ninternal sealed class Use;\n")]
    [InlineData("a static one", "«using|using static System.Math;»\n\nnamespace App;\n\ninternal sealed class Use;\n")]
    [InlineData("one between two that are used", "using System;\n«using|using System.IO;»\nusing Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public Shelf Own;\n    public Uri Place;\n}\n")]
    [InlineData("two on one line", "«using|using System.IO;»«using|using System.Text;»\n\nnamespace App;\n\ninternal sealed class Use;\n")]
    [InlineData("one inside a namespace", "namespace App\n{\n    «using|using System.Text;»\n\n    internal sealed class Use;\n}\n")]
    [InlineData("a library of the solution", "«using|using Models;»\n\nnamespace App;\n\ninternal sealed class Use;\n")]
    [InlineData("characters of several units and other line ends before it", "// é𝄞\r\n«using|using System.Text;»\r\n\r\nnamespace App;\r\n\r\ninternal sealed class Use;\r\n")]
    [InlineData("a name for a type that the code writes out", "«using|using Builder = System.Text.StringBuilder;»\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public System.Text.StringBuilder Text;\n}\n")]
    public Task RunAsync_WhenAUsingIsNotNeeded_ShouldFindIt(string testCase, string marked) => AssertFoundAsync(testCase, marked);

    /// <summary>Covers SYNTAX-086: whatever in the file needs a directive keeps it.</summary>
    [Theory]
    [InlineData("code", "using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public Shelf Own;\n}\n")]
    [InlineData("an attribute", "using System.ComponentModel;\n\nnamespace App;\n\n[Description(\"a\")]\ninternal sealed class Use;\n")]
    [InlineData("a cref", "using System.Text;\n\nnamespace App;\n\n/// <summary>Not a <see cref=\"StringBuilder\"/>.</summary>\ninternal sealed class Use;\n")]
    [InlineData("an extension method", "using System.Linq;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public int First(int[] all) => all.First();\n}\n")]
    [InlineData("a name given to a type", "using Builder = System.Text.StringBuilder;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public Builder Text;\n}\n")]
    [InlineData("a static member", "using static System.Math;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public int Larger(int left, int right) => Max(left, right);\n}\n")]
    [InlineData("nameof", "using System.Text;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public string Name => nameof(StringBuilder);\n}\n")]
    [InlineData("other files, for a global one", "global using System.Text;\n\nnamespace App;\n\ninternal sealed class Use;\n")]
    [InlineData("other files, for a global static one", "global using static System.Math;\n\nnamespace App;\n\ninternal sealed class Use;\n")]
    [InlineData("other files, for a global name", "global using Builder = System.Text.StringBuilder;\n\nnamespace App;\n\ninternal sealed class Use;\n")]
    public Task RunAsync_WhenAUsingIsNeeded_ShouldNotFindIt(string neededBy, string code) => AssertFoundAsync(neededBy, code);

    /// <summary>Covers SYNTAX-085 and SYNTAX-086: both brackets and the type, not the value.</summary>
    [Theory]
    [InlineData("a number of the same type", "int Read(int value) => «cast|(int)»value;")]
    [InlineData("a text", "string Read(string text) => «cast|(string)»text;")]
    [InlineData("spaces in and after it", "int Read(int value) => «cast|( int )» value;")]
    [InlineData("a longer name of the type", "System.Text.StringBuilder Read(System.Text.StringBuilder text) => «cast|(System.Text.StringBuilder)»text;")]
    [InlineData("a bracketed value", "int Read(int value) => «cast|(int)»(value + 1);")]
    [InlineData("two in one expression", "int Read(int left, int right) => «cast|(int)»left + «cast|(int)»right;")]
    [InlineData("an argument of the only method", "void Take(int value) { } void Read(int value) { Take(«cast|(int)»value); }")]
    [InlineData("a wider number that the place takes anyway", "long Read(int value) => «cast|(long)»value;")]
    [InlineData("a base class that the place takes anyway", "object Read(string text) { return «cast|(object)»text; }")]
    public Task RunAsync_WhenACastIsRedundant_ShouldFindIt(string testCase, string member) => AssertFoundInClassAsync(testCase, member);

    /// <summary>Covers SYNTAX-086: a cast without which the program does something else, or does not compile, is needed.</summary>
    [Theory]
    [InlineData("the value changes", "int Read(double value) => (int)value;")]
    [InlineData("the value is cut", "byte Read(int value) => (byte)value;")]
    [InlineData("the division changes", "double Read(int left, int right) => (double)left / right;")]
    [InlineData("the product may be larger", "long Read(int left, int right) => (long)left * right;")]
    [InlineData("the type of a variable", "void Read(int value) { var wide = (long)value; Take(wide); } void Take(object value) { }")]
    [InlineData("the method that is called", "void Take(object value) { } void Take(string value) { } void Read(string text) { Take((object)text); }")]
    [InlineData("the comparison", "bool Read(string left, string right) => (object)left == (object)right;")]
    [InlineData("the type inside an object", "int Read(object value) => (int)value;")]
    [InlineData("a more exact type", "string Read(object value) => (string)value;")]
    [InlineData("a number of an enumeration", "int Read(System.DayOfWeek day) => (int)day;")]
    public Task RunAsync_WhenACastIsNeeded_ShouldNotFindIt(string testCase, string member) => AssertFoundInClassAsync(testCase, member);

    /// <summary>Covers SYNTAX-085 and SYNTAX-086: the word alone, not the dot.</summary>
    [Theory]
    [InlineData("a field", "int count; int Read() => «this|this».count;")]
    [InlineData("a method", "void Take() { } void Read() { «this|this».Take(); }")]
    [InlineData("a property", "int Count { get; set; } void Read() { «this|this».Count = 1; }")]
    [InlineData("several in one statement", "int count; int Read() => «this|this».count + «this|this».count;")]
    [InlineData("a space before the dot", "int count; int Read() => «this|this» .count;")]
    [InlineData("a parameter of another name", "int count; void Read(int total) { «this|this».count = total; }")]
    [InlineData("the variable of the name is in another method", "int count; int Read() => «this|this».count; int Other(int count) => count;")]
    public Task RunAsync_WhenAThisIsNotNeeded_ShouldFindIt(string testCase, string member) => AssertFoundInClassAsync(testCase, member);

    /// <summary>Covers SYNTAX-086: where the name would mean something else without it, or the object itself is meant.</summary>
    [Theory]
    [InlineData("a parameter of the name", "int count; void Read(int count) { this.count = count; }")]
    [InlineData("a parameter of a constructor", "readonly int count; public Use(int count) { this.count = count; }")]
    [InlineData("a local variable of the name", "int count; int Read() { int count = 1; return this.count + count; }")]
    [InlineData("a parameter of a lambda", "int count; System.Func<int, int> Read() => count => this.count + count;")]
    [InlineData("an extension method", "int Read() => this.Grow();")]
    [InlineData("the object as a result", "Use Read() => this;")]
    [InlineData("the object as an argument", "void Take(Use use) { } void Read() { Take(this); }")]
    [InlineData("an element", "int this[int index] => index; int Read() => this[0];")]
    [InlineData("another constructor", "public Use() : this(1) { } public Use(int count) { }")]
    public Task RunAsync_WhenAThisIsNeeded_ShouldNotFindIt(string testCase, string member) => AssertFoundInClassAsync(testCase, member);

    /// <summary>Covers SYNTAX-085 and SYNTAX-086: every statement that can never run is a piece of its own.</summary>
    [Theory]
    [InlineData("after a return", "void Take() { } void Read() { return; «dead|Take();» }")]
    [InlineData("several after a return", "int Read() { return 1; «dead|int late = 1;» «dead|late++;» «dead|return late;» }")]
    [InlineData("after a throw", "void Take() { } void Read() { throw new System.Exception(); «dead|Take();» }")]
    [InlineData("after a break", "void Take() { } void Read(int value) { while (value > 0) { break; «dead|Take();» } Take(); }")]
    [InlineData("after a break of a switch", "void Take() { } void Read(int value) { switch (value) { case 1: Take(); break; «dead|Take();» } }")]
    [InlineData("after a continue", "void Take() { } void Read(int value) { while (value > 0) { continue; «dead|Take();» } }")]
    [InlineData("in a block below false", "void Take() { } void Read() { if (false) { «dead|Take();» «dead|Take();» } Take(); }")]
    [InlineData("below false without a block", "void Take() { } void Read() { if (false) «dead|Take();» Take(); }")]
    [InlineData("below a constant that is false", "const bool IsOn = false; void Take() { } void Read() { if (IsOn) { «dead|Take();» } }")]
    [InlineData("in a loop over false", "void Take() { } void Read() { while (false) { «dead|Take();» } }")]
    [InlineData("a statement with others inside it", "void Take() { } void Read(int value) { return; «dead|if (value > 0) { Take(); return; }» }")]
    [InlineData("after a choice that always returns", "void Take() { } int Read(bool value) { if (value) { return 1; } else { return 2; } «dead|Take();» }")]
    [InlineData("comments around it", "void Take() { }\n    void Read()\n    {\n        return;\n        // before\n        «dead|Take();» // after\n        /* between */\n        «dead|Take();»\n    }")]
    [InlineData("a statement over several lines", "void Take(int left, int right) { }\n    void Read()\n    {\n        return;\n        «dead|Take(\n            1,\n            2);»\n    }")]
    [InlineData("in a lambda", "void Take() { } System.Action Read() => () => { return; «dead|Take();» };")]
    [InlineData("in an accessor", "void Take() { } int Count { get { return 1; «dead|Take();» } }")]
    [InlineData("around a local function", "void Take() { } int Read() { return Late(); «dead|Take();» int Late() => 1; «dead|Take();» }")]
    public Task RunAsync_WhenAStatementCanNeverRun_ShouldFindIt(string testCase, string member) => AssertFoundInClassAsync(testCase, member);

    /// <summary>Covers SYNTAX-086: what can run after all is not found.</summary>
    [Theory]
    [InlineData("below a condition", "void Take() { } void Read(bool value) { if (value) { return; } Take(); }")]
    [InlineData("a statement that a goto reaches", "void Take() { } void Read(int value) { if (value > 0) { goto late; } return; late: Take(); Take(); }")]
    [InlineData("a local function after a return", "int Read() { return Late(); int Late() { return 1; } }")]
    [InlineData("below a field that is false now", "bool isOn = false; void Take() { } void Read() { if (isOn) { Take(); } }")]
    [InlineData("after a loop that ends by a break", "void Take() { } void Read() { while (true) { break; } Take(); }")]
    public Task RunAsync_WhenAStatementCanRun_ShouldNotFindIt(string testCase, string member) => AssertFoundInClassAsync(testCase, member);

    /// <summary>Covers SYNTAX-089 and SYNTAX-092: a piece inside another one is a piece of its own; of two that begin at the same place the longer is first.</summary>
    [Theory]
    [InlineData("a cast", "void Read(int value) { return; «dead|int late = «cast|(int)»value;» }")]
    [InlineData("a this at the start", "void Take() { } void Read() { return; «dead|«this|this».Take();» }")]
    [InlineData("both", "int count; int Read(int value) { return 1; «dead|«this|this».count = «cast|(int)»value;» «dead|return «this|this».count;» }")]
    [InlineData("one around the other", "int count; int Read() => «cast|(int)»«this|this».count;")]
    public Task RunAsync_WhenPiecesAreInsideOthers_ShouldFindEachOfThem(string testCase, string member) => AssertFoundInClassAsync(testCase, member);

    /// <summary>Covers SYNTAX-086: errors in the file do not switch the fading off elsewhere in it.</summary>
    [Theory]
    [InlineData("a type that is missing", "Missing gone;")]
    [InlineData("a value of the wrong type", "int Wrong() { return \"a\"; }")]
    [InlineData("a statement without its end", "void Wrong() { int late = 1 }")]
    public Task RunAsync_WhenTheFileHasAnError_ShouldFindTheRest(string testCase, string wrongMember) => AssertFoundAsync(
        testCase,
        $"«using|using System.Text;»\n\nnamespace App;\n\ninternal sealed class Use\n{{\n    {wrongMember}\n    int count;\n    int Read(int value) {{ return «cast|(int)»value + «this|this».count; «dead|return 2;» }}\n}}\n");

    /// <summary>Covers SYNTAX-092: a document without anything unnecessary, even an empty one, is answered with no pieces.</summary>
    [Theory]
    [InlineData("empty", "")]
    [InlineData("only a comment", "// nothing\n")]
    [InlineData("not C#", "\0é𝄞 <<< }}} \"")]
    public Task RunAsync_WhenNothingIsUnnecessary_ShouldAnswerNoPieces(string testCase, string text) => AssertFoundAsync(testCase, text);

    /// <summary>Covers SYNTAX-086: outside a project the language host cannot be sure of anything.</summary>
    [Fact]
    public async Task RunAsync_WhenTheFileIsInNoProject_ShouldAnswerNoPieces()
    {
        // Arrange
        const string Text = "using System.Text;\n\nclass Use\n{\n    int count;\n    int Read(int value) { return (int)value + this.count; return 2; }\n}\n";
        ulong version = await solution.OpenAsync(SampleCode.LoosePath, Text);

        // Act
        JsonNode outcome = await solution.AskAsync(SampleCode.LoosePath, version);

        // Assert
        Assert.Empty(UnnecessaryCodeSolution.PiecesOf(outcome));
    }

    /// <summary>Covers SYNTAX-092: a version the language host does not have, older or newer, is answered as cancelled.</summary>
    [Theory]
    [InlineData("the version before", -1)]
    [InlineData("a version that is still to come", 1)]
    public async Task RunAsync_WhenTheVersionIsAnother_ShouldAnswerCancelled(string testCase, int difference)
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, "using System.Text;\n");

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, difference < 0 ? version - 1 : version + 1);

        // Assert
        Assert.True(outcome.ToJsonString() == """{"kind":"cancelled"}""", $"{testCase}: {outcome.ToJsonString()}");
    }

    /// <summary>Covers SYNTAX-092: a document that is not open is answered as cancelled.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentIsNotOpen_ShouldAnswerCancelled()
    {
        // Act
        JsonNode outcome = await solution.AskAsync(Path.ChangeExtension(solution.UsePath, ".missing.cs"), 1);

        // Assert
        Assert.Equal("""{"kind":"cancelled"}""", outcome.ToJsonString());
    }

    /// <summary>Covers SYNTAX-092: an edit right behind the request changes nothing of its answer.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentChangesRightAfterTheRequest_ShouldAnswerForTheVersionAsked()
    {
        // Arrange: the lines go to the host together, so that it reads the change while it works on the request.
        MarkedCode code = MarkedCode.Parse("«using|using System.Text;»\n\nnamespace App;\n\ninternal sealed class Use;\n");
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);
        ulong requestId = solution.NextNumber();
        string change = JsonSerializer.Serialize(new
        {
            type = "documentChangedNotification",
            body = new { path = solution.UsePath, version = version + 1, changes = new[] { new { start = 0u, end = 0u, text = "// note\n" } } },
        });

        // Act
        await AssertRequestIsKnownAsync();
        await solution.Host.SendAsync(UnnecessaryCodeSolution.RequestLine(requestId, solution.UsePath, version) + "\n" + change);
        JsonNode body = await solution.Host.ReceiveUntilAsync("unnecessaryCodeResponse");

        // Assert
        Assert.Equal(requestId, body["requestId"]?.GetValue<ulong>());
        JsonNode? outcome = body["outcome"];
        Assert.NotNull(outcome);
        Assert.Equal(code.Describe(code.Pieces), code.Describe(UnnecessaryCodeSolution.PiecesOf(outcome)));
    }

    /// <summary>Covers SYNTAX-092: a cancelled request is answered too, exactly once, and as cancelled unless it was already done.</summary>
    [Fact]
    public async Task RunAsync_WhenTheRequestIsCancelled_ShouldAnswerItOnce()
    {
        // Arrange
        string[] lines =
        [
            UnnecessaryCodeSolution.OpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            UnnecessaryCodeSolution.RequestLine(5, SampleCode.LoosePath, 1),
            """{"type":"cancelRequestNotification","body":{"requestId":5}}""",
            """{"type":"cancelRequestNotification","body":{"requestId":5}}""",
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification", "unnecessaryCodeResponse"], output.MessageTypes);
        JsonNode body = HostOutput.ParseEnvelope(output.Lines[^1]).Body;
        Assert.Equal(5UL, body["requestId"]?.GetValue<ulong>());
        Assert.Contains(body["outcome"]?["kind"]?.GetValue<string>(), new[] { "cancelled", "completed" });
    }

    /// <summary>
    /// Covers SYNTAX-087 and SYNTAX-092: while a long document is analyzed, another request is answered, and a cancellation ends the
    /// analysis.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenAnotherRequestComesDuringALongAnalysis_ShouldAnswerItFirst()
    {
        // Arrange: the other request was answered once before, so that its first, slow run is over.
        await AssertRequestIsKnownAsync();
        string longText = "namespace App;\n\n" + string.Concat(Enumerable.Range(0, 20_000).Select(
            index => $"class Use{index} {{ int count; int Read(int value) {{ return (int)value + this.count; }} }}\n"));
        ulong looseVersion = await solution.OpenAsync(SampleCode.LoosePath, SampleCode.ShelfAndUse);
        await solution.Host.SendAsync(HighlightLine(solution.NextNumber(), looseVersion));
        await solution.Host.ReceiveUntilAsync("highlightSymbolResponse");
        ulong longVersion = await solution.OpenAsync(solution.UsePath, longText);
        ulong longRequest = solution.NextNumber();
        ulong otherRequest = solution.NextNumber();

        // Act
        await solution.Host.SendAsync(UnnecessaryCodeSolution.RequestLine(longRequest, solution.UsePath, longVersion));
        await solution.Host.SendAsync(HighlightLine(otherRequest, looseVersion));

        // Assert: waiting for the other answer skips what comes before it, so the long answer is found only if it comes after it.
        JsonNode other = await solution.Host.ReceiveUntilAsync("highlightSymbolResponse");
        Assert.Equal(otherRequest, other["requestId"]?.GetValue<ulong>());
        await solution.Host.SendAsync(JsonSerializer.Serialize(new { type = "cancelRequestNotification", body = new { requestId = longRequest } }));
        JsonNode answer = await solution.Host.ReceiveUntilAsync("unnecessaryCodeResponse");
        Assert.Equal(longRequest, answer["requestId"]?.GetValue<ulong>());
        Assert.Equal("cancelled", answer["outcome"]?["kind"]?.GetValue<string>());
    }

    // Fails at once, instead of waiting for an answer that never comes, when the host does not know the request.
    private async Task AssertRequestIsKnownAsync() => await solution.AskAsync(Path.ChangeExtension(solution.UsePath, ".missing.cs"), 1);

    private static string HighlightLine(ulong requestId, ulong version) => JsonSerializer.Serialize(new
    {
        type = "highlightSymbolRequest",
        body = new { requestId, path = SampleCode.LoosePath, version, position = (uint)"class ".Length },
    });

    // Checks the pieces of a class of the project with `member` in it. Another class has an extension method for it.
    private Task AssertFoundInClassAsync(string testCase, string member) => AssertFoundAsync(
        testCase,
        $"namespace App;\n\ninternal sealed class Use\n{{\n    {member}\n}}\n\ninternal static class UseExtensions\n{{\n    public static int Grow(this Use use) => 1;\n}}\n");

    // Checks that the host finds exactly the pieces that are marked, in their order.
    private async Task AssertFoundAsync(string testCase, string marked)
    {
        // Arrange
        MarkedCode code = MarkedCode.Parse(marked);

        // Act
        IReadOnlyList<UnnecessaryPiece> found = await solution.FindInAsync(code.Text);

        // Assert
        string expected = code.Describe(code.Pieces);
        string actual = code.Describe(found);
        Assert.True(expected == actual, $"{testCase}: expected\n{expected}\nbut found\n{actual}");
    }
}
