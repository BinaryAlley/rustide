using Microsoft.CodeAnalysis;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Tells the types and members that the source files of a solution declare, in batches while it reads them, at the pace the frontend sets
/// (GOTOALL-022). It goes by the syntax alone: no project is compiled.
/// </summary>
/// <param name="requestId">The request the batches belong to.</param>
/// <param name="send">Sends a batch. Called for one at a time.</param>
internal sealed class SolutionDeclarations(ulong requestId, Action<DeclarationsFoundNotification> send)
{
    // How many files are read before what they declare is told.
    private const int MaximumBatchFileCount = 200;

    private const uint MaximumPendingBatchCount = 4;

    // The paths of a solution are compared as the file system of the machine does.
    private static readonly StringComparer PathComparer = OperatingSystem.IsLinux() ? StringComparer.Ordinal : StringComparer.OrdinalIgnoreCase;

    /// <summary>How fast the batches are taken.</summary>
    public BatchPace Pace { get; } = new(MaximumPendingBatchCount);

    /// <summary>
    /// Tells what the files of <paramref name="solution"/> declare. With <paramref name="known"/> only the files that differ from it are told, also
    /// with nothing in them when they declare nothing any more; otherwise a file that declares nothing is left out. To be called once.
    /// </summary>
    /// <param name="solution">The solution.</param>
    /// <param name="known">An earlier state of the same solution that was told whole, or <see langword="null"/>.</param>
    /// <param name="cancellationToken">Stops it.</param>
    /// <returns>Whether every file was told, which it always returns.</returns>
    public async Task<bool> TellAsync(Solution solution, Solution? known, CancellationToken cancellationToken)
    {
        bool tellsEmptyFiles = known is not null;
        string[] paths = [.. (known is null ? SourcePathsOf(solution) : ChangedPaths(known, solution)).Distinct(PathComparer).Order(PathComparer)];
        // Something else that somebody waits for needs processor cores as well.
        ParallelOptions options = new() { CancellationToken = cancellationToken, MaxDegreeOfParallelism = Math.Max(1, Environment.ProcessorCount / 2) };
        foreach (string[] chunk in paths.Chunk(MaximumBatchFileCount))
        {
            await Pace.WaitUntilTakenAsync(cancellationToken).ConfigureAwait(false);
            DeclaringFile[] files = new DeclaringFile[chunk.Length];
            await Parallel.ForAsync(0, chunk.Length, options, async (index, stopToken) =>
            {
                files[index] = new DeclaringFile(chunk[index], await DeclarationsOfAsync(solution, chunk[index], stopToken).ConfigureAwait(false));
            }).ConfigureAwait(false);
            DeclaringFile[] told = tellsEmptyFiles ? files : [.. files.Where(file => file.Declarations.Count > 0)];
            if (told.Length == 0)
            {
                continue;
            }
            cancellationToken.ThrowIfCancellationRequested();
            Pace.Add();
            send(new DeclarationsFoundNotification(requestId, told));
        }
        return true;
    }

    private static IEnumerable<string> SourcePathsOf(Solution solution) => solution.Projects.SelectMany(PathsOf);

    private static IEnumerable<string> PathsOf(Project project)
    {
        string? projectFolder = Path.GetDirectoryName(project.FilePath);
        return project.Documents.Select(document => PathOf(document, projectFolder)).OfType<string>();
    }

    private static IEnumerable<string> ChangedPaths(Solution known, Solution solution)
    {
        SolutionChanges changes = solution.GetChanges(known);
        foreach (Project project in changes.GetAddedProjects().Concat(changes.GetRemovedProjects()))
        {
            foreach (string path in PathsOf(project))
            {
                yield return path;
            }
        }
        foreach (ProjectChanges project in changes.GetProjectChanges())
        {
            string? projectFolder = Path.GetDirectoryName(project.NewProject.FilePath);
            IEnumerable<Document?> documents = project.GetChangedDocuments(onlyGetDocumentsWithTextChanges: true).Concat(project.GetAddedDocuments()).Select(project.NewProject.GetDocument)
                .Concat(project.GetRemovedDocuments().Select(project.OldProject.GetDocument));
            foreach (Document? document in documents)
            {
                if (document is not null && PathOf(document, projectFolder) is { } path)
                {
                    yield return path;
                }
            }
        }
    }

    /// <summary>Returns the path of <paramref name="document"/>, or <see langword="null"/> for one that nobody wrote: without a file, or below <c>obj</c>.</summary>
    private static string? PathOf(Document document, string? projectFolder)
    {
        if (document.FilePath is not { } path || !Path.IsPathFullyQualified(path))
        {
            return null;
        }
        return projectFolder is not null && path.StartsWith(Path.Join(projectFolder, "obj") + Path.DirectorySeparatorChar, PathComparison) ? null : path;
    }

    private static StringComparison PathComparison => OperatingSystem.IsLinux() ? StringComparison.Ordinal : StringComparison.OrdinalIgnoreCase;

    /// <summary>
    /// Returns what the file at <paramref name="path"/> declares. A file of several projects or target frameworks is read once, unless it says itself
    /// that its code depends on them.
    /// </summary>
    private static async Task<IReadOnlyList<Declaration>> DeclarationsOfAsync(Solution solution, string path, CancellationToken cancellationToken)
    {
        IReadOnlyList<Declaration> declarations = [];
        foreach (DocumentId documentId in solution.GetDocumentIdsWithFilePath(path))
        {
            if (solution.GetDocument(documentId) is not { } document
                || await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false) is not { } root)
            {
                continue;
            }
            IReadOnlyList<Declaration> found = DeclaredNames.Of(root, cancellationToken);
            declarations = declarations.Count == 0 ? found : [.. declarations.Union(found).OrderBy(declaration => (declaration.Line, declaration.Column))];
            if (!root.ContainsDirectives)
            {
                break;
            }
        }
        return declarations;
    }
}
