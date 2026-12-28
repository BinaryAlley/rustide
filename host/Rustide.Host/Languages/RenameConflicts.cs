using System.Collections.Concurrent;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.FindSymbols;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Finds what a new name brings into conflict (RENAME-016, RENAME-031), because Roslyn's public call returns a solution without a word about it. It looks at the documents
/// that changed and at those that already had the new name.
/// </summary>
/// <param name="renamed">The solution before and after the rename.</param>
/// <param name="symbol">What was renamed.</param>
/// <param name="newName">Its new name.</param>
/// <param name="asked">The document that the rename started in, whose conflicts come first.</param>
/// <param name="open">The open documents.</param>
internal sealed class RenameConflicts(RenamedSolution renamed, ISymbol symbol, string newName, DocumentId asked, IReadOnlyDictionary<DocumentId, OpenDocument> open)
{
    /// <summary>The largest number of conflicts that are told.</summary>
    private const int MaximumCount = 1_000;

    private readonly Dictionary<DocumentId, RenamedPositions> _positions =
        renamed.Documents.ToDictionary(pair => pair.Key, pair => new RenamedPositions(pair.Value.Edits));

    private readonly ConcurrentDictionary<(DocumentId Document, TextSpan Span), byte> _found = [];

    /// <summary>Finds the conflicts.</summary>
    /// <param name="cancellationToken">Cancels the search.</param>
    /// <returns>The first conflicts, in order and each once, and whether there are more.</returns>
    public async Task<(IReadOnlyList<RenameConflict> Conflicts, bool HasMore)> FindAsync(CancellationToken cancellationToken)
    {
        DocumentId[] changed = [.. renamed.Documents.Where(pair => pair.Value.Edits.Any(edit => edit.Kind == RenamePlaceKind.Code)).Select(pair => pair.Key)];
        await Parallel.ForEachAsync(changed, cancellationToken, async (id, token) => await LookThroughAsync(id, hasToHaveTheName: false, token).ConfigureAwait(false)).ConfigureAwait(false);
        if (IsKnownOutsideItsFile(symbol))
        {
            IEnumerable<DocumentId> others = ProjectsThatMaySee(changed).SelectMany(project => project.DocumentIds).Except(changed);
            await Parallel.ForEachAsync(others, cancellationToken, async (id, token) => await LookThroughAsync(id, hasToHaveTheName: true, token).ConfigureAwait(false)).ConfigureAwait(false);
        }
        RenameConflict[] conflicts =
        [
            .. _found.Keys
                .Select(place => (Path: open.GetValueOrDefault(place.Document)?.Path ?? renamed.Before.GetDocument(place.Document)?.FilePath, place.Document, place.Span))
                .Where(place => place.Path is not null)
                .OrderBy(place => place.Document == asked ? 0 : 1)
                .ThenBy(place => place.Path, StringComparer.Ordinal)
                .ThenBy(place => place.Span)
                .Select(place => new RenameConflict(place.Path ?? "", (uint)place.Span.Start, (uint)place.Span.End))
                .Distinct()
                .Take(MaximumCount + 1),
        ];
        return (conflicts[..Math.Min(conflicts.Length, MaximumCount)], conflicts.Length > MaximumCount);
    }

    /// <summary>Returns whether code in files that do not use <paramref name="symbol"/> could mean it after the rename.</summary>
    private static bool IsKnownOutsideItsFile(ISymbol symbol) =>
        symbol is not (ILocalSymbol or IParameterSymbol or IRangeVariableSymbol or ILabelSymbol or ITypeParameterSymbol or IMethodSymbol { MethodKind: MethodKind.LocalFunction });

    /// <summary>Returns the projects of <paramref name="changed"/>, and those that see them when what was renamed can be seen there.</summary>
    private IEnumerable<Project> ProjectsThatMaySee(IEnumerable<DocumentId> changed)
    {
        HashSet<ProjectId> projects = [.. changed.Select(id => id.ProjectId)];
        bool isSeenInOthers = true;
        for (ISymbol? each = symbol; each is not null and not INamespaceSymbol; each = each.ContainingSymbol)
        {
            isSeenInOthers &= each.DeclaredAccessibility is not (Accessibility.Private or Accessibility.Internal);
        }
        if (isSeenInOthers)
        {
            ProjectDependencyGraph graph = renamed.Before.GetProjectDependencyGraph();
            foreach (ProjectId id in projects.ToArray())
            {
                projects.UnionWith(graph.GetProjectsThatTransitivelyDependOnThisProject(id));
            }
        }
        return projects.Select(renamed.Before.GetProject).OfType<Project>();
    }

