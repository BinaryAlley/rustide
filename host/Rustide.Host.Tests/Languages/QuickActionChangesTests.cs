using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CodeActions;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for <see cref="QuickActionChanges"/> with actions of their own, in a solution whose projects <c>First</c> and <c>Second</c> share a file.</summary>
public sealed class QuickActionChangesTests : IDisposable
{
    private readonly AdhocWorkspace _workspace = new();
    private readonly List<string> _log = [];
    private readonly DocumentId _own;
    private readonly DocumentId _shared;
    private readonly DocumentId _sharedAgain;
    private readonly Solution _solution;

    /// <summary>Makes the solution.</summary>
    public QuickActionChangesTests()
    {
        ProjectId first = ProjectId.CreateNewId();
        ProjectId second = ProjectId.CreateNewId();
        (_own, _shared, _sharedAgain) = (DocumentId.CreateNewId(first), DocumentId.CreateNewId(first), DocumentId.CreateNewId(second));
        _solution = _workspace.CurrentSolution
            .AddProject(first, "First", "First", LanguageNames.CSharp)
            .AddProject(second, "Second", "Second", LanguageNames.CSharp)
            .AddDocument(_own, "Own.cs", "class Own;\n", filePath: "/s/Own.cs")
            .AddDocument(_shared, "Shared.cs", "class Shared;\n", filePath: "/s/Shared.cs")
            .AddDocument(_sharedAgain, "Shared.cs", "class Shared;\n", filePath: "/s/Shared.cs");
    }

    /// <inheritdoc/>
    public void Dispose() => _workspace.Dispose();

    /// <summary>Covers QUICKACT-021 and QUICKACT-025: what is more than changed texts of C# files is told with its reason.</summary>
    [Fact]
    public async Task WorkOutAsync_WhenTheActionDoesMoreThanChangeTexts_ShouldTellWhatIsInTheWay()
    {
        // Arrange
        ProjectId first = _own.ProjectId;
        (string TestCase, string Reason, Func<Solution, Solution> Change)[] cases =
        [
            ("a new file", "files", solution => solution.AddDocument(DocumentId.CreateNewId(first), "New.cs", "")),
            ("a deleted file", "files", solution => solution.RemoveDocument(_own)),
            ("a renamed file", "files", solution => solution.WithDocumentName(_own, "Other.cs")),
            ("a new project", "project", solution => solution.AddProject("Third", "Third", LanguageNames.CSharp).Solution),
            ("a deleted project", "project", solution => solution.RemoveProject(_sharedAgain.ProjectId)),
            ("a reference to a project", "project", solution => solution.AddProjectReference(first, new ProjectReference(_sharedAgain.ProjectId))),
            ("a reference to a library", "project", solution => solution.AddMetadataReference(first, MetadataReference.CreateFromFile(typeof(object).Assembly.Location))),
            ("the language version", "project", solution => solution.WithProjectParseOptions(first, new CSharpParseOptions(LanguageVersion.CSharp7))),
            ("unsafe code", "project", solution => solution.WithProjectCompilationOptions(first, new CSharpCompilationOptions(OutputKind.ConsoleApplication, allowUnsafe: true))),
            ("a file that is not C#", "project", solution => solution.AddAdditionalDocument(DocumentId.CreateNewId(first), "notes.txt", "")),
        ];
        foreach ((string testCase, string reason, Func<Solution, Solution> change) in cases)
        {
            // Act
            QuickActionChangesOutcome outcome = await WorkOutAsync(solution => change(solution).WithDocumentText(_shared, SourceText.From("class Changed;\n")));

            // Assert
            Assert.True(outcome is QuickActionChangesOutcome.NotPossible notPossible && notPossible.Reason == reason, $"{testCase}: {outcome}");
        }
    }

    /// <summary>Covers QUICKACT-025 and QUICKACT-027: opening a document is ignored, any other operation is not possible, and without a change there is nothing.</summary>
    [Fact]
    public async Task WorkOutAsync_WhenTheActionHasOtherOperations_ShouldGoByTheirKind()
    {
        // Arrange
        ApplyChangesOperation apply = new(_solution.WithDocumentText(_own, SourceText.From("class Changed;\n")));

        // Act
        QuickActionChangesOutcome opening = await WorkOutAsync(new ActionWithOperations(apply, new OpenDocumentOperation(_own)));
        QuickActionChangesOutcome other = await WorkOutAsync(new ActionWithOperations(apply, new OtherOperation()));
        QuickActionChangesOutcome twice = await WorkOutAsync(new ActionWithOperations(apply, apply));
        QuickActionChangesOutcome none = await WorkOutAsync(new ActionWithOperations());
        QuickActionChangesOutcome same = await WorkOutAsync(solution => solution);

        // Assert
        Assert.IsType<QuickActionChangesOutcome.Changes>(opening);
        Assert.Equal("other", Assert.IsType<QuickActionChangesOutcome.NotPossible>(other).Reason);
        Assert.Equal("other", Assert.IsType<QuickActionChangesOutcome.NotPossible>(twice).Reason);
        Assert.IsType<QuickActionChangesOutcome.Nothing>(none);
        Assert.IsType<QuickActionChangesOutcome.Nothing>(same);
    }

