using System.Text;
using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for <see cref="MessageCodec.EncodeLine"/>. The expected JSON is copied from the wire-format tests of the Rust
/// crate <c>rustide-host-protocol</c>, which defines the protocol.
/// </summary>
public sealed class MessageCodecEncodeTests
{
    private static readonly EvaluatedProject RustExampleProject = new(
        IsWebProject: true,
        IsTestProject: false,
        IsSdkStyle: true,
        PropertiesFolder: "Properties",
        TargetFrameworks: ["net10.0"],
        RootNamespace: "Sample.App",
        LanguageVersion: "14.0",
        Items: [new ProjectItem("None", "C:/Sample/appsettings.json", null, null)],
        ItemPatterns: [new ItemPattern("Compile", ["**/*.cs"], ["obj/**"])],
        PackageReferences: [new PackageReference("Sample.Package", null)],
        ProjectReferences: ["C:/Sample.Library/Sample.Library.csproj"],
        FrameworkReferences: ["Microsoft.AspNetCore.App"],
        Analyzers: ["C:/analyzers/Sample.Analyzer.dll"],
        StartTarget: new StartTarget("C:/Sample/bin/Debug/net10.0/Sample.App.exe", ["--urls", "http://localhost:5000"], "C:/Sample", true),
        Restore: new RestoreFiles("C:/Sample/obj", ["C:/Sample/Sample.csproj"]));

    // The Rust test writes this on several lines with concat!; here it is one line.
    private const string RustExampleProjectJson = """{"isWebProject":true,"isTestProject":false,"isSdkStyle":true,"propertiesFolder":"Properties","targetFrameworks":["net10.0"],"rootNamespace":"Sample.App","languageVersion":"14.0","items":[{"itemType":"None","path":"C:/Sample/appsettings.json","link":null,"dependentUpon":null}],"itemPatterns":[{"itemType":"Compile","includes":["**/*.cs"],"excludes":["obj/**"]}],"packageReferences":[{"name":"Sample.Package","version":null}],"projectReferences":["C:/Sample.Library/Sample.Library.csproj"],"frameworkReferences":["Microsoft.AspNetCore.App"],"analyzers":["C:/analyzers/Sample.Analyzer.dll"],"startTarget":{"command":"C:/Sample/bin/Debug/net10.0/Sample.App.exe","arguments":["--urls","http://localhost:5000"],"workingDirectory":"C:/Sample","isConsoleProgram":true},"restore":{"folder":"C:/Sample/obj","inputs":["C:/Sample/Sample.csproj"]}}""";

    // The project of the Rust test for one that builds no program, on one line as well.
    private const string RustExampleLibraryProjectJson = """{"isWebProject":false,"isTestProject":false,"isSdkStyle":true,"propertiesFolder":null,"targetFrameworks":[],"rootNamespace":null,"languageVersion":null,"items":[],"itemPatterns":[],"packageReferences":[],"projectReferences":[],"frameworkReferences":[],"analyzers":[],"startTarget":null,"restore":null}""";

    [Fact]
    public void EncodeLine_WhenMessageIsHostReadyNotification_ShouldProduceTheWireFormat()
    {
        // Act
        string line = Encode(new HostReadyNotification(1));

        // Assert
        Assert.Equal("""{"type":"hostReadyNotification","body":{"protocolVersion":1}}""" + "\n", line);
    }

    /// <summary>Covers TESTEXP-100, REFHINT-033, USINGS-040 and BUILDCONFIG-025: the host announces protocol version 40, with the messages about collectors and those that find callers; since version 38 there are those that organize using directives; since version 25 there are those that create projects (NEWPROJ-080); since version 24 the request to evaluate projects has the path of the solution.</summary>
    [Fact]
    public void EncodeLine_WhenTheHostAnnouncesItsProtocolVersion_ShouldWriteVersion29()
    {
        // Act
        string line = Encode(new HostReadyNotification(ProtocolVersion.Current));

        // Assert
        Assert.Equal("""{"type":"hostReadyNotification","body":{"protocolVersion":40}}""" + "\n", line);
    }

    [Fact]
    public void EncodeLine_WhenMessageIsLanguageKnowledgeChangedNotification_ShouldProduceTheWireFormat()
    {
        // Act
        string line = Encode(new LanguageKnowledgeChangedNotification());

        // Assert
        Assert.Equal("""{"type":"languageKnowledgeChangedNotification","body":{}}""" + "\n", line);
    }

