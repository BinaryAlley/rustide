using Microsoft.CodeAnalysis;
using System.Collections.Immutable;
using System.Diagnostics.CodeAnalysis;
using System.Xml;
using Microsoft.CodeAnalysis.CodeActions;
using Microsoft.CodeAnalysis.Completion;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.FindSymbols;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Building;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;
using CompletionTrigger = Rustide.Host.Protocol.CompletionTrigger;

namespace Rustide.Host.Languages;

/// <summary>
/// The language services' view of the code: the open solution's projects, loaded with Roslyn's MSBuild workspace, and
/// the documents the frontend has open, whose text the frontend owns. A document that belongs to none of the solution's
/// projects, or any document while no solution is open, is a loose file: it is compiled on its own, without references,
/// so names from libraries do not resolve in it. Safe to use from several threads at once.
/// </summary>
internal sealed class LanguageWorkspace : IDisposable
{
    // Loads the code that colors, once for the program, while the first solution is loaded (SYNTAX-093).
    private static readonly Lazy<Task> ClassificationLoading = new(() => Task.Run(LoadClassificationAsync));

    private readonly Lock _lock = new();
    private readonly BackgroundWork _backgroundWork = new();
    // Quick actions give way to all that the other background work gives way to, and to diagnostics as well (QUICKACT-026).
    private readonly BackgroundWork _quickActionWork = new();
    // Reading names ahead gives way to all that the other background work gives way to, and to the searches it is for, which read what they need themselves.
    private readonly BackgroundWork _nameReadingWork = new();
    private readonly AdhocWorkspace _looseWorkspace = new(RoslynServices.ForWorkspaces);
    private readonly Dictionary<string, MirroredDocument> _documents = new(StringComparer.Ordinal);
    private readonly Dictionary<string, LatestCompletionList> _completionLists = new(StringComparer.Ordinal);
    // The latest list of an input at a place of each document, which stands beside that of the document itself (IMMEDIATE-032).
    private readonly Dictionary<string, LatestCompletionList> _inputCompletionLists = new(StringComparer.Ordinal);
    private readonly Dictionary<string, CancellationTokenSource> _warmUps = new(StringComparer.Ordinal);
    // The latest list of quick actions of each document, also while it is being made (QUICKACT-024).
    private readonly Dictionary<string, LatestQuickActions> _quickActions = new(StringComparer.Ordinal);
    private ulong _lastQuickActionList;
    private uint _nextCompletionEntryId;
    private ulong _nextOpening;
    private bool _isCompletionLoaded;
    private Workspace? _solutionWorkspace;
    private Solution? _solution;
    private Solution _looseSolution;
    // Why it is not known that something has no uses, although the solution was opened (REFHINT-016).
    private string? _reasonWithoutCounts;
    private int _loadingSolutionCount;
    private readonly List<(string ProjectPath, string Path)> _addedWhileLoading = [];
    // The text each document had last whose file is to be read anew, for a file that cannot be read.
    private readonly Dictionary<DocumentId, SourceText> _lastTexts = [];
    // The documents whose file is still to be compared with the text that earlier answers go by.
    private readonly Dictionary<DocumentId, AwaitedComparison> _awaitedComparisons = [];
    private bool _isComparing;
    // The solution before the files that are being compared took the place of their documents' texts, and right after the last one did. When
    // all files have the texts known before, the earlier one is taken again, with everything that Roslyn has worked out about it.
    private (Solution Before, Solution After)? _comparedSolutions;
    private readonly KnownCounts _knownCounts = new();
    // Stops reading the names of the solution's files (REFHINT-018).
    private CancellationTokenSource? _nameReading;
    private Task _comparisons = Task.CompletedTask;
    // The solution as it was when its declarations were last told whole, for telling only what changed since (GOTOALL-022).
    private ListedDeclarations? _listedDeclarations;
    // It begins anywhere, so that a revision of a host that ran before is not taken for one of this host.
    private ulong _lastDeclarationsRevision = (ulong)Random.Shared.NextInt64();

    /// <summary>Creates a workspace with no solution and no open document.</summary>
    public LanguageWorkspace()
    {
        _looseSolution = _looseWorkspace.CurrentSolution;
    }

    /// <summary>
    /// Raised when the workspace knows more or something else than before, so that earlier answers may be different when
    /// asked for again (SYNTAX-083): a solution was loaded or closed, source files were added, or a file turned out to have
    /// another text after its document was closed or it was changed on disk. Every open document is where it belongs by then, and no lock is held.
    /// </summary>
    public event Action? KnowledgeChanged;

    /// <summary>
    /// Loads the solution at <paramref name="solutionPath"/>, replacing the one loaded before. Open documents keep the
    /// text the frontend gave them, in whichever project they now belong to, and are prepared for completion there
    /// (COMPLETION-181).
    /// </summary>
    /// <param name="solutionPath">The absolute path of the solution file.</param>
    /// <param name="cancellationToken">Cancels the load.</param>
    /// <param name="configuration">The solution configuration whose symbols the language services use, or <see langword="null"/> for the default.</param>
    /// <param name="platform">The solution platform whose symbols the language services use, or <see langword="null"/> for the default.</param>
    /// <param name="unloadedProjects">The absolute paths of the projects that the user has unloaded, whose code is not known (SECTX-048).</param>
    /// <returns>How the load ended.</returns>
    public async Task<EvaluationCompletion> OpenSolutionAsync(
        string solutionPath,
        CancellationToken cancellationToken,
        string? configuration = null,
        string? platform = null,
        IReadOnlyList<string>? unloadedProjects = null)
    {
        if (cancellationToken.IsCancellationRequested)
        {
            return new EvaluationCompletion.Cancelled();
        }
        string solutionFolder = Path.GetDirectoryName(solutionPath) ?? solutionPath;
        _ = ClassificationLoading.Value;
        try
        {
            if (!await MSBuildRegistration.TryRegisterAsync(solutionFolder, Console.Error, cancellationToken).ConfigureAwait(false))
            {
                return FailToLoad(RequestedSdk.DescribeMissingForLoading(solutionFolder));
            }
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new EvaluationCompletion.Cancelled();
        }
        lock (_lock)
        {
            _loadingSolutionCount++;
        }
        try
        {
            SolutionLoader loader = new(solutionPath, configuration, platform, unloadedProjects);
            Workspace workspace = await loader.LoadAsync(cancellationToken).ConfigureAwait(false);
            string? reasonWithoutCounts = ReasonWithout(loader.UnknownProjects);
            if (reasonWithoutCounts is not null)
            {
                await Console.Error.WriteLineAsync(reasonWithoutCounts).ConfigureAwait(false);
            }
            lock (_lock)
            {
                CloseSolutionLocked();
                _reasonWithoutCounts = reasonWithoutCounts;
                _solutionWorkspace = workspace;
                _solution = workspace.CurrentSolution;
                foreach ((string projectPath, string path) in _addedWhileLoading)
                {
                    AddSourceFileLocked(projectPath, path);
                }
                foreach ((string path, MirroredDocument document) in _documents.ToArray())
                {
                    MirroredDocument placed = Place(path, document.Version, document.Text, document);
                    _documents[path] = placed;
                    StartWarmUpLocked(path, placed);
                }
                StartReadingNamesLocked(_solution);
            }
            KnowledgeChanged?.Invoke();
            return new EvaluationCompletion.Completed();
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new EvaluationCompletion.Cancelled();
        }
        catch (Exception exception) when (exception
            is IOException or InvalidOperationException or ArgumentException or InvalidDataException or UnauthorizedAccessException or XmlException)
        {
            return FailToLoad(exception.Message);
        }
        finally
        {
            lock (_lock)
            {
                _loadingSolutionCount--;
                if (_loadingSolutionCount == 0)
                {
                    _addedWhileLoading.Clear();
                }
            }
        }
    }

    /// <summary>
    /// Adds files that are new on disk to the project at <paramref name="projectPath"/>, for each of its target frameworks, so
    /// that their code is known before the project is read again (FILEOP-192). An open document among them keeps the text
    /// the frontend gave it. Files the project has already, files that are not there and projects the solution does not
    /// have are passed over. While a solution loads, the files are kept and added to it as well.
    /// </summary>
    /// <param name="projectPath">The absolute path of the project file.</param>
    /// <param name="paths">The absolute paths of the new files.</param>
    public void AddSourceFiles(string projectPath, IReadOnlyList<string> paths)
    {
        string[] existing = [.. paths.Where(File.Exists)];
        bool hasChanged = false;
        lock (_lock)
        {
            foreach (string path in existing)
            {
                if (_loadingSolutionCount > 0)
                {
                    _addedWhileLoading.Add((projectPath, path));
                }
                if (!AddSourceFileLocked(projectPath, path))
                {
                    continue;
                }
                hasChanged = true;
                if (_documents.TryGetValue(path, out MirroredDocument? document))
                {
                    MirroredDocument placed = Place(path, document.Version, document.Text, document);
                    _documents[path] = placed;
                    StartWarmUpLocked(path, placed);
                }
            }
        }
        if (hasChanged)
        {
            KnowledgeChanged?.Invoke();
        }
    }

    /// <summary>
    /// Goes by the files at <paramref name="paths"/> as they are on disk now, after they were changed, made, replaced or
    /// deleted (DIAG-015): in every project that has one of them, it is read anew when it is needed, and a file that is
    /// gone declares nothing until it is there again. An open document keeps the frontend's text, a file that cannot be read
    /// its last one, and everything else is passed over. The files are not read by this call. <see cref="KnowledgeChanged"/> is
    /// raised once, when one of them turns out to be another one, before <see cref="WaitForComparisonsAsync"/> ends.
    /// </summary>
    /// <param name="paths">The paths of the files.</param>
    public void ChangeSourceFiles(IReadOnlyList<string> paths)
    {
        lock (_lock)
        {
            // A solution that is being loaded needs nothing: its files are read when they are needed, once it is loaded.
            if (_solution is null)
            {
                return;
            }
            HashSet<DocumentId> open = [.. _documents.Values.Where(document => !document.IsLoose).Select(document => document.Id)];
            foreach (string path in paths)
            {
                DocumentId[] holders = [.. _solution.GetDocumentIdsWithFilePath(path)];
                if (holders.Any(open.Contains))
                {
                    continue;
                }
                foreach (DocumentId holder in holders)
                {
                    // Project files and the like are among the holders, but are no documents (DIAG-017).
                    if (_solution.GetDocument(holder) is { } document)
                    {
                        GoByFileLocked(document, ReadTextOf(document), declaresNothingWhenGone: true);
                    }
                }
            }
        }
    }

