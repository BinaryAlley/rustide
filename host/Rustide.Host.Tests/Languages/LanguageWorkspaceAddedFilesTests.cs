using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// End-to-end tests of <see cref="LanguageWorkspace.AddSourceFiles"/>: files that are new in a project are known to the
/// language services before the project is read again (FILEOP-192).
/// </summary>
public sealed class LanguageWorkspaceAddedFilesTests : IDisposable
{
    private const string LampText = "namespace Models;\n\npublic class Lamp;\n";
    private const string UseText = "using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public Lamp Lit { get; } = new Lamp();\n}\n";

    private readonly SampleSolution _solution = new();
    private readonly LanguageWorkspace _workspace = new();

    public LanguageWorkspaceAddedFilesTests()
    {
        Assert.True(MSBuildRegistration.TryRegister(_solution.SolutionFolder, out string? failure), failure);
    }

    private string LampPath => _solution.PathOf("Models/Lamp.cs");

    private string ModelsProjectPath => _solution.PathOf("Models/Models.csproj");

    public void Dispose()
    {
        _workspace.Dispose();
        _solution.Dispose();
    }

    /// <summary>Covers FILEOP-192: a new class can be used at once, from its file on disk.</summary>
    [Fact]
    public async Task AddSourceFiles_WhenTheFileIsNew_ShouldMakeItsTypesKnownToOtherProjects()
    {
        // Arrange
        await OpenSolutionAsync();
        await File.WriteAllTextAsync(LampPath, LampText, TestContext.Current.CancellationToken);
        _workspace.OpenDocument(_solution.UseDocumentPath, 1, UseText);
        Assert.Null(await ClassificationOfLampAsync());

        // Act
        _workspace.AddSourceFiles(ModelsProjectPath, [LampPath]);

        // Assert
        Assert.Equal("type.class", await ClassificationOfLampAsync());
    }

    /// <summary>Covers FILEOP-192: the frontend's text counts, also before it is saved, whether the document was opened before or after.</summary>
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task AddSourceFiles_WhenTheDocumentIsOpen_ShouldUseTheFrontendsText(bool isOpenedBefore)
    {
        // Arrange
        await OpenSolutionAsync();
        await File.WriteAllTextAsync(LampPath, "", TestContext.Current.CancellationToken);
        _workspace.OpenDocument(_solution.UseDocumentPath, 1, UseText);
        if (isOpenedBefore)
        {
            _workspace.OpenDocument(LampPath, 1, LampText);
        }

        // Act
        _workspace.AddSourceFiles(ModelsProjectPath, [LampPath]);

        // Assert
        if (!isOpenedBefore)
        {
            _workspace.OpenDocument(LampPath, 1, LampText);
        }
        Assert.Equal("type.class", await ClassificationOfLampAsync());
    }

    /// <summary>Two declarations of one class would make its uses ambiguous, so this fails when a file is added twice.</summary>
    [Fact]
    public async Task AddSourceFiles_WhenTheProjectHasTheFileAlready_ShouldNotAddItAgain()
    {
        // Arrange
        await OpenSolutionAsync();
        string shelfPath = _solution.PathOf("Models/Shelf.cs");
        _workspace.OpenDocument(_solution.UseDocumentPath, 1, SampleSolution.UseDocumentText);

        // Act
        _workspace.AddSourceFiles(ModelsProjectPath, [shelfPath]);
        _workspace.AddSourceFiles(ModelsProjectPath, [shelfPath, shelfPath]);

        // Assert
        Assert.Equal("type.class", await ClassificationAsync(SampleSolution.UseDocumentText, "public Shelf Stored", "Shelf"));
    }

    /// <summary>The frontend shows the tree before the language services have loaded the solution, so a file can be added meanwhile.</summary>
    [Fact]
    public async Task AddSourceFiles_WhenTheSolutionIsStillLoading_ShouldKnowTheFileOnceItIsLoaded()
    {
        // Arrange
        Task<EvaluationCompletion> load = _workspace.OpenSolutionAsync(_solution.SolutionPath, TestContext.Current.CancellationToken);
        await File.WriteAllTextAsync(LampPath, LampText, TestContext.Current.CancellationToken);

        // Act
        _workspace.AddSourceFiles(ModelsProjectPath, [LampPath]);

        // Assert
        Assert.IsType<EvaluationCompletion.Completed>(await load);
        _workspace.OpenDocument(_solution.UseDocumentPath, 1, UseText);
        Assert.Equal("type.class", await ClassificationOfLampAsync());
    }

    [Fact]
    public async Task AddSourceFiles_WhenTheProjectOrTheFileDoesNotExist_ShouldChangeNothing()
    {
        // Arrange
        await OpenSolutionAsync();
        _workspace.OpenDocument(_solution.UseDocumentPath, 1, SampleSolution.UseDocumentText);

        // Act
        _workspace.AddSourceFiles(_solution.PathOf("Missing/Missing.csproj"), [LampPath]);
        _workspace.AddSourceFiles(ModelsProjectPath, [_solution.PathOf("Models/Missing.cs")]);

        // Assert
        Assert.Equal("type.class", await ClassificationAsync(SampleSolution.UseDocumentText, "public Shelf Stored", "Shelf"));
    }

    private async Task OpenSolutionAsync() =>
        Assert.IsType<EvaluationCompletion.Completed>(await _workspace.OpenSolutionAsync(_solution.SolutionPath, TestContext.Current.CancellationToken));

    private Task<string?> ClassificationOfLampAsync() => ClassificationAsync(UseText, "public Lamp Lit", "Lamp");

    private async Task<string?> ClassificationAsync(string text, string context, string piece)
    {
        ClassifyOutcome outcome = await _workspace.ClassifyAsync(_solution.UseDocumentPath, 1, 0, (uint)text.Length, true, true, TestContext.Current.CancellationToken);
        return ClassifiedText.ClassificationOf(ClassifiedText.RangesOf(outcome), text, context, piece);
    }
}