    [Fact]
    public void EncodeLine_WhenEvaluationFailed_ShouldProduceTheWireFormat()
    {
        // Arrange
        ProjectEvaluatedNotification notification = new(4, "C:/Sample/Sample.App.csproj", new ProjectEvaluationOutcome.Failed("the SDK was not found"));

        // Act
        string line = Encode(notification);

        // Assert
        Assert.Equal(
            """{"type":"projectEvaluatedNotification","body":{"requestId":4,"projectPath":"C:/Sample/Sample.App.csproj","outcome":{"kind":"failed","message":"the SDK was not found"}}}"""
            + "\n",
            line);
    }

    [Fact]
    public void EncodeLine_WhenProjectWasEvaluated_ShouldProduceTheWireFormat()
    {
        // Arrange
        ProjectEvaluatedNotification notification = new(4, "C:/Sample/Sample.App.csproj", new ProjectEvaluationOutcome.Evaluated(RustExampleProject));

        // Act
        string line = Encode(notification);

        // Assert
        Assert.Equal(
            """{"type":"projectEvaluatedNotification","body":{"requestId":4,"projectPath":"C:/Sample/Sample.App.csproj","outcome":{"kind":"evaluated","project":"""
            + RustExampleProjectJson + "}}}\n",
            line);
    }

    [Fact]
    public void EncodeLine_WhenProjectBuildsNoProgram_ShouldProduceANullStartTarget()
    {
        // Arrange
        EvaluatedProject project = new(
            IsWebProject: false,
            IsTestProject: false,
            IsSdkStyle: true,
            PropertiesFolder: null,
            TargetFrameworks: [],
            RootNamespace: null,
            LanguageVersion: null,
            Items: [],
            ItemPatterns: [],
            PackageReferences: [],
            ProjectReferences: [],
            FrameworkReferences: [],
            Analyzers: [],
            StartTarget: null,
            Restore: null);
        ProjectEvaluatedNotification notification = new(4, "C:/Sample/Sample.Library.csproj", new ProjectEvaluationOutcome.Evaluated(project));

        // Act
        string line = Encode(notification);

        // Assert
        Assert.Equal(
            """{"type":"projectEvaluatedNotification","body":{"requestId":4,"projectPath":"C:/Sample/Sample.Library.csproj","outcome":{"kind":"evaluated","project":"""
            + RustExampleLibraryProjectJson + "}}}\n",
            line);
    }

    [Fact]
    public void EncodeLine_WhenItemAndPackageHaveEveryValue_ShouldProduceTheWireFormat()
    {
        // Arrange
        EvaluatedProject project = RustExampleProject with
        {
            Items = [new ProjectItem("Compile", "C:/Sample/Customer.cs", "Models/Customer.cs", "Customer.tt")],
            PackageReferences = [new PackageReference("Sample.Package", "1.2.3")],
        };

        // Act
        string line = Encode(new ProjectEvaluatedNotification(1, "p", new ProjectEvaluationOutcome.Evaluated(project)));

        // Assert
        Assert.Contains("""{"itemType":"Compile","path":"C:/Sample/Customer.cs","link":"Models/Customer.cs","dependentUpon":"Customer.tt"}""", line, StringComparison.Ordinal);
        Assert.Contains("""{"name":"Sample.Package","version":"1.2.3"}""", line, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("completed", """{"requestId":5,"completion":{"kind":"completed"}}""")]
    [InlineData("cancelled", """{"requestId":5,"completion":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":5,"completion":{"kind":"failed","message":"no SDK"}}""")]
    public void EncodeLine_WhenMessageIsEvaluateProjectsResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        EvaluationCompletion completion = kind switch
        {
            "completed" => new EvaluationCompletion.Completed(),
            "cancelled" => new EvaluationCompletion.Cancelled(),
            _ => new EvaluationCompletion.Failed("no SDK"),
        };

        // Act
        string line = Encode(new EvaluateProjectsResponse(5, completion));

        // Assert
        Assert.Equal("""{"type":"evaluateProjectsResponse","body":""" + expectedBody + "}\n", line);
    }

    [Theory]
    [InlineData("completed", """{"requestId":5,"completion":{"kind":"completed"}}""")]
    [InlineData("cancelled", """{"requestId":5,"completion":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":5,"completion":{"kind":"failed","message":"no SDK"}}""")]
    public void EncodeLine_WhenMessageIsOpenWorkspaceResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        EvaluationCompletion completion = kind switch
        {
            "completed" => new EvaluationCompletion.Completed(),
            "cancelled" => new EvaluationCompletion.Cancelled(),
            _ => new EvaluationCompletion.Failed("no SDK"),
        };

        // Act
        string line = Encode(new OpenWorkspaceResponse(5, completion));

