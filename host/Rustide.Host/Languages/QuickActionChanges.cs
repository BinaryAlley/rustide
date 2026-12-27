using System.Security.Cryptography;
using System.Text;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CodeActions;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Works out what a quick action changes (QUICKACT-025, QUICKACT-027): the difference between a solution and what the action makes of it.
/// Nothing is applied and no file is written. Uses Roslyn's public APIs only.
/// </summary>
internal static class QuickActionChanges
{
    /// <summary>The largest number of files that change.</summary>
    internal const int MaximumFileCount = 10_000;

    /// <summary>The largest number of edits in all files together.</summary>
    internal const int MaximumEditCount = 100_000;

    /// <summary>The largest number of warnings.</summary>
    internal const int MaximumWarningCount = 20;

    /// <summary>The open documents where only the kind of the outcome counts.</summary>
    public static readonly IReadOnlyDictionary<DocumentId, OpenDocument> NothingIsOpen = new Dictionary<DocumentId, OpenDocument>();

    /// <summary>Works out what <paramref name="action"/> makes of <paramref name="solution"/>.</summary>
    /// <param name="action">The action, which has no children.</param>
    /// <param name="solution">The solution that the action was offered for.</param>
    /// <param name="open">The open documents of the solution.</param>
    /// <param name="log">Takes a line for warnings that are left out.</param>
    /// <param name="cancellationToken">Cancels the work.</param>
    /// <returns>The edits of each file, or why there are none.</returns>
    public static async Task<QuickActionChangesOutcome> WorkOutAsync(
        CodeAction action,
        Solution solution,
        IReadOnlyDictionary<DocumentId, OpenDocument> open,
        Action<string> log,
        CancellationToken cancellationToken)
    {
        Solution? changedSolution = null;
        foreach (CodeActionOperation operation in await action.GetOperationsAsync(solution, new Progress<CodeAnalysisProgress>(), cancellationToken).ConfigureAwait(false))
        {
            switch (operation)
            {
                case ApplyChangesOperation apply when changedSolution is null:
                    changedSolution = apply.ChangedSolution;
                    break;
                case OpenDocumentOperation:
                    break;
                default:
                    return new QuickActionChangesOutcome.NotPossible(QuickActionObstacle.Other);
            }
        }
        if (changedSolution is null)
        {
            return new QuickActionChangesOutcome.Nothing();
        }
        SolutionChanges changes = changedSolution.GetChanges(solution);
        if (ObstacleIn(changes) is { } obstacle)
        {
            return new QuickActionChangesOutcome.NotPossible(obstacle);
        }
        return await EditsOfAsync(changes, open, log, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>Returns what <paramref name="changes"/> hold besides changed texts of C# files, or <see langword="null"/> when there is nothing else.</summary>
    private static string? ObstacleIn(SolutionChanges changes)
    {
        ProjectChanges[] projects = [.. changes.GetProjectChanges()];
        if (projects.Any(MovesFiles))
        {
            return QuickActionObstacle.Files;
        }
        bool changesProjects = changes.GetAddedProjects().Any()
            || changes.GetRemovedProjects().Any()
            || changes.GetAddedAnalyzerReferences().Any()
            || changes.GetRemovedAnalyzerReferences().Any()
            || projects.Any(ChangesProject);
        return changesProjects ? QuickActionObstacle.Project : null;
    }

    private static bool MovesFiles(ProjectChanges changes) =>
        changes.GetAddedDocuments().Any()
        || changes.GetRemovedDocuments().Any()
        || changes.GetChangedDocuments().Any(id => changes.OldProject.GetDocument(id) is { } before
            && changes.NewProject.GetDocument(id) is { } after
            && (before.Name != after.Name || before.FilePath != after.FilePath || !before.Folders.SequenceEqual(after.Folders)));

    private static bool ChangesProject(ProjectChanges changes)
    {
        Project before = changes.OldProject;
        Project after = changes.NewProject;
        return changes.GetAddedProjectReferences().Any()
            || changes.GetRemovedProjectReferences().Any()
            || changes.GetAddedMetadataReferences().Any()
            || changes.GetRemovedMetadataReferences().Any()
            || changes.GetAddedAnalyzerReferences().Any()
            || changes.GetRemovedAnalyzerReferences().Any()
            || changes.GetAddedAdditionalDocuments().Any()
            || changes.GetRemovedAdditionalDocuments().Any()
            || changes.GetChangedAdditionalDocuments().Any()
            || changes.GetAddedAnalyzerConfigDocuments().Any()
            || changes.GetRemovedAnalyzerConfigDocuments().Any()
            || changes.GetChangedAnalyzerConfigDocuments().Any()
            || !Equals(before.CompilationOptions, after.CompilationOptions)
            || !Equals(before.ParseOptions, after.ParseOptions)
            || before.Name != after.Name
            || before.AssemblyName != after.AssemblyName
            || before.DefaultNamespace != after.DefaultNamespace
            || (before.Language != LanguageNames.CSharp && changes.GetChangedDocuments().Any());
    }

    private static async Task<QuickActionChangesOutcome> EditsOfAsync(
        SolutionChanges changes,
        IReadOnlyDictionary<DocumentId, OpenDocument> open,
        Action<string> log,
        CancellationToken cancellationToken)
    {
        // A file in several projects is told once (RENAME-031).
        Dictionary<string, FileEdits> files = new(ProjectPath.Comparer);
        HashSet<string> warnings = new(StringComparer.Ordinal);
        int editCount = 0;
        foreach (ProjectChanges project in changes.GetProjectChanges())
        {
            foreach (DocumentId id in project.GetChangedDocuments())
            {
                cancellationToken.ThrowIfCancellationRequested();
                if (project.OldProject.GetDocument(id) is not { } before || project.NewProject.GetDocument(id) is not { } after)
                {
                    continue;
                }
                SourceText text = await before.GetTextAsync(cancellationToken).ConfigureAwait(false);
                IReadOnlyList<DocumentChange> edits = LineEndingEdits.Of(text, await after.GetTextChangesAsync(before, cancellationToken).ConfigureAwait(false));
                if (edits.Count == 0)
                {
                    continue;
                }
                OpenDocument? opened = open.GetValueOrDefault(id);
                if ((opened?.Path ?? before.FilePath) is not { } path)
                {
                    // It has no file, so nobody could apply the edits.
                    return new QuickActionChangesOutcome.NotPossible(QuickActionObstacle.Other);
                }
                if (files.TryGetValue(path, out FileEdits? known))
                {
                    if (!known.Edits.SequenceEqual(edits))
                    {
                        return new QuickActionChangesOutcome.Failed("This file means different things in two projects.");
                    }
                    continue;
                }
                editCount += edits.Count;
                if (files.Count == MaximumFileCount || editCount > MaximumEditCount)
                {
                    return new QuickActionChangesOutcome.NotPossible(QuickActionObstacle.TooMany);
                }
                files.Add(path, new FileEdits(path, opened?.Version, opened is null ? HashOf(text) : null, edits));
                warnings.UnionWith(await WarningsInAsync(after, cancellationToken).ConfigureAwait(false));
            }
        }
        if (files.Count == 0)
        {
            return new QuickActionChangesOutcome.Nothing();
        }
        if (warnings.Count > MaximumWarningCount)
        {
            log($"Left out {warnings.Count - MaximumWarningCount} of the {warnings.Count} warnings about a quick action.");
        }
        // The box for a new name comes with a later stage (QUICKACT-021).
        return new QuickActionChangesOutcome.Changes([.. files.Values], [.. warnings.Take(MaximumWarningCount)], NewName: null);
    }

    private static async Task<IEnumerable<string>> WarningsInAsync(Document document, CancellationToken cancellationToken)
    {
        SyntaxNode? root = await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false);
        return root is null
            ? []
            : root.GetAnnotatedNodesAndTokens(WarningAnnotation.Kind)
                .SelectMany(place => place.GetAnnotations(WarningAnnotation.Kind))
                .Select(WarningAnnotation.GetDescription)
                .OfType<string>();
    }

    /// <summary>Returns the SHA-256 of <paramref name="text"/> as RENAME-030 asks for it.</summary>
    private static string HashOf(SourceText text) => Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes(text.ToString())));
}

/// <summary>A document that the frontend has open.</summary>
/// <param name="Path">Its path, as the frontend writes it.</param>
/// <param name="Version">The version of its text.</param>
internal sealed record OpenDocument(string Path, ulong Version);
