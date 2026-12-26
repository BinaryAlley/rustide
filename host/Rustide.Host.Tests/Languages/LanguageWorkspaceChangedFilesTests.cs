using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// End-to-end tests of <see cref="LanguageWorkspace.ChangeSourceFiles"/>: once the workspace was told that files of the
/// solution were changed on disk, it goes by the files as they are now (DIAG-015, DIAG-017).
/// </summary>
public sealed class LanguageWorkspaceChangedFilesTests : IDisposable
{
    private const string ShelfText = "namespace Models;\n\npublic class Shelf;\n";
    private const string CrateText = "namespace Models;\n\npublic class Crate;\n";
    private const string UseOfCrate = "using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public Crate Stored;\n}\n";
    private const string UseOfShelf = "using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public Shelf Stored;\n}\n";
    private const string UnknownName = "CS0246";

    private static readonly string TargetFramework = $"net{Environment.Version.Major}.0";

    // `Second` compiles the file of `Models` that declares `Shelf` too, as a link, for two target frameworks. The second one needs
    // nothing that does not come with the SDK, so restoring needs no download.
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
              <PropertyGroup>
                <TargetFrameworks>{TargetFramework};{TargetFramework}-windows</TargetFrameworks>
                <EnableWindowsTargeting>true</EnableWindowsTargeting>
                <DisableTransitiveFrameworkReferenceDownloads>true</DisableTransitiveFrameworkReferenceDownloads>
              </PropertyGroup>
              <ItemGroup><Compile Include="..\Models\Shelf.cs" Link="Shelf.cs" /></ItemGroup>
            </Project>
            """,
        ["Second/Use.cs"] = "",
        ["Models/Lamp.cs"] = "namespace Models;\n\npublic class Lamp;\n",
        [".editorconfig"] = "root = true\n",
    });
    private readonly LanguageWorkspace _workspace = new();
    private int _knowledgeChangedCount;

    public LanguageWorkspaceChangedFilesTests()
    {
        Assert.True(MSBuildRegistration.TryRegister(_solution.SolutionFolder, out string? failure), failure);
    }

    private string ShelfPath => _solution.PathOf("Models/Shelf.cs");

    private string LampPath => _solution.PathOf("Models/Lamp.cs");

    public void Dispose()
    {
        _workspace.Dispose();
        _solution.Dispose();
    }

    /// <summary>Covers DIAG-015: the new text counts in every project and for every target framework that has the file, written in place or replaced.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task ChangeSourceFiles_WhenAFileHasAnotherText_ShouldGoByItInEveryProject(bool isReplaced)
    {
        // Arrange
        await OpenSolutionAndReadShelfAsync();
        if (isReplaced)
        {
            string otherPath = _solution.PathOf("other.tmp");
            await WriteAsync(otherPath, CrateText);
            File.Move(otherPath, ShelfPath, overwrite: true);
        }
        else
        {
            await WriteAsync(ShelfPath, CrateText);
        }

        // Act
        _workspace.ChangeSourceFiles([ShelfPath]);

        // Assert
        Assert.Equal([UnknownName], await IdsOfAsync("App/Use.cs", UseOfShelf));
        Assert.Equal([UnknownName], await IdsOfAsync("Second/Use.cs", UseOfShelf));
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfCrate));
        Assert.Empty(await IdsOfAsync("Second/Use.cs", UseOfCrate));
        await AssertToldAsync(1);
    }

    /// <summary>Covers DIAG-015: what a deleted file declared is gone, and is known again once the file is back, as after going to another branch and back.</summary>
    [Fact]
    public async Task ChangeSourceFiles_WhenAFileIsDeletedAndMadeAgain_ShouldForgetItAndKnowItAgain()
    {
        // Arrange
        await OpenSolutionAndReadShelfAsync();
        File.Delete(ShelfPath);

        // Act
        _workspace.ChangeSourceFiles([ShelfPath]);
        IReadOnlyList<string> inAppWhileGone = await IdsOfAsync("App/Use.cs", UseOfShelf);
        IReadOnlyList<string> inSecondWhileGone = await IdsOfAsync("Second/Use.cs", UseOfShelf);
        await AssertToldAsync(1);
        await WriteAsync(ShelfPath, ShelfText);
        _workspace.ChangeSourceFiles([ShelfPath]);

        // Assert
        Assert.Equal([UnknownName], inAppWhileGone);
        // `Second` has nothing else of `Models`, so there the namespace of the using directive is unknown too.
        Assert.Equal([UnknownName, UnknownName], inSecondWhileGone);
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfShelf));
        Assert.Empty(await IdsOfAsync("Second/Use.cs", UseOfShelf));
        await AssertToldAsync(2);
    }

    /// <summary>Covers DIAG-015: of a renamed file the old name is gone, and the new one, which no project has yet, counts once it was added (FILEOP-192).</summary>
    [Fact]
    public async Task ChangeSourceFiles_WhenAFileIsRenamed_ShouldForgetTheOldNameUntilTheNewOneIsAdded()
    {
        // Arrange
        await OpenSolutionAndReadShelfAsync();
        string newPath = _solution.PathOf("Models/Rack.cs");
        File.Move(ShelfPath, newPath);

        // Act
        _workspace.ChangeSourceFiles([ShelfPath, newPath]);
        IReadOnlyList<string> beforeItIsAdded = await IdsOfAsync("App/Use.cs", UseOfShelf);
        await AssertToldAsync(1);
        _workspace.AddSourceFiles(_solution.PathOf("Models/Models.csproj"), [newPath]);

        // Assert
        Assert.Equal([UnknownName], beforeItIsAdded);
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfShelf));
    }

    /// <summary>Covers DIAG-015 and DIAG-008: an open document keeps the editor's text, and counts with its new file once it is closed.</summary>
    [Fact]
    public async Task ChangeSourceFiles_WhenTheDocumentIsOpen_ShouldKeepTheTextOfTheEditor()
    {
        // Arrange
        await OpenSolutionAndReadShelfAsync();
        _workspace.OpenDocument(ShelfPath, 1, ShelfText);
        await WriteAsync(ShelfPath, CrateText);

        // Act
        _workspace.ChangeSourceFiles([ShelfPath]);

        // Assert
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfShelf));
        Assert.Empty(await IdsOfAsync("Second/Use.cs", UseOfShelf));
        await AssertToldAsync(0);
        _workspace.CloseDocument(ShelfPath);
        Assert.Equal([UnknownName], await IdsOfAsync("App/Use.cs", UseOfShelf));
        await AssertToldAsync(1);
    }

    /// <summary>Covers DIAG-015: a file that nobody else may read keeps the text that was read last, and counts again when it can be read and is told again.</summary>
    [Fact]
    public async Task ChangeSourceFiles_WhenTheFileCannotBeRead_ShouldKeepTheLastText()
    {
        // Arrange
        await OpenSolutionAndReadShelfAsync();
        await WriteAsync(ShelfPath, CrateText);
        IReadOnlyList<string> whileHeld;
        await using (FileStream holder = new(ShelfPath, FileMode.Open, FileAccess.ReadWrite, FileShare.None))
        {
            // Act
            _workspace.ChangeSourceFiles([ShelfPath]);
            whileHeld = await IdsOfAsync("App/Use.cs", UseOfShelf);
            await AssertToldAsync(0);
        }
        _workspace.ChangeSourceFiles([ShelfPath]);

        // Assert
        Assert.Empty(whileHeld);
        Assert.Equal([UnknownName], await IdsOfAsync("App/Use.cs", UseOfShelf));
        await AssertToldAsync(1);
    }

    /// <summary>Covers DIAG-015: a file that was written with the same text changes nothing, so no document is asked for again.</summary>
    [Fact]
    public async Task ChangeSourceFiles_WhenTheTextIsTheSame_ShouldTellNothing()
    {
        // Arrange
        await OpenSolutionAndReadShelfAsync();
        await WriteAsync(ShelfPath, ShelfText);

        // Act
        _workspace.ChangeSourceFiles([ShelfPath]);

        // Assert
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfShelf));
        await AssertToldAsync(0);
    }

    /// <summary>Covers DIAG-015 and DIAG-044: however many files a message names, and however often, it is said once that something else is known.</summary>
    [Fact]
    public async Task ChangeSourceFiles_WhenSeveralFilesChangeAndOneIsNamedTwice_ShouldTellOnce()
    {
        // Arrange
        await OpenSolutionAndReadShelfAsync();
        await WriteAsync(ShelfPath, CrateText);
        await WriteAsync(LampPath, ShelfText);

        // Act
        _workspace.ChangeSourceFiles([ShelfPath, LampPath, ShelfPath]);

        // Assert
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfShelf));
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfCrate));
        await AssertToldAsync(1);
    }

    /// <summary>Covers DIAG-015, DIAG-017 and DIAG-044: paths that are none, files of no project, and project files are ignored, and the file among them counts.</summary>
    [Fact]
    public async Task ChangeSourceFiles_WhenPathsAreNotThoseOfSourceFiles_ShouldIgnoreThem()
    {
        // Arrange
        await OpenSolutionAndReadShelfAsync();
        string[] ignored =
        [
            "", " ", "Shelf.cs", "Models/Shelf.cs", "..", "C:", "\0", $"{ShelfPath}\0", "http://localhost/Shelf.cs", "\uD834",
            Path.Combine(_solution.SolutionFolder, new string('a', 40_000)),
            _solution.SolutionFolder,
            SampleCode.LoosePath,
            _solution.PathOf("Models/Unknown.cs"),
            _solution.SolutionPath,
            _solution.PathOf("Models/Models.csproj"),
            _solution.PathOf(".editorconfig"),
            _solution.PathOf("Directory.Build.props"),
        ];
        await WriteAsync(_solution.PathOf("Models/Unknown.cs"), CrateText);

        // Act
        _workspace.ChangeSourceFiles(ignored);
        await AssertToldAsync(0);
        IReadOnlyList<string> idsOfCrate = await IdsOfAsync("App/Use.cs", UseOfCrate);
        await WriteAsync(ShelfPath, "");
        _workspace.ChangeSourceFiles([.. ignored, ShelfPath, .. ignored]);

        // Assert
        Assert.Equal([UnknownName], idsOfCrate);
        Assert.Equal([UnknownName], await IdsOfAsync("App/Use.cs", UseOfShelf));
        await AssertToldAsync(1);
    }

    /// <summary>Covers DIAG-044: no paths, and no solution, are nothing to do.</summary>
    [Fact]
    public async Task ChangeSourceFiles_WhenThereIsNothingToRead_ShouldDoNothing()
    {
        // Act
        _workspace.ChangeSourceFiles([ShelfPath]);
        await OpenSolutionAndReadShelfAsync();
        _workspace.ChangeSourceFiles([]);

        // Assert
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfShelf));
        await AssertToldAsync(0);
    }

    /// <summary>Covers DIAG-015: a file that was changed while the solution was loaded counts with its new text then.</summary>
    [Fact]
    public async Task ChangeSourceFiles_WhenTheSolutionIsStillLoading_ShouldGoByTheNewTextOnceItIsLoaded()
    {
        // Arrange
        Task<EvaluationCompletion> load = _workspace.OpenSolutionAsync(_solution.SolutionPath, TestContext.Current.CancellationToken);
        await WriteAsync(ShelfPath, CrateText);

        // Act
        _workspace.ChangeSourceFiles([ShelfPath]);

        // Assert
        Assert.IsType<EvaluationCompletion.Completed>(await load);
        Assert.Equal([UnknownName], await IdsOfAsync("App/Use.cs", UseOfShelf));
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfCrate));
    }

    /// <summary>
    /// Covers DIAG-015 and DIAG-044: requests that run while files change are answered from the old or the new text and do not
    /// fail, also when thousands of messages come, and afterwards the last text counts.
    /// </summary>
    [Fact]
    public async Task ChangeSourceFiles_WhenRequestsRunMeanwhile_ShouldAnswerEachOfThem()
    {
        // Arrange
        await OpenSolutionAndReadShelfAsync();
        string usePath = _solution.UseDocumentPath;
        _workspace.OpenDocument(usePath, 1, UseOfShelf);
        List<Task<DiagnosticsOutcome>> requests = [];

        // Act
        for (int round = 0; round < 20; round++)
        {
            await WriteAsync(ShelfPath, round % 2 == 0 ? CrateText : ShelfText);
            requests.Add(_workspace.FindDiagnosticsAsync(usePath, 1, TestContext.Current.CancellationToken));
            for (int message = 0; message < 200; message++)
            {
                _workspace.ChangeSourceFiles([ShelfPath, LampPath]);
            }
        }
        await WriteAsync(ShelfPath, CrateText);
        _workspace.ChangeSourceFiles([ShelfPath]);

        // Assert
        foreach (DiagnosticsOutcome outcome in await Task.WhenAll(requests))
        {
            IReadOnlyList<string> ids = ErrorIdsOf(outcome);
            Assert.True(ids.Count == 0 || ids.SequenceEqual([UnknownName]), string.Join(", ", ids));
        }
        Assert.Equal([UnknownName], await IdsOfAsync("App/Use.cs", UseOfShelf));
    }

    /// <summary>Loads the solution, and has it read the file that declares <c>Shelf</c>, so that a later text is another one than it knows.</summary>
    private async Task OpenSolutionAndReadShelfAsync()
    {
        Assert.IsType<EvaluationCompletion.Completed>(await _workspace.OpenSolutionAsync(_solution.SolutionPath, TestContext.Current.CancellationToken));
        Assert.Empty(await IdsOfAsync("App/Use.cs", UseOfShelf));
        Assert.Empty(await IdsOfAsync("Second/Use.cs", UseOfShelf));
        _workspace.KnowledgeChanged += () => Interlocked.Increment(ref _knowledgeChangedCount);
    }

    private static Task WriteAsync(string path, string text) => File.WriteAllTextAsync(path, text, TestContext.Current.CancellationToken);

    // Checks how often the workspace said that it knows something else, once it has looked at all the files that it was told of.
    private async Task AssertToldAsync(int count)
    {
        await _workspace.WaitForComparisonsAsync();
        Assert.Equal(count, Volatile.Read(ref _knowledgeChangedCount));
    }

    // Opens `text` as the document at `relativePath` and returns the ids of its errors.
    private async Task<IReadOnlyList<string>> IdsOfAsync(string relativePath, string text)
    {
        string path = _solution.PathOf(relativePath);
        _workspace.OpenDocument(path, 1, text);
        return ErrorIdsOf(await _workspace.FindDiagnosticsAsync(path, 1, TestContext.Current.CancellationToken));
    }

    // Returns the ids of the errors of `outcome`. The warning that nothing sets a field is left out.
    private static IReadOnlyList<string> ErrorIdsOf(DiagnosticsOutcome outcome)
    {
        DiagnosticsOutcome.Completed completed = Assert.IsType<DiagnosticsOutcome.Completed>(outcome);
        Assert.False(completed.IsSyntaxOnly);
        return [.. completed.Diagnostics.Where(each => each.Severity == CodeDiagnosticSeverity.Error).Select(each => each.Id)];
    }
}
