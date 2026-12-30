using System.Text;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>A C# file in a project in memory, whose using directives are put in order (USINGS-010 to USINGS-042).</summary>
/// <param name="text">The text of the file.</param>
internal sealed class UsingsFile(string text)
{
    /// <summary>The file's path. The folder does not have to exist.</summary>
    public string FilePath { get; init; } = Path.Combine(Path.GetTempPath(), "rustide-no-such-folder", "Use.cs");

    /// <summary>The text of a second file of the project, or <see langword="null"/>.</summary>
    public string? OtherText { get; init; }

    /// <summary>The symbols of each project that has the file.</summary>
    public IReadOnlyList<string[]> SymbolsOfProjects { get; init; } = [[]];

    /// <summary>Whether the projects have the library with the basic types.</summary>
    public bool HasReferences { get; init; } = true;

    /// <summary>Whether the file counts as one in no project.</summary>
    public bool IsLoose { get; init; }

    /// <summary>What the project does with warnings.</summary>
    public ReportDiagnostic Warnings { get; init; } = ReportDiagnostic.Default;

    /// <summary>Asks for the edits.</summary>
    public Task<OrganizeUsingsOutcome> AskAsync(
        string action,
        bool systemFirst = true,
        bool separateGroups = false,
        QuickActionProviders? providers = null,
        CancellationToken cancellationToken = default) => UsingsOrganizer.OrganizeAsync(
            Document(),
            IsLoose,
            new OrganizeUsingsRequest(1, FilePath, 1, action, systemFirst, separateGroups),
            providers ?? RoslynServices.QuickActions,
            cancellationToken);

    /// <summary>Asks for the edits and makes them. Fails when they are out of order or overlap.</summary>
    /// <returns>The text afterwards, how many directives were removed, and what was left undone.</returns>
    public async Task<(string Text, uint RemovedCount, IReadOnlyList<string> LeftUndone)> OrganizeAsync(string action, bool systemFirst = true, bool separateGroups = false)
    {
        OrganizeUsingsOutcome.Organized organized = Assert.IsType<OrganizeUsingsOutcome.Organized>(await AskAsync(action, systemFirst, separateGroups).ConfigureAwait(false));
        StringBuilder edited = new();
        int copiedUntil = 0;
        foreach (DocumentChange edit in organized.Edits)
        {
            Assert.True(copiedUntil <= edit.Start && edit.Start <= edit.End && edit.End <= text.Length, $"{edit} is out of order or outside the text");
            edited.Append(text, copiedUntil, (int)edit.Start - copiedUntil).Append(edit.Text);
            copiedUntil = (int)edit.End;
        }
        return (edited.Append(text, copiedUntil, text.Length - copiedUntil).ToString(), organized.RemovedCount, organized.LeftUndone);
    }

    private Document Document()
    {
        IEnumerable<MetadataReference> references = HasReferences
            ? ((string)AppContext.GetData("TRUSTED_PLATFORM_ASSEMBLIES")!).Split(Path.PathSeparator)
                .Where(path => Path.GetFileName(path).StartsWith("System.", StringComparison.Ordinal))
                .Select(path => MetadataReference.CreateFromFile(path))
            : [];
        using AdhocWorkspace workspace = new(RoslynServices.ForWorkspaces);
        Solution solution = workspace.CurrentSolution;
        List<DocumentId> ids = [];
        foreach (string[] symbols in SymbolsOfProjects)
        {
            ProjectId project = ProjectId.CreateNewId();
            DocumentId id = DocumentId.CreateNewId(project);
            ids.Add(id);
            solution = solution
                .AddProject(project, $"App{ids.Count}", "App", LanguageNames.CSharp)
                .WithProjectCompilationOptions(project, new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary, generalDiagnosticOption: Warnings))
                .WithProjectParseOptions(project, new CSharpParseOptions(preprocessorSymbols: symbols))
                .AddMetadataReferences(project, references)
                .AddDocument(id, "Use.cs", SourceText.From(text), filePath: FilePath);
            if (OtherText is not null)
            {
                solution = solution.AddDocument(DocumentId.CreateNewId(project), "Other.cs", SourceText.From(OtherText), filePath: Path.ChangeExtension(FilePath, ".other.cs"));
            }
        }
        return solution.GetDocument(ids[0])!;
    }
}
