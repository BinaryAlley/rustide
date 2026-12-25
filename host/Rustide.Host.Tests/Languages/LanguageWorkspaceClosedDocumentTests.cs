using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// End-to-end tests of <see cref="LanguageWorkspace.CloseDocument"/> for files of a solution: once a document is closed, its
/// file counts again for all other documents, whatever text the frontend had (DIAG-008).
/// </summary>
public sealed class LanguageWorkspaceClosedDocumentTests : IDisposable
{
    private const string CrateText = "namespace Models;\n\npublic class Crate;\n";
    private const string UseOfCrate = "using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public Crate Stored;\n}\n";
    private const string UseOfShelf = "using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public Shelf Stored;\n}\n";

    // `Second` compiles the file of `Models` that declares `Shelf` too, as a link.
    private readonly SampleSolution _solution = new(new Dictionary<string, string>
    {
        ["Sample.slnx"] = """
            <Solution>
              <Project Path="Models/Models.csproj" />
              <Project Path="App/App.csproj" />
              <Project Path="Second/Second.csproj" />
            </Solution>
            """,
        ["Second/Second.csproj"] = $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup><TargetFramework>net{Environment.Version.Major}.0</TargetFramework></PropertyGroup>
              <ItemGroup><Compile Include="..\Models\Shelf.cs" Link="Shelf.cs" /></ItemGroup>
            </Project>
            """,
        ["Second/Use.cs"] = "",
    });
    private readonly LanguageWorkspace _workspace = new();
    private int _knowledgeChangedCount;

    public LanguageWorkspaceClosedDocumentTests()
    {
        Assert.True(MSBuildRegistration.TryRegister(_solution.SolutionFolder, out string? failure), failure);
    }

    private string ShelfPath => _solution.PathOf("Models/Shelf.cs");

    public void Dispose()
    {
        _workspace.Dispose();
        _solution.Dispose();
    }

    /// <summary>Covers DIAG-008: a name that only the discarded text took away is there again, and one that only it declared is gone, in every project.</summary>
    [Fact]
    public async Task CloseDocument_WhenTheTextWasNotSaved_ShouldGoByTheFileInEveryProject()
    {
        // Arrange
        await OpenSolutionAsync();
        _workspace.OpenDocument(ShelfPath, 1, CrateText);
        Assert.Equal(["CS0246"], await IdsOfAsync("App/Use.cs", UseOfShelf));
        Assert.Equal(["CS0246"], await IdsOfAsync("Second/Use.cs", UseOfShelf));

        // Act
        _workspace.CloseDocument(ShelfPath);

        // Assert
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfShelf));
        Assert.Empty(await IdsOfAsync("Second/Use.cs", UseOfShelf));
        Assert.Equal(["CS0246"], await IdsOfAsync("App/Use.cs", UseOfCrate));
        Assert.Equal(["CS0246"], await IdsOfAsync("Second/Use.cs", UseOfCrate));
        await AssertToldAsync(1);
    }

    /// <summary>Covers DIAG-008: a document that was open before the solution was loaded belongs to its project by then.</summary>
    [Fact]
    public async Task CloseDocument_WhenTheDocumentWasOpenedBeforeTheSolution_ShouldGoByTheFile()
    {
        // Arrange
        _workspace.OpenDocument(ShelfPath, 1, CrateText);
        await OpenSolutionAsync();
        Assert.Equal(["CS0246"], await IdsOfAsync("App/Use.cs", UseOfShelf));

        // Act
        _workspace.CloseDocument(ShelfPath);

        // Assert
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfShelf));
        await AssertToldAsync(1);
    }

    /// <summary>Covers DIAG-008: a change that did not fit ends the mirroring of the document, and closing it still brings its file back.</summary>
    [Fact]
    public async Task CloseDocument_WhenAChangeDidNotFitBefore_ShouldGoByTheFile()
    {
        // Arrange
        await OpenSolutionAsync();
        _workspace.OpenDocument(ShelfPath, 1, CrateText);
        Assert.False(_workspace.ChangeDocument(ShelfPath, 2, [new DocumentChange(0, 1_000, "")]));

        // Act
        _workspace.CloseDocument(ShelfPath);

        // Assert
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfShelf));
        await AssertToldAsync(1);
    }

    /// <summary>Covers DIAG-008: without a file to read, the last text stays, and nothing fails.</summary>
    [Theory]
    [InlineData("a file that is gone", false)]
    [InlineData("a file that nobody else may read", true)]
    public async Task CloseDocument_WhenTheFileCannotBeRead_ShouldKeepTheText(string testCase, bool isThere)
    {
        // Arrange
        await OpenSolutionAsync();
        _workspace.OpenDocument(ShelfPath, 1, CrateText);
        using FileStream? holder = isThere ? new FileStream(ShelfPath, FileMode.Open, FileAccess.ReadWrite, FileShare.None) : null;
        if (!isThere)
        {
            File.Delete(ShelfPath);
        }

        // Act
        _workspace.CloseDocument(ShelfPath);

        // Assert
        Assert.True((await IdsOfAsync("App/Use.cs", UseOfCrate)).Count == 0, testCase);
        await AssertToldAsync(0);
    }

    /// <summary>Covers DIAG-008: closing a saved document changes nothing, so no document is asked for again.</summary>
    [Fact]
    public async Task CloseDocument_WhenTheTextIsThatOfTheFile_ShouldTellNothing()
    {
        // Arrange
        await OpenSolutionAsync();
        _workspace.OpenDocument(ShelfPath, 1, CrateText);
        await File.WriteAllTextAsync(ShelfPath, CrateText, TestContext.Current.CancellationToken);

        // Act
        _workspace.CloseDocument(ShelfPath);

        // Assert
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfCrate));
        await AssertToldAsync(0);
    }

    /// <summary>A file outside the solution, and one that was never open, are nothing to other documents.</summary>
    [Fact]
    public async Task CloseDocument_WhenNoOtherDocumentKnewTheText_ShouldTellNothing()
    {
        // Arrange
        await OpenSolutionAsync();
        _workspace.OpenDocument(SampleCode.LoosePath, 1, CrateText);

        // Act
        _workspace.CloseDocument(SampleCode.LoosePath);
        _workspace.CloseDocument(SampleCode.LoosePath);
        _workspace.CloseDocument(ShelfPath);

        // Assert
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfShelf));
        await AssertToldAsync(0);
    }

    /// <summary>Covers DIAG-001 and DIAG-008: a document that is opened again counts with the frontend's text at once.</summary>
    [Fact]
    public async Task OpenDocument_WhenTheDocumentWasJustClosed_ShouldGoByTheFrontendsText()
    {
        // Arrange
        await OpenSolutionAsync();
        _workspace.OpenDocument(ShelfPath, 1, CrateText);

        // Act
        _workspace.CloseDocument(ShelfPath);
        _workspace.OpenDocument(ShelfPath, 2, CrateText);

        // Assert
        await _workspace.WaitForComparisonsAsync();
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfCrate));
        Assert.Equal(["CS0246"], await IdsOfAsync("App/Use.cs", UseOfShelf));
    }

    /// <summary>Covers DIAG-008 and DIAG-015: a closed document whose file is gone keeps its text only until the host is told that the file is gone.</summary>
    [Fact]
    public async Task ChangeSourceFiles_WhenTheFileOfAClosedDocumentIsGone_ShouldForgetItsText()
    {
        // Arrange
        await OpenSolutionAsync();
        _workspace.OpenDocument(ShelfPath, 1, CrateText);
        File.Delete(ShelfPath);
        _workspace.CloseDocument(ShelfPath);
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfCrate));
        await AssertToldAsync(0);

        // Act
        _workspace.ChangeSourceFiles([ShelfPath]);

        // Assert
        // The namespace is gone with its only file, so the using directive has an error too, in both projects.
        Assert.Equal(["CS0246", "CS0246"], await IdsOfAsync("App/Use.cs", UseOfCrate));
        Assert.Equal(["CS0246", "CS0246"], await IdsOfAsync("Second/Use.cs", UseOfCrate));
        await AssertToldAsync(1);
        await File.WriteAllTextAsync(ShelfPath, CrateText, TestContext.Current.CancellationToken);
        _workspace.ChangeSourceFiles([ShelfPath]);
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfCrate));
        Assert.Empty(await IdsOfAsync("Second/Use.cs", UseOfCrate));
        await AssertToldAsync(2);
    }

    /// <summary>Covers DIAG-015: an open document keeps the editor's text, also when its file is named with other capitals, as another program may do.</summary>
    [Fact]
    public async Task ChangeSourceFiles_WhenAnOpenDocumentIsNamedWithOtherCapitals_ShouldKeepTheTextOfTheEditor()
    {
        // Arrange
        await OpenSolutionAsync();
        _workspace.OpenDocument(ShelfPath, 1, CrateText);

        // Act
        _workspace.ChangeSourceFiles([_solution.PathOf("Models/SHELF.cs")]);

        // Assert
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfCrate));
        await AssertToldAsync(0);
    }

    private async Task OpenSolutionAsync()
    {
        Assert.IsType<EvaluationCompletion.Completed>(await _workspace.OpenSolutionAsync(_solution.SolutionPath, TestContext.Current.CancellationToken));
        _workspace.KnowledgeChanged += () => Interlocked.Increment(ref _knowledgeChangedCount);
    }

    // Checks how often the workspace said that it knows something else, once it has looked at the files of all closed documents.
    private async Task AssertToldAsync(int count)
    {
        await _workspace.WaitForComparisonsAsync();
        Assert.Equal(count, Volatile.Read(ref _knowledgeChangedCount));
    }

    // Opens `text` as the document at `relativePath` and returns the ids of its errors. The warning that nothing sets a field is left out.
    private async Task<IReadOnlyList<string>> IdsOfAsync(string relativePath, string text)
    {
        string path = _solution.PathOf(relativePath);
        _workspace.OpenDocument(path, 1, text);
        DiagnosticsOutcome outcome = await _workspace.FindDiagnosticsAsync(path, 1, TestContext.Current.CancellationToken);
        DiagnosticsOutcome.Completed completed = Assert.IsType<DiagnosticsOutcome.Completed>(outcome);
        Assert.False(completed.IsSyntaxOnly);
        return [.. completed.Diagnostics.Where(each => each.Severity == CodeDiagnosticSeverity.Error).Select(each => each.Id)];
    }
}
