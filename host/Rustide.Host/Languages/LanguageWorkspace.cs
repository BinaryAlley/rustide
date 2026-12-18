using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Classification;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.MSBuild;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// The language services' view of the code: the open solution's projects, loaded with Roslyn's MSBuild workspace, and
/// the documents the frontend has open, whose text the frontend owns. A document that belongs to none of the solution's
/// projects, or any document while no solution is open, is a loose file: it is compiled on its own, without references,
/// so names from libraries do not resolve in it. Safe to use from several threads at once.
/// </summary>
internal sealed class LanguageWorkspace : IDisposable
{
    private readonly Lock _lock = new();
    private readonly AdhocWorkspace _looseWorkspace = new();
    private readonly Dictionary<string, MirroredDocument> _documents = new(StringComparer.Ordinal);
    private MSBuildWorkspace? _solutionWorkspace;
    private Solution? _solution;
    private Solution _looseSolution;

    /// <summary>Creates a workspace with no solution and no open document.</summary>
    public LanguageWorkspace()
    {
        _looseSolution = _looseWorkspace.CurrentSolution;
    }

    /// <summary>
    /// Loads the solution at <paramref name="solutionPath"/>, replacing the one loaded before. Open documents keep the
    /// text the frontend gave them, in whichever project they now belong to.
    /// </summary>
    /// <param name="solutionPath">The absolute path of the solution file.</param>
    /// <param name="cancellationToken">Cancels the load.</param>
    /// <returns>How the load ended.</returns>
    public async Task<EvaluationCompletion> OpenSolutionAsync(string solutionPath, CancellationToken cancellationToken)
    {
        if (cancellationToken.IsCancellationRequested)
        {
            return new EvaluationCompletion.Cancelled();
        }
        string solutionFolder = Path.GetDirectoryName(solutionPath) ?? solutionPath;
        if (!MSBuildRegistration.TryRegister(solutionFolder, out string? failure))
        {
            return new EvaluationCompletion.Failed(failure);
        }
        MSBuildWorkspace workspace = MSBuildWorkspace.Create();
        try
        {
            Solution solution = await workspace.OpenSolutionAsync(solutionPath, cancellationToken: cancellationToken).ConfigureAwait(false);
            lock (_lock)
            {
                CloseSolutionLocked();
                _solutionWorkspace = workspace;
                _solution = solution;
                foreach ((string path, MirroredDocument document) in _documents.ToArray())
                {
                    _documents[path] = Place(path, document.Version, document.Text, document);
                }
            }
            return new EvaluationCompletion.Completed();
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            workspace.Dispose();
            return new EvaluationCompletion.Cancelled();
        }
        catch (Exception exception) when (exception is IOException or InvalidOperationException or ArgumentException or InvalidDataException or UnauthorizedAccessException)
        {
            workspace.Dispose();
            return new EvaluationCompletion.Failed(exception.Message);
        }
    }

    /// <summary>Unloads the open solution, if any: every open document becomes a loose file.</summary>
    public void CloseSolution()
    {
        lock (_lock)
        {
            CloseSolutionLocked();
            foreach ((string path, MirroredDocument document) in _documents.ToArray())
            {
                _documents[path] = Place(path, document.Version, document.Text, document);
            }
        }
    }

    /// <summary>Takes the frontend's text for the document at <paramref name="path"/>, replacing any it had.</summary>
    /// <param name="path">The absolute path of the document's file.</param>
    /// <param name="version">The text's version.</param>
    /// <param name="text">The whole text.</param>
    public void OpenDocument(string path, ulong version, string text)
    {
        lock (_lock)
        {
            _documents.TryGetValue(path, out MirroredDocument? previous);
            _documents[path] = Place(path, version, SourceText.From(text), previous);
        }
    }