    private async Task LookThroughAsync(DocumentId id, bool hasToHaveTheName, CancellationToken cancellationToken)
    {
        if (renamed.Before.GetDocument(id) is not { } before || renamed.After.GetDocument(id) is not { } after)
        {
            return;
        }
        string text = (await before.GetTextAsync(cancellationToken).ConfigureAwait(false)).ToString();
        List<TextSpan> names = await UnchangedNamesAsync(before, text, cancellationToken).ConfigureAwait(false);
        if (hasToHaveTheName && names.Count == 0)
        {
            return;
        }
        RenamedPositions? positions = _positions.GetValueOrDefault(id);
        await LookAtRenamedPlacesAsync(before, after, positions, cancellationToken).ConfigureAwait(false);
        foreach (TextSpan name in names)
        {
            // It has the new name and is not renamed, so it meant something else before.
            if (await SymbolFinder.FindSymbolAtPositionAsync(after, positions?.After(name.Start) ?? name.Start, cancellationToken).ConfigureAwait(false) is { } meant && IsRenamed(meant))
            {
                _found.TryAdd((id, name), 0);
            }
        }
        await LookAtErrorsAsync(before, after, positions, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>Returns the places in the code of <paramref name="document"/> that had the new name already.</summary>
    private async Task<List<TextSpan>> UnchangedNamesAsync(Document document, string text, CancellationToken cancellationToken)
    {
        List<TextSpan> names = [];
        SyntaxNode? root = null;
        string shortest = newName.Length > RenamedName.AttributeEnding.Length && newName.EndsWith(RenamedName.AttributeEnding, StringComparison.Ordinal)
            ? newName[..^RenamedName.AttributeEnding.Length]
            : newName;
        for (int start = text.IndexOf(shortest, StringComparison.Ordinal); start >= 0; start = text.IndexOf(shortest, start + shortest.Length, StringComparison.Ordinal))
        {
            if (start > 0 && SyntaxFacts.IsIdentifierPartCharacter(text[start - 1]))
            {
                continue;
            }
            root ??= await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false);
            if (root is null)
            {
                break;
            }
            SyntaxToken token = root.FindToken(start, findInsideTrivia: true);
            if (token.IsKind(SyntaxKind.IdentifierToken) && token.Span.Contains(start) && new RenamedName(newName).IsWrittenAs(token.ValueText))
            {
                names.Add(token.Span);
            }
        }
        return names;
    }

    /// <summary>Looks for renamed places that no longer mean what was renamed.</summary>
    private async Task LookAtRenamedPlacesAsync(Document before, Document after, RenamedPositions? positions, CancellationToken cancellationToken)
    {
        foreach (RenameEdit edit in renamed.Documents.GetValueOrDefault(before.Id)?.Edits ?? [])
        {
            if (positions is null || edit.Kind != RenamePlaceKind.Code || edit.NameOffset is not { } offset)
            {
                continue;
            }
            ISymbol? meant = await SymbolFinder.FindSymbolAtPositionAsync(after, positions.After(edit.Span.Start) + offset, cancellationToken).ConfigureAwait(false);
            bool isConflict = meant is null
                ? await SymbolFinder.FindSymbolAtPositionAsync(before, edit.Span.Start, cancellationToken).ConfigureAwait(false) is not null
                : !IsRenamed(meant);
            if (isConflict)
            {
                _found.TryAdd((before.Id, edit.Span), 0);
            }
        }
    }

    /// <summary>Looks for errors that were not there before. What an error says may change with the name, so its place and its number count.</summary>
    private async Task LookAtErrorsAsync(Document before, Document after, RenamedPositions? positions, CancellationToken cancellationToken)
    {
        if (await after.GetSemanticModelAsync(cancellationToken).ConfigureAwait(false) is not { } model)
        {
            return;
        }
        Diagnostic[] errors = [.. ErrorsIn(model, cancellationToken)];
        if (errors.Length == 0 || await before.GetSemanticModelAsync(cancellationToken).ConfigureAwait(false) is not { } earlier)
        {
            return;
        }
        HashSet<(string Id, TextSpan Span)> known = [.. ErrorsIn(earlier, cancellationToken).Select(error => (error.Id, error.Location.SourceSpan))];
        foreach (Diagnostic error in errors)
        {
            TextSpan span = error.Location.SourceSpan;
            TextSpan old = positions?.Before(span) ?? span;
            if (known.Contains((error.Id, old)))
            {
                continue;
            }
            _found.TryAdd((before.Id, old), 0);
            foreach (Location other in NamesakesOf(model, span, cancellationToken))
            {
                if (renamed.After.GetDocumentId(other.SourceTree) is { } holder && renamed.Before.GetDocument(holder) is not null)
                {
                    _found.TryAdd((holder, _positions.GetValueOrDefault(holder)?.Before(other.SourceSpan) ?? other.SourceSpan), 0);
                }
            }
        }
    }

    private static IEnumerable<Diagnostic> ErrorsIn(SemanticModel model, CancellationToken cancellationToken) => model.GetDiagnostics(cancellationToken: cancellationToken)
        .Where(diagnostic => diagnostic.Severity == DiagnosticSeverity.Error && !diagnostic.IsSuppressed && diagnostic.Location.SourceTree == model.SyntaxTree);

    /// <summary>
    /// Returns where the others are declared that have the name which is declared at <paramref name="span"/>, none when nothing is declared there. The compiler tells only the later one
    /// of two that have the same name.
    /// </summary>
    private static IEnumerable<Location> NamesakesOf(SemanticModel model, TextSpan span, CancellationToken cancellationToken)
    {
        SyntaxToken token = model.SyntaxTree.GetRoot(cancellationToken).FindToken(span.Start);
        if (token.Span != span || token.Parent is not { } declaration || model.GetDeclaredSymbol(declaration, cancellationToken) is not { } declared)
        {
            return [];
        }
        IEnumerable<ISymbol> namesakes = declared.ContainingSymbol is INamespaceOrTypeSymbol container
            ? container.GetMembers(declared.Name).Where(member => declared is not IMethodSymbol method || member is not IMethodSymbol other || HaveSameParameters(method, other))
            : model.LookupSymbols(span.Start, name: declared.Name).Where(local => SymbolEqualityComparer.Default.Equals(local.ContainingSymbol, declared.ContainingSymbol));
        return namesakes.SelectMany(namesake => namesake.Locations).Where(location => location.IsInSource);
    }

    private static bool HaveSameParameters(IMethodSymbol first, IMethodSymbol second) =>
        first.Parameters.Select(parameter => parameter.Type).SequenceEqual(second.Parameters.Select(parameter => parameter.Type), SymbolEqualityComparer.Default);

    /// <summary>Returns whether <paramref name="meant"/>, a symbol after the rename, is declared at a place that was renamed.</summary>
    private bool IsRenamed(ISymbol meant) => RenameTarget.Renamed(meant).Locations.Any(location =>
        location.IsInSource
        && renamed.After.GetDocumentId(location.SourceTree) is { } id
        && _positions.TryGetValue(id, out RenamedPositions? positions)
        && positions.HasNameAt(location.SourceSpan.Start));
}

/// <summary>Where the positions of a text are after the edits of a rename, and the other way round.</summary>
internal sealed class RenamedPositions
{
    private readonly IReadOnlyList<RenameEdit> _edits;
    // Where each edit begins after the rename, in order.
    private readonly int[] _starts;
    private readonly HashSet<int> _names = [];