    /// <summary>Unloads the open solution, if any: every open document becomes a loose file.</summary>
    public void CloseSolution()
    {
        bool hadSolution;
        lock (_lock)
        {
            hadSolution = _solution is not null;
            CloseSolutionLocked();
            foreach ((string path, MirroredDocument document) in _documents.ToArray())
            {
                _documents[path] = Place(path, document.Version, document.Text, document);
            }
        }
        if (hadSolution)
        {
            KnowledgeChanged?.Invoke();
        }
    }

    /// <summary>
    /// Takes the frontend's text for the document at <paramref name="path"/>, replacing any it had, and starts preparing
    /// the document for completion in the background (COMPLETION-181).
    /// </summary>
    /// <param name="path">The absolute path of the document's file.</param>
    /// <param name="version">The text's version.</param>
    /// <param name="text">The whole text.</param>
    public void OpenDocument(string path, ulong version, string text)
    {
        lock (_lock)
        {
            _documents.TryGetValue(path, out MirroredDocument? previous);
            MirroredDocument placed = Place(path, version, SourceText.From(text), previous);
            _documents[path] = placed;
            StartWarmUpLocked(path, placed);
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

    /// <summary>
    /// Forgets the frontend's text for the document at <paramref name="path"/>: in every project that has the file, the file
    /// counts again (DIAG-008). It is read later, not by this call, and <see cref="KnowledgeChanged"/> is raised once it turns
    /// out to have another text.
    /// </summary>
    /// <param name="path">The absolute path of the document's file.</param>
    public void CloseDocument(string path)
    {
        lock (_lock)
        {
            if (_documents.TryGetValue(path, out MirroredDocument? document))
            {
                RemoveLocked(path, document);
            }
            ReturnToFileLocked(path, document?.Text);
        }
    }

    /// <summary>
    /// The state of the solution's code that requests are answered from now, or <see langword="null"/> without a solution. While it stays the same
    /// object, nothing that Roslyn has worked out is lost (SYNTAX-094).
    /// </summary>
    internal Solution? CurrentSolution
    {
        get
        {
            lock (_lock)
            {
                return _solution;
            }
        }
    }

    /// <summary>
    /// Waits until every file that counts again so far, because its document was closed or it was changed on disk, was compared
    /// with the text known before, and <see cref="KnowledgeChanged"/> raised if it has another.
    /// </summary>
    /// <returns>A task that ends then.</returns>
    public Task WaitForComparisonsAsync()
    {
        lock (_lock)
        {
            return _comparisons;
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
    /// <param name="colorizeRegularExpressions">Whether the parts of regular expressions are classified (SYNTAX-091).</param>
    /// <param name="colorizeJson">Whether the parts of JSON in strings are classified (SYNTAX-091).</param>
    /// <param name="cancellationToken">Cancels the classification.</param>
    /// <returns>
    /// The classified ranges, in order, not overlapping and inside the range, with shared classification names; or
    /// cancelled when the document is not open at that version or the request was cancelled; or failed when the range
    /// does not fit the text.
    /// </returns>
    public async Task<ClassifyOutcome> ClassifyAsync(
        string path,
        ulong version,
        uint start,
        uint end,
        bool colorizeRegularExpressions,
        bool colorizeJson,
        CancellationToken cancellationToken)
    {
        using IDisposable waiting = _backgroundWork.GiveWay();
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
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            TextSpan span = TextSpan.FromBounds((int)start, (int)end);
            return new ClassifyOutcome.Classified(
                await CodeClassification.ClassifyAsync(roslynDocument, span, colorizeRegularExpressions, colorizeJson, cancellationToken).ConfigureAwait(false));
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new ClassifyOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Makes the completion list at <paramref name="position"/> of the open document at <paramref name="path"/>
    /// (specs/editor/completion-list.md), which replaces the document's previous list. Entry identifiers are unique
    /// among every list of the document.
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text the position refers to.</param>
    /// <param name="position">The caret's position, in UTF-16 code units.</param>
    /// <param name="trigger">What made the frontend ask.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The list, with no entries when nothing is offered at the position for that trigger; or cancelled when the
    /// document is not open at that version or the request was cancelled; or failed when the position is outside the
    /// text.
    /// </returns>
    public async Task<CompletionOutcome> CompleteAsync(string path, ulong version, uint position, CompletionTrigger trigger, CancellationToken cancellationToken)
    {
        using IDisposable waiting = _backgroundWork.GiveWay();
        Document? roslynDocument;
        ulong opening;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new CompletionOutcome.Cancelled();
            }
            if (position > document.Text.Length)
            {
                return new CompletionOutcome.Failed($"the position {position} is outside the text, which is {document.Text.Length} code units long");
            }
            opening = document.Opening;
            roslynDocument = (document.IsLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new CompletionOutcome.Cancelled();
        }
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            CompletionList? list = await ListAsync(roslynDocument, (int)position, trigger, cancellationToken).ConfigureAwait(false);
            if (list is null)
            {
                return Empty(position);
            }
            IReadOnlyList<CompletionEntry> entries = KeepList(_completionLists, path, opening, version, roslynDocument, list, CompletionEntries.EntryOf);
            return new CompletionOutcome.Completed((uint)list.Span.Start, (uint)list.Span.End, entries, list.SuggestionModeItem is not null);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new CompletionOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Makes the completion list of <paramref name="input"/>, a text that is in no document, as if it stood at
    /// <paramref name="place"/> of the open document at <paramref name="path"/>, where a program is paused
    /// (specs/debugger/immediate.md, IMMEDIATE-030 to IMMEDIATE-033). It works on a copy of the document: neither the document
    /// nor its latest list changes. The list replaces that of the input before.
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text the place refers to.</param>
    /// <param name="place">Where the statement begins that runs next, in UTF-16 code units.</param>
    /// <param name="input">The text to complete, and the caret in it.</param>
    /// <param name="trigger">What was typed in the input, or that the list was asked for.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The list, in the offsets of the input, with no entries when nothing is offered at its caret or nothing is known at the place;
    /// or cancelled when the document is not open at that version or the request was cancelled; or failed when the place, the
    /// caret or the input itself is not one that can be completed. The message repeats nothing of the input.
    /// </returns>
    public async Task<CompletionOutcome> CompleteInputAsync(
        string path, ulong version, uint place, CompletionInput input, CompletionTrigger trigger, CancellationToken cancellationToken)
    {
        using IDisposable waiting = _backgroundWork.GiveWay();
        Document? roslynDocument;
        SourceText text;
        ulong opening;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new CompletionOutcome.Cancelled();
            }
            text = document.Text;
            opening = document.Opening;
            roslynDocument = (document.IsLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new CompletionOutcome.Cancelled();
        }
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        if (place > text.Length)
        {
            return new CompletionOutcome.Failed($"the place {place} is outside the text, which is {text.Length} code units long");
        }
        if (CompletionInputs.ReasonAgainst(input) is { } reason)
        {
            return new CompletionOutcome.Failed(reason);
        }
        try
        {
            SyntaxNode? root = await roslynDocument.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false);
            if (root is null || PausedPlace.WithInput(root, text, (int)place, input.Text) is not { } paused)
            {
                return Empty(input.Caret);
            }
            // Every project that has the file gets the copy, because Roslyn asks all of them at the same position.
            DocumentId[] holders = [roslynDocument.Id, .. roslynDocument.GetLinkedDocumentIds()];
            Document copy = roslynDocument.Project.Solution.WithDocumentText([.. holders], paused.Text).GetDocument(roslynDocument.Id) ?? roslynDocument;
            CompletionList? list = await ListAsync(copy, paused.InputStart + (int)input.Caret, trigger, cancellationToken).ConfigureAwait(false);
            if (list is null)
            {
                return Empty(input.Caret);
            }
            IReadOnlyList<CompletionEntry> entries = KeepList(
                _inputCompletionLists,
                path,
                opening,
                version,
                copy,
                list,
                (item, id) => CompletionInputs.EntryOf(item, id) is { } entry && (entry.Kind != "localOrParameter" || entry.DisplayText != paused.LocalWithoutValue) ? entry : null);
            if (entries.Count == 0)
            {
                return Empty(input.Caret);
            }
            return new CompletionOutcome.Completed(
                (uint)Math.Clamp(list.Span.Start - paused.InputStart, 0, input.Text.Length),
                (uint)Math.Clamp(list.Span.End - paused.InputStart, 0, input.Text.Length),
                entries,
                list.SuggestionModeItem is not null);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new CompletionOutcome.Cancelled();
        }
    }

    /// <summary>Describes an entry of the latest completion list of the open document at <paramref name="path"/>, or of the latest one of an input there.</summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="entryId">The entry's identifier.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The description; or cancelled when the entry is in neither list or the request was cancelled.</returns>
    public async Task<CompletionDescriptionOutcome> DescribeCompletionAsync(string path, uint entryId, CancellationToken cancellationToken)
    {
        using IDisposable waiting = _backgroundWork.GiveWay();
        if (!TryGetLatestEntry(_completionLists, path, entryId, out LatestCompletionList? list, out CompletionItem? item)
            && !TryGetLatestEntry(_inputCompletionLists, path, entryId, out list, out item))
        {
            return new CompletionDescriptionOutcome.Cancelled();
        }
        await Task.Yield();
        CompletionService? service = CompletionService.GetService(list.Document);
        if (service is null)
        {
            return new CompletionDescriptionOutcome.Cancelled();
        }
        try
        {
            CompletionDescription? description = await service.GetDescriptionAsync(list.Document, item, cancellationToken).ConfigureAwait(false);
            return new CompletionDescriptionOutcome.Described(description is null ? [] : CompletionEntries.PartsOf(description));
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new CompletionDescriptionOutcome.Cancelled();
        }
    }

    /// <summary>Makes the edits that commit an entry of the latest completion list of the open document at <paramref name="path"/>.</summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text the list was asked for, whatever was typed since (COMPLETION-183).</param>
    /// <param name="entryId">The entry's identifier.</param>
    /// <param name="commitCharacter">The character typed to commit, or <see langword="null"/>.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The edits, in that version's offsets, and the caret; or cancelled when the document is not open, the
    /// entry is not in its latest list, that list is of another version, or the request was cancelled.
    /// </returns>
    public async Task<CompletionCommitOutcome> CommitCompletionAsync(string path, ulong version, uint entryId, string? commitCharacter, CancellationToken cancellationToken)
    {
        using IDisposable waiting = _backgroundWork.GiveWay();
        if (!TryGetLatestEntry(_completionLists, path, entryId, out LatestCompletionList? list, out CompletionItem? item) || list.Version != version)
        {
            return new CompletionCommitOutcome.Cancelled();
        }
        await Task.Yield();
        CompletionService? service = CompletionService.GetService(list.Document);
        if (service is null)
        {
            return new CompletionCommitOutcome.Cancelled();
        }
        try
        {
            char? committing = commitCharacter is { Length: 1 } single ? single[0] : null;
            CompletionChange change = await service.GetChangeAsync(list.Document, item, committing, cancellationToken).ConfigureAwait(false);
            List<DocumentChange> edits = change.TextChanges
                .OrderBy(edit => edit.Span.Start)
                .Select(edit => new DocumentChange((uint)edit.Span.Start, (uint)edit.Span.End, edit.NewText ?? string.Empty))
                .ToList();
            return new CompletionCommitOutcome.Committed(edits, change.NewPosition is int caret ? (uint)caret : null);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new CompletionCommitOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Counts the places where the symbol whose declared name begins at <paramref name="position"/> of the open document
    /// at <paramref name="path"/> is used (REFHINT-020): in the source files of the solution, or in the document alone
    /// when it is a loose file. It counts in the texts as they are when it is called, holds no lock while it counts, and
    /// gives way to other work (<see cref="BackgroundWork"/>).
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text the position refers to.</param>
    /// <param name="position">Where the name begins, in UTF-16 code units.</param>
    /// <param name="limit">The largest number of interest: counting stops once more places are known.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The number, which is <see langword="null"/> when no declared name begins at the position; or cancelled when the
    /// document is not open at that version or the request was cancelled; or failed when the position is outside the text, or
    /// nothing was found and code of the solution is not known in which the symbol could be used (REFHINT-016).
    /// </returns>
    public async Task<CountReferencesOutcome> CountReferencesAsync(string path, ulong version, uint position, uint limit, CancellationToken cancellationToken)
    {
        using IDisposable waiting = _nameReadingWork.GiveWay();
        Document? roslynDocument;
        bool isLoose;
        string? missing;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new CountReferencesOutcome.Cancelled();
            }
            if (position > document.Text.Length)
            {
                return new CountReferencesOutcome.Failed($"the position {position} is outside the text, which is {document.Text.Length} code units long");
            }
            isLoose = document.IsLoose;
            missing = _reasonWithoutCounts;
            if (isLoose && missing is not null)
            {
                return new CountReferencesOutcome.Failed(missing);
            }
            roslynDocument = (isLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new CountReferencesOutcome.Cancelled();
        }
        // The documents are read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            Solution solution = roslynDocument.Project.Solution;
            KnownCounts.CountedName? name = isLoose ? null : await KnownCounts.NameAtAsync(roslynDocument, (int)position, limit, cancellationToken).ConfigureAwait(false);
            KnownCounts.KnownPart? known = name is null ? null : await _knownCounts.FindAsync(solution, name, cancellationToken).ConfigureAwait(false);
            CountReferencesOutcome outcome;
            if (known is not null && (known.HasMore || known.Outdated.IsEmpty))
            {
                // Nothing is searched, so this need not give way to anything.
                outcome = new CountReferencesOutcome.Completed(Math.Min((uint)known.CountByPath.Values.Sum(), limit), known.HasMore);
            }
            else
            {
                ImmutableHashSet<Document>? searched = isLoose ? [roslynDocument] : known?.Outdated;
                (outcome, ImmutableDictionary<string, int> countByPath) = await _backgroundWork
                    .RunAsync(stopToken => CountReferencesAsync(roslynDocument, (int)position, limit, searched, known, stopToken), cancellationToken)
                    .ConfigureAwait(false);
                if (name is not null && outcome is CountReferencesOutcome.Completed { Count: not null } counted)
                {
                    KeepCount(solution, name, countByPath, counted.HasMore);
                }
            }
            // What was found is there, whatever is missing. That nothing was found says nothing without all code.
            return missing is not null && outcome is CountReferencesOutcome.Completed { Count: 0 } ? new CountReferencesOutcome.Failed(missing) : outcome;
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new CountReferencesOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Finds the methods of the projects at <paramref name="projectPaths"/> that use the member whose declared name begins at
    /// <paramref name="position"/> of the open document at <paramref name="path"/> in their own body and bear an attribute, as every test does
    /// (REFHINT-033). It reads the texts as they are when it is called, holds no lock while it searches, and gives way to other work
    /// (<see cref="BackgroundWork"/>).
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text the position refers to.</param>
    /// <param name="position">Where the name begins, in UTF-16 code units.</param>
    /// <param name="projectPaths">The files of the projects to search.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The methods, none for what is no member and for a loose file; or cancelled when the document is not open at that version or the request was
    /// cancelled; or failed when the position is outside the text.
    /// </returns>
    public async Task<FindCallersOutcome> FindCallersAsync(
        string path,
        ulong version,
        uint position,
        IReadOnlyList<string> projectPaths,
        CancellationToken cancellationToken)
    {
        using IDisposable waiting = _nameReadingWork.GiveWay();
        Document? document;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? mirrored) || mirrored.Version != version)
            {
                return new FindCallersOutcome.Cancelled();
            }
            if (position > mirrored.Text.Length)
            {
                return new FindCallersOutcome.Failed($"the position {position} is outside the text, which is {mirrored.Text.Length} code units long");
            }
            if (mirrored.IsLoose || projectPaths.Count == 0)
            {
                return new FindCallersOutcome.Completed([]);
            }
            document = _solution?.GetDocument(mirrored.Id);
        }
        if (document is null)
        {
            return new FindCallersOutcome.Cancelled();
        }
        // The documents are read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            Solution solution = document.Project.Solution;
            KnownCounts.CallersName? name = await KnownCounts.CallersNameAtAsync(document, (int)position, projectPaths, cancellationToken).ConfigureAwait(false);
            if (name is null)
            {
                return new FindCallersOutcome.Completed([]);
            }
            KnownCounts.KnownCallers? known = await _knownCounts.FindCallersAsync(solution, name, cancellationToken).ConfigureAwait(false);
            ImmutableDictionary<string, ImmutableArray<CallingMethod>> callers =
                known?.CallersByPath ?? ImmutableDictionary.Create<string, ImmutableArray<CallingMethod>>(ProjectPath.Comparer);
            if (known is null || !known.Outdated.IsEmpty)
            {
                HashSet<string> wanted = new(projectPaths, ProjectPath.Comparer);
                IEnumerable<Document> ofProjects = solution.Projects
                    .Where(project => project.FilePath is { } projectPath && wanted.Contains(projectPath))
                    .SelectMany(project => project.Documents);
                ImmutableHashSet<Document> searched = [.. ofProjects.Where(candidate => known is null || known.Outdated.Contains(candidate))];
                callers = callers.SetItems(await _backgroundWork
                    .RunAsync(stopToken => CallersInAsync(document, (int)position, searched, stopToken), cancellationToken)
                    .ConfigureAwait(false));
                lock (_lock)
                {
                    if (ReferenceEquals(_solution, solution) && _comparedSolutions is null)
                    {
                        _knownCounts.KeepCallers(solution, name, callers);
                    }
                }
            }
            return new FindCallersOutcome.Completed([.. callers.OrderBy(file => file.Key, StringComparer.Ordinal).SelectMany(file => file.Value).Distinct()]);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new FindCallersOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Finds the places in the open document at <paramref name="path"/> that mean the same as the name that
    /// <paramref name="position"/> is in or directly behind (SYMHIGH-030), in the texts as they are when it is called.
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text the position refers to.</param>
    /// <param name="position">The position, in UTF-16 code units.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The places, none when there is no symbol at the position; or cancelled when the document is not open at that version
    /// or the request was cancelled; or failed when the position is outside the text.
    /// </returns>
    public async Task<HighlightSymbolOutcome> HighlightSymbolAsync(string path, ulong version, uint position, CancellationToken cancellationToken)
    {
        using IDisposable waiting = _backgroundWork.GiveWay();
        Document? roslynDocument;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new HighlightSymbolOutcome.Cancelled();
            }
            if (position > document.Text.Length)
            {
                return new HighlightSymbolOutcome.Failed($"the position {position} is outside the text, which is {document.Text.Length} code units long");
            }
            roslynDocument = (document.IsLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new HighlightSymbolOutcome.Cancelled();
        }
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            return new HighlightSymbolOutcome.Completed(await SymbolPlaces.FindAsync(roslynDocument, (int)position, cancellationToken).ConfigureAwait(false));
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new HighlightSymbolOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Describes the name that <paramref name="position"/> of the open document at <paramref name="path"/> is in or
    /// directly behind (SYMINFO-040), in the texts as they are when it is called.
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text the position refers to.</param>
    /// <param name="position">The position, in UTF-16 code units.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// What is known, nothing when there is nothing to describe; or cancelled when the document is not open at that version
    /// or the request was cancelled; or failed when the position is outside the text.
    /// </returns>
    public async Task<DescribeSymbolOutcome> DescribeSymbolAsync(string path, ulong version, uint position, CancellationToken cancellationToken)
    {
        using IDisposable waiting = _backgroundWork.GiveWay();
        Document? roslynDocument;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new DescribeSymbolOutcome.Cancelled();
            }
            if (position > document.Text.Length)
            {
                return new DescribeSymbolOutcome.Failed($"the position {position} is outside the text, which is {document.Text.Length} code units long");
            }
            roslynDocument = (document.IsLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new DescribeSymbolOutcome.Cancelled();
        }
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            return new DescribeSymbolOutcome.Described(await SymbolDescriptions.DescribeAsync(roslynDocument, (int)position, cancellationToken).ConfigureAwait(false));
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new DescribeSymbolOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Describes what the call around <paramref name="position"/> of the open document at <paramref name="path"/> expects
    /// (PARAMINFO-014), in the texts as they are when it is called.
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text the position refers to.</param>
    /// <param name="position">The caret's position, in UTF-16 code units.</param>
    /// <param name="typedCharacter">The character typed just before the position, or <see langword="null"/>.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The call, nothing when there is none that is known; or cancelled when the document is not open at that version or the
    /// request was cancelled; or failed when the position is outside the text.
    /// </returns>
    public async Task<ParameterInfoOutcome> DescribeCallAsync(string path, ulong version, uint position, string? typedCharacter, CancellationToken cancellationToken)
    {
        using IDisposable waiting = _backgroundWork.GiveWay();
        Document? roslynDocument;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new ParameterInfoOutcome.Cancelled();
            }
            if (position > document.Text.Length)
            {
                return new ParameterInfoOutcome.Failed($"the position {position} is outside the text, which is {document.Text.Length} code units long");
            }
            roslynDocument = (document.IsLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new ParameterInfoOutcome.Cancelled();
        }
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            cancellationToken.ThrowIfCancellationRequested();
            return new ParameterInfoOutcome.Described(
                await CallDescriptions.DescribeAsync(roslynDocument, (int)position, typedCharacter, cancellationToken).ConfigureAwait(false));
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new ParameterInfoOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Finds the declarations in <paramref name="start"/>..<paramref name="end"/> of the open document at
    /// <paramref name="path"/> that take part in an inheritance relationship, and what they are related to (INHERIT-030,
    /// INHERIT-031). It reads the texts as they are when it is called, holds no lock while it searches, and gives way to
    /// other work (<see cref="BackgroundWork"/>).
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text the range refers to.</param>
    /// <param name="start">Where the range starts, in UTF-16 code units.</param>
    /// <param name="end">Where the range ends, in UTF-16 code units.</param>
    /// <param name="includeGlobalImports">Whether the global imports in scope at the top of the document are listed too.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The declarations and global import groups; or cancelled when the document is not open at that version or the
    /// request was cancelled; or failed when the range is inverted or past the end of the text.
    /// </returns>
    public async Task<InheritanceMarginOutcome> InheritanceMarginAsync(
        string path,
        ulong version,
        uint start,
        uint end,
        bool includeGlobalImports,
        CancellationToken cancellationToken)
    {
        using IDisposable waiting = _nameReadingWork.GiveWay();
        Document? roslynDocument;
        bool isLoose;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new InheritanceMarginOutcome.Cancelled();
            }
            if (start > end || end > document.Text.Length)
            {
                return new InheritanceMarginOutcome.Failed($"the range {start}..{end} does not fit the text, which is {document.Text.Length} code units long");
            }
            isLoose = document.IsLoose;
            roslynDocument = (isLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new InheritanceMarginOutcome.Cancelled();
        }
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            return await _backgroundWork
                .RunAsync(
                    stopToken => InheritanceMargin.FindAsync(roslynDocument, (int)start, (int)end, includeGlobalImports, isLoose, stopToken),
                    cancellationToken)
                .ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new InheritanceMarginOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Finds the source places for the symbol at <paramref name="position"/> of the open document at <paramref name="path"/>
    /// that <paramref name="relation"/> asks about (GODEF-002 to GODEF-004, GODEF-010), in the texts as they are when it is
    /// called.
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text the position refers to.</param>
    /// <param name="position">The position, in UTF-16 code units.</param>
    /// <param name="relation">Which places to find, one of <see cref="SymbolRelation"/>.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The places, none when there is no symbol or no such place in source; or cancelled when the document is not open at
    /// that version or the request was cancelled; or failed when the position is outside the text.
    /// </returns>
    public async Task<SymbolLocationOutcome> FindSymbolLocationsAsync(
        string path,
        ulong version,
        uint position,
        string relation,
        CancellationToken cancellationToken)
    {
        using IDisposable waiting = _backgroundWork.GiveWay();
        Document? roslynDocument;
        bool isLoose;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new SymbolLocationOutcome.Cancelled();
            }
            if (position > document.Text.Length)
            {
                return new SymbolLocationOutcome.Failed($"the position {position} is outside the text, which is {document.Text.Length} code units long");
            }
            isLoose = document.IsLoose;
            roslynDocument = (isLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new SymbolLocationOutcome.Cancelled();
        }
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            (string symbol, IReadOnlyList<SymbolLocation> locations) =
                await SymbolLocations.FindAsync(roslynDocument, (int)position, relation, isLoose, cancellationToken).ConfigureAwait(false);
            return new SymbolLocationOutcome.Completed(symbol, locations);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new SymbolLocationOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Finds every place that uses the symbol at <paramref name="position"/> of the open document at <paramref name="path"/>, and
    /// tells them through <paramref name="references"/> while it goes on (FINDREF-024): in the source files of the solution, or in
    /// the document alone when it is a loose file. It searches the texts as they are when it is called, holds no lock while it
    /// searches, and leaves the processor to other requests that need it.
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text the position refers to.</param>
    /// <param name="position">The position, in UTF-16 code units.</param>
    /// <param name="references">The search, which is new.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// That the search was completed; or cancelled when the document is not open at that version or the request was cancelled; or
    /// failed when the position is outside the text or inside a character.
    /// </returns>
    public async Task<FindReferencesOutcome> FindReferencesAsync(string path, ulong version, uint position, SymbolReferences references, CancellationToken cancellationToken)
    {
        Document? roslynDocument;
        bool isLoose;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new FindReferencesOutcome.Cancelled();
            }
            if (position > document.Text.Length)
            {
                return new FindReferencesOutcome.Failed($"the position {position} is outside the text, which is {document.Text.Length} code units long");
            }
            if (ReferenceLines.IsInsideCharacter(document.Text, (int)position))
            {
                return new FindReferencesOutcome.Failed($"the position {position} is inside a character");
            }
            isLoose = document.IsLoose;
            roslynDocument = (isLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new FindReferencesOutcome.Cancelled();
        }
        // The documents are read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            return await BackgroundWork.RunBesideAsync(() => references.FindAsync(roslynDocument, (int)position, isLoose, cancellationToken)).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new FindReferencesOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Tells the types and members that the source files of the solution declare, through <paramref name="declarations"/> while it
    /// reads them (GOTOALL-022): all of them, or only those of the files that changed since <paramref name="knownRevision"/>. It goes by the
    /// texts as they are when it is called, holds no lock while it reads, and leaves the processor to other requests that need it.
    /// </summary>
    /// <param name="knownRevision">The revision of the list that the frontend has, or <see langword="null"/>.</param>
    /// <param name="declarations">The list to tell, which is new.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>That everything was told; or cancelled when no solution is open or the request was cancelled.</returns>
    public async Task<ListDeclarationsOutcome> ListDeclarationsAsync(ulong? knownRevision, SolutionDeclarations declarations, CancellationToken cancellationToken)
    {
        Solution? solution;
        Solution? known;
        lock (_lock)
        {
            solution = _solution;
            known = _listedDeclarations is { } listed && listed.Revision == knownRevision ? listed.Solution : null;
        }
        if (solution is null)
        {
            return new ListDeclarationsOutcome.Cancelled();
        }
        // The documents are read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            await BackgroundWork.RunBesideAsync(() => declarations.TellAsync(solution, known, cancellationToken)).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new ListDeclarationsOutcome.Cancelled();
        }
        lock (_lock)
        {
            _lastDeclarationsRevision++;
            // Another solution may have been opened meanwhile. Then nothing can be told as a change of this one.
            if (_solution?.Id == solution.Id)
            {
                _listedDeclarations = new ListedDeclarations(_lastDeclarationsRevision, solution);
            }
            return new ListDeclarationsOutcome.Completed(_lastDeclarationsRevision, IsWhole: known is null);
        }
    }

    /// <summary>
    /// Finds the code of the open document at <paramref name="path"/> that does nothing (SYNTAX-085 to SYNTAX-087). It reads the
    /// texts as they are when it is called, holds no lock while it analyzes them, and gives way to other work
    /// (<see cref="BackgroundWork"/>).
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text to analyze.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The pieces, none in a loose file, where the names from libraries are unknown; or cancelled when the document is not open
    /// at that version or the request was cancelled.
    /// </returns>
    public async Task<UnnecessaryCodeOutcome> FindUnnecessaryCodeAsync(string path, ulong version, CancellationToken cancellationToken)
    {
        Document? roslynDocument;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new UnnecessaryCodeOutcome.Cancelled();
            }
            if (document.IsLoose)
            {
                return new UnnecessaryCodeOutcome.Completed([]);
            }
            roslynDocument = _solution?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new UnnecessaryCodeOutcome.Cancelled();
        }
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            return new UnnecessaryCodeOutcome.Completed(await _backgroundWork
                .RunAsync(stopToken => UnnecessaryCode.FindAsync(roslynDocument, stopToken), cancellationToken)
                .ConfigureAwait(false));
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new UnnecessaryCodeOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Finds the errors, warnings and messages of the open document at <paramref name="path"/> (DIAG-001 to DIAG-007). It reads
    /// the texts as they are when it is called, holds no lock while it analyzes them, and gives way to other work
    /// (<see cref="BackgroundWork"/>).
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text to analyze.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// What was found, in a loose file only about its syntax; or cancelled when the document is not open at that version or
    /// the request was cancelled.
    /// </returns>
    public async Task<DiagnosticsOutcome> FindDiagnosticsAsync(string path, ulong version, CancellationToken cancellationToken)
    {
        using IDisposable waiting = _quickActionWork.GiveWay();
        Document? roslynDocument;
        bool isLoose;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new DiagnosticsOutcome.Cancelled();
            }
            isLoose = document.IsLoose;
            roslynDocument = (isLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new DiagnosticsOutcome.Cancelled();
        }
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            return await _backgroundWork
                .RunAsync(stopToken => CodeDiagnostics.FindAsync(roslynDocument, isLoose, stopToken), cancellationToken)
                .ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new DiagnosticsOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Finds the quick actions at a place of the open document at <paramref name="path"/> (QUICKACT-022 to QUICKACT-024). It reads the texts as they are when
    /// it is called, holds no lock while it looks for the actions, and gives way to other work (<see cref="BackgroundWork"/>). The list before it of the same
    /// document is forgotten.
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text that the place is in.</param>
    /// <param name="start">Where the selection starts, or the place of the caret.</param>
    /// <param name="end">Where the selection ends, or the place of the caret.</param>
    /// <param name="log">Takes a line for each thing that is left out or cut.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The list; or cancelled when the document is not open at that version, the request was cancelled, or the document changed or was asked about again
    /// meanwhile; or failed when the place is not one of the text.
    /// </returns>
    public async Task<QuickActionsOutcome> FindQuickActionsAsync(string path, ulong version, uint start, uint end, Action<string> log, CancellationToken cancellationToken)
    {
        Document? roslynDocument;
        bool isLoose;
        ulong number;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new QuickActionsOutcome.Cancelled();
            }
            if (WhatIsWrong(document.Text, start, end) is { } wrong)
            {
                return new QuickActionsOutcome.Failed(wrong);
            }
            // A list for a solution that has changed cannot be used any more, and would only keep its old state in memory.
            foreach ((string listed, LatestQuickActions latest) in _quickActions.ToArray())
            {
                if (latest.List is { } list && list.Solution != _solution && list.Solution != _looseSolution)
                {
                    _quickActions.Remove(listed);
                }
            }
            isLoose = document.IsLoose;
            roslynDocument = (isLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
            number = ++_lastQuickActionList;
            _quickActions[path] = new LatestQuickActions(number, null);
        }
        if (roslynDocument is null)
        {
            return new QuickActionsOutcome.Cancelled();
        }
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        TextSpan place = TextSpan.FromBounds((int)start, (int)end);
        IReadOnlyList<FoundQuickAction> found;
        try
        {
            found = await _quickActionWork
                .RunAsync(
                    outerToken => _backgroundWork.RunAsync(
                        stopToken => new QuickActionFinder(roslynDocument, isLoose, place, RoslynServices.QuickActions, log).FindAsync(stopToken),
                        outerToken),
                    cancellationToken)
                .ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new QuickActionsOutcome.Cancelled();
        }
        QuickActionList made = new(found, roslynDocument.Project.Solution, log);
        lock (_lock)
        {
            if (_quickActions.GetValueOrDefault(path)?.Number != number)
            {
                return new QuickActionsOutcome.Cancelled();
            }
            _quickActions[path] = new LatestQuickActions(number, made);
        }
        return new QuickActionsOutcome.Listed(number, made.Actions);
    }