        // Assert
        Assert.Equal("""{"type":"openWorkspaceResponse","body":""" + expectedBody + "}\n", line);
    }

    [Fact]
    public void EncodeLine_WhenRangesWereClassified_ShouldProduceTheWireFormat()
    {
        // Arrange
        ClassifyResponse response = new(
            6,
            new ClassifyOutcome.Classified([new ClassifiedRange(0, 5, "keyword"), new ClassifiedRange(6, 5, "type.class")]));

        // Act
        string line = Encode(response);

        // Assert
        Assert.Equal(
            """{"type":"classifyResponse","body":{"requestId":6,"outcome":{"kind":"classified","ranges":[{"start":0,"length":5,"classification":"keyword"},{"start":6,"length":5,"classification":"type.class"}]}}}"""
            + "\n",
            line);
    }

    [Theory]
    [InlineData("no ranges", """{"requestId":6,"outcome":{"kind":"classified","ranges":[]}}""")]
    [InlineData("cancelled", """{"requestId":6,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":6,"outcome":{"kind":"failed","message":"the range ends after the text"}}""")]
    public void EncodeLine_WhenMessageIsClassifyResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        ClassifyOutcome outcome = kind switch
        {
            "no ranges" => new ClassifyOutcome.Classified([]),
            "cancelled" => new ClassifyOutcome.Cancelled(),
            _ => new ClassifyOutcome.Failed("the range ends after the text"),
        };

        // Act
        string line = Encode(new ClassifyResponse(6, outcome));

        // Assert
        Assert.Equal("""{"type":"classifyResponse","body":""" + expectedBody + "}\n", line);
    }

    /// <summary>Covers SYMHIGH-030.</summary>
    [Theory]
    [InlineData("completed", """{"requestId":6,"outcome":{"kind":"completed","highlights":[{"start":6,"end":11,"kind":"definition"},{"start":25,"end":4294967295,"kind":"reference"}]}}""")]
    [InlineData("no symbol", """{"requestId":6,"outcome":{"kind":"completed","highlights":[]}}""")]
    [InlineData("cancelled", """{"requestId":6,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":6,"outcome":{"kind":"failed","message":"the position is after the text"}}""")]
    public void EncodeLine_WhenMessageIsHighlightSymbolResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        HighlightSymbolOutcome outcome = kind switch
        {
            "completed" => new HighlightSymbolOutcome.Completed(
                [new HighlightedRange(6, 11, HighlightKind.Definition), new HighlightedRange(25, uint.MaxValue, HighlightKind.Reference)]),
            "no symbol" => new HighlightSymbolOutcome.Completed([]),
            "cancelled" => new HighlightSymbolOutcome.Cancelled(),
            _ => new HighlightSymbolOutcome.Failed("the position is after the text"),
        };

        // Act
        string line = Encode(new HighlightSymbolResponse(6, outcome));

        // Assert
        Assert.Equal("""{"type":"highlightSymbolResponse","body":""" + expectedBody + "}\n", line);
    }

    /// <summary>Covers GODEF-010 and GODEF-015: the completed body is the example of GODEF-015.</summary>
    [Theory]
    [InlineData("completed", """{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"code":[{"text":"class","classification":"keyword"},{"text":" ","classification":null},{"text":"Shelf","classification":"type.class"}]}]}}""")]
    [InlineData("a code without parts", """{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"code":[]}]}}""")]
    [InlineData("no destination", """{"requestId":9,"outcome":{"kind":"completed","symbol":"","locations":[]}}""")]
    [InlineData("cancelled", """{"requestId":9,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":9,"outcome":{"kind":"failed","message":"the position is after the text"}}""")]
    public void EncodeLine_WhenMessageIsSymbolLocationResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        SymbolLocationOutcome outcome = kind switch
        {
            "completed" => new SymbolLocationOutcome.Completed(
                "ValueObject",
                [new SymbolLocation("C:/Sample/Shelf.cs", 3, 14, 3, 19, [new DescriptionPart("class", "keyword"), new DescriptionPart(" ", null), new DescriptionPart("Shelf", "type.class")])]),
            "a code without parts" => new SymbolLocationOutcome.Completed("ValueObject", [new SymbolLocation("C:/Sample/Shelf.cs", 3, 14, 3, 19, [])]),
            "no destination" => new SymbolLocationOutcome.Completed("", []),
            "cancelled" => new SymbolLocationOutcome.Cancelled(),
            _ => new SymbolLocationOutcome.Failed("the position is after the text"),
        };

        // Act
        string line = Encode(new SymbolLocationResponse(9, outcome));

        // Assert
        Assert.Equal("""{"type":"symbolLocationResponse","body":""" + expectedBody + "}\n", line);
    }

    /// <summary>Covers GODEF-015: what the host writes for a code, the protocol's JSON context reads back as the same parts.</summary>
    [Fact]
    public void EncodeLine_WhenASymbolLocationResponseIsReadBack_ShouldReturnTheSamePartsOfEachCode()
    {
        // Arrange
        SymbolLocationResponse response = new(
            9,
            new SymbolLocationOutcome.Completed(
                "ValueObject",
                [
                    new SymbolLocation("C:/Sample/Shelf.cs", 3, 14, 3, 19, [new DescriptionPart("class", "keyword"), new DescriptionPart(" ", null), new DescriptionPart("é𝄞\n", "type.class")]),
                    new SymbolLocation("C:/Sample/Empty.cs", 1, 1, 1, 1, []),
                ]));

        // Act
        string line = Encode(response);

        // Assert
        SymbolLocationResponse readBack = Assert.IsType<SymbolLocationResponse>(ReadBack(line));
        SymbolLocationOutcome.Completed completed = Assert.IsType<SymbolLocationOutcome.Completed>(readBack.Outcome);
        (string Text, string? Classification)[] expected = [("class", "keyword"), (" ", null), ("é𝄞\n", "type.class")];
        Assert.Equal(2, completed.Locations.Count);
        Assert.Equal(expected, completed.Locations[0].Code.Select(part => (part.Text, part.Classification)));
        Assert.Empty(completed.Locations[1].Code);
    }

    /// <summary>Covers SYMINFO-040 and SYMINFO-041.</summary>
    [Theory]
    [InlineData("described", """{"requestId":6,"outcome":{"kind":"described","description":{"start":6,"end":4294967295,"entryKind":"class","accessibility":"internal","sections":[{"kind":"signature","parts":[{"text":"class","classification":"keyword"},{"text":" Shelf","classification":null}]},{"kind":"documentation","parts":[]},{"kind":"remarks","parts":[]},{"kind":"more","parts":[]}]}}}""")]
    [InlineData("without kind and accessibility", """{"requestId":6,"outcome":{"kind":"described","description":{"start":0,"end":1,"entryKind":null,"accessibility":null,"sections":[]}}}""")]
    [InlineData("nothing to describe", """{"requestId":6,"outcome":{"kind":"described","description":null}}""")]
    [InlineData("cancelled", """{"requestId":6,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":6,"outcome":{"kind":"failed","message":"the position is after the text"}}""")]
    public void EncodeLine_WhenMessageIsDescribeSymbolResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        DescribeSymbolOutcome outcome = kind switch
        {
            "described" => new DescribeSymbolOutcome.Described(new SymbolDescription(
                6,
                uint.MaxValue,
                "class",
                "internal",
                [
                    new DescriptionSection(DescriptionSectionKind.Signature, [new DescriptionPart("class", "keyword"), new DescriptionPart(" Shelf", null)]),
                    new DescriptionSection(DescriptionSectionKind.Documentation, []),
                    new DescriptionSection(DescriptionSectionKind.Remarks, []),
                    new DescriptionSection(DescriptionSectionKind.More, []),
                ])),
            "without kind and accessibility" => new DescribeSymbolOutcome.Described(new SymbolDescription(0, 1, null, null, [])),
            "nothing to describe" => new DescribeSymbolOutcome.Described(null),
            "cancelled" => new DescribeSymbolOutcome.Cancelled(),
            _ => new DescribeSymbolOutcome.Failed("the position is after the text"),
        };

        // Act
        string line = Encode(new DescribeSymbolResponse(6, outcome));

        // Assert
        Assert.Equal("""{"type":"describeSymbolResponse","body":""" + expectedBody + "}\n", line);
    }

    /// <summary>Covers REFHINT-030.</summary>
    [Theory]
    [InlineData("completed", """{"requestId":6,"outcome":{"kind":"completed","count":99,"hasMore":true}}""")]
    [InlineData("the largest number", """{"requestId":6,"outcome":{"kind":"completed","count":4294967295,"hasMore":false}}""")]
    [InlineData("nothing declared", """{"requestId":6,"outcome":{"kind":"completed","count":null,"hasMore":false}}""")]
    [InlineData("cancelled", """{"requestId":6,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":6,"outcome":{"kind":"failed","message":"the position is after the text"}}""")]
    public void EncodeLine_WhenMessageIsCountReferencesResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        CountReferencesOutcome outcome = kind switch
        {
            "completed" => new CountReferencesOutcome.Completed(99, true),
            "the largest number" => new CountReferencesOutcome.Completed(uint.MaxValue, false),
            "nothing declared" => new CountReferencesOutcome.Completed(null, false),
            "cancelled" => new CountReferencesOutcome.Cancelled(),
            _ => new CountReferencesOutcome.Failed("the position is after the text"),
        };

        // Act
        string line = Encode(new CountReferencesResponse(6, outcome));

        // Assert
        Assert.Equal("""{"type":"countReferencesResponse","body":""" + expectedBody + "}\n", line);
    }

    [Fact]
    public void EncodeLine_WhenRangeValuesAreAtTheirLargest_ShouldWriteThemInFull()
    {
        // Arrange
        ClassifyResponse response = new(ulong.MaxValue, new ClassifyOutcome.Classified([new ClassifiedRange(uint.MaxValue, uint.MaxValue, "regex.character-class")]));

        // Act
        string line = Encode(response);

        // Assert
        Assert.Equal(
            """{"type":"classifyResponse","body":{"requestId":18446744073709551615,"outcome":{"kind":"classified","ranges":[{"start":4294967295,"length":4294967295,"classification":"regex.character-class"}]}}}"""
            + "\n",
            line);
    }

    [Fact]
    public void EncodeLine_WhenACompletionListWasMade_ShouldProduceTheWireFormat()
    {
        // Arrange
        CompletionResponse response = new(
            9,
            new CompletionOutcome.Completed(
                13,
                15,
                [
                    new CompletionEntry(1, "Water", "", "", "Water", "Water", "method", "private", false, true, "Water"),
                    new CompletionEntry(2, "PriorityQueue", "<>", "System.Collections.Generic", "PriorityQueue", "PriorityQueue", "class", "public", true, false, null),
                ],
                false));

        // Act
        string line = Encode(response);

        // Assert
        Assert.Equal(
            // The Rust test writes this on several lines with concat!; here it is one line.
            """{"type":"completionResponse","body":{"requestId":9,"outcome":{"kind":"completed","start":13,"end":15,"entries":[{"id":1,"displayText":"Water","displaySuffix":"","secondaryText":"","filterText":"Water","sortText":"Water","kind":"method","accessibility":"private","isFromUnimportedNamespace":false,"isPreselected":true,"insertionText":"Water"},{"id":2,"displayText":"PriorityQueue","displaySuffix":"<>","secondaryText":"System.Collections.Generic","filterText":"PriorityQueue","sortText":"PriorityQueue","kind":"class","accessibility":"public","isFromUnimportedNamespace":true,"isPreselected":false,"insertionText":null}],"isSuggestionModeRequired":false}}}"""
            + "\n",
            line);
    }

    [Theory]
    [InlineData("completed without entries, in suggestion mode", """{"requestId":9,"outcome":{"kind":"completed","start":0,"end":0,"entries":[],"isSuggestionModeRequired":true}}""")]
    [InlineData("cancelled", """{"requestId":9,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":9,"outcome":{"kind":"failed","message":"no compilation"}}""")]
    public void EncodeLine_WhenMessageIsCompletionResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        CompletionOutcome outcome = kind switch
        {
            "cancelled" => new CompletionOutcome.Cancelled(),
            "failed" => new CompletionOutcome.Failed("no compilation"),
            _ => new CompletionOutcome.Completed(0, 0, [], true),
        };

        // Act
        string line = Encode(new CompletionResponse(9, outcome));

        // Assert
        Assert.Equal("""{"type":"completionResponse","body":""" + expectedBody + "}\n", line);
    }

    [Fact]
    public void EncodeLine_WhenAnEntryWasDescribed_ShouldProduceTheWireFormat()
    {
        // Arrange
        CompletionDescriptionResponse response = new(
            10,
            new CompletionDescriptionOutcome.Described(
            [
                new DescriptionPart("void", "keyword"),
                new DescriptionPart(" ", null),
                new DescriptionPart("Bed", "type.class"),
                new DescriptionPart(".", "punctuation"),
                new DescriptionPart("Water", "method"),
                new DescriptionPart("()\nGives the bed water.", null),
            ]));

        // Act
        string line = Encode(response);

        // Assert
        Assert.Equal(
            """{"type":"completionDescriptionResponse","body":{"requestId":10,"outcome":{"kind":"described","parts":["""
            + """{"text":"void","classification":"keyword"},{"text":" ","classification":null},{"text":"Bed","classification":"type.class"},"""
            + """{"text":".","classification":"punctuation"},{"text":"Water","classification":"method"},"""
            + """{"text":"()\nGives the bed water.","classification":null}]}}}"""
            + "\n",
            line);
    }

    [Theory]
    [InlineData("no parts", """{"requestId":10,"outcome":{"kind":"described","parts":[]}}""")]
    [InlineData("cancelled", """{"requestId":10,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":10,"outcome":{"kind":"failed","message":"no symbol"}}""")]
    public void EncodeLine_WhenMessageIsCompletionDescriptionResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        CompletionDescriptionOutcome outcome = kind switch
        {
            "cancelled" => new CompletionDescriptionOutcome.Cancelled(),
            "failed" => new CompletionDescriptionOutcome.Failed("no symbol"),
            _ => new CompletionDescriptionOutcome.Described([]),
        };

        // Act
        string line = Encode(new CompletionDescriptionResponse(10, outcome));

        // Assert
        Assert.Equal("""{"type":"completionDescriptionResponse","body":""" + expectedBody + "}\n", line);
    }

    [Theory]
    [InlineData("committed with a caret", """{"requestId":11,"outcome":{"kind":"committed","edits":[{"start":48,"end":48,"text":"using System.Text;\n"},{"start":1170,"end":1175,"text":"StringBuilder"}],"caret":1202}}""")]
    [InlineData("committed without a caret", """{"requestId":11,"outcome":{"kind":"committed","edits":[],"caret":null}}""")]
    [InlineData("cancelled", """{"requestId":11,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":11,"outcome":{"kind":"failed","message":"the snippet could not be expanded"}}""")]
    public void EncodeLine_WhenMessageIsCompletionCommitResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        CompletionCommitOutcome outcome = kind switch
        {
            "committed with a caret" => new CompletionCommitOutcome.Committed(
                [new DocumentChange(48, 48, "using System.Text;\n"), new DocumentChange(1170, 1175, "StringBuilder")],
                1202),
            "committed without a caret" => new CompletionCommitOutcome.Committed([], null),
            "cancelled" => new CompletionCommitOutcome.Cancelled(),
            _ => new CompletionCommitOutcome.Failed("the snippet could not be expanded"),
        };

        // Act
        string line = Encode(new CompletionCommitResponse(11, outcome));

        // Assert
        Assert.Equal("""{"type":"completionCommitResponse","body":""" + expectedBody + "}\n", line);
    }

    [Fact]
    public void EncodeLine_WhenCompletionValuesAreAtTheirLargest_ShouldWriteThemInFull()
    {
        // Arrange
        CompletionResponse response = new(
            ulong.MaxValue,
            new CompletionOutcome.Completed(uint.MaxValue, uint.MaxValue, [new CompletionEntry(uint.MaxValue, "é𝄞", "", "", "é𝄞", "é𝄞", "other", "public", false, false, "é𝄞")], false));

        // Act
        string line = Encode(response);

        // Assert
        Assert.StartsWith("""{"type":"completionResponse","body":{"requestId":18446744073709551615,"outcome":{"kind":"completed","start":4294967295,"end":4294967295,"entries":[{"id":4294967295,"displayText":"é𝄞",""", line, StringComparison.Ordinal);
    }

    [Fact]
    public void EncodeLine_WhenTextHasLineBreaksAndNonAsciiCharacters_ShouldProduceOneLineOfUtf8()
    {
        // Arrange
        EvaluateProjectsResponse response = new(ulong.MaxValue, new EvaluationCompletion.Failed("line one\nline two é𝄞 <&>"));

        // Act
        string line = Encode(response);

        // Assert
        Assert.Equal(1, line.Count(character => character == '\n'));
        Assert.EndsWith("\n", line, StringComparison.Ordinal);
        Assert.Contains(@"line one\nline two é", line, StringComparison.Ordinal);
        Assert.Contains("<&>", line, StringComparison.Ordinal);
        Assert.Contains("18446744073709551615", line, StringComparison.Ordinal);
    }

    [Fact]
    public void EncodeLine_WhenMessageIsNotOfTheProtocol_ShouldThrowArgumentException()
    {
        // Act
        void Act() => MessageCodec.EncodeLine(new UnknownMessage());

        // Assert
        Assert.Throws<ArgumentException>(Act);
    }

    [Fact]
    public void EncodeLine_WhenOutputIsReadBack_ShouldReturnTheSameMessages()
    {
        // Arrange
        EvaluatedProject project = RustExampleProject with
        {
            IsWebProject = false,
            PropertiesFolder = null,
            TargetFrameworks = ["net8.0", "net10.0"],
            Items = [new ProjectItem("Compile", "é/𝄞.cs", "a", "b")],
            PackageReferences = [new PackageReference("a", "[1.0,2.0)")],
            StartTarget = new StartTarget("é/𝄞.exe", ["", "a b", "\"é\""], "é/𝄞", false),
        };
        IMessageFromHost[] messages =
        [
            new HostReadyNotification(uint.MaxValue),
            new ProjectEvaluatedNotification(ulong.MaxValue, "C:/Sample/Sample.App.csproj", new ProjectEvaluationOutcome.Failed("line one\nline two")),
            new ProjectEvaluatedNotification(1, "é𝄞", new ProjectEvaluationOutcome.Evaluated(project)),
            new ProjectEvaluatedNotification(2, "é𝄞", new ProjectEvaluationOutcome.Evaluated(project with { StartTarget = null })),
            new EvaluateProjectsResponse(8, new EvaluationCompletion.Cancelled()),
            new EvaluateProjectsResponse(1, new EvaluationCompletion.Failed("é𝄞")),
            new OpenWorkspaceResponse(ulong.MaxValue, new EvaluationCompletion.Completed()),
            new OpenWorkspaceResponse(2, new EvaluationCompletion.Failed("line one\nline two é𝄞")),
            new ClassifyResponse(3, new ClassifyOutcome.Classified([new ClassifiedRange(0, 1, "string.escape"), new ClassifiedRange(1, 2, "regex.anchor")])),
            new ClassifyResponse(4, new ClassifyOutcome.Cancelled()),
            new ClassifyResponse(5, new ClassifyOutcome.Failed("é𝄞 \" <&>")),
            new CompletionResponse(6, new CompletionOutcome.Completed(1, 2, [new CompletionEntry(3, "List", "<>", "System.Collections.Generic", "List", "List", "class", "public", true, false, null)], false)),
            new CompletionResponse(7, new CompletionOutcome.Cancelled()),
            new CompletionResponse(8, new CompletionOutcome.Failed("é𝄞")),
            new CompletionDescriptionResponse(9, new CompletionDescriptionOutcome.Described([new DescriptionPart("int", "keyword"), new DescriptionPart("\n", null)])),
            new CompletionDescriptionResponse(10, new CompletionDescriptionOutcome.Cancelled()),
            new CompletionDescriptionResponse(11, new CompletionDescriptionOutcome.Failed("é𝄞")),
            new CompletionCommitResponse(12, new CompletionCommitOutcome.Committed([new DocumentChange(0, 1, "é𝄞")], 3)),
            new CompletionCommitResponse(13, new CompletionCommitOutcome.Committed([], null)),
            new CompletionCommitResponse(14, new CompletionCommitOutcome.Cancelled()),
            new CompletionCommitResponse(15, new CompletionCommitOutcome.Failed("é𝄞")),
            new FindCallersResponse(15, new FindCallersOutcome.Completed([new CallingMethod("C:/é.csproj", "Shop.𝄞", "Runs")])),
            new CountReferencesResponse(16, new CountReferencesOutcome.Completed(3, false)),
            new CountReferencesResponse(17, new CountReferencesOutcome.Completed(null, false)),
            new CountReferencesResponse(18, new CountReferencesOutcome.Cancelled()),
            new CountReferencesResponse(19, new CountReferencesOutcome.Failed("é𝄞")),
            new HighlightSymbolResponse(20, new HighlightSymbolOutcome.Completed([new HighlightedRange(0, 1, HighlightKind.Reference)])),
            new HighlightSymbolResponse(21, new HighlightSymbolOutcome.Cancelled()),
            new HighlightSymbolResponse(22, new HighlightSymbolOutcome.Failed("é𝄞")),
            new DescribeSymbolResponse(23, new DescribeSymbolOutcome.Described(null)),
            new DescribeSymbolResponse(24, new DescribeSymbolOutcome.Cancelled()),
            new DescribeSymbolResponse(25, new DescribeSymbolOutcome.Failed("é𝄞")),
            new InheritanceMarginResponse(26, new InheritanceMarginOutcome.Completed(
            [
                new InheritanceMarginItem(28, "Artist", "class", null, [new InheritanceTarget(InheritanceRelationships.BaseType, "AggregateRoot<ArtistId>", "class", "C:/Sample/Models.cs", 12, 18)]),
                new InheritanceMarginItem(1, "Global using directives", "namespace", "Global using directives",
                    [new InheritanceTarget(InheritanceRelationships.InheritedImport, "System", "namespace", null, null, null)]),
            ])),
            new InheritanceMarginResponse(27, new InheritanceMarginOutcome.Cancelled()),
            new InheritanceMarginResponse(28, new InheritanceMarginOutcome.Failed("é𝄞")),
            new SymbolLocationResponse(29, new SymbolLocationOutcome.Completed(
                "é𝄞",
                [
                    new SymbolLocation("C:/Sample/é𝄞.cs", 1, 2, 3, uint.MaxValue, [new DescriptionPart("class", "keyword"), new DescriptionPart(" é𝄞 \" <&>\n", null)]),
                    new SymbolLocation("p", uint.MaxValue, 1, uint.MaxValue, 1, []),
                ])),
            new SymbolLocationResponse(30, new SymbolLocationOutcome.Completed("", [])),
            new SymbolLocationResponse(31, new SymbolLocationOutcome.Cancelled()),
            new SymbolLocationResponse(32, new SymbolLocationOutcome.Failed("é𝄞")),
        ];

        foreach (IMessageFromHost message in messages)
        {
            string line = Encode(message);

            // Act
            IMessageFromHost readBack = ReadBack(line);

            // Assert
            Assert.Equal(line, Encode(readBack));
        }
    }

    [Fact]
    public void EncodeLine_WhenMessageIsInheritanceMarginResponse_ShouldProduceTheWireFormat()
    {
        // Arrange
        InheritanceMarginResponse response = new(9, new InheritanceMarginOutcome.Completed(
        [
            new InheritanceMarginItem(28, "Artist", "class", null,
                [new InheritanceTarget(InheritanceRelationships.BaseType, "AggregateRoot<ArtistId>", "class", "C:/Sample/Models.cs", 12, 18)]),
            new InheritanceMarginItem(1, "Global using directives", "namespace", "Global using directives",
                [new InheritanceTarget(InheritanceRelationships.InheritedImport, "System", "namespace", null, null, null)]),
        ]));

        // Act
        string line = Encode(response);

        // Assert
        Assert.Equal(
            """{"type":"inheritanceMarginResponse","body":{"requestId":9,"outcome":{"kind":"completed","items":[{"line":28,"name":"Artist","kind":"class","title":null,"targets":[{"relationship":"baseType","name":"AggregateRoot<ArtistId>","kind":"class","path":"C:/Sample/Models.cs","line":12,"column":18}]},{"line":1,"name":"Global using directives","kind":"namespace","title":"Global using directives","targets":[{"relationship":"inheritedImport","name":"System","kind":"namespace","path":null,"line":null,"column":null}]}]}}}"""
            + "\n",
            line);
    }

    private static string Encode(IMessageFromHost message) => Encoding.UTF8.GetString(MessageCodec.EncodeLine(message));

    private static IMessageFromHost ReadBack(string line)
    {
        (string type, System.Text.Json.Nodes.JsonNode body) = HostOutput.ParseEnvelope(line);
        IMessageFromHost? message = type switch
        {
            "hostReadyNotification" => body.Deserialize(ProtocolJsonContext.Default.HostReadyNotification),
            "projectEvaluatedNotification" => body.Deserialize(ProtocolJsonContext.Default.ProjectEvaluatedNotification),
            "evaluateProjectsResponse" => body.Deserialize(ProtocolJsonContext.Default.EvaluateProjectsResponse),
            "openWorkspaceResponse" => body.Deserialize(ProtocolJsonContext.Default.OpenWorkspaceResponse),
            "classifyResponse" => body.Deserialize(ProtocolJsonContext.Default.ClassifyResponse),
            "completionResponse" => body.Deserialize(HostOutput.TypeInfoOf<CompletionResponse>()),
            "completionDescriptionResponse" => body.Deserialize(HostOutput.TypeInfoOf<CompletionDescriptionResponse>()),
            "highlightSymbolResponse" => body.Deserialize(HostOutput.TypeInfoOf<HighlightSymbolResponse>()),
            "describeSymbolResponse" => body.Deserialize(HostOutput.TypeInfoOf<DescribeSymbolResponse>()),
            "countReferencesResponse" => body.Deserialize(HostOutput.TypeInfoOf<CountReferencesResponse>()),
            "findCallersResponse" => body.Deserialize(HostOutput.TypeInfoOf<FindCallersResponse>()),
            "completionCommitResponse" => body.Deserialize(HostOutput.TypeInfoOf<CompletionCommitResponse>()),
            "inheritanceMarginResponse" => body.Deserialize(HostOutput.TypeInfoOf<InheritanceMarginResponse>()),
            "symbolLocationResponse" => body.Deserialize(HostOutput.TypeInfoOf<SymbolLocationResponse>()),
            _ => null,
        };
        Assert.NotNull(message);
        return message;
    }

    private sealed class UnknownMessage : IMessageFromHost;
}