    /// <summary>
    /// Applies <paramref name="changes"/>, which turn the open document's current text into <paramref name="version"/>.
    /// </summary>
    /// <param name="path">The absolute path of the document's file.</param>
    /// <param name="version">The version the changes make.</param>
    /// <param name="changes">The changes, in order, with UTF-16 ranges in the current text.</param>
    /// <returns>
    /// Whether the changes were applied: <see langword="false"/> when the document is not open or a change does not fit
    /// its text, in which case the document is closed, as its text is no longer known.
    /// </returns>
    public bool ChangeDocument(string path, ulong version, IReadOnlyList<DocumentChange> changes)
    {
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document))
            {
                return false;
            }
            int position = 0;
            List<TextChange> textChanges = new(changes.Count);
            foreach (DocumentChange change in changes)
            {
                if (change.Start < position || change.End < change.Start || change.End > document.Text.Length)
                {
                    RemoveLocked(path, document);
                    return false;
                }
                textChanges.Add(new TextChange(TextSpan.FromBounds((int)change.Start, (int)change.End), change.Text));
                position = (int)change.End;
            }
            _documents[path] = Place(path, version, document.Text.WithChanges(textChanges), document);
            return true;
        }
    }

    /// <summary>Forgets the frontend's text for the document at <paramref name="path"/>.</summary>
    /// <param name="path">The absolute path of the document's file.</param>
    public void CloseDocument(string path)
    {
        lock (_lock)
        {
            if (_documents.TryGetValue(path, out MirroredDocument? document))
            {
                RemoveLocked(path, document);
            }
        }
    }

    /// <summary>
    /// Classifies the range from <paramref name="start"/> to <paramref name="end"/> of the open document at
    /// <paramref name="path"/>, as its text is at <paramref name="version"/>.
    /// </summary>
    /// <param name="path">The absolute path of the open document.</param>
    /// <param name="version">The version the range refers to.</param>
    /// <param name="start">Where the range starts, in UTF-16 code units.</param>
    /// <param name="end">Where the range ends, in UTF-16 code units.</param>
    /// <param name="cancellationToken">Cancels the classification.</param>
    /// <returns>
    /// The classified ranges, in order, not overlapping and inside the range, with shared classification names; or
    /// cancelled when the document is not open at that version or the request was cancelled; or failed when the range
    /// does not fit the text.
    /// </returns>
    public async Task<ClassifyOutcome> ClassifyAsync(string path, ulong version, uint start, uint end, CancellationToken cancellationToken)
    {
        Document? roslynDocument;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new ClassifyOutcome.Cancelled();
            }
            if (start > end || end > document.Text.Length)
            {
                return new ClassifyOutcome.Failed($"the range {start}..{end} is outside the text, which is {document.Text.Length} code units long");
            }
            roslynDocument = (document.IsLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new ClassifyOutcome.Cancelled();
        }
        try
        {
            TextSpan span = TextSpan.FromBounds((int)start, (int)end);
            IEnumerable<ClassifiedSpan> classified = await Classifier.GetClassifiedSpansAsync(roslynDocument, span, cancellationToken).ConfigureAwait(false);
            IEnumerable<(TextSpan Span, string Classification)> shared = classified
                .Select(item => (item.TextSpan, Classification: SharedClassifications.FromRoslyn(item.ClassificationType)))
                .Where(item => item.Classification is not null)
                .Select(item => (item.TextSpan, item.Classification!));
            SyntaxNode? root = await roslynDocument.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false);
            SourceText text = await roslynDocument.GetTextAsync(cancellationToken).ConfigureAwait(false);
            if (root is not null)
            {
                shared = shared.Concat(EmbeddedLanguages.Classify(root, text, span).ToList());
            }
            return new ClassifyOutcome.Classified(Flatten(shared, span));
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new ClassifyOutcome.Cancelled();
        }
    }

    /// <inheritdoc/>
    public void Dispose()
    {
        lock (_lock)
        {
            CloseSolutionLocked();
            _looseWorkspace.Dispose();
        }
    }

    /// <summary>
    /// Returns the classified spans as ranges, in order and not overlapping, inside <paramref name="span"/>: where spans
    /// nest (an escape inside a string), the innermost wins.
    /// </summary>
    private static List<ClassifiedRange> Flatten(IEnumerable<(TextSpan Span, string Classification)> classified, TextSpan span)
    {
        string?[] names = new string?[span.Length];
        foreach ((TextSpan itemSpan, string name) in classified.OrderByDescending(item => item.Span.Length))
        {
            int itemStart = Math.Max(itemSpan.Start, span.Start) - span.Start;
            int itemEnd = Math.Min(itemSpan.End, span.End) - span.Start;
            for (int index = itemStart; index < itemEnd; index++)
            {
                names[index] = name;
            }
        }
        List<ClassifiedRange> ranges = [];
        int runStart = 0;
        for (int index = 1; index <= names.Length; index++)
        {
            if (index < names.Length && names[index] == names[runStart])
            {
                continue;
            }
            if (names[runStart] is { } runName)
            {
                ranges.Add(new ClassifiedRange((uint)(span.Start + runStart), (uint)(index - runStart), runName));
            }
            runStart = index;
        }
        return ranges;
    }

    /// <summary>Puts the text of the document at <paramref name="path"/> where it belongs now, moving it from <paramref name="previous"/>'s place.</summary>
    private MirroredDocument Place(string path, ulong version, SourceText text, MirroredDocument? previous)
    {
        DocumentId[] inSolution = _solution?.GetDocumentIdsWithFilePath(path).ToArray() ?? [];
        if (inSolution.Length > 0 && _solution is not null)
        {
            if (previous is { IsLoose: true })
            {
                _looseSolution = _looseSolution.RemoveProject(previous.Id.ProjectId);
            }
            _solution = _solution.WithDocumentText(inSolution, text);
            return new MirroredDocument(version, text, inSolution[0], IsLoose: false);
        }
        if (previous is { IsLoose: true } && _looseSolution.GetDocument(previous.Id) is not null)
        {
            _looseSolution = _looseSolution.WithDocumentText(previous.Id, text);
            return new MirroredDocument(version, text, previous.Id, IsLoose: true);
        }
        ProjectId projectId = ProjectId.CreateNewId(path);
        DocumentId documentId = DocumentId.CreateNewId(projectId, path);
        ProjectInfo project = ProjectInfo.Create(projectId, VersionStamp.Create(), Path.GetFileNameWithoutExtension(path), Path.GetFileNameWithoutExtension(path), LanguageNames.CSharp,
            parseOptions: new CSharpParseOptions(LanguageVersion.Preview));
        _looseSolution = _looseSolution.AddProject(project).AddDocument(documentId, Path.GetFileName(path), text, filePath: path);
        return new MirroredDocument(version, text, documentId, IsLoose: true);
    }

    private void RemoveLocked(string path, MirroredDocument document)
    {
        _documents.Remove(path);
        if (document.IsLoose)
        {
            _looseSolution = _looseSolution.RemoveProject(document.Id.ProjectId);
        }
    }

    private void CloseSolutionLocked()
    {
        _solutionWorkspace?.Dispose();
        _solutionWorkspace = null;
        _solution = null;
    }

    /// <summary>A document the frontend has open.</summary>
    /// <param name="Version">The version of its text.</param>
    /// <param name="Text">Its text.</param>
    /// <param name="Id">Its document, in the solution or in its own loose project.</param>
    /// <param name="IsLoose">Whether it is a loose file.</param>
    private sealed record MirroredDocument(ulong Version, SourceText Text, DocumentId Id, bool IsLoose);
}
