using Microsoft.CodeAnalysis;
using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// End-to-end tests that <see cref="LanguageWorkspace"/> keeps what it knows while nothing changes, and that numbers counted from what is known are
/// those that a new count gives (SYNTAX-094, REFHINT-017, REFHINT-018).
/// </summary>
public sealed class LanguageWorkspaceKnownCountTests : IDisposable
{
    private const string ShelfFile = "Models/Shelf.cs";
    private const string UseFile = "App/Use.cs";
    private const string ShelfText = "namespace Models;\n\npublic class Shelf\n{\n    public int Size;\n    public int Twice() { return Size; }\n}\n";
    private const string UseText = "using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    int Read(Shelf shelf) { return shelf.Size; }\n}\n";

    private readonly SampleSolution _solution = new(new Dictionary<string, string> { [ShelfFile] = ShelfText, [UseFile] = UseText });
    private readonly LanguageWorkspace _workspace = new();
    private ulong _version;

    public LanguageWorkspaceKnownCountTests()
    {
        Assert.True(MSBuildRegistration.TryRegister(_solution.SolutionFolder, out string? failure), failure);
    }

    public void Dispose()
    {
        _workspace.Dispose();
        _solution.Dispose();
    }

    [Theory]
    [InlineData("REFHINT-017 one more use in a body", "return shelf.Size;", "return shelf.Size + shelf.Size;", 3U)]
    [InlineData("REFHINT-017 no use in a body any more", "return shelf.Size;", "return 0;", 1U)]
    [InlineData("REFHINT-017 the name means something else in a body", "return shelf.Size;", "int Size = 1; return Size;", 1U)]
    [InlineData("REFHINT-017 a new member uses it", "    int Read(", "    int More(Shelf shelf) => shelf.Size;\n    int Read(", 3U)]
    [InlineData("REFHINT-017 the parameter has another type", "Read(Shelf shelf)", "Read(string shelf)", 1U)]
    public async Task CountReferencesAsync_WhenAnotherFileWasEditedSinceTheLastCount_ShouldCountWhatIsThereNow(
        string requirement,
        string oldPart,
        string newPart,
        uint expected)
    {
        // Arrange
        await OpenSolutionAsync();
        Open(UseFile, UseText);
        Assert.Equal(new CountReferencesOutcome.Completed(2, false), await CountSizeAsync());

        // Act
        Open(UseFile, UseText.Replace(oldPart, newPart, StringComparison.Ordinal));
        CountReferencesOutcome outcome = await CountSizeAsync();

        // Assert
        Assert.True(new CountReferencesOutcome.Completed(expected, false) == outcome, $"{requirement}: expected {expected}, got {outcome}");
    }

    /// <summary>Covers REFHINT-017: edits one after the other, and one that is taken back, are counted as they are each time.</summary>
    [Fact]
    public async Task CountReferencesAsync_WhenBodiesAreEditedAgainAndAgain_ShouldCountWhatIsThereNow()
    {
        // Arrange
        await OpenSolutionAsync();
        Open(UseFile, UseText);
        List<uint?> counts = [];

        // Act
        foreach (string body in new[] { "return shelf.Size;", "return shelf.Size + shelf.Size;", "return 0;", "return shelf.Size;" })
        {
            Open(UseFile, UseText.Replace("return shelf.Size;", body, StringComparison.Ordinal));
            counts.Add(Assert.IsType<CountReferencesOutcome.Completed>(await CountSizeAsync()).Count);
        }

        // Assert
        Assert.Equal([2U, 3U, 1U, 2U], counts);
    }

    /// <summary>Covers REFHINT-017: a document that is closed without saving counts as its file is.</summary>
    [Fact]
    public async Task CountReferencesAsync_WhenAnEditedDocumentWasClosedWithoutSaving_ShouldCountInTheFile()
    {
        // Arrange
        await OpenSolutionAsync();
        Open(UseFile, UseText.Replace("return shelf.Size;", "return 0;", StringComparison.Ordinal));
        Assert.Equal(new CountReferencesOutcome.Completed(1, false), await CountSizeAsync());

        // Act
        _workspace.CloseDocument(_solution.PathOf(UseFile));
        await _workspace.WaitForComparisonsAsync();

        // Assert
        Assert.Equal(new CountReferencesOutcome.Completed(2, false), await CountSizeAsync());
    }