    /// <summary>Covers QUICKACT-025 and RENAME-031: a file of two projects is told once, and not at all when they do not agree about it.</summary>
    [Fact]
    public async Task WorkOutAsync_WhenAFileIsInTwoProjects_ShouldTellItOnceOrFail()
    {
        // Act
        QuickActionChangesOutcome same = await WorkOutAsync(new ActionWithOperations(new ApplyChangesOperation(
            _solution.WithDocumentText(_shared, SourceText.From("class Changed;\n")).WithDocumentText(_sharedAgain, SourceText.From("class Changed;\n")))));
        QuickActionChangesOutcome different = await WorkOutAsync(new ActionWithOperations(new ApplyChangesOperation(
            _solution.WithDocumentText(_shared, SourceText.From("class Changed;\n")).WithDocumentText(_sharedAgain, SourceText.From("class Another;\n")))));

        // Assert
        Assert.Equal("/s/Shared.cs", Assert.Single(Assert.IsType<QuickActionChangesOutcome.Changes>(same).Files).Path);
        Assert.Equal("This file means different things in two projects.", Assert.IsType<QuickActionChangesOutcome.Failed>(different).Message);
    }

    /// <summary>Covers QUICKACT-025: more edits than a message may have are refused, not cut.</summary>
    [Fact]
    public async Task WorkOutAsync_WhenThereAreTooManyEdits_ShouldAnswerTooMany()
    {
        // Arrange: each second character changes.
        SourceText before = SourceText.From(string.Concat(Enumerable.Repeat("ab", QuickActionChanges.MaximumEditCount + 1)));
        Solution solution = _solution.WithDocumentText(_own, before);
        TextChange[] changes = [.. Enumerable.Range(0, QuickActionChanges.MaximumEditCount + 1).Select(number => new TextChange(new TextSpan(number * 2, 1), "c"))];

        // Act
        QuickActionChangesOutcome tooMany = await WorkOutAsync(new ActionWithOperations(new ApplyChangesOperation(solution.WithDocumentText(_own, before.WithChanges(changes)))), solution);
        QuickActionChangesOutcome asManyAsThereMayBe =
            await WorkOutAsync(new ActionWithOperations(new ApplyChangesOperation(solution.WithDocumentText(_own, before.WithChanges(changes.Skip(1))))), solution);

        // Assert
        Assert.Equal("tooMany", Assert.IsType<QuickActionChangesOutcome.NotPossible>(tooMany).Reason);
        Assert.Equal(QuickActionChanges.MaximumEditCount, Assert.Single(Assert.IsType<QuickActionChangesOutcome.Changes>(asManyAsThereMayBe).Files).Edits.Count);
    }

    /// <summary>Covers QUICKACT-025: at most 10,000 files.</summary>
    [Fact]
    public async Task WorkOutAsync_WhenThereAreTooManyFiles_ShouldAnswerTooMany()
    {
        // Arrange
        DocumentId[] ids = [.. Enumerable.Range(0, QuickActionChanges.MaximumFileCount + 1).Select(_ => DocumentId.CreateNewId(_own.ProjectId))];
        Solution solution = _solution.AddDocuments([.. ids.Select((id, number) =>
            DocumentInfo.Create(id, $"{number}.cs", loader: TextLoader.From(TextAndVersion.Create(SourceText.From("a"), VersionStamp.Create())), filePath: $"/s/{number}.cs"))]);
        Solution changed = ids.Aggregate(solution, (current, id) => current.WithDocumentText(id, SourceText.From("b")));

        // Act
        QuickActionChangesOutcome outcome = await WorkOutAsync(new ActionWithOperations(new ApplyChangesOperation(changed)), solution);

        // Assert
        Assert.Equal("tooMany", Assert.IsType<QuickActionChangesOutcome.NotPossible>(outcome).Reason);
    }

