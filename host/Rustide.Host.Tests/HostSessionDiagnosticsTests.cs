using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for how <see cref="HostSession"/> answers a request for the errors, warnings and messages of a document (DIAG-001 to
/// DIAG-007 and DIAG-040 to DIAG-042). What is expected is marked in the code itself: see <see cref="MarkedDiagnostics"/>.
/// </summary>
public sealed class HostSessionDiagnosticsTests(DiagnosticsSolution solution) : IClassFixture<DiagnosticsSolution>
{
    /// <summary>Covers DIAG-001 and DIAG-004: what the compiler says about syntax and meaning, at its place.</summary>
    [Theory]
    [InlineData("a name that is missing", "void Read() { «error CS0103|Missing»(); }")]
    [InlineData("a type that is missing", "«error CS0246|Missing» gone;")]
    [InlineData("a value of the wrong type", "int Read() => «error CS0029|\"a\"»;")]
    [InlineData("a path without a result", "int «error CS0161|Read»(int value) { if (value > 0) { return 1; } }")]
    [InlineData("a statement without its end, before a bracket", "void Read(int late) { late = 1 «error CS1002|}»")]
    [InlineData("a statement without its end, before a line break", "void Read(int late)\n    {\n        late = 1«error CS1002|»\n        late++;\n    }")]
    [InlineData("a variable that nothing uses", "void Read() { int «warning CS0168|late»; }")]
    [InlineData("a statement that can never run", "int Read() { return 1; «warning CS0162|return» 2; }")]
    [InlineData("something obsolete", "[System.Obsolete(\"old\")] void Old() { } void Read() { «warning CS0618|Old()»; }")]
    [InlineData("two on one line", "void Read() { int «warning CS0168|late»; «error CS0103|Missing»(); }")]
    [InlineData("characters of several units before it", "// é𝄞\n    string Read() => \"𝄞\" + «error CS0103|Missing»;")]
    [InlineData("nothing wrong", "int Read(int value) => value;")]
    public Task RunAsync_WhenTheCompilerFindsSomething_ShouldTellItWithItsPlace(string testCase, string member) =>
        AssertFoundAsync(testCase, solution.UsePath, InClass(member));

    /// <summary>Covers DIAG-001 and DIAG-004: diagnostics of the whole file and of directives.</summary>
    [Theory]
    [InlineData("a directive that warns", "namespace App;\n\n#warning «warning CS1030|late»\n#error «error CS1029|later»\ninternal sealed class Use;\n")]
    [InlineData("a namespace that is missing", "using «error CS0246|Missing».Library;\n\nnamespace App;\n\ninternal sealed class Use;\n")]
    [InlineData("a value that may be null", "#nullable enable\nnamespace App;\n\ninternal sealed class Use\n{\n    string Read() => «warning CS8603|null»;\n}\n")]
    [InlineData("a type that another file declares", "namespace App;\n\ninternal sealed class «error CS0101|Twice»;\n")]
    [InlineData("a comment without its end", "class Use;\n«error CS1035|»/* never closed")]
    [InlineData("other line ends", "namespace App;\r\n\r\ninternal sealed class Use\r\n{\r\n    void Read(int late) { late = 1«error CS1002|»\r\n    }\r\n}\r\n")]
    [InlineData("a type of the project beside it", "using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public Shelf Own;\n}\n")]
    [InlineData("an empty file", "")]
    public Task RunAsync_WhenTheFileIsOpen_ShouldTellWhatIsWrongInIt(string testCase, string marked) => AssertFoundAsync(testCase, solution.UsePath, marked);

    /// <summary>Covers DIAG-001: what counts is the frontend's text, not the file, and each of its versions.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentWasChanged_ShouldTellWhatIsWrongInTheNewText()
    {
        // Arrange
        MarkedDiagnostics code = MarkedDiagnostics.Parse(InClass("void Read() { }"));
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);
        uint place = (uint)code.Text.IndexOf("{ }", StringComparison.Ordinal) + 2;
        ulong next = solution.NextNumber();

        // Act
        JsonNode before = await solution.AskAsync(solution.UsePath, version);
        await solution.Host.SendAsync(ChangedLine(next, place, "Missing(); "));
        JsonNode after = await solution.AskAsync(solution.UsePath, next);

        // Assert
        Assert.Empty(DiagnosticsSolution.DiagnosticsOf(before));
        FoundDiagnostic found = Assert.Single(DiagnosticsSolution.DiagnosticsOf(after));
        Assert.Equal((place, 7u, "CS0103"), (found.Start, found.Length, found.Id));
    }

    /// <summary>Covers DIAG-011: what is wrong depends on the text that another open document has, not on its file.</summary>
    [Fact]
    public async Task RunAsync_WhenAnotherOpenDocumentDeclaresTheName_ShouldNotTellThatItIsMissing()
    {
        // Arrange
        string other = solution.PathOf("App/Twice.cs");
        MarkedDiagnostics code = MarkedDiagnostics.Parse(InClass("«error CS0246|Fresh» fresh;"));
        JsonNode before = await solution.FindInAsync(solution.UsePath, code.Text);
        await solution.OpenAsync(other, "namespace App;\n\ninternal sealed class Twice;\n\ninternal sealed class Fresh;\n");

        // Act
        JsonNode after = await solution.FindInAsync(solution.UsePath, code.Text);

        // Assert
        await solution.Host.SendAsync(JsonSerializer.Serialize(new { type = "documentClosedNotification", body = new { path = other } }));
        Assert.Equal(code.Expected, code.Describe(DiagnosticsSolution.DiagnosticsOf(before)));
        Assert.Empty(DiagnosticsSolution.DiagnosticsOf(after));
    }

    /// <summary>
    /// Covers DIAG-008 and DIAG-041: closing another document without saving it brings its file back, and a request about that
    /// document, sent right before, is answered for the text it had.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenAnotherDocumentIsClosedWithoutSaving_ShouldGoByItsFile()
    {
        // Arrange
        solution.AssertRequestIsKnown();
        string other = solution.PathOf("App/Twice.cs");
        MarkedDiagnostics otherCode = MarkedDiagnostics.Parse("namespace App;\n\ninternal sealed class Twice;\n\ninternal sealed class Fresh { «error CS0246|Gone» gone; }\n");
        MarkedDiagnostics code = MarkedDiagnostics.Parse(InClass("«error CS0246|Fresh» fresh;"));
        ulong otherVersion = await solution.OpenAsync(other, otherCode.Text);
        JsonNode before = await solution.FindInAsync(solution.UsePath, code.Text);

        // Act
        await solution.Host.SendAsync(DiagnosticsSolution.RequestLine(solution.NextNumber(), other, otherVersion) + "\n"
            + JsonSerializer.Serialize(new { type = "documentClosedNotification", body = new { path = other } }));
        JsonNode aboutOther = await solution.Host.ReceiveUntilAsync("diagnosticsResponse");
        JsonNode after = await solution.FindInAsync(solution.UsePath, code.Text);

        // Assert
        Assert.Empty(DiagnosticsSolution.DiagnosticsOf(before));
        JsonNode? outcome = aboutOther["outcome"];
        Assert.NotNull(outcome);
        Assert.Equal(otherCode.Expected, otherCode.Describe(DiagnosticsSolution.DiagnosticsOf(outcome)));
        Assert.Equal(code.Expected, code.Describe(DiagnosticsSolution.DiagnosticsOf(after)));
    }

    /// <summary>Covers DIAG-008 and SYNTAX-083: the frontend hears that earlier answers may be different now.</summary>
    [Fact]
    public async Task RunAsync_WhenAChangedDocumentIsClosed_ShouldTellThatItKnowsSomethingElse()
    {
        // Arrange
        string other = solution.PathOf("App/Twice.cs");
        await solution.OpenAsync(other, "namespace App;\n\ninternal sealed class Another;\n");

        // Act
        await solution.Host.SendAsync(JsonSerializer.Serialize(new { type = "documentClosedNotification", body = new { path = other } }));

        // Assert
        await solution.Host.ReceiveUntilAsync("languageKnowledgeChangedNotification");
    }

    /// <summary>Covers DIAG-004: the compiler's message comes unchanged and names what is wrong, and the address of the help is one that a browser opens.</summary>
    [Fact]
    public async Task RunAsync_WhenADiagnosticHasHelp_ShouldTellItsMessageAndAddress()
    {
        // Act
        JsonNode outcome = await solution.FindInAsync(solution.UsePath, InClass("void Read() { Missing(); }"));

        // Assert: the words of the message are those of the machine's language, the name in it is not.
        FoundDiagnostic found = Assert.Single(DiagnosticsSolution.DiagnosticsOf(outcome));
        Assert.Contains("Missing", found.Message, StringComparison.Ordinal);
        Assert.NotNull(found.HelpAddress);
        Assert.StartsWith("https://", found.HelpAddress, StringComparison.Ordinal);
        Assert.Contains("CS0103", found.HelpAddress, StringComparison.Ordinal);
    }

    /// <summary>Covers DIAG-002: what the code switches off, and what is only a hint, is not told.</summary>
    [Theory]
    [InlineData("a directive that nothing needs", "using System.Text;\n\nnamespace App;\n\ninternal sealed class Use;\n")]
    [InlineData("a warning that is switched off", "namespace App;\n\ninternal sealed class Use\n{\n#pragma warning disable CS0168\n    void Read() { int late; }\n#pragma warning restore CS0168\n    void Again() { int «warning CS0168|late»; }\n}\n")]
    public Task RunAsync_WhenSomethingIsHiddenOrSuppressed_ShouldLeaveItOut(string testCase, string marked) => AssertFoundAsync(testCase, solution.UsePath, marked);

    /// <summary>Covers DIAG-002: a project that treats warnings as errors has errors, and what it does not want to know is left out.</summary>
    [Fact]
    public Task RunAsync_WhenTheProjectDecidesAboutWarnings_ShouldFollowIt() =>
        AssertFoundAsync("a strict project", solution.PathOf("Strict/Use.cs"), InClass("void Read() { int «error CS0168|late»; int other = 1; }"));

    /// <summary>Covers DIAG-002: the severities of an <c>.editorconfig</c> file count: an error, a message, a hint and none at all.</summary>
    [Fact]
    public Task RunAsync_WhenAnEditorConfigSetsSeverities_ShouldFollowIt() => AssertFoundAsync(
        "rated diagnostics",
        solution.PathOf("App/Rated.cs"),
        "namespace App;\n\ninternal sealed class Rated\n{\n    void Read() { int «message CS0168|late»; int other = 1; return; «error CS0162|Old»(); }\n"
            + "    [System.Obsolete(\"old\")] void Old() { }\n    void Next() { Old(); }\n}\n");

    /// <summary>Covers DIAG-003: a <c>#line</c> directive moves nothing, in a named file, in a hidden part, or back.</summary>
    [Fact]
    public Task RunAsync_WhenLinesAreRenamed_ShouldTellTheRealPlaces() => AssertFoundAsync(
        "renamed lines",
        solution.UsePath,
        "namespace App;\n\n#line 200 \"Elsewhere.cs\"\ninternal sealed class Use\n{\n    void Read() { «error CS0103|Missing»(); }\n}\n"
            + "#line hidden\ninternal sealed class Hidden { «error CS0246|Gone» gone; }\n#line default\ninternal sealed class Last { «error CS0246|Gone» gone; }\n");

    /// <summary>Covers DIAG-005: the compiler reports both missing brackets at the end of the file, which is the same diagnostic.</summary>
    [Fact]
    public Task RunAsync_WhenTheCompilerReportsTheSameTwice_ShouldTellItOnce() =>
        AssertFoundAsync("two missing brackets", solution.UsePath, "namespace App;\n\ninternal sealed class Use\n{\n    void Read() {«error CS1513|»");

    /// <summary>Covers DIAG-005 and DIAG-006: a file of two projects has what is wrong in either of them, and what is wrong in both once.</summary>
    [Fact]
    public Task RunAsync_WhenTheFileIsInTwoProjects_ShouldTellTheDiagnosticsOfBoth() => AssertFoundAsync(
        "a shared file",
        solution.PathOf("First/Shared.cs"),
        "internal sealed class Shared\n{\n    «error CS0246|Missing» gone;\n#if FIRST\n    «error CS0246|Early» early;\n#endif\n#if SECOND\n    «error CS0246|Late» late;\n#endif\n}\n");

    /// <summary>Covers DIAG-007: nobody knows what a file outside a project may refer to, so only its syntax can be wrong.</summary>
    [Fact]
    public Task RunAsync_WhenTheFileIsInNoProject_ShouldTellErrorsOfSyntaxOnly() => AssertFoundAsync(
        "a loose file",
        SampleCode.LoosePath,
        "using Missing.Library;\n\nclass Use\n{\n    Missing gone;\n    void Read(int late) { int unused; Missing(); late = 1 «error CS1002|}»\n}\n",
        isSyntaxOnly: true);

    /// <summary>Covers DIAG-009: what only a script may have is no error in one, and what is wrong in a script is.</summary>
    [Theory]
    [InlineData("directives and a value at the end", "Run.csx", "#r \"nuget: Sample, 1.0\"\n#load \"Other.csx\"\nusing System;\n\n1 + 1")]
    [InlineData("a line that names the program to run it", "Run.csx", "#!/usr/bin/env dotnet-script\nint late = 1;\nlate + 1\n")]
    [InlineData("an ending in other letters", "Run.CSX", "#r \"Sample.dll\"\n1 + 1")]
    [InlineData("members between statements", "Run.csx", "int Twice(int value) => value * 2;\nclass Shelf { }\nTwice(2);\npublic int count = 1;\ncount")]
    [InlineData("a statement without its end", "Run.csx", "#r \"Sample.dll\"\nint late = 1«error CS1002|»\nlate++;\n1 + 1")]
    [InlineData("a directive behind code", "Run.csx", "int late = 1;\n#«error CS7009|r» \"Sample.dll\"\n")]
    public Task RunAsync_WhenTheFileIsAScript_ShouldReadItAsOne(string testCase, string name, string marked) =>
        AssertFoundAsync(testCase, Path.Combine(Path.GetDirectoryName(SampleCode.LoosePath)!, name), marked, isSyntaxOnly: true);

    /// <summary>Covers DIAG-007: Roslyn takes files whose names differ only in capitals for one file, but a file in no project stands alone.</summary>
    [Fact]
    public async Task RunAsync_WhenLooseFilesDifferOnlyInCapitals_ShouldTellOnlyWhatIsWrongInTheOneAsked()
    {
        // Arrange
        string folder = Path.GetDirectoryName(SampleCode.LoosePath)!;
        await solution.OpenAsync(Path.Combine(folder, "Twin.cs"), "class Late { int late = 1 }");

        // Act
        JsonNode outcome = await solution.FindInAsync(Path.Combine(folder, "Twin.CS"), "class Late { }");

        // Assert
        Assert.Empty(DiagnosticsSolution.DiagnosticsOf(outcome));
    }

    /// <summary>Covers DIAG-009: a script stays one while it is edited.</summary>
    [Fact]
    public async Task RunAsync_WhenAScriptWasChanged_ShouldStillReadItAsOne()
    {
        // Arrange
        string path = Path.ChangeExtension(SampleCode.LoosePath, ".csx");
        await solution.OpenAsync(path, "1 + 1");
        ulong version = solution.NextNumber();

        // Act
        await solution.Host.SendAsync(JsonSerializer.Serialize(new
        {
            type = "documentChangedNotification",
            body = new { path, version, changes = new[] { new { start = 0, end = 0, text = "#r \"Sample.dll\"\n" } } },
        }));

        // Assert
        Assert.Empty(DiagnosticsSolution.DiagnosticsOf(await solution.AskAsync(path, version)));
    }

    /// <summary>Covers DIAG-009: a file that is no script does not get the rules of one.</summary>
    [Fact]
    public async Task RunAsync_WhenTheFileIsNoScript_ShouldTellWhatOnlyAScriptMayHave()
    {
        // Act
        JsonNode outcome = await solution.FindInAsync(SampleCode.LoosePath, "#r \"Sample.dll\"\n1 + 1");

        // Assert
        IReadOnlyList<FoundDiagnostic> found = DiagnosticsSolution.DiagnosticsOf(outcome);
        Assert.Contains(found, each => each.Start < 15);
        Assert.Contains(found, each => each.Start > 15);
    }

    /// <summary>Covers DIAG-007: without a core library every word would be an error, which would be told of a project that was only not restored.</summary>
    [Fact]
    public Task RunAsync_WhenTheProjectHasNoCoreLibrary_ShouldTellErrorsOfSyntaxOnly() =>
        AssertFoundAsync("a bare project", solution.PathOf("Bare/Use.cs"), InClass("void Read(int late) { Missing(); late = 1 «error CS1002|}»"), isSyntaxOnly: true);

    /// <summary>Covers DIAG-041: diagnostics come in the order of the text; of two that start at the same place the longer is first.</summary>
    [Theory]
    [InlineData("a text that is not C#", "\0é𝄞 <<< }}} \"")]
    [InlineData("many of every kind", "namespace App;\n\nclass Use : Missing, Gone\n{\n    int Read() { int late; return \"a\" }\n    int Read() { Missing(; }\n    void\n}\n}\n")]
    public async Task RunAsync_WhenThereAreManyDiagnostics_ShouldTellThemInOrder(string testCase, string text)
    {
        // Act
        IReadOnlyList<FoundDiagnostic> found = DiagnosticsSolution.DiagnosticsOf(await solution.FindInAsync(solution.UsePath, text));

        // Assert
        Assert.True(found.Count > 3, $"{testCase}: {found.Count} were found");
        IEnumerable<FoundDiagnostic> ordered = found.OrderBy(each => each.Start).ThenByDescending(each => each.Length).ThenBy(RankOf).ThenBy(each => each.Id, StringComparer.Ordinal);
        Assert.Equal(ordered, found);
        Assert.Equal(found.Distinct(), found);
        Assert.All(found, each => Assert.True(each.Start + (long)each.Length <= text.Length, $"{testCase}: {each} is not in the text"));
    }

    /// <summary>
    /// Covers DIAG-042: of 10,000 errors and as many warnings the first 1,000 errors are told, also when the warnings come first, and the
    /// others are counted.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenThereAreTooManyDiagnostics_ShouldTellTheWorstAndCountTheOthers()
    {
        // Arrange
        string warnings = string.Concat(Enumerable.Range(0, 10_000).Select(index => $"    void Read{index}() {{ int late; }}\n"));
        string errors = string.Concat(Enumerable.Range(0, 10_000).Select(index => $"    Missing{index} gone{index};\n"));
        string text = $"namespace App;\n\ninternal sealed class Use\n{{\n{warnings}{errors}}}\n";

        // Act
        JsonNode outcome = await solution.FindInAsync(solution.UsePath, text);

        // Assert
        IReadOnlyList<FoundDiagnostic> found = DiagnosticsSolution.DiagnosticsOf(outcome);
        Assert.Equal(1_000, found.Count);
        Assert.All(found, each => Assert.Equal("CS0246", each.Id));
        Assert.Equal((uint)text.IndexOf("Missing0 ", StringComparison.Ordinal), found[0].Start);
        Assert.Equal((uint)text.IndexOf("Missing999 ", StringComparison.Ordinal), found[^1].Start);
        Assert.Equal(19_000u, outcome["omittedCount"]?.GetValue<uint>());
    }

    /// <summary>Covers DIAG-042: nothing is left out below the limit.</summary>
    [Fact]
    public async Task RunAsync_WhenThereAreFewDiagnostics_ShouldCountNoOthers()
    {
        // Act
        JsonNode outcome = await solution.FindInAsync(solution.UsePath, InClass("Missing gone;"));

        // Assert
        Assert.Single(DiagnosticsSolution.DiagnosticsOf(outcome));
        Assert.Equal(0u, outcome["omittedCount"]?.GetValue<uint>());
    }

    /// <summary>Covers DIAG-042: a message that repeats a very long name is cut at its limit, never inside a character.</summary>
    [Theory]
    [InlineData("letters of one unit", "a", 20_000)]
    [InlineData("letters of two units", "𠀀", 10_000)]
    [InlineData("letters of two units, moved by one", "a𠀀", 7_000)]
    public async Task RunAsync_WhenAMessageIsVeryLong_ShouldCutIt(string testCase, string letters, int count)
    {
        // Arrange
        string name = string.Concat(Enumerable.Repeat(letters, count));

        // Act
        JsonNode outcome = await solution.FindInAsync(solution.UsePath, InClass($"object Read() => {name};"));

        // Assert
        IReadOnlyList<FoundDiagnostic> found = DiagnosticsSolution.DiagnosticsOf(outcome);
        Assert.NotEmpty(found);
        Assert.Contains(found, each => each.Message.EndsWith('…'));
        foreach (FoundDiagnostic each in found)
        {
            Assert.True(each.Message.Length <= 10_000, $"{testCase}: a message has {each.Message.Length} units");
            Assert.True(!each.Message.EndsWith('…') || each.Message.Length >= 9_999, $"{testCase}: a message was cut to {each.Message.Length} units");
            Assert.True(IsWhole(each.Message), $"{testCase}: a message is cut inside a character");
        }
    }

    /// <summary>Covers DIAG-041: a version the language host does not have, older or newer, is answered as cancelled.</summary>
    [Theory]
    [InlineData("the version before", -1)]
    [InlineData("a version that is still to come", 1)]
    public async Task RunAsync_WhenTheVersionIsAnother_ShouldAnswerCancelled(string testCase, int difference)
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, "class Use;\n");

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, difference < 0 ? version - 1 : version + 1);

        // Assert
        Assert.True(outcome.ToJsonString() == """{"kind":"cancelled"}""", $"{testCase}: {outcome.ToJsonString()}");
    }

    /// <summary>Covers DIAG-041: a document that is not open is answered as cancelled.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentIsNotOpen_ShouldAnswerCancelled()
    {
        // Act
        JsonNode outcome = await solution.AskAsync(Path.ChangeExtension(solution.UsePath, ".missing.cs"), 1);

        // Assert
        Assert.Equal("""{"kind":"cancelled"}""", outcome.ToJsonString());
    }

    /// <summary>Covers DIAG-041: an edit right behind the request changes nothing of its answer.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentChangesRightAfterTheRequest_ShouldAnswerForTheVersionAsked()
    {
        // Arrange: the lines go to the host together, so that it reads the change while it works on the request.
        solution.AssertRequestIsKnown();
        MarkedDiagnostics code = MarkedDiagnostics.Parse(InClass("«error CS0246|Missing» gone;"));
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);
        ulong requestId = solution.NextNumber();
        string lines = DiagnosticsSolution.RequestLine(requestId, solution.UsePath, version) + "\n" + ChangedLine(solution.NextNumber(), 0, "// note\n");

        // Act
        await solution.Host.SendAsync(lines);
        JsonNode body = await solution.Host.ReceiveUntilAsync("diagnosticsResponse");

        // Assert
        Assert.Equal(requestId, body["requestId"]?.GetValue<ulong>());
        JsonNode? outcome = body["outcome"];
        Assert.NotNull(outcome);
        Assert.Equal(code.Expected, code.Describe(DiagnosticsSolution.DiagnosticsOf(outcome)));
    }

    /// <summary>Covers DIAG-041: a cancelled request is answered too, exactly once, and as cancelled unless it was already done.</summary>
    [Fact]
    public async Task RunAsync_WhenTheRequestIsCancelled_ShouldAnswerItOnce()
    {
        // Arrange
        string[] lines =
        [
            DiagnosticsSolution.OpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            DiagnosticsSolution.RequestLine(5, SampleCode.LoosePath, 1),
            """{"type":"cancelRequestNotification","body":{"requestId":5}}""",
            """{"type":"cancelRequestNotification","body":{"requestId":5}}""",
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification", "diagnosticsResponse"], output.MessageTypes);
        JsonNode body = HostOutput.ParseEnvelope(output.Lines[^1]).Body;
        Assert.Equal(5UL, body["requestId"]?.GetValue<ulong>());
        Assert.Contains(body["outcome"]?["kind"]?.GetValue<string>(), new[] { "cancelled", "completed" });
    }

    /// <summary>Covers DIAG-014: while a long document is analyzed, another request is answered, and a cancellation ends the analysis.</summary>
    [Fact]
    public async Task RunAsync_WhenAnotherRequestComesDuringALongAnalysis_ShouldAnswerItFirst()
    {
        // Arrange: the other request was answered once before, so that its first, slow run is over.
        solution.AssertRequestIsKnown();
        string longText = "namespace App;\n\n" + string.Concat(Enumerable.Range(0, 20_000).Select(
            index => $"class Use{index} {{ int count; int Read(int value) {{ int late; return value + count; }} }}\n"));
        ulong looseVersion = await solution.OpenAsync(SampleCode.LoosePath, SampleCode.ShelfAndUse);
        await solution.Host.SendAsync(HighlightLine(solution.NextNumber(), looseVersion));
        await solution.Host.ReceiveUntilAsync("highlightSymbolResponse");
        ulong longVersion = await solution.OpenAsync(solution.UsePath, longText);
        ulong longRequest = solution.NextNumber();
        ulong otherRequest = solution.NextNumber();

        // Act
        await solution.Host.SendAsync(DiagnosticsSolution.RequestLine(longRequest, solution.UsePath, longVersion));
        await solution.Host.SendAsync(HighlightLine(otherRequest, looseVersion));

        // Assert: waiting for the other answer skips what comes before it, so the long answer is found only if it comes after it.
        JsonNode other = await solution.Host.ReceiveUntilAsync("highlightSymbolResponse");
        Assert.Equal(otherRequest, other["requestId"]?.GetValue<ulong>());
        await solution.Host.SendAsync(JsonSerializer.Serialize(new { type = "cancelRequestNotification", body = new { requestId = longRequest } }));
        JsonNode answer = await solution.Host.ReceiveUntilAsync("diagnosticsResponse");
        Assert.Equal(longRequest, answer["requestId"]?.GetValue<ulong>());
        Assert.Equal("cancelled", answer["outcome"]?["kind"]?.GetValue<string>());
    }

    // Returns a file of the project whose class `Use` has `member`.
    private static string InClass(string member) => $"namespace App;\n\ninternal sealed class Use\n{{\n    {member}\n}}\n";

    private static int RankOf(FoundDiagnostic diagnostic) => Array.IndexOf(["error", "warning", "message"], diagnostic.Severity);

    private static bool IsWhole(string text)
    {
        for (int index = 0; index < text.Length; index++)
        {
            if (char.IsHighSurrogate(text[index]) && index + 1 < text.Length && char.IsLowSurrogate(text[index + 1]))
            {
                index++;
            }
            else if (char.IsSurrogate(text[index]))
            {
                return false;
            }
        }
        return true;
    }

    private static string HighlightLine(ulong requestId, ulong version) => JsonSerializer.Serialize(new
    {
        type = "highlightSymbolRequest",
        body = new { requestId, path = SampleCode.LoosePath, version, position = (uint)"class ".Length },
    });

    // Returns the line that inserts `text` at `place` of `App/Use.cs`.
    private string ChangedLine(ulong version, uint place, string text) => JsonSerializer.Serialize(new
    {
        type = "documentChangedNotification",
        body = new { path = solution.UsePath, version, changes = new[] { new { start = place, end = place, text } } },
    });

    // Checks that the host finds exactly the diagnostics that are marked, in their order, and says whether it looked at syntax only.
    private async Task AssertFoundAsync(string testCase, string path, string marked, bool isSyntaxOnly = false)
    {
        // Arrange
        MarkedDiagnostics code = MarkedDiagnostics.Parse(marked);

        // Act
        JsonNode outcome = await solution.FindInAsync(path, code.Text);

        // Assert
        string actual = code.Describe(DiagnosticsSolution.DiagnosticsOf(outcome));
        Assert.True(code.Expected == actual, $"{testCase}: expected\n{code.Expected}\nbut found\n{actual}");
        Assert.Equal(isSyntaxOnly, outcome["isSyntaxOnly"]?.GetValue<bool>());
    }
}