    /// <summary>Covers SYNTAX-094: opening a file with its own text and closing it again leaves the solution, which holds all that Roslyn has worked out.</summary>
    [Fact]
    public async Task OpenDocument_WhenTheTextIsThatOfTheFile_ShouldKeepWhatIsKnown()
    {
        // Arrange
        await OpenSolutionAsync();
        await CountSizeAsync();
        Open(UseFile, UseText);
        Solution? known = _workspace.CurrentSolution;

        // Act
        Open(UseFile, UseText);
        Solution? opened = _workspace.CurrentSolution;
        _workspace.CloseDocument(_solution.PathOf(UseFile));
        await _workspace.WaitForComparisonsAsync();

        // Assert
        Assert.NotNull(known);
        Assert.Same(known, opened);
        Assert.Same(known, _workspace.CurrentSolution);
    }

    /// <summary>Covers SYNTAX-094: what was edited in another document while a closed one was compared with its file is not lost.</summary>
    [Fact]
    public async Task CloseDocument_WhenAnotherDocumentIsEditedMeanwhile_ShouldKeepTheEdit()
    {
        // Arrange
        await OpenSolutionAsync();
        Open(UseFile, UseText);
        await CountSizeAsync();

        // Act
        _workspace.CloseDocument(_solution.PathOf(ShelfFile));
        Open(UseFile, UseText.Replace("return shelf.Size;", "return shelf.Size + shelf.Size;", StringComparison.Ordinal));
        await _workspace.WaitForComparisonsAsync();

        // Assert
        Assert.Equal(new CountReferencesOutcome.Completed(3, false), await CountSizeAsync());
    }

    /// <summary>Covers REFHINT-018: there is something to read ahead in a solution, and nothing in an empty one.</summary>
    [Fact]
    public async Task ReadNamesAsync_WhenTheSolutionHasProjects_ShouldReadThem()
    {
        // Arrange
        await OpenSolutionAsync();
        using AdhocWorkspace empty = new();

        // Act
        bool hasRead = await LanguagePreparation.ReadNamesAsync(_workspace.CurrentSolution!, TestContext.Current.CancellationToken);
        bool hasReadEmpty = await LanguagePreparation.ReadNamesAsync(empty.CurrentSolution, TestContext.Current.CancellationToken);

        // Assert
        Assert.True(hasRead);
        Assert.False(hasReadEmpty);
    }

    /// <summary>Covers SYNTAX-093: the text that is colored ahead can be colored.</summary>
    [Fact]
    public async Task LoadClassificationAsync_WhenCalled_ShouldEndWithoutAFailure()
    {
        // Act
        Exception? failure = await Record.ExceptionAsync(() => LanguagePreparation.LoadClassificationAsync(TestContext.Current.CancellationToken));

        // Assert
        Assert.Null(failure);
    }

    private async Task OpenSolutionAsync() =>
        Assert.IsType<EvaluationCompletion.Completed>(await _workspace.OpenSolutionAsync(_solution.SolutionPath, TestContext.Current.CancellationToken));

    private void Open(string relativePath, string text) => _workspace.OpenDocument(_solution.PathOf(relativePath), ++_version, text);

    // Opens the file that declares `Size` as it is on disk, and counts its uses.
    private Task<CountReferencesOutcome> CountSizeAsync()
    {
        Open(ShelfFile, ShelfText);
        uint position = (uint)ClassifiedText.OffsetOf(ShelfText, "int Size", "Size");
        return _workspace.CountReferencesAsync(_solution.PathOf(ShelfFile), _version, position, 99, TestContext.Current.CancellationToken);
    }
}
