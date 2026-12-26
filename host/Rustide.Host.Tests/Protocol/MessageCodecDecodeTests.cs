using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for <see cref="MessageCodec.DecodeMessageToHost"/>. The well-formed lines are those the Rust crate
/// <c>rustide-host-protocol</c> writes in its wire-format tests.
/// </summary>
public sealed class MessageCodecDecodeTests
{
    [Fact]
    public void DecodeMessageToHost_WhenLineIsEvaluateProjectsRequest_ShouldReturnTheRequest()
    {
        // Arrange
        const string Line = """{"type":"evaluateProjectsRequest","body":{"requestId":3,"solutionPath":"C:/Solutions/Sample/Sample.slnx","projectPaths":["C:/Solutions/Sample/Sample.App/Sample.App.csproj"]}}""";

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(Line);

        // Assert
        EvaluateProjectsRequest request = Assert.IsType<EvaluateProjectsRequest>(message);
        Assert.Equal(3UL, request.RequestId);
        Assert.Equal("C:/Solutions/Sample/Sample.slnx", request.SolutionPath);
        Assert.Equal(["C:/Solutions/Sample/Sample.App/Sample.App.csproj"], request.ProjectPaths);
        Assert.Null(request.Configuration);
        Assert.Null(request.Platform);
    }

    [Fact]
    public void DecodeMessageToHost_WhenEvaluateProjectsRequestNamesAConfigurationAndPlatform_ShouldReturnThem()
    {
        // Arrange
        const string Line = """{"type":"evaluateProjectsRequest","body":{"requestId":3,"solutionPath":"C:/Solutions/Sample/Sample.slnx","projectPaths":["C:/Solutions/Sample/Sample.App/Sample.App.csproj"],"configuration":"Release","platform":"x64"}}""";

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(Line);

        // Assert
        EvaluateProjectsRequest request = Assert.IsType<EvaluateProjectsRequest>(message);
        Assert.Equal("Release", request.Configuration);
        Assert.Equal("x64", request.Platform);
    }

    [Fact]
    public void DecodeMessageToHost_WhenLineIsCancelRequestNotification_ShouldReturnTheNotification()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost("""{"type":"cancelRequestNotification","body":{"requestId":2}}""");