    /// <summary>Covers QUICKACT-025 and QUICKACT-027: warnings that Roslyn puts on changed code, each once and at most 20.</summary>
    [Theory]
    [InlineData("a few", 3, 3, false)]
    [InlineData("as many as there may be", 20, 20, false)]
    [InlineData("too many", 21, 20, true)]
    public async Task WorkOutAsync_WhenTheChangedCodeHasWarnings_ShouldTellThem(string testCase, int count, int expected, bool isLogged)
    {
        // Arrange
        CancellationToken cancellationToken = TestContext.Current.CancellationToken;
        SyntaxNode root = await CSharpSyntaxTree.ParseText("class Changed;\n", cancellationToken: cancellationToken).GetRootAsync(cancellationToken);
        SyntaxNode warned = root.ReplaceNode(root.ChildNodes().First(), root.ChildNodes().First().WithAdditionalAnnotations(
            Enumerable.Range(0, count).Append(0).Select(number => WarningAnnotation.Create($"Warning {number}"))));

        // Act
        QuickActionChangesOutcome outcome = await WorkOutAsync(new ActionWithOperations(new ApplyChangesOperation(_solution.WithDocumentSyntaxRoot(_own, warned))));

        // Assert
        IReadOnlyList<string> warnings = Assert.IsType<QuickActionChangesOutcome.Changes>(outcome).Warnings;
        Assert.True(warnings.Count == expected, $"{testCase}: {warnings.Count}");
        Assert.Equal(warnings.Count, warnings.Distinct().Count());
        Assert.Equal(isLogged, _log.Count > 0);
    }

    /// <summary>Covers QUICKACT-028: the name that Roslyn marks is told where it is in the new text, with the line ends of the document, first in the file that was asked about.</summary>
    [Theory]
    [InlineData("in another file", "class One;\nclass [Two];\n", null, "/s/Own.cs", 17)]
    [InlineData("in both files", "class [One];\n", "class A;\r\nclass [Three];\r\n", "/s/Shared.cs", 15)]
    [InlineData("several in one file", "class [One];\nclass [Two];\n", null, "/s/Own.cs", 6)]
    [InlineData("none", "class One;\n", "class Two;\n", null, 0)]
    public async Task WorkOutAsync_WhenANameIsMarked_ShouldTellItsPlace(string testCase, string own, string? shared, string? expectedPath, uint expectedPosition)
    {
        // Arrange
        Solution changed = _solution.WithDocumentSyntaxRoot(_own, await MarkedAsync(own));
        changed = shared is null ? changed : changed.WithDocumentSyntaxRoot(_shared, await MarkedAsync(shared)).WithDocumentSyntaxRoot(_sharedAgain, await MarkedAsync(shared));

        // Act
        QuickActionChangesOutcome outcome = await WorkOutAsync(new ActionWithOperations(new ApplyChangesOperation(changed)));

        // Assert
        NewNamePlace? expected = expectedPath is null ? null : new NewNamePlace(expectedPath, expectedPosition);
        NewNamePlace? place = Assert.IsType<QuickActionChangesOutcome.Changes>(outcome).NewName;
        Assert.True(place == expected, $"{testCase}: {place}");
    }

    // Parses the code, in which the names in brackets get the mark of Roslyn for a name to choose.
    private static async Task<SyntaxNode> MarkedAsync(string code)
    {
        string[] names = [.. code.Split('[').Skip(1).Select(part => part.Split(']')[0])];
        string plain = code.Replace("[", "", StringComparison.Ordinal).Replace("]", "", StringComparison.Ordinal);
        CancellationToken cancellationToken = TestContext.Current.CancellationToken;
        SyntaxNode root = await CSharpSyntaxTree.ParseText(plain, cancellationToken: cancellationToken).GetRootAsync(cancellationToken);
        return root.ReplaceTokens(
            root.DescendantTokens().Where(token => names.Contains(token.Text)),
            (token, _) => token.WithAdditionalAnnotations(RenameAnnotation.Create()));
    }

    private Task<QuickActionChangesOutcome> WorkOutAsync(Func<Solution, Solution> change) => WorkOutAsync(new ActionWithOperations(new ApplyChangesOperation(change(_solution))));

    private Task<QuickActionChangesOutcome> WorkOutAsync(CodeAction action, Solution? solution = null) =>
        QuickActionChanges.WorkOutAsync(action, solution ?? _solution, QuickActionChanges.NothingIsOpen, "/s/Shared.cs", _log.Add, TestContext.Current.CancellationToken);

    private sealed class ActionWithOperations(params CodeActionOperation[] operations) : CodeAction
    {
        public override string Title => "Do it";

        protected override Task<IEnumerable<CodeActionOperation>> ComputeOperationsAsync(CancellationToken cancellationToken) => Task.FromResult<IEnumerable<CodeActionOperation>>(operations);
    }

    private sealed class OtherOperation : CodeActionOperation;
}
