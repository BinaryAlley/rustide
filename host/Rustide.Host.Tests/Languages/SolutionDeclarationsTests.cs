using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for how <see cref="SolutionDeclarations"/> tells the declarations of a solution (GOTOALL-022).</summary>
public sealed class SolutionDeclarationsTests : IDisposable
{
    private static readonly string Folder = Path.Join(Path.GetTempPath(), "rustide-declarations", "App");

    private readonly AdhocWorkspace _workspace = new();
    private readonly List<DeclarationsFoundNotification> _batches = [];

    public void Dispose() => _workspace.Dispose();

    /// <summary>Covers GOTOALL-022 and the edge case of generated files.</summary>
    [Fact]
    public async Task TellAsync_WhenNothingIsKnown_ShouldTellEveryFileThatDeclaresSomething()
    {
        // Arrange
        Solution solution = SolutionWith(("Shelf.cs", "class Shelf;"), ("Empty.cs", "// nothing"), (Path.Join("obj", "Made.cs"), "class Made;"), (Path.Join("objects", "Kept.cs"), "class Kept;"));

        // Act
        await Declarations().TellAsync(solution, null, TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal(["Kept", "Shelf"], Told().Order());
    }

    /// <summary>Covers GOTOALL-022.</summary>
    [Fact]
    public async Task TellAsync_WhenAnEarlierStateIsKnown_ShouldTellOnlyTheFilesThatChanged()
    {
        // Arrange
        Solution known = SolutionWith(("Shelf.cs", "class Shelf;"), ("Box.cs", "class Box;"), ("Gone.cs", "class Gone;"));
        Solution solution = known.WithDocumentText(IdOf(known, "Box.cs"), SourceText.From("class Crate;")).WithDocumentText(IdOf(known, "Gone.cs"), SourceText.From(""));

        // Act
        await Declarations().TellAsync(solution, known, TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal(["Crate"], Told());
        Assert.Equal(["Box.cs", "Gone.cs"], _batches.SelectMany(batch => batch.Files).Select(file => Path.GetFileName(file.Path)));
    }

    /// <summary>Covers GOTOALL-022.</summary>
    [Fact]
    public async Task TellAsync_WhenNothingChanged_ShouldTellNothing()
    {
        // Arrange
        Solution solution = SolutionWith(("Shelf.cs", "class Shelf;"));

        // Act
        await Declarations().TellAsync(solution, solution, TestContext.Current.CancellationToken);

        // Assert
        Assert.Empty(_batches);
    }

    /// <summary>Covers GOTOALL-022.</summary>
    [Fact]
    public async Task TellAsync_WhenFileBelongsToTwoProjects_ShouldTellItOnceWithTheNamesOfBoth()
    {
        // Arrange
        string path = Path.Join(Folder, "Shared.cs");
        SourceText text = SourceText.From("class Shared;\n#if FIRST\nclass First;\n#endif\n#if SECOND\nclass Second;\n#endif\n");
        Solution solution = _workspace.CurrentSolution;
        foreach (string symbol in new[] { "FIRST", "SECOND" })
        {
            ProjectId projectId = ProjectId.CreateNewId();
            solution = solution
                .AddProject(ProjectInfo.Create(projectId, VersionStamp.Default, symbol, symbol, LanguageNames.CSharp, parseOptions: CSharpParseOptions.Default.WithPreprocessorSymbols(symbol)))
                .AddDocument(DocumentId.CreateNewId(projectId), "Shared.cs", text, filePath: path);
        }

        // Act
        await Declarations().TellAsync(solution, null, TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal(["Shared", "First", "Second"], Told());
    }

    /// <summary>Covers GOTOALL-022: with too many batches on their way it waits, and goes on when one was taken.</summary>
    [Fact]
    public async Task TellAsync_WhenNoBatchIsTaken_ShouldHoldBackUntilOneIs()
    {
        // Arrange
        (string, string)[] files = [.. Enumerable.Range(0, 1_001).Select(number => ($"File{number}.cs", $"class Type{number};"))];
        SolutionDeclarations declarations = Declarations();

        // Act
        Task telling = declarations.TellAsync(SolutionWith(files), null, TestContext.Current.CancellationToken);
        while (!telling.IsCompleted)
        {
            lock (_batches)
            {
                Assert.InRange(_batches.Count, 0, 6);
            }
            await Task.Yield();
            declarations.Pace.Take(1);
        }
        await telling;

        // Assert
        Assert.Equal(1_001, Told().Distinct().Count());
        Assert.All(_batches, batch => Assert.True(batch.Files.Count <= 200));
    }

    /// <summary>Covers GOTOALL-022.</summary>
    [Fact]
    public async Task TellAsync_WhenCancelledWhileItHoldsBack_ShouldStop()
    {
        // Arrange
        (string, string)[] files = [.. Enumerable.Range(0, 1_001).Select(number => ($"File{number}.cs", $"class Type{number};"))];
        using CancellationTokenSource cancellation = new();
        TaskCompletionSource isFull = new(TaskCreationOptions.RunContinuationsAsynchronously);
        int count = 0;
        SolutionDeclarations declarations = new(1, _ =>
        {
            if (++count == 4)
            {
                isFull.SetResult();
            }
        });

        // Act
        Task telling = declarations.TellAsync(SolutionWith(files), null, cancellation.Token);
        await isFull.Task.WaitAsync(TestContext.Current.CancellationToken);
        await cancellation.CancelAsync();

        // Assert
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => telling);
        Assert.Equal(4, count);
    }

    private static DocumentId IdOf(Solution solution, string name) => solution.Projects.SelectMany(project => project.Documents).Single(document => document.Name == name).Id;

    private SolutionDeclarations Declarations() => new(1, batch =>
    {
        lock (_batches)
        {
            _batches.Add(batch);
        }
    });

    private IEnumerable<string> Told() => _batches.SelectMany(batch => batch.Files).SelectMany(file => file.Declarations).Select(declaration => declaration.Name);

    private Solution SolutionWith(params (string Path, string Code)[] files)
    {
        ProjectId projectId = ProjectId.CreateNewId();
        Solution solution = _workspace.CurrentSolution.AddProject(
            ProjectInfo.Create(projectId, VersionStamp.Default, "App", "App", LanguageNames.CSharp, filePath: Path.Join(Folder, "App.csproj")));
        foreach ((string path, string code) in files)
        {
            solution = solution.AddDocument(DocumentId.CreateNewId(projectId), path, SourceText.From(code), filePath: Path.Join(Folder, path));
        }
        return solution;
    }
}