        // Assert
        Assert.Equal(new CancelRequestNotification(2), message);
    }

    [Theory]
    [InlineData("\n")]
    [InlineData("\r\n")]
    [InlineData("")]
    public void DecodeMessageToHost_WhenLineEndsWithLineBreaks_ShouldIgnoreThem(string ending)
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost("""{"type":"cancelRequestNotification","body":{"requestId":2}}""" + ending);

        // Assert
        Assert.Equal(new CancelRequestNotification(2), message);
    }

    [Fact]
    public void DecodeMessageToHost_WhenFieldsComeInAnotherOrder_ShouldReturnTheMessage()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(
            """{"body":{"projectPaths":["é𝄞"],"solutionPath":"C:/S.slnx","requestId":18446744073709551615},"type":"evaluateProjectsRequest"}""");

        // Assert
        EvaluateProjectsRequest request = Assert.IsType<EvaluateProjectsRequest>(message);
        Assert.Equal(ulong.MaxValue, request.RequestId);
        Assert.Equal(["é𝄞"], request.ProjectPaths);
    }

    [Fact]
    public void DecodeMessageToHost_WhenLineIsOpenWorkspaceRequest_ShouldReturnTheRequest()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(
            """{"type":"openWorkspaceRequest","body":{"requestId":4,"solutionPath":"C:/Solutions/Sample/Sample.sln"}}""");

        // Assert
        Assert.Equal(new OpenWorkspaceRequest(4, "C:/Solutions/Sample/Sample.sln"), message);
    }

    [Fact]
    public void DecodeMessageToHost_WhenOpenWorkspaceRequestNamesAConfigurationAndPlatform_ShouldReturnThem()
    {
        // Arrange
        const string Line = """{"type":"openWorkspaceRequest","body":{"requestId":4,"solutionPath":"C:/Solutions/Sample/Sample.sln","configuration":"Debug","platform":"Any CPU"}}""";

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(Line);

        // Assert
        OpenWorkspaceRequest request = Assert.IsType<OpenWorkspaceRequest>(message);
        Assert.Equal("Debug", request.Configuration);
        Assert.Equal("Any CPU", request.Platform);
    }

    [Fact]
    public void DecodeMessageToHost_WhenLineIsWorkspaceClosedNotification_ShouldReturnTheNotification()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost("""{"type":"workspaceClosedNotification","body":{}}""");

        // Assert
        Assert.Equal(new WorkspaceClosedNotification(), message);
    }

    [Fact]
    public void DecodeMessageToHost_WhenLineIsDocumentOpenedNotification_ShouldReturnTheNotification()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(
            """{"type":"documentOpenedNotification","body":{"path":"C:/Sample/Program.cs","version":1,"text":"class A;\né𝄞"}}""");

        // Assert
        Assert.Equal(new DocumentOpenedNotification("C:/Sample/Program.cs", 1, "class A;\né𝄞"), message);
    }

    [Fact]
    public void DecodeMessageToHost_WhenLineIsSourceFilesAddedNotification_ShouldReturnTheNotification()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(
            """{"type":"sourceFilesAddedNotification","body":{"projectPath":"C:/a.csproj","paths":["C:/a.cs","C:/Café.cs"]}}""");

        // Assert
        SourceFilesAddedNotification notification = Assert.IsType<SourceFilesAddedNotification>(message);
        Assert.Equal("C:/a.csproj", notification.ProjectPath);
        Assert.Equal(["C:/a.cs", "C:/Café.cs"], notification.Paths);
    }

    /// <summary>Covers DIAG-044: up to a thousand paths, none among them, are read as they are, also those that can be no path.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenLineIsSourceFilesChangedNotification_ShouldReturnTheNotification()
    {
        // Arrange
        string[][] cases = [["C:/a.cs", "C:/Caf\u00E9.cs"], [], ["", "a.cs", "\0", "a.cs"], [.. Enumerable.Range(0, 1_000).Select(number => $"C:/File{number}.cs")]];
        foreach (string[] paths in cases)
        {
            // Act
            IMessageToHost message = MessageCodec.DecodeMessageToHost(ChangedFilesLine(paths));

            // Assert
            Assert.Equal(paths, Assert.IsType<SourceFilesChangedNotification>(message).Paths);
        }
    }

    /// <summary>Covers DIAG-044: too many paths, a null among them, an unknown field and a missing one make the message invalid, and what is wrong is named.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenAMessageAboutChangedFilesBreaksTheRules_ShouldThrow()
    {
        // Arrange
        (string Line, string Named)[] cases =
        [
            (ChangedFilesLine([.. Enumerable.Range(0, 1_001).Select(number => $"C:/File{number}.cs")]), "`paths`"),
            ("""{"type":"sourceFilesChangedNotification","body":{"paths":["C:/a.cs",null]}}""", "`paths`"),
            ("""{"type":"sourceFilesChangedNotification","body":{"paths":[],"extra":1}}""", "extra"),
            ("""{"type":"sourceFilesChangedNotification","body":{}}""", "paths"),
            ("""{"type":"sourceFilesChangedNotification","body":{"paths":null}}""", "paths"),
        ];
        foreach ((string line, string named) in cases)
        {
            // Act
            InvalidMessageException exception = Assert.Throws<InvalidMessageException>(() => MessageCodec.DecodeMessageToHost(line));

            // Assert
            Assert.Contains(named, exception.Message, StringComparison.Ordinal);
        }
    }

    private static string ChangedFilesLine(string[] paths) => JsonSerializer.Serialize(new { type = "sourceFilesChangedNotification", body = new { paths } });

    [Fact]
    public void DecodeMessageToHost_WhenAnAddedSourceFileIsNull_ShouldThrow()
    {
        // Act
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(
            () => MessageCodec.DecodeMessageToHost("""{"type":"sourceFilesAddedNotification","body":{"projectPath":"C:/a.csproj","paths":[null]}}"""));

        // Assert
        Assert.Contains("paths", exception.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void DecodeMessageToHost_WhenLineIsDocumentChangedNotification_ShouldReturnTheChangesInOrder()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(
            """{"type":"documentChangedNotification","body":{"path":"C:/Sample/Program.cs","version":2,"changes":[{"start":0,"end":5,"text":"struct"},{"start":7,"end":7,"text":""}]}}""");

        // Assert
        DocumentChangedNotification notification = Assert.IsType<DocumentChangedNotification>(message);
        Assert.Equal("C:/Sample/Program.cs", notification.Path);
        Assert.Equal(2UL, notification.Version);
        Assert.Equal([new DocumentChange(0, 5, "struct"), new DocumentChange(7, 7, "")], notification.Changes);
    }

    [Fact]
    public void DecodeMessageToHost_WhenDocumentChangedNotificationHasNoChanges_ShouldReturnAnEmptyList()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(
            """{"type":"documentChangedNotification","body":{"path":"C:/Sample/Program.cs","version":3,"changes":[]}}""");

        // Assert
        Assert.Empty(Assert.IsType<DocumentChangedNotification>(message).Changes);
    }

    [Fact]
    public void DecodeMessageToHost_WhenLineIsDocumentClosedNotification_ShouldReturnTheNotification()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost("""{"type":"documentClosedNotification","body":{"path":"C:/Sample/Program.cs"}}""");

        // Assert
        Assert.Equal(new DocumentClosedNotification("C:/Sample/Program.cs"), message);
    }

    [Fact]
    public void DecodeMessageToHost_WhenLineIsClassifyRequest_ShouldReturnTheRequest()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(
            """{"type":"classifyRequest","body":{"requestId":6,"path":"C:/Sample/Program.cs","version":3,"start":10,"end":120,"colorizeRegularExpressions":true,"colorizeJson":false}}""");

        // Assert
        Assert.Equal(new ClassifyRequest(6, "C:/Sample/Program.cs", 3, 10, 120, true, false), message);
    }

    [Theory]
    [InlineData("usual values", """{"type":"highlightSymbolRequest","body":{"requestId":6,"path":"C:/Sample/Program.cs","version":3,"position":10}}""", 6UL, "C:/Sample/Program.cs", 3UL, 10U)]
    [InlineData("the largest values in another order", """{"type":"highlightSymbolRequest","body":{"position":4294967295,"version":18446744073709551615,"path":"é𝄞","requestId":18446744073709551615}}""", ulong.MaxValue, "é𝄞", ulong.MaxValue, uint.MaxValue)]
    public void DecodeMessageToHost_WhenLineIsHighlightSymbolRequest_ShouldReturnTheRequest(
        string values,
        string line,
        ulong requestId,
        string path,
        ulong version,
        uint position)
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(new HighlightSymbolRequest(requestId, path, version, position).Equals(message), $"SYMHIGH-030 {values}: got {message}");
    }

    [Theory]
    [InlineData("usual values", """{"type":"describeSymbolRequest","body":{"requestId":6,"path":"C:/Sample/Program.cs","version":3,"position":10}}""", 6UL, "C:/Sample/Program.cs", 3UL, 10U)]
    [InlineData("the largest values in another order", """{"type":"describeSymbolRequest","body":{"position":4294967295,"version":18446744073709551615,"path":"é𝄞","requestId":18446744073709551615}}""", ulong.MaxValue, "é𝄞", ulong.MaxValue, uint.MaxValue)]
    public void DecodeMessageToHost_WhenLineIsDescribeSymbolRequest_ShouldReturnTheRequest(
        string values,
        string line,
        ulong requestId,
        string path,
        ulong version,
        uint position)
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(new DescribeSymbolRequest(requestId, path, version, position).Equals(message), $"SYMINFO-040 {values}: got {message}");
    }

    [Theory]
    [InlineData("definition", """{"type":"symbolLocationRequest","body":{"requestId":6,"path":"C:/Sample/Program.cs","version":3,"position":10,"relation":"definition"}}""", 6UL, "C:/Sample/Program.cs", 3UL, 10U, "definition")]
    [InlineData("base", """{"type":"symbolLocationRequest","body":{"requestId":6,"path":"C:/Sample/Program.cs","version":3,"position":10,"relation":"base"}}""", 6UL, "C:/Sample/Program.cs", 3UL, 10U, "base")]
    [InlineData("implementation", """{"type":"symbolLocationRequest","body":{"relation":"implementation","position":4294967295,"version":18446744073709551615,"path":"é𝄞","requestId":18446744073709551615}}""", ulong.MaxValue, "é𝄞", ulong.MaxValue, uint.MaxValue, "implementation")]
    public void DecodeMessageToHost_WhenLineIsSymbolLocationRequest_ShouldReturnTheRequest(
        string relationName,
        string line,
        ulong requestId,
        string path,
        ulong version,
        uint position,
        string relation)
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(new SymbolLocationRequest(requestId, path, version, position, relation).Equals(message), $"{relationName}: got {message}");
    }

    [Fact]
    public void DecodeMessageToHost_WhenSymbolLocationRequestNamesAnotherRelation_ShouldThrow()
    {
        // Act
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(
            () => MessageCodec.DecodeMessageToHost(
                """{"type":"symbolLocationRequest","body":{"requestId":6,"path":"C:/Sample/Program.cs","version":3,"position":10,"relation":"resolve"}}"""));

        // Assert
        Assert.Contains("resolve", exception.Message, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("usual values", """{"type":"countReferencesRequest","body":{"requestId":6,"path":"C:/Sample/Program.cs","version":3,"position":10,"limit":99}}""", 6UL, "C:/Sample/Program.cs", 3UL, 10U, 99U)]
    [InlineData("the largest values in another order", """{"type":"countReferencesRequest","body":{"limit":4294967295,"position":4294967295,"version":18446744073709551615,"path":"é𝄞","requestId":18446744073709551615}}""", ulong.MaxValue, "é𝄞", ulong.MaxValue, uint.MaxValue, uint.MaxValue)]
    public void DecodeMessageToHost_WhenLineIsCountReferencesRequest_ShouldReturnTheRequest(
        string values,
        string line,
        ulong requestId,
        string path,
        ulong version,
        uint position,
        uint limit)
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(new CountReferencesRequest(requestId, path, version, position, limit).Equals(message), $"REFHINT-030 {values}: got {message}");
    }

    /// <summary>Covers IMMEDIATE-030: without the field, or with null in it, the request is that of the editor.</summary>
    [Theory]
    [InlineData("one line", ""","input":{"text":"dep","caret":3}""", "dep", 3)]
    [InlineData("the caret first", ""","input":{"caret":2,"text":"a."}""", "a.", 2)]
    [InlineData("several lines", ""","input":{"text":"var a = 1;\r\na.","caret":14}""", "var a = 1;\r\na.", 14)]
    [InlineData("outside the basic multilingual plane", ""","input":{"text":"\"𝄞\".","caret":5}""", "\"𝄞\".", 5)]
    [InlineData("an empty text", ""","input":{"text":"","caret":0}""", "", 0)]
    [InlineData("null", ""","input":null""", null, 0)]
    [InlineData("left out", "", null, 0)]
    public void DecodeMessageToHost_WhenACompletionRequestHasAnInput_ShouldReturnItsTextAndCaret(string kind, string input, string? expectedText, int expectedCaret)
    {
        // Arrange
        string line = """{"type":"completionRequest","body":{"requestId":9,"path":"C:/a.cs","version":4,"position":13,"trigger":{"kind":"invoked"}""" + input + "}}";

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        CompletionInput? expected = expectedText is null ? null : new CompletionInput(expectedText, (uint)expectedCaret);
        Assert.True(message is CompletionRequest { Position: 13 } request && request.Input == expected, $"{kind}: {message}");
    }

    [Theory]
    [InlineData("invoked", """{"type":"completionRequest","body":{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13,"trigger":{"kind":"invoked"}}}""", null)]
    [InlineData("typed", """{"type":"completionRequest","body":{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13,"trigger":{"kind":"typed","character":"."}}}""", ".")]
    [InlineData("typed outside the basic multilingual plane", """{"type":"completionRequest","body":{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13,"trigger":{"kind":"typed","character":"𝄞"}}}""", "𝄞")]
    [InlineData("typed with the kind last", """{"type":"completionRequest","body":{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13,"trigger":{"character":"é","kind":"typed"}}}""", "é")]
    public void DecodeMessageToHost_WhenLineIsCompletionRequest_ShouldReturnTheRequest(string kind, string line, string? typedCharacter)
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        CompletionTrigger trigger = typedCharacter is null ? new CompletionTrigger.Invoked() : new CompletionTrigger.Typed(typedCharacter);
        Assert.True(new CompletionRequest(9, "C:/Sample/Shelf.cs", 4, 13, trigger).Equals(message), $"{kind}: {message}");
    }

    [Fact]
    public void DecodeMessageToHost_WhenLineIsCompletionDescriptionRequest_ShouldReturnTheRequest()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(
            """{"type":"completionDescriptionRequest","body":{"requestId":10,"path":"C:/Sample/Shelf.cs","entryId":4294967295}}""");

        // Assert
        Assert.Equal(new CompletionDescriptionRequest(10, "C:/Sample/Shelf.cs", uint.MaxValue), message);
    }

    [Theory]
    [InlineData("""{"type":"completionCommitRequest","body":{"requestId":11,"path":"C:/Sample/Shelf.cs","version":4,"entryId":7,"commitCharacter":"("}}""", "(")]
    [InlineData("""{"type":"completionCommitRequest","body":{"requestId":11,"path":"C:/Sample/Shelf.cs","version":4,"entryId":7,"commitCharacter":"𝄞"}}""", "𝄞")]
    [InlineData("""{"type":"completionCommitRequest","body":{"requestId":11,"path":"C:/Sample/Shelf.cs","version":4,"entryId":7,"commitCharacter":null}}""", null)]
    public void DecodeMessageToHost_WhenLineIsCompletionCommitRequest_ShouldReturnTheRequest(string line, string? commitCharacter)
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.Equal(new CompletionCommitRequest(11, "C:/Sample/Shelf.cs", 4, 7, commitCharacter), message);
    }

    [Fact]
    public void DecodeMessageToHost_WhenVersionsAndOffsetsAreAtTheirLargest_ShouldReturnThem()
    {
        // Act
        IMessageToHost classify = MessageCodec.DecodeMessageToHost(
            """{"type":"classifyRequest","body":{"colorizeJson":true,"colorizeRegularExpressions":false,"start":4294967295,"end":4294967295,"version":18446744073709551615,"path":"é𝄞","requestId":18446744073709551615}}""");
        IMessageToHost change = MessageCodec.DecodeMessageToHost(
            """{"body":{"changes":[{"text":"é𝄞","end":4294967295,"start":4294967295}],"version":18446744073709551615,"path":"p"},"type":"documentChangedNotification"}""");

        // Assert
        Assert.Equal(new ClassifyRequest(ulong.MaxValue, "é𝄞", ulong.MaxValue, uint.MaxValue, uint.MaxValue, false, true), classify);
        DocumentChangedNotification notification = Assert.IsType<DocumentChangedNotification>(change);
        Assert.Equal(ulong.MaxValue, notification.Version);
        Assert.Equal([new DocumentChange(uint.MaxValue, uint.MaxValue, "é𝄞")], notification.Changes);
    }

    [Theory]
    [InlineData("on the envelope", """{"type":"cancelRequestNotification","body":{"requestId":2},"extra":1}""")]
    [InlineData("on a cancellation", """{"type":"cancelRequestNotification","body":{"requestId":9,"extra":1}}""")]
    [InlineData("on a request", """{"type":"evaluateProjectsRequest","body":{"requestId":3,"solutionPath":"C:/S.slnx","projectPaths":[],"extra":1}}""")]
    [InlineData("on an open workspace request", """{"type":"openWorkspaceRequest","body":{"requestId":3,"solutionPath":"C:/a.sln","extra":1}}""")]
    [InlineData("on a workspace closed notification", """{"type":"workspaceClosedNotification","body":{"extra":1}}""")]
    [InlineData("on a document opened notification", """{"type":"documentOpenedNotification","body":{"path":"p","version":1,"text":"","extra":1}}""")]
    [InlineData("on a document changed notification", """{"type":"documentChangedNotification","body":{"path":"p","version":2,"changes":[],"extra":1}}""")]
    [InlineData("on a document change", """{"type":"documentChangedNotification","body":{"path":"p","version":2,"changes":[{"start":0,"end":0,"text":"","extra":1}]}}""")]
    [InlineData("on a document closed notification", """{"type":"documentClosedNotification","body":{"path":"p","extra":1}}""")]
    [InlineData("on a classify request", """{"type":"classifyRequest","body":{"requestId":1,"path":"p","version":1,"start":0,"end":0,"colorizeRegularExpressions":true,"colorizeJson":true,"extra":1}}""")]
    [InlineData("on a highlight symbol request", """{"type":"highlightSymbolRequest","body":{"requestId":1,"path":"p","version":1,"position":0,"extra":1}}""")]
    [InlineData("on a describe symbol request", """{"type":"describeSymbolRequest","body":{"requestId":1,"path":"p","version":1,"position":0,"extra":1}}""")]
    [InlineData("on a count references request", """{"type":"countReferencesRequest","body":{"requestId":1,"path":"p","version":1,"position":0,"limit":0,"extra":1}}""")]
    [InlineData("on a completion request", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"invoked"},"extra":1}}""")]
    [InlineData("on the input of a completion request", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"invoked"},"input":{"text":"a","caret":0,"extra":1}}}""")]
    [InlineData("on an invoked trigger", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"invoked","extra":1}}}""")]
    [InlineData("on a typed trigger", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"typed","character":".","extra":1}}}""")]
    [InlineData("on a completion description request", """{"type":"completionDescriptionRequest","body":{"requestId":10,"path":"p","entryId":1,"extra":1}}""")]
    [InlineData("on a completion commit request", """{"type":"completionCommitRequest","body":{"requestId":11,"path":"p","version":4,"entryId":1,"commitCharacter":null,"extra":1}}""")]
    public void DecodeMessageToHost_WhenLineHasAnUnknownField_ShouldThrowNamingTheField(string place, string line)
    {
        // Act
        void Act() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(Act);
        Assert.True(exception.Message.Contains("extra", StringComparison.Ordinal), $"{place}: {exception.Message}");
    }

    [Theory]
    [InlineData("empty", "")]
    [InlineData("not JSON", "not json")]
    [InlineData("empty object", "{}")]
    [InlineData("null", "null")]
    [InlineData("array", "[]")]
    [InlineData("number", "42")]
    [InlineData("missing type", """{"body":{"requestId":2}}""")]
    [InlineData("missing body", """{"type":"cancelRequestNotification"}""")]
    [InlineData("type not a string", """{"type":1,"body":{"requestId":2}}""")]
    [InlineData("unknown type", """{"type":"extraNotification","body":{"requestId":2}}""")]
    [InlineData("message from the host", """{"type":"hostReadyNotification","body":{"protocolVersion":1}}""")]
    [InlineData("null body", """{"type":"cancelRequestNotification","body":null}""")]
    [InlineData("body not an object", """{"type":"cancelRequestNotification","body":2}""")]
    [InlineData("missing body field", """{"type":"cancelRequestNotification","body":{}}""")]
    [InlineData("null body field", """{"type":"evaluateProjectsRequest","body":{"requestId":1,"solutionPath":null,"projectPaths":[]}}""")]
    [InlineData("evaluate projects without the path of the solution", """{"type":"evaluateProjectsRequest","body":{"requestId":1,"projectPaths":[]}}""")]
    [InlineData("evaluate projects with the folder of version 23", """{"type":"evaluateProjectsRequest","body":{"requestId":1,"solutionFolder":"C:/","projectPaths":[]}}""")]
    [InlineData("null list element", """{"type":"evaluateProjectsRequest","body":{"requestId":1,"solutionPath":"a","projectPaths":[null]}}""")]
    [InlineData("duplicate body field", """{"type":"cancelRequestNotification","body":{"requestId":1,"requestId":2}}""")]
    [InlineData("duplicate envelope field", """{"type":"cancelRequestNotification","type":"cancelRequestNotification","body":{"requestId":1}}""")]
    [InlineData("negative number", """{"type":"cancelRequestNotification","body":{"requestId":-1}}""")]
    [InlineData("fractional number", """{"type":"cancelRequestNotification","body":{"requestId":1.5}}""")]
    [InlineData("number too large", """{"type":"cancelRequestNotification","body":{"requestId":18446744073709551616}}""")]
    [InlineData("number as text", """{"type":"cancelRequestNotification","body":{"requestId":"1"}}""")]
    [InlineData("field in another letter case", """{"type":"cancelRequestNotification","body":{"RequestId":1}}""")]
    [InlineData("truncated", """{"type":"cancelRequestNotification","body":{"requ""")]
    [InlineData("NUL character", "\0")]
    [InlineData("byte-order mark", "\uFEFF{}")]
    [InlineData("classify response, a message from the host", """{"type":"classifyResponse","body":{"requestId":1,"outcome":{"kind":"cancelled"}}}""")]
    [InlineData("open workspace response, a message from the host", """{"type":"openWorkspaceResponse","body":{"requestId":1,"completion":{"kind":"completed"}}}""")]
    [InlineData("workspace closed with a null body", """{"type":"workspaceClosedNotification","body":null}""")]
    [InlineData("workspace closed with a body that is not an object", """{"type":"workspaceClosedNotification","body":[]}""")]
    [InlineData("open workspace without its path", """{"type":"openWorkspaceRequest","body":{"requestId":1}}""")]
    [InlineData("open workspace with a null path", """{"type":"openWorkspaceRequest","body":{"requestId":1,"solutionPath":null}}""")]
    [InlineData("document opened without its text", """{"type":"documentOpenedNotification","body":{"path":"p","version":1}}""")]
    [InlineData("document opened with a null text", """{"type":"documentOpenedNotification","body":{"path":"p","version":1,"text":null}}""")]
    [InlineData("document opened with a negative version", """{"type":"documentOpenedNotification","body":{"path":"p","version":-1,"text":""}}""")]
    [InlineData("document opened with a version too large", """{"type":"documentOpenedNotification","body":{"path":"p","version":18446744073709551616,"text":""}}""")]
    [InlineData("document changed with null changes", """{"type":"documentChangedNotification","body":{"path":"p","version":2,"changes":null}}""")]
    [InlineData("document changed with changes that are not a list", """{"type":"documentChangedNotification","body":{"path":"p","version":2,"changes":{}}}""")]
    [InlineData("document changed with a null change", """{"type":"documentChangedNotification","body":{"path":"p","version":2,"changes":[null]}}""")]
    [InlineData("document changed with a null change after a valid one", """{"type":"documentChangedNotification","body":{"path":"p","version":2,"changes":[{"start":0,"end":0,"text":""},null]}}""")]
    [InlineData("document change without its text", """{"type":"documentChangedNotification","body":{"path":"p","version":2,"changes":[{"start":0,"end":0}]}}""")]
    [InlineData("document change with a null text", """{"type":"documentChangedNotification","body":{"path":"p","version":2,"changes":[{"start":0,"end":0,"text":null}]}}""")]
    [InlineData("document change with an offset too large", """{"type":"documentChangedNotification","body":{"path":"p","version":2,"changes":[{"start":4294967296,"end":0,"text":""}]}}""")]
    [InlineData("document change with a negative offset", """{"type":"documentChangedNotification","body":{"path":"p","version":2,"changes":[{"start":0,"end":-1,"text":""}]}}""")]
    [InlineData("document closed without its path", """{"type":"documentClosedNotification","body":{}}""")]
    [InlineData("classify without its end", """{"type":"classifyRequest","body":{"requestId":1,"path":"p","version":1,"start":0,"colorizeRegularExpressions":true,"colorizeJson":true}}""")]
    [InlineData("classify with a null path", """{"type":"classifyRequest","body":{"requestId":1,"path":null,"version":1,"start":0,"end":0,"colorizeRegularExpressions":true,"colorizeJson":true}}""")]
    [InlineData("classify with an offset too large", """{"type":"classifyRequest","body":{"requestId":1,"path":"p","version":1,"start":0,"end":4294967296,"colorizeRegularExpressions":true,"colorizeJson":true}}""")]
    [InlineData("classify with a fractional offset", """{"type":"classifyRequest","body":{"requestId":1,"path":"p","version":1,"start":0.5,"end":1,"colorizeRegularExpressions":true,"colorizeJson":true}}""")]
    [InlineData("classify with an offset as text", """{"type":"classifyRequest","body":{"requestId":1,"path":"p","version":1,"start":"0","end":1,"colorizeRegularExpressions":true,"colorizeJson":true}}""")]
    [InlineData("classify with a field in another letter case", """{"type":"classifyRequest","body":{"requestId":1,"Path":"p","version":1,"start":0,"end":1,"colorizeRegularExpressions":true,"colorizeJson":true}}""")]
    [InlineData("highlight symbol response, a message from the host", """{"type":"highlightSymbolResponse","body":{"requestId":1,"outcome":{"kind":"cancelled"}}}""")]
    [InlineData("highlight symbol without its version", """{"type":"highlightSymbolRequest","body":{"requestId":1,"path":"p","position":0}}""")]
    [InlineData("highlight symbol without its position", """{"type":"highlightSymbolRequest","body":{"requestId":1,"path":"p","version":1}}""")]
    [InlineData("highlight symbol with a null path", """{"type":"highlightSymbolRequest","body":{"requestId":1,"path":null,"version":1,"position":0}}""")]
    [InlineData("highlight symbol with a negative position", """{"type":"highlightSymbolRequest","body":{"requestId":1,"path":"p","version":1,"position":-1}}""")]
    [InlineData("highlight symbol with a position too large", """{"type":"highlightSymbolRequest","body":{"requestId":1,"path":"p","version":1,"position":4294967296}}""")]
    [InlineData("describe symbol response, a message from the host", """{"type":"describeSymbolResponse","body":{"requestId":1,"outcome":{"kind":"cancelled"}}}""")]
    [InlineData("describe symbol without its version", """{"type":"describeSymbolRequest","body":{"requestId":1,"path":"p","position":0}}""")]
    [InlineData("describe symbol without its position", """{"type":"describeSymbolRequest","body":{"requestId":1,"path":"p","version":1}}""")]
    [InlineData("describe symbol with a null path", """{"type":"describeSymbolRequest","body":{"requestId":1,"path":null,"version":1,"position":0}}""")]
    [InlineData("describe symbol with a negative position", """{"type":"describeSymbolRequest","body":{"requestId":1,"path":"p","version":1,"position":-1}}""")]
    [InlineData("describe symbol with a position too large", """{"type":"describeSymbolRequest","body":{"requestId":1,"path":"p","version":1,"position":4294967296}}""")]
    [InlineData("count references response, a message from the host", """{"type":"countReferencesResponse","body":{"requestId":1,"outcome":{"kind":"cancelled"}}}""")]
    [InlineData("count references without its position", """{"type":"countReferencesRequest","body":{"requestId":1,"path":"p","version":1,"limit":0}}""")]
    [InlineData("count references without its limit", """{"type":"countReferencesRequest","body":{"requestId":1,"path":"p","version":1,"position":0}}""")]
    [InlineData("count references with a null path", """{"type":"countReferencesRequest","body":{"requestId":1,"path":null,"version":1,"position":0,"limit":0}}""")]
    [InlineData("count references with a negative limit", """{"type":"countReferencesRequest","body":{"requestId":1,"path":"p","version":1,"position":0,"limit":-1}}""")]
    [InlineData("count references with a position too large", """{"type":"countReferencesRequest","body":{"requestId":1,"path":"p","version":1,"position":4294967296,"limit":0}}""")]
    [InlineData("completion without its trigger", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0}}""")]
    [InlineData("completion without its position", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"trigger":{"kind":"invoked"}}}""")]
    [InlineData("completion with a null trigger", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":null}}""")]
    [InlineData("completion with a trigger that is not an object", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":"invoked"}}""")]
    [InlineData("completion with a trigger without its kind", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{}}}""")]
    [InlineData("completion with a trigger of an unknown kind", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"guessed"}}}""")]
    [InlineData("completion with a trigger kind in another letter case", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"Invoked"}}}""")]
    [InlineData("typed trigger without its character", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"typed"}}}""")]
    [InlineData("typed trigger with an empty character", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"typed","character":""}}}""")]
    [InlineData("typed trigger with two characters", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"typed","character":"ab"}}}""")]
    [InlineData("typed trigger with a character and a combining mark", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"typed","character":"e\u0301"}}}""")]
    [InlineData("typed trigger with a lone surrogate", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"typed","character":"\ud834"}}}""")]
    [InlineData("typed trigger with a number", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"typed","character":46}}}""")]
    [InlineData("typed trigger with a null character", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"typed","character":null}}}""")]
    [InlineData("completion with a position too large", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":4294967296,"trigger":{"kind":"invoked"}}}""")]
    [InlineData("completion with a negative position", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":-1,"trigger":{"kind":"invoked"}}}""")]
    [InlineData("completion of an input without its text", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"invoked"},"input":{"caret":0}}}""")]
    [InlineData("completion of an input without its caret", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"invoked"},"input":{"text":"a"}}}""")]
    [InlineData("completion of an input with a null text", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"invoked"},"input":{"text":null,"caret":0}}}""")]
    [InlineData("completion of an input with a null caret", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"invoked"},"input":{"text":"a","caret":null}}}""")]
    [InlineData("completion of an input with a negative caret", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"invoked"},"input":{"text":"a","caret":-1}}}""")]
    [InlineData("completion of an input with a caret too large", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"invoked"},"input":{"text":"a","caret":4294967296}}}""")]
    [InlineData("completion of an input with a number as its text", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"invoked"},"input":{"text":7,"caret":0}}}""")]
    [InlineData("completion of an input with half a character", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"invoked"},"input":{"text":"\ud834","caret":0}}}""")]
    [InlineData("completion of an input that is not an object", """{"type":"completionRequest","body":{"requestId":9,"path":"p","version":4,"position":0,"trigger":{"kind":"invoked"},"input":"a"}}""")]
    [InlineData("completion response, a message from the host", """{"type":"completionResponse","body":{"requestId":9,"outcome":{"kind":"cancelled"}}}""")]
    [InlineData("description without its entry", """{"type":"completionDescriptionRequest","body":{"requestId":10,"path":"p"}}""")]
    [InlineData("description with a null path", """{"type":"completionDescriptionRequest","body":{"requestId":10,"path":null,"entryId":1}}""")]
    [InlineData("description with an entry too large", """{"type":"completionDescriptionRequest","body":{"requestId":10,"path":"p","entryId":4294967296}}""")]
    [InlineData("description with a negative entry", """{"type":"completionDescriptionRequest","body":{"requestId":10,"path":"p","entryId":-1}}""")]
    [InlineData("description with an entry as text", """{"type":"completionDescriptionRequest","body":{"requestId":10,"path":"p","entryId":"1"}}""")]
    [InlineData("description response, a message from the host", """{"type":"completionDescriptionResponse","body":{"requestId":10,"outcome":{"kind":"cancelled"}}}""")]
    [InlineData("commit without its version", """{"type":"completionCommitRequest","body":{"requestId":11,"path":"p","entryId":1,"commitCharacter":null}}""")]
    [InlineData("commit without its entry", """{"type":"completionCommitRequest","body":{"requestId":11,"path":"p","version":4,"commitCharacter":null}}""")]
    [InlineData("commit with an empty commit character", """{"type":"completionCommitRequest","body":{"requestId":11,"path":"p","version":4,"entryId":1,"commitCharacter":""}}""")]
    [InlineData("commit with two commit characters", """{"type":"completionCommitRequest","body":{"requestId":11,"path":"p","version":4,"entryId":1,"commitCharacter":".("}}""")]
    [InlineData("commit with a commit character as a number", """{"type":"completionCommitRequest","body":{"requestId":11,"path":"p","version":4,"entryId":1,"commitCharacter":40}}""")]
    [InlineData("commit with an entry too large", """{"type":"completionCommitRequest","body":{"requestId":11,"path":"p","version":4,"entryId":4294967296,"commitCharacter":null}}""")]
    [InlineData("commit response, a message from the host", """{"type":"completionCommitResponse","body":{"requestId":11,"outcome":{"kind":"cancelled"}}}""")]
    [InlineData("symbol location response, a message from the host", """{"type":"symbolLocationResponse","body":{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"code":[{"text":"class","classification":"keyword"},{"text":" ","classification":null},{"text":"Shelf","classification":"type.class"}]}]}}}""")]
    [InlineData("two messages on one line", """{"type":"cancelRequestNotification","body":{"requestId":1}}{"type":"cancelRequestNotification","body":{"requestId":1}}""")]
    public void DecodeMessageToHost_WhenLineIsNotAMessageToTheHost_ShouldThrowInvalidMessage(string kind, string line)
    {
        // Act
        void Act() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(Act);
        Assert.False(string.IsNullOrWhiteSpace(exception.Message), kind);
    }

    [Fact]
    public void DecodeMessageToHost_WhenLineIsHuge_ShouldThrowInvalidMessage()
    {
        // Arrange
        string[] lines =
        [
            """{"type":"cancelRequestNotification","body":{"requestId":" """ + new string('a', 1_048_576) + "\"}}",
            new string('[', 1_000) + new string(']', 1_000),
        ];

        foreach (string line in lines)
        {
            // Act
            void Act() => MessageCodec.DecodeMessageToHost(line);

            // Assert
            Assert.Throws<InvalidMessageException>(Act);
        }
    }

    [Fact]
    public void DecodeMessageToHost_WhenRequestIsWrittenAndReadBack_ShouldReturnTheSameValues()
    {
        // Arrange
        string[] solutionPaths = ["", "C:/", "é𝄞", "quote \" and backslash \\ and tab \t"];

        foreach (string solutionPath in solutionPaths)
        {
            string line = System.Text.Json.JsonSerializer.Serialize(new
            {
                type = "evaluateProjectsRequest",
                body = new { requestId = 7UL, solutionPath, projectPaths = new[] { solutionPath, "a.csproj" } },
            });

            // Act
            IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

            // Assert
            EvaluateProjectsRequest request = Assert.IsType<EvaluateProjectsRequest>(message);
            Assert.Equal(solutionPath, request.SolutionPath);
            Assert.Equal([solutionPath, "a.csproj"], request.ProjectPaths);
        }
    }
    [Fact]
    public void DecodeMessageToHost_WhenLineIsInheritanceMarginRequest_ShouldReturnTheRequest()
    {
        // Arrange
        const string Line = """{"type":"inheritanceMarginRequest","body":{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"start":10,"end":152,"includeGlobalImports":true}}""";

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(Line);

        // Assert
        Assert.Equal(new InheritanceMarginRequest(9, "C:/Sample/Shelf.cs", 4, 10, 152, true), message);
    }

    [Theory]
    [InlineData("without includeGlobalImports", """{"type":"inheritanceMarginRequest","body":{"requestId":9,"path":"p","version":4,"start":10,"end":152}}""")]
    [InlineData("without end", """{"type":"inheritanceMarginRequest","body":{"requestId":9,"path":"p","version":4,"start":10}}""")]
    [InlineData("with an unknown relationship", """{"type":"inheritanceMarginRequest","body":{"requestId":9,"path":"p","version":4,"start":10,"end":152,"includeGlobalImports":false,"relationship":"x"}}""")]
    [InlineData("with includeGlobalImports as a number", """{"type":"inheritanceMarginRequest","body":{"requestId":9,"path":"p","version":4,"start":10,"end":152,"includeGlobalImports":1}}""")]
    [InlineData("with an end past 32 bits", """{"type":"inheritanceMarginRequest","body":{"requestId":9,"path":"p","version":4,"start":10,"end":4294967296,"includeGlobalImports":false}}""")]
    public void DecodeMessageToHost_WhenInheritanceMarginRequestIsMalformed_ShouldThrowInvalidMessage(string kind, string line)
    {
        // Act
        void Act() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(Act);
        Assert.False(string.IsNullOrWhiteSpace(exception.Message), kind);
    }

    /// <summary>
    /// Covers GODEF-015. The host writes a symbol location response and never reads one; it is the protocol's JSON context,
    /// with which the host's tests read what the host wrote, that has to read a code without parts as an empty list.
    /// </summary>
    [Fact]
    public void Deserialize_WhenTheCodeOfASymbolLocationHasNoParts_ShouldReturnAnEmptyCode()
    {
        // Arrange
        string body = SymbolLocationResponseBody("[]");

        // Act
        SymbolLocationResponse? response = JsonSerializer.Deserialize(body, HostOutput.TypeInfoOf<SymbolLocationResponse>());

        // Assert
        Assert.NotNull(response);
        SymbolLocationOutcome.Completed completed = Assert.IsType<SymbolLocationOutcome.Completed>(response.Outcome);
        Assert.Empty(Assert.Single(completed.Locations).Code);
    }

    /// <summary>Covers GODEF-015: the body is the example of the requirement, which the Rust crate writes in its wire-format tests.</summary>
    [Fact]
    public void Deserialize_WhenBodyIsASymbolLocationResponse_ShouldReturnThePartsOfTheCodeInOrder()
    {
        // Arrange
        const string Body = """{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"code":[{"text":"class","classification":"keyword"},{"text":" ","classification":null},{"text":"Shelf","classification":"type.class"}]}]}}""";

        // Act
        SymbolLocationResponse? response = JsonSerializer.Deserialize(Body, HostOutput.TypeInfoOf<SymbolLocationResponse>());

        // Assert
        Assert.NotNull(response);
        SymbolLocationOutcome.Completed completed = Assert.IsType<SymbolLocationOutcome.Completed>(response.Outcome);
        (string Text, string? Classification)[] expected = [("class", "keyword"), (" ", null), ("Shelf", "type.class")];
        Assert.Equal(expected, Assert.Single(completed.Locations).Code.Select(part => (part.Text, part.Classification)));
    }

    /// <summary>Covers GODEF-015: a part has exactly the fields <c>text</c> and <c>classification</c>.</summary>
    [Theory]
    [InlineData("a field the protocol does not define", """[{"text":"class","classification":"keyword","extra":1}]""", "extra")]
    [InlineData("no text", """[{"classification":"keyword"}]""", "text")]
    [InlineData("no classification", """[{"text":"class"}]""", "classification")]
    public void Deserialize_WhenAPartOfASymbolLocationCodeHasAnUnknownOrMissingField_ShouldThrowNamingTheField(string kind, string code, string field)
    {
        // Arrange
        string body = SymbolLocationResponseBody(code);

        // Act
        void Act() => JsonSerializer.Deserialize(body, HostOutput.TypeInfoOf<SymbolLocationResponse>());

        // Assert
        JsonException exception = Assert.Throws<JsonException>(Act);
        Assert.True(exception.Message.Contains(field, StringComparison.Ordinal), $"{kind}: {exception.Message}");
    }

    /// <summary>Covers GODEF-015: a code is a list of parts, each with a text and a classification name or <c>null</c>.</summary>
    [Theory]
    [InlineData("code that is a string, as in version 13", "\"class Shelf\"")]
    [InlineData("code that is a number", "1")]
    [InlineData("code that is null", "null")]
    [InlineData("code that is one part outside a list", """{"text":"class","classification":"keyword"}""")]
    [InlineData("part that is a string", """["class"]""")]
    [InlineData("part that is a number", "[7]")]
    [InlineData("text that is a number", """[{"text":1,"classification":"keyword"}]""")]
    [InlineData("text that is a boolean", """[{"text":true,"classification":"keyword"}]""")]
    [InlineData("text that is null", """[{"text":null,"classification":"keyword"}]""")]
    [InlineData("classification that is a number", """[{"text":"class","classification":7}]""")]
    [InlineData("classification that is a boolean", """[{"text":"class","classification":false}]""")]
    [InlineData("classification that is an object", """[{"text":"class","classification":{"name":"keyword"}}]""")]
    [InlineData("wrong part after a well-formed one", """[{"text":"class","classification":"keyword"},{"text":2,"classification":null}]""")]
    public void Deserialize_WhenTheCodeOfASymbolLocationIsNotAListOfParts_ShouldThrowJsonException(string kind, string code)
    {
        // Arrange
        string body = SymbolLocationResponseBody(code);

        // Act
        void Act() => JsonSerializer.Deserialize(body, HostOutput.TypeInfoOf<SymbolLocationResponse>());

        // Assert
        JsonException exception = Assert.Throws<JsonException>(Act);
        Assert.False(string.IsNullOrWhiteSpace(exception.Message), kind);
    }

    private static string SymbolLocationResponseBody(string code) =>
        """{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"code":""" + code + "}]}}";

}