    /// <summary>
    /// Works out what a quick action of the latest list of the open document at <paramref name="path"/> changes (QUICKACT-025). It gives way to other
    /// work as <see cref="FindQuickActionsAsync"/> does, and changes nothing.
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of its text that the list is for.</param>
    /// <param name="list">The number of the list.</param>
    /// <param name="action">The number of the action.</param>
    /// <param name="fixAll">Where everything that is the same is fixed, or <see langword="null"/> for the one place.</param>
    /// <param name="log">Takes a line for each thing that is left out.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The changes, or why there are none.</returns>
    public async Task<QuickActionChangesOutcome> WorkOutQuickActionAsync(
        string path,
        ulong version,
        ulong list,
        uint action,
        string? fixAll,
        Action<string> log,
        CancellationToken cancellationToken)
    {
        QuickActionList? known;
        CodeAction? chosen;
        IReadOnlyDictionary<DocumentId, OpenDocument> open;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new QuickActionChangesOutcome.Cancelled();
            }
            Solution? solution = document.IsLoose ? _looseSolution : _solution;
            known = _quickActions.GetValueOrDefault(path) is { } latest && latest.Number == list ? latest.List : null;
            if (known is null || known.Solution != solution || !known.TryGet(action, out chosen))
            {
                return new QuickActionChangesOutcome.Expired();
            }
            open = OpenDocumentsLocked(known.Solution);
        }
        if (chosen is null)
        {
            return new QuickActionChangesOutcome.Failed("This action only opens a submenu.");
        }
        if (fixAll is not null)
        {
            return new QuickActionChangesOutcome.Failed("This action is not offered for more than its one place.");
        }
        // The documents are read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            return await _quickActionWork
                .RunAsync(
                    outerToken => _backgroundWork.RunAsync(stopToken => QuickActionChanges.WorkOutAsync(chosen, known.Solution, open, path, log, stopToken), outerToken),
                    cancellationToken)
                .ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new QuickActionChangesOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Finds what a rename of the symbol at <paramref name="position"/> of the open document at <paramref name="path"/> would change (RENAME-026,
    /// RENAME-027). It reads the texts as they are when it is called, holds no lock while it searches, and gives way to other work
    /// (<see cref="BackgroundWork"/>).
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text the position refers to.</param>
    /// <param name="position">The position, in UTF-16 code units.</param>
    /// <param name="scope">What is renamed besides the symbol.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The places, or why there are none; or cancelled when the document is not open at that version or the request was cancelled; or failed when the
    /// position is not one of the text.
    /// </returns>
    public Task<RenamePlacesOutcome> FindRenamePlacesAsync(string path, ulong version, uint position, RenameScope scope, CancellationToken cancellationToken) =>
        RenameAsync<RenamePlacesOutcome>(
            path,
            version,
            position,
            (rename, stopToken) => rename.FindPlacesAsync((int)position, scope, stopToken),
            new RenamePlacesOutcome.Cancelled(),
            message => new RenamePlacesOutcome.Failed(message),
            cancellationToken);

    /// <summary>
    /// Works out the edits that give the symbol at <paramref name="position"/> of the open document at <paramref name="path"/> a new name (RENAME-028,
    /// RENAME-029), as <see cref="FindRenamePlacesAsync"/> does. It changes nothing.
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text the position refers to.</param>
    /// <param name="position">The position, in UTF-16 code units.</param>
    /// <param name="scope">What is renamed besides the symbol.</param>
    /// <param name="newName">The new name.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The edits and the conflicts, or why there are none.</returns>
    public Task<RenameOutcome> WorkOutRenameAsync(string path, ulong version, uint position, RenameScope scope, string newName, CancellationToken cancellationToken) =>
        RenameAsync<RenameOutcome>(
            path,
            version,
            position,
            (rename, stopToken) => rename.WorkOutAsync((int)position, scope, newName, stopToken),
            new RenameOutcome.Cancelled(),
            message => new RenameOutcome.Failed(message),
            cancellationToken);

    /// <summary>
    /// Reads an expression as if it stood in front of the statement where a program is paused (EXPREAD-010 to EXPREAD-026), in the text of the file as it is
    /// when it is called. It changes no document.
    /// </summary>
    /// <param name="request">The place and the expression.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// What the expression is; or that the place is not known; or cancelled when the file is not open at the version, is open although no version was named, or
    /// the request was cancelled; or failed when the expression or the value is too long.
    /// </returns>
    public async Task<ReadExpressionOutcome> ReadExpressionAsync(ReadExpressionRequest request, CancellationToken cancellationToken)
    {
        if (request.Expression.Length > ReadExpressionRequest.MaximumTextLength || request.Value?.Length > ReadExpressionRequest.MaximumTextLength)
        {
            return new ReadExpressionOutcome.Failed($"The expression or the value has more than {ReadExpressionRequest.MaximumTextLength} code units.");
        }
        using IDisposable waiting = _backgroundWork.GiveWay();
        Document? roslynDocument;
        lock (_lock)
        {
            MirroredDocument? open = _documents.GetValueOrDefault(request.Path);
            roslynDocument = open is null
                ? _solution?.GetDocumentIdsWithFilePath(request.Path).Select(_solution.GetDocument).FirstOrDefault(document => document is not null)
                : (open.IsLoose ? _looseSolution : _solution)?.GetDocument(open.Id);
            if (roslynDocument is null)
            {
                return new ReadExpressionOutcome.UnknownPlace();
            }
            if (open?.Version != request.Version)
            {
                return new ReadExpressionOutcome.Cancelled();
            }
        }
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            return await new ExpressionReader(roslynDocument).ReadAsync(request.Line, request.Column, request.Expression, request.Value, cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new ReadExpressionOutcome.Cancelled();
        }
    }

    /// <summary>Finds the types that the program of the project at <paramref name="projectPath"/> can start with (PROJPROP-041).</summary>
    /// <param name="projectPath">The absolute path of the project file.</param>
    /// <param name="cancellationToken">Cancels the search.</param>
    /// <returns>The full names, sorted; none when the project is not loaded.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public async Task<IReadOnlyList<string>> FindStartupObjectsAsync(string projectPath, CancellationToken cancellationToken)
    {
        Project? project;
        lock (_lock)
        {
            project = _solution?.Projects.FirstOrDefault(candidate => string.Equals(candidate.FilePath, projectPath, StringComparison.OrdinalIgnoreCase));
        }
        return project is null
            ? []
            : await _backgroundWork.RunAsync(stopToken => StartupObjects.FindAsync(project, stopToken), cancellationToken).ConfigureAwait(false);
    }

    /// <summary>
    /// Finds the edits that format code of the open document at <paramref name="path"/> (FORMAT-019 to FORMAT-022), in the text as it is
    /// when it is called.
    /// </summary>
    /// <param name="path">The document's absolute path.</param>
    /// <param name="version">The version of the text to format.</param>
    /// <param name="scope">Which code is formatted.</param>
    /// <param name="style">What the editor uses for the document.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The edits, none when nothing has to change; or cancelled when the document is not open at that version or the request was
    /// cancelled; or failed when the scope or the style makes no sense for the text.
    /// </returns>
    public async Task<FormatOutcome> FormatAsync(string path, ulong version, FormatScope scope, FormatStyle style, CancellationToken cancellationToken)
    {
        using IDisposable waiting = _backgroundWork.GiveWay();
        Document? roslynDocument;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return new FormatOutcome.Cancelled();
            }
            if (CodeFormatting.WhatIsWrong(document.Text, scope, style) is { } wrong)
            {
                return new FormatOutcome.Failed(wrong);
            }
            roslynDocument = (document.IsLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new FormatOutcome.Cancelled();
        }
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            return new FormatOutcome.Formatted(await CodeFormatting.FormatAsync(roslynDocument, scope, style, cancellationToken).ConfigureAwait(false));
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new FormatOutcome.Cancelled();
        }
    }

    /// <summary>
    /// Finds the edits that put the using directives of an open document in order (USINGS-010 to USINGS-044), in the text as it is when it is called.
    /// </summary>
    /// <param name="request">The document and what is done.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>
    /// The edits, none when nothing has to change; or cancelled when the document is not open at that version or the request was cancelled; or failed when a
    /// directive has an error of syntax or the protocol does not define the action.
    /// </returns>
    public async Task<OrganizeUsingsOutcome> OrganizeUsingsAsync(OrganizeUsingsRequest request, CancellationToken cancellationToken)
    {
        if (request.Action is not (OrganizeUsingsAction.Sort or OrganizeUsingsAction.RemoveAndSort))
        {
            return new OrganizeUsingsOutcome.Failed("The action of the request is not known.");
        }
        using IDisposable waiting = _backgroundWork.GiveWay();
        Document? roslynDocument;
        bool isLoose;
        lock (_lock)
        {
            if (!_documents.TryGetValue(request.Path, out MirroredDocument? document) || document.Version != request.Version)
            {
                return new OrganizeUsingsOutcome.Cancelled();
            }
            isLoose = document.IsLoose;
            roslynDocument = (isLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        }
        if (roslynDocument is null)
        {
            return new OrganizeUsingsOutcome.Cancelled();
        }
        // The document is read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            return await UsingsOrganizer.OrganizeAsync(roslynDocument, isLoose, request, RoslynServices.QuickActions, cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new OrganizeUsingsOutcome.Cancelled();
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

    /// <summary>Returns the open documents that are in <paramref name="solution"/>, in every project that has them.</summary>
    private Dictionary<DocumentId, OpenDocument> OpenDocumentsLocked(Solution solution)
    {
        Dictionary<DocumentId, OpenDocument> open = [];
        foreach ((string path, MirroredDocument document) in _documents)
        {
            foreach (DocumentId id in document.IsLoose ? [document.Id] : solution.GetDocumentIdsWithFilePath(path))
            {
                open[id] = new OpenDocument(path, document.Version);
            }
        }
        return open;
    }

    /// <summary>Does <paramref name="work"/> for a request about a rename at <paramref name="position"/> of the open document at <paramref name="path"/>.</summary>
    private async Task<TOutcome> RenameAsync<TOutcome>(
        string path,
        ulong version,
        uint position,
        Func<SymbolRename, CancellationToken, Task<TOutcome>> work,
        TOutcome cancelled,
        Func<string, TOutcome> failed,
        CancellationToken cancellationToken)
    {
        Document? roslynDocument;
        bool isLoose;
        IReadOnlyDictionary<DocumentId, OpenDocument> open;
        lock (_lock)
        {
            if (!_documents.TryGetValue(path, out MirroredDocument? document) || document.Version != version)
            {
                return cancelled;
            }
            if (WhatIsWrong(document.Text, position, position) is { } wrong)
            {
                return failed(wrong);
            }
            isLoose = document.IsLoose;
            roslynDocument = (isLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
            if (roslynDocument is null)
            {
                return cancelled;
            }
            open = OpenDocumentsLocked(roslynDocument.Project.Solution);
        }
        // The documents are read: the rest runs off the thread that reads the frontend's messages.
        await Task.Yield();
        try
        {
            return await _backgroundWork.RunAsync(stopToken => work(new SymbolRename(roslynDocument, isLoose, open), stopToken), cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return cancelled;
        }
    }

    /// <summary>Returns why there is no place from <paramref name="start"/> to <paramref name="end"/> in <paramref name="text"/>, or <see langword="null"/> when there is one.</summary>
    private static string? WhatIsWrong(SourceText text, uint start, uint end)
    {
        if (end < start)
        {
            return $"The place ends at {end}, before its start at {start}.";
        }
        if (end > text.Length)
        {
            return $"The place ends at {end}, behind the end of the text at {text.Length}.";
        }
        return IsInsideCharacter(start) || IsInsideCharacter(end) ? "The place starts or ends inside a character." : null;

        bool IsInsideCharacter(uint position) => position > 0 && position < text.Length && char.IsSurrogatePair(text[(int)position - 1], text[(int)position]);
    }

    /// <summary>
    /// Counts the places in <paramref name="searched"/>, or in the whole solution without it, together with those that are <paramref name="known"/>.
    /// </summary>
    /// <returns>The outcome, and how many places each file has.</returns>
    private static async Task<(CountReferencesOutcome Outcome, ImmutableDictionary<string, int> CountByPath)> CountReferencesAsync(
        Document document,
        int position,
        uint limit,
        ImmutableHashSet<Document>? searched,
        KnownCounts.KnownPart? known,
        CancellationToken cancellationToken)
    {
        ImmutableDictionary<string, int> countByPath = known?.CountByPath ?? ImmutableDictionary.Create<string, int>(ProjectPath.Comparer);
        if (await DeclaredSymbolAsync(document, position, cancellationToken).ConfigureAwait(false) is not { } symbol)
        {
            return (new CountReferencesOutcome.Completed(null, HasMore: false), countByPath);
        }
        using CancellationTokenSource enough = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        ReferencePlaces places = new(limit, enough);
        try
        {
            await SymbolFinder.FindReferencesAsync(symbol, document.Project.Solution, places, searched, enough.Token).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (places.HasMore)
        {
            // Enough places are known, so the search was stopped.
        }
        foreach ((string path, int count) in places.CountByPath())
        {
            countByPath = countByPath.SetItem(path, count);
        }
        uint total = (uint)countByPath.Values.Sum();
        return (new CountReferencesOutcome.Completed(Math.Min(total, limit), places.HasMore || total > limit), countByPath);
    }

    /// <summary>
    /// Returns the methods in <paramref name="searched"/> that use the member whose name begins at <paramref name="position"/>, by the file they are in.
    /// </summary>
    private static async Task<IReadOnlyDictionary<string, ImmutableArray<CallingMethod>>> CallersInAsync(
        Document document,
        int position,
        ImmutableHashSet<Document> searched,
        CancellationToken cancellationToken)
    {
        if (searched.IsEmpty
            || await DeclaredSymbolAsync(document, position, cancellationToken).ConfigureAwait(false) is not { Kind: SymbolKind.Method or SymbolKind.Property } symbol)
        {
            return ImmutableDictionary<string, ImmutableArray<CallingMethod>>.Empty;
        }
        // Nothing ends this search early, but what takes in the places can.
        using CancellationTokenSource enough = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        CallingMethods callers = new(enough);
        await SymbolFinder.FindReferencesAsync(symbol, document.Project.Solution, callers, searched, enough.Token).ConfigureAwait(false);
        return callers.ByPath();
    }

    /// <summary>
    /// Keeps what was counted in <paramref name="solution"/>, unless another one is current by now, or this one is likely to be given up for the one
    /// before, whose numbers are worth more (REFHINT-017).
    /// </summary>
    private void KeepCount(Solution solution, KnownCounts.CountedName name, ImmutableDictionary<string, int> countByPath, bool hasMore)
    {
        lock (_lock)
        {
            if (ReferenceEquals(_solution, solution) && _comparedSolutions is null)
            {
                _knownCounts.Keep(solution, name, countByPath, hasMore);
            }
        }
    }

    /// <summary>
    /// Returns the symbol whose declared name begins at <paramref name="position"/>, or <see langword="null"/> when none
    /// does. The name of an indexer is its <c>this</c>.
    /// </summary>
    private static async Task<ISymbol?> DeclaredSymbolAsync(Document document, int position, CancellationToken cancellationToken)
    {
        if (await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false) is not { } root)
        {
            return null;
        }
        SyntaxToken name = root.FindToken(position);
        bool isName = name.IsKind(SyntaxKind.IdentifierToken) || (name.IsKind(SyntaxKind.ThisKeyword) && name.Parent.IsKind(SyntaxKind.IndexerDeclaration));
        if (!isName || name.SpanStart != position || name.Parent is not { } declaration)
        {
            return null;
        }
        SemanticModel? model = await document.GetSemanticModelAsync(cancellationToken).ConfigureAwait(false);
        return model?.GetDeclaredSymbol(declaration, cancellationToken);
    }

    /// <summary>Puts the text of the document at <paramref name="path"/> where it belongs now, moving it from <paramref name="previous"/>'s place.</summary>
    private MirroredDocument Place(string path, ulong version, SourceText text, MirroredDocument? previous)
    {
        _quickActions.Remove(path);
        ulong opening = previous?.Opening ?? _nextOpening++;
        DocumentId[] inSolution = _solution?.GetDocumentIdsWithFilePath(path).ToArray() ?? [];
        if (inSolution.Length > 0 && _solution is not null)
        {
            if (previous is { IsLoose: true })
            {
                _looseSolution = _looseSolution.RemoveProject(previous.Id.ProjectId);
            }
            // Opening a file seldom changes its text. A solution with another text object would make Roslyn work out everything anew that depends on
            // the file, in every project that needs its project.
            Solution current = _solution;
            if (!inSolution.All(id => current.GetDocument(id) is { } known && ReadTextOf(known) is { } knownText && knownText.ContentEquals(text)))
            {
                _solution = current.WithDocumentText(inSolution, text);
                _knownCounts.FollowEdit(current, _solution, inSolution);
            }
            return new MirroredDocument(version, text, inSolution[0], IsLoose: false, opening);
        }
        if (previous is { IsLoose: true } && _looseSolution.GetDocument(previous.Id) is not null)
        {
            _looseSolution = _looseSolution.WithDocumentText(previous.Id, text);
            return new MirroredDocument(version, text, previous.Id, IsLoose: true, opening);
        }
        ProjectId projectId = ProjectId.CreateNewId(path);
        DocumentId documentId = DocumentId.CreateNewId(projectId, path);
        ProjectInfo project = ProjectInfo.Create(projectId, VersionStamp.Create(), Path.GetFileNameWithoutExtension(path), Path.GetFileNameWithoutExtension(path), LanguageNames.CSharp,
            parseOptions: new CSharpParseOptions(LanguageVersion.Preview));
        _looseSolution = _looseSolution.AddProject(project).AddDocument(documentId, Path.GetFileName(path), text, filePath: path);
        if (Path.GetExtension(path).Equals(".csx", StringComparison.OrdinalIgnoreCase))
        {
            // The syntax of a script is another one (DIAG-009).
            _looseSolution = _looseSolution.WithDocumentSourceCodeKind(documentId, SourceCodeKind.Script);
        }
        return new MirroredDocument(version, text, documentId, IsLoose: true, opening);
    }

    /// <summary>Adds the file at <paramref name="path"/> to the project at <paramref name="projectPath"/>, where it is missing.</summary>
    /// <returns>Whether the solution changed.</returns>
    private bool AddSourceFileLocked(string projectPath, string path)
    {
        if (_solution is null)
        {
            return false;
        }
        HashSet<ProjectId> holders = [.. _solution.GetDocumentIdsWithFilePath(path).Select(documentId => documentId.ProjectId)];
        // A project with several target frameworks is one project for each of them here.
        Project[] targets = [.. _solution.Projects.Where(project => ProjectPath.Comparer.Equals(project.FilePath, projectPath) && !holders.Contains(project.Id))];
        foreach (Project target in targets)
        {
            DocumentId documentId = DocumentId.CreateNewId(target.Id, path);
            _solution = _solution.AddDocument(DocumentInfo.Create(documentId, Path.GetFileName(path), loader: new FileTextLoader(path, defaultEncoding: null), filePath: path));
        }
        return targets.Length > 0;
    }

    private void RemoveLocked(string path, MirroredDocument document)
    {
        _documents.Remove(path);
        _completionLists.Remove(path);
        _inputCompletionLists.Remove(path);
        _quickActions.Remove(path);
        StopWarmUpLocked(path);
        if (document.IsLoose)
        {
            _looseSolution = _looseSolution.RemoveProject(document.Id.ProjectId);
        }
    }

    /// <summary>
    /// Lets the file at <paramref name="path"/> count again in every project that has it, in place of <paramref name="lastText"/>,
    /// and starts comparing the two. Without <paramref name="lastText"/> the document was not mirrored any more, because a
    /// change did not fit, and the text that the solution still has takes its place.
    /// </summary>
    private void ReturnToFileLocked(string path, SourceText? lastText)
    {
        if (_solution is null)
        {
            return;
        }
        Document[] documents = [.. _solution.GetDocumentIdsWithFilePath(path).Select(_solution.GetDocument).OfType<Document>()];
        // A text that was never loaded is not the frontend's.
        if (documents.Length == 0 || (lastText is null && !documents[0].TryGetText(out lastText)))
        {
            return;
        }
        foreach (Document document in documents)
        {
            GoByFileLocked(document, lastText, declaresNothingWhenGone: false);
        }
    }

    /// <summary>
    /// Lets <paramref name="document"/> of the solution go by its file, which is read anew when it is needed, and has it compared
    /// with <paramref name="knownText"/>, the text that earlier answers went by. Without one no answer did.
    /// </summary>
    private void GoByFileLocked(Document document, SourceText? knownText, bool declaresNothingWhenGone)
    {
        if (_solution is null || document.FilePath is not { } path)
        {
            return;
        }
        if (knownText is not null)
        {
            _lastTexts[document.Id] = knownText;
        }
        ClosedDocumentLoader loader = new(path, _lastTexts.GetValueOrDefault(document.Id), declaresNothingWhenGone);
        // Anything else that changed the solution since then would be lost with the earlier one.
        Solution before = _comparedSolutions is { } compared && ReferenceEquals(compared.After, _solution) ? compared.Before : _solution;
        _solution = _solution.WithDocumentTextLoader(document.Id, loader, PreservationMode.PreserveValue);
        _comparedSolutions = (before, _solution);
        // While a comparison waits, answers may still go by the text it was asked for with. Another object tells that the file has to be read once more.
        SourceText? answeredText = _awaitedComparisons.TryGetValue(document.Id, out AwaitedComparison? awaited) ? awaited.AnsweredText : knownText;
        if (answeredText is null)
        {
            // Nobody compares this file, so nobody would know that the earlier solution still holds.
            _comparedSolutions = null;
            return;
        }
        _awaitedComparisons[document.Id] = new AwaitedComparison(answeredText);
        if (!_isComparing)
        {
            _isComparing = true;
            _comparisons = Task.WhenAll(_comparisons, Task.Run(CompareWithFilesAsync));
        }
    }

    /// <summary>
    /// Compares the documents that wait for it with their files, one after another, and raises <see cref="KnowledgeChanged"/> at
    /// the first that has another text than answers went by. That covers all that wait by then: every one goes by its file
    /// already, so whatever is asked afterwards is answered from the new texts.
    /// </summary>
    private async Task CompareWithFilesAsync()
    {
        while (true)
        {
            DocumentId documentId;
            AwaitedComparison awaited;
            Document? document;
            lock (_lock)
            {
                if (_awaitedComparisons.Count == 0)
                {
                    _isComparing = false;
                    return;
                }
                (documentId, awaited) = _awaitedComparisons.First();
                document = _solution?.GetDocument(documentId);
                if (document is null)
                {
                    _awaitedComparisons.Remove(documentId);
                    continue;
                }
            }
            SourceText text = await document.GetTextAsync().ConfigureAwait(false);
            bool isAnother = !text.ContentEquals(awaited.AnsweredText);
            lock (_lock)
            {
                // It was asked for once more, or closing the solution has told it already.
                if (!_awaitedComparisons.TryGetValue(documentId, out AwaitedComparison? current) || current != awaited)
                {
                    continue;
                }
                if (isAnother)
                {
                    _awaitedComparisons.Clear();
                    _comparedSolutions = null;
                }
                else
                {
                    _awaitedComparisons.Remove(documentId);
                    TakeEarlierSolutionLocked();
                }
            }
            if (isAnother)
            {
                KnowledgeChanged?.Invoke();
            }
        }
    }

    /// <summary>
    /// Goes back to the solution from before the comparisons once every file turned out to have the text known before, unless something else has
    /// changed the solution since. Both say the same, but Roslyn has worked out much about the earlier one.
    /// </summary>
    private void TakeEarlierSolutionLocked()
    {
        if (_awaitedComparisons.Count > 0)
        {
            return;
        }
        if (_comparedSolutions is { } compared && ReferenceEquals(compared.After, _solution))
        {
            _solution = compared.Before;
        }
        _comparedSolutions = null;
    }

    /// <summary>Returns the text of <paramref name="document"/> if anything has read it, without reading it now.</summary>
    private static SourceText? ReadTextOf(Document document)
    {
        // Roslyn may have given up the text of a file while the syntax tree made of it, which has the text too, is still in use.
        return document.TryGetText(out SourceText? text) || (document.TryGetSyntaxTree(out SyntaxTree? tree) && tree.TryGetText(out text)) ? text : null;
    }

    /// <summary>Notes that the solution could not be loaded because of <paramref name="message"/>. What an earlier load brought stays.</summary>
    private EvaluationCompletion.Failed FailToLoad(string message)
    {
        lock (_lock)
        {
            if (_solution is null)
            {
                _reasonWithoutCounts = "The solution could not be loaded, so nobody knows how often something is used.";
            }
        }
        return new EvaluationCompletion.Failed(message);
    }

    /// <summary>Returns why it is not known that something has no uses without <paramref name="projects"/>, or <see langword="null"/> when there are none.</summary>
    private static string? ReasonWithout(IReadOnlyList<string> projects)
    {
        const int NamedCount = 5;
        if (projects.Count == 0)
        {
            return null;
        }
        // Agents may read this, so it names no folder.
        string names = string.Join(", ", projects.Take(NamedCount).Select(Path.GetFileName));
        string others = projects.Count > NamedCount ? $" and {projects.Count - NamedCount} more" : "";
        return $"These projects could not be loaded, so nobody knows how often something is used: {names}{others}.";
    }

    private void CloseSolutionLocked()
    {
        _reasonWithoutCounts = null;
        foreach (string path in _warmUps.Keys.ToArray())
        {
            StopWarmUpLocked(path);
        }
        _solutionWorkspace?.Dispose();
        _solutionWorkspace = null;
        _solution = null;
        _listedDeclarations = null;
        _lastTexts.Clear();
        _awaitedComparisons.Clear();
        _comparedSolutions = null;
        _knownCounts.Clear();
        _nameReading?.Cancel();
        _nameReading?.Dispose();
        _nameReading = null;
    }

    /// <summary>
    /// Starts reading which names the files of <paramref name="solution"/> have, so that the first count does not wait for it (REFHINT-018). It gives
    /// way to everything that somebody waits for, and ends when the solution is closed.
    /// </summary>
    private void StartReadingNamesLocked(Solution solution)
    {
        CancellationTokenSource reading = new();
        CancellationToken cancellationToken = reading.Token;
        _nameReading = reading;
        _ = Task.Run(ReadNamesAsync, CancellationToken.None);

        async Task ReadNamesAsync()
        {
            try
            {
                await _nameReadingWork
                    .RunAheadAsync(
                        giveWayToken => _backgroundWork.RunAheadAsync(stopToken => LanguagePreparation.ReadNamesAsync(solution, stopToken), giveWayToken),
                        cancellationToken)
                    .ConfigureAwait(false);
            }
            catch (Exception exception) when (exception is not OperationCanceledException)
            {
                // Nobody asked for this work. A request that fails the same way answers with the failure.
                await Console.Error.WriteLineAsync($"The names in the files of the solution were not read ahead: {exception.Message}").ConfigureAwait(false);
            }
            catch (OperationCanceledException)
            {
                // The solution was closed.
            }
        }
    }

    /// <summary>Loads the code that colors. A failure is told only in the diagnostics, since a request that fails the same way answers with it.</summary>
    private static async Task LoadClassificationAsync()
    {
        try
        {
            await LanguagePreparation.LoadClassificationAsync(CancellationToken.None).ConfigureAwait(false);
        }
        catch (Exception exception)
        {
            await Console.Error.WriteLineAsync($"The code that colors was not loaded ahead: {exception.Message}").ConfigureAwait(false);
        }
    }

    /// <summary>
    /// Starts preparing the open document at <paramref name="path"/> for completion, as <paramref name="document"/> places
    /// it, in place of any preparation started before for that path (COMPLETION-181).
    /// </summary>
    private void StartWarmUpLocked(string path, MirroredDocument document)
    {
        StopWarmUpLocked(path);
        Document? roslynDocument = (document.IsLoose ? _looseSolution : _solution)?.GetDocument(document.Id);
        if (roslynDocument is null)
        {
            return;
        }
        CancellationTokenSource warmUp = new();
        CancellationToken cancellationToken = warmUp.Token;
        _warmUps[path] = warmUp;
        _ = Task.Run(() => WarmUpAsync(path, roslynDocument, warmUp, cancellationToken), CancellationToken.None);
    }

    /// <summary>
    /// Stops the preparation of the document at <paramref name="path"/>, if one is running. Whoever takes a preparation
    /// out of <see cref="_warmUps"/> disposes of its cancellation, so it is never cancelled once disposed.
    /// </summary>
    private void StopWarmUpLocked(string path)
    {
        if (_warmUps.Remove(path, out CancellationTokenSource? warmUp))
        {
            warmUp.Cancel();
            warmUp.Dispose();
        }
    }

    /// <summary>
    /// Prepares <paramref name="document"/> for completion: computes its semantic model, so that the project's
    /// compilation, which the document's later versions start from, and the references' symbols are ready, and, the
    /// first time, loads Roslyn's completion (<see cref="LoadCompletionAsync"/>). It holds no lock while Roslyn works, so
    /// a request for the document runs beside it and shares what it has computed, never waiting for it to end. A failure
    /// is not reported: the frontend did not ask for this work, and a request that fails the same way answers with the
    /// failure.
    /// </summary>
    private async Task WarmUpAsync(string path, Document document, CancellationTokenSource warmUp, CancellationToken cancellationToken)
    {
        try
        {
            await document.GetSemanticModelAsync(cancellationToken).ConfigureAwait(false);
            bool isCompletionLoaded;
            lock (_lock)
            {
                isCompletionLoaded = _isCompletionLoaded;
            }
            if (!isCompletionLoaded)
            {
                await LoadCompletionAsync(document.Project.MetadataReferences, cancellationToken).ConfigureAwait(false);
                lock (_lock)
                {
                    _isCompletionLoaded = true;
                }
            }
        }
        catch (Exception)
        {
            // Dropped on purpose: see the summary.
        }
        finally
        {
            lock (_lock)
            {
                if (_warmUps.TryGetValue(path, out CancellationTokenSource? current) && current == warmUp)
                {
                    _warmUps.Remove(path);
                    warmUp.Dispose();
                }
            }
        }
    }

    /// <summary>
    /// Asks Roslyn for the list a user invokes and the list a typed letter opens, in a method body of a scratch
    /// workspace with <paramref name="references"/>, and drops them, so that Roslyn's completion code is loaded and
    /// compiled before the first list the frontend asks for. These lists move items that the list the frontend is showing
    /// has too, which <see cref="TryGetLatestEntry"/> makes harmless.
    /// </summary>
    private static async Task LoadCompletionAsync(IEnumerable<MetadataReference> references, CancellationToken cancellationToken)
    {
        const string Text = "class WarmUp\n{\n    void Method()\n    {\n        \n    }\n}\n";
        int position = Text.IndexOf("        \n", StringComparison.Ordinal) + "        ".Length;
        using AdhocWorkspace scratch = new(RoslynServices.ForWorkspaces);
        ProjectInfo project = ProjectInfo.Create(ProjectId.CreateNewId(), VersionStamp.Create(), "WarmUp", "WarmUp", LanguageNames.CSharp, metadataReferences: references);
        Document document = scratch.AddProject(project).AddDocument("WarmUp.cs", Text);
        if (CompletionService.GetService(document) is not { } service)
        {
            return;
        }
        await service.GetCompletionsAsync(document, position, Microsoft.CodeAnalysis.Completion.CompletionTrigger.Invoke, cancellationToken: cancellationToken).ConfigureAwait(false);
        SourceText typed = SourceText.From(Text.Insert(position, "a"));
        Microsoft.CodeAnalysis.Completion.CompletionTrigger letter = Microsoft.CodeAnalysis.Completion.CompletionTrigger.CreateInsertionTrigger('a');
        if (service.ShouldTriggerCompletion(typed, position + 1, letter))
        {
            await service.GetCompletionsAsync(document.WithText(typed), position + 1, letter, cancellationToken: cancellationToken).ConfigureAwait(false);
        }
    }

    /// <summary>
    /// Asks Roslyn for the list at <paramref name="position"/> of <paramref name="document"/>, or returns <see langword="null"/>
    /// when what was typed opens none there.
    /// </summary>
    private static async Task<CompletionList?> ListAsync(Document document, int position, CompletionTrigger trigger, CancellationToken cancellationToken)
    {
        CompletionService service = CompletionService.GetService(document) ?? throw new InvalidOperationException("the document's language offers no completion");
        Microsoft.CodeAnalysis.Completion.CompletionTrigger roslynTrigger = Microsoft.CodeAnalysis.Completion.CompletionTrigger.Invoke;
        if (trigger is CompletionTrigger.Typed { Character: var typed })
        {
            // Roslyn triggers on one UTF-16 code unit; a character outside the BMP opens no list.
            if (typed.Length != 1)
            {
                return null;
            }
            roslynTrigger = Microsoft.CodeAnalysis.Completion.CompletionTrigger.CreateInsertionTrigger(typed[0]);
            SourceText text = await document.GetTextAsync(cancellationToken).ConfigureAwait(false);
            if (!service.ShouldTriggerCompletion(text, position, roslynTrigger))
            {
                return null;
            }
        }
        return await service.GetCompletionsAsync(document, position, roslynTrigger, cancellationToken: cancellationToken).ConfigureAwait(false);
    }

    /// <summary>
    /// Keeps <paramref name="list"/> in <paramref name="lists"/> as the latest one of the document at <paramref name="path"/>, and
    /// returns its entries: what <paramref name="entryOf"/> makes of each item, without those it makes nothing of.
    /// </summary>
    private IReadOnlyList<CompletionEntry> KeepList(
        Dictionary<string, LatestCompletionList> lists,
        string path,
        ulong opening,
        ulong version,
        Document document,
        CompletionList list,
        Func<CompletionItem, uint, CompletionEntry?> entryOf)
    {
        List<CompletionEntry> entries = new(list.ItemsList.Count);
        Dictionary<uint, CompletionItem> items = new(list.ItemsList.Count);
        lock (_lock)
        {
            foreach (CompletionItem item in list.ItemsList)
            {
                if (entryOf(item, _nextCompletionEntryId) is { } entry)
                {
                    items[_nextCompletionEntryId++] = item;
                    entries.Add(entry);
                }
            }
            // A document that was closed meanwhile, also one that is open again, has no list from before (COMPLETION-183).
            if (_documents.TryGetValue(path, out MirroredDocument? current) && current.Opening == opening)
            {
                lists[path] = new LatestCompletionList(version, document, list.Span, items);
            }
        }
        return entries;
    }

    /// <summary>A document the frontend has open.</summary>
    /// <param name="Version">The version of its text.</param>
    /// <param name="Text">Its text.</param>
    /// <param name="Id">Its document, in the solution or in its own loose project.</param>
    /// <param name="IsLoose">Whether it is a loose file.</param>
    // An empty list at the position: nothing is offered there.
    private static CompletionOutcome.Completed Empty(uint position) => new(position, position, [], false);

    /// <summary>
    /// Finds an entry of the latest completion list in <paramref name="lists"/> of the document at <paramref name="path"/>. The returned item is a copy
    /// that nobody else has, with the span of that list: Roslyn shares its items for types that are not imported between
    /// all lists of the process, whatever their workspace, and moves them to the span of the list made last.
    /// </summary>
    private bool TryGetLatestEntry(
        Dictionary<string, LatestCompletionList> lists,
        string path,
        uint entryId,
        [NotNullWhen(true)] out LatestCompletionList? list,
        [NotNullWhen(true)] out CompletionItem? item)
    {
        lock (_lock)
        {
            if (lists.TryGetValue(path, out list) && list.Items.TryGetValue(entryId, out CompletionItem? shared))
            {
                // Only a changed property makes a copy, and only a new list sets the span of its items.
                item = shared.WithIsComplexTextEdit(!shared.IsComplexTextEdit).WithIsComplexTextEdit(shared.IsComplexTextEdit);
                CompletionList.Create(list.Span, [item]);
                return true;
            }
        }
        list = null;
        item = null;
        return false;
    }

    // A document's latest completion list: the version and document it was made for, the span it replaces, and its items by entry id.
    private sealed record LatestCompletionList(ulong Version, Document Document, TextSpan Span, Dictionary<uint, CompletionItem> Items);

    // A list of quick actions by its number; without the list while it is being made.
    private sealed record LatestQuickActions(ulong Number, QuickActionList? List);

    // A comparison of a document with its file that is still to be made: the text that earlier answers went by. Each request for one is an object of its own.
    private sealed class AwaitedComparison(SourceText answeredText)
    {
        public SourceText AnsweredText { get; } = answeredText;
    }

    // An open document. `Opening` stays the same until it is closed, also when its whole text is given anew.
    private sealed record MirroredDocument(ulong Version, SourceText Text, DocumentId Id, bool IsLoose, ulong Opening);
}