    /// <summary>Takes the edits of a text.</summary>
    /// <param name="edits">The edits, in order and not overlapping.</param>
    public RenamedPositions(IReadOnlyList<RenameEdit> edits)
    {
        _edits = edits;
        _starts = new int[edits.Count];
        int moved = 0;
        for (int index = 0; index < edits.Count; index++)
        {
            _starts[index] = edits[index].Span.Start + moved;
            moved += edits[index].Text.Length - edits[index].Span.Length;
            if (edits[index].NameOffset is { } offset)
            {
                _names.Add(_starts[index] + offset);
            }
        }
    }

    /// <summary>Returns whether a new name begins at <paramref name="position"/>.</summary>
    /// <param name="position">A position after the rename.</param>
    /// <returns>Whether one does.</returns>
    public bool HasNameAt(int position) => _names.Contains(position);

    /// <summary>Returns where <paramref name="position"/> is after the rename. The beginning of an edit stays its beginning.</summary>
    /// <param name="position">A position before the rename, at the beginning of an edit or in none.</param>
    /// <returns>The position after it.</returns>
    public int After(int position)
    {
        (int low, int high) = (0, _edits.Count);
        while (low < high)
        {
            int middle = (low + high) / 2;
            if (_edits[middle].Span.Start < position || (_edits[middle].Span.IsEmpty && _edits[middle].Span.Start == position))
            {
                low = middle + 1;
            }
            else
            {
                high = middle;
            }
        }
        return low == 0 ? position : position + _starts[low - 1] + _edits[low - 1].Text.Length - _edits[low - 1].Span.End;
    }

    /// <summary>Returns where <paramref name="span"/> was before the rename. An end in the text of an edit was that end of what the edit replaced.</summary>
    /// <param name="span">A part of the text after the rename.</param>
    /// <returns>The part before it.</returns>
    public TextSpan Before(TextSpan span)
    {
        int start = Before(span.Start, isEnd: false);
        return TextSpan.FromBounds(start, Math.Max(start, Before(span.End, isEnd: true)));
    }

    private int Before(int position, bool isEnd)
    {
        int index = Array.BinarySearch(_starts, position);
        // Of edits at the same place the last counts.
        index = index >= 0 ? index : ~index - 1;
        while (index + 1 < _starts.Length && _starts[index + 1] == position)
        {
            index++;
        }
        if (index < 0)
        {
            return position;
        }
        RenameEdit edit = _edits[index];
        int end = _starts[index] + edit.Text.Length;
        if (position == _starts[index])
        {
            return edit.Span.Start;
        }
        return position < end ? (isEnd ? edit.Span.End : edit.Span.Start) : position - end + edit.Span.End;
    }
}
