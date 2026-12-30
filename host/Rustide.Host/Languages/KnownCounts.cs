using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// The places where declarations of the solution are used, as they were counted before, so that they are not searched for again while nothing has
/// changed them (REFHINT-017). An edit inside of bodies changes no other document's uses, so after one only the edited documents have to be searched.
/// Whatever else changes the solution makes everything forgotten. Safe to use from several threads at once.
/// </summary>
/// <remarks>
/// The workspace reports its edits with <see cref="FollowEdit"/>. Any other change shows by itself, because the solution is then not the one that is
/// known here.
/// </remarks>
internal sealed class KnownCounts
{
    private readonly Lock _lock = new();
    private readonly Dictionary<CountedName, KnownPlaces> _places = [];
    private readonly Dictionary<CallersName, FoundCallers> _callers = [];
    // The documents that were edited since the first of the places was counted.
    private readonly Dictionary<DocumentId, EditedDocument> _edited = [];
    // The state of the code that the places are of, once the edited documents are searched again.
    private Solution? _solution;
    private int _edition;

    /// <summary>
    /// Returns the name that begins at <paramref name="position"/> as one that keeps its identity while bodies are edited, or <see langword="null"/>
    /// when it is not that of a type or a member.
    /// </summary>
    /// <param name="document">The document.</param>
    /// <param name="position">Where the name begins, in UTF-16 code units.</param>
    /// <param name="limit">The largest number of interest.</param>
    /// <param name="cancellationToken">Cancels the search.</param>
    /// <returns>The name.</returns>
    public static async Task<CountedName?> NameAtAsync(Document document, int position, uint limit, CancellationToken cancellationToken)
    {
        if (await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false) is not CompilationUnitSyntax root)
        {
            return null;
        }
        SyntaxToken name = root.FindToken(position);
        if (name.SpanStart != position || name.Parent is not MemberDeclarationSyntax)
        {
            return null;
        }
        // Edits inside of bodies change neither the number of declarations nor their order. Each has one name at most, and one that contains others
        // has it before them. The statements at the top of a program are a body.
        int ordinal = root
            .DescendantNodes(node => node is CompilationUnitSyntax or BaseNamespaceDeclarationSyntax or BaseTypeDeclarationSyntax)
            .OfType<MemberDeclarationSyntax>()
            .Where(declaration => declaration is not GlobalStatementSyntax)
            .TakeWhile(declaration => declaration.SpanStart <= position)
            .Count();
        return new CountedName(document.Id, ordinal, limit);
    }

    /// <summary>
    /// Returns the name of a member that begins at <paramref name="position"/>, for a search in the projects at <paramref name="projectPaths"/>, or
    /// <see langword="null"/> when it is not that of a type or a member.
    /// </summary>
    /// <param name="document">The document.</param>
    /// <param name="position">Where the name begins, in UTF-16 code units.</param>
    /// <param name="projectPaths">The files of the projects.</param>
    /// <param name="cancellationToken">Cancels the search.</param>
    /// <returns>The name.</returns>
    public static async Task<CallersName?> CallersNameAtAsync(Document document, int position, IReadOnlyList<string> projectPaths, CancellationToken cancellationToken) =>
        await NameAtAsync(document, position, limit: 0, cancellationToken).ConfigureAwait(false) is { } name
            ? new CallersName(name, string.Join('\n', projectPaths.Order(StringComparer.Ordinal)))
            : null;

    /// <summary>Notes that the text of a document was replaced, which made <paramref name="after"/> from <paramref name="before"/>.</summary>
    /// <param name="before">The solution before.</param>
    /// <param name="after">The solution with the new text.</param>
    /// <param name="documentIds">The document, in every project that has it.</param>
    public void FollowEdit(Solution before, Solution after, IReadOnlyList<DocumentId> documentIds)
    {
        lock (_lock)
        {
            if (!ReferenceEquals(_solution, before))
            {
                return;
            }
            _edition++;
            foreach (DocumentId documentId in documentIds)
            {
                if (_edited.TryGetValue(documentId, out EditedDocument? edited))
                {
                    _edited[documentId] = edited with { Edition = _edition };
                }
                else if (before.GetDocument(documentId) is { } document && document.TryGetSyntaxTree(out SyntaxTree? tree))
                {
                    _edited[documentId] = new EditedDocument(tree, _edition, CheckedEdition: 0);
                }
                else
                {
                    // Nobody knows what the edit has changed.
                    ClearLocked();
                    return;
                }
            }
            _solution = after;
        }
    }

    /// <summary>
    /// Returns what is known of <paramref name="name"/> in <paramref name="solution"/>, or <see langword="null"/> when it has to be counted anew.
    /// </summary>
    /// <param name="solution">The solution to count in.</param>
    /// <param name="name">The name.</param>
    /// <param name="cancellationToken">Cancels the search.</param>
    /// <returns>The places outside of the documents that have to be searched again, and those documents.</returns>
    public async Task<KnownPart?> FindAsync(Solution solution, CountedName name, CancellationToken cancellationToken)
    {
        (KeyValuePair<DocumentId, EditedDocument>[] Edited, KnownPlaces Known)? found =
            await FindKeptAsync(solution, () => _places.GetValueOrDefault(name), cancellationToken).ConfigureAwait(false);
        if (found is not var (edited, known))
        {
            return null;
        }
        ImmutableHashSet<Document> outdated = OutdatedSince(solution, edited, known.Edition);
        ImmutableDictionary<string, int> others = known.CountByPath.RemoveRange(outdated.Select(document => document.FilePath).OfType<string>());
        // Where the search was stopped early, only what it had found by then is known. More than the limit stay more, fewer say nothing.
        return known.HasMore && others.Values.Sum() <= name.Limit ? null : new KnownPart(others, known.HasMore, outdated);
    }

    /// <summary>
    /// Returns what is known of the methods that use <paramref name="name"/> in <paramref name="solution"/>, or <see langword="null"/> when they have to
    /// be found anew.
    /// </summary>
    /// <param name="solution">The solution to search in.</param>
    /// <param name="name">The name with the projects searched.</param>
    /// <param name="cancellationToken">Cancels the search.</param>
    /// <returns>The methods outside of the documents that have to be searched again, and those documents.</returns>
    public async Task<KnownCallers?> FindCallersAsync(Solution solution, CallersName name, CancellationToken cancellationToken)
    {
        (KeyValuePair<DocumentId, EditedDocument>[] Edited, FoundCallers Known)? found =
            await FindKeptAsync(solution, () => _callers.GetValueOrDefault(name), cancellationToken).ConfigureAwait(false);
        if (found is not var (edited, known))
        {
            return null;
        }
        ImmutableHashSet<Document> outdated = OutdatedSince(solution, edited, known.Edition);
        return new KnownCallers(known.CallersByPath.RemoveRange(outdated.Select(document => document.FilePath).OfType<string>()), outdated);
    }

    /// <summary>
    /// Returns what <paramref name="keptOf"/> finds under the lock with the documents that were edited, once all their edits are known to be inside of
    /// bodies; or <see langword="null"/> when nothing is kept for <paramref name="solution"/>.
    /// </summary>
    private async Task<(KeyValuePair<DocumentId, EditedDocument>[] Edited, TKept Kept)?> FindKeptAsync<TKept>(
        Solution solution,
        Func<TKept?> keptOf,
        CancellationToken cancellationToken)
        where TKept : class
    {
        KeyValuePair<DocumentId, EditedDocument>[] edited;
        TKept? known;
        lock (_lock)
        {
            if (!ReferenceEquals(_solution, solution))
            {
                return null;
            }
            edited = [.. _edited];
            known = keptOf();
        }
        foreach ((DocumentId documentId, EditedDocument document) in edited)
        {
            if (document.CheckedEdition == document.Edition)
            {
                continue;
            }
            SyntaxTree? tree = solution.GetDocument(documentId) is { } current ? await current.GetSyntaxTreeAsync(cancellationToken).ConfigureAwait(false) : null;
            bool isInsideBodies = tree is not null && SyntaxFactory.AreEquivalent(document.Before, tree, topLevel: true);
            lock (_lock)
            {
                if (!ReferenceEquals(_solution, solution))
                {
                    return null;
                }
                if (!isInsideBodies)
                {
                    ClearLocked();
                    return null;
                }
                _edited[documentId] = document with { CheckedEdition = document.Edition };
            }
        }
        return known is null ? null : (edited, known);
    }

    private static ImmutableHashSet<Document> OutdatedSince(Solution solution, KeyValuePair<DocumentId, EditedDocument>[] edited, int edition) =>
        [.. edited.Where(item => item.Value.Edition > edition).Select(item => solution.GetDocument(item.Key)).OfType<Document>()];

    /// <summary>Keeps what was counted for <paramref name="name"/> in <paramref name="solution"/>, after <see cref="FindAsync"/> was asked about it there.</summary>
    /// <param name="solution">The solution that was searched, which is still the current one.</param>
    /// <param name="name">The name.</param>
    /// <param name="countByPath">How many places each file has.</param>
    /// <param name="hasMore">Whether there are more places than the limit, not all of which are among them.</param>
    public void Keep(Solution solution, CountedName name, ImmutableDictionary<string, int> countByPath, bool hasMore)
    {
        lock (_lock)
        {
            BeginLocked(solution);
            _places[name] = new KnownPlaces(countByPath, hasMore, _edition);
        }
    }

    /// <summary>Keeps the methods found for <paramref name="name"/> in <paramref name="solution"/>, after <see cref="FindCallersAsync"/> was asked about it there.</summary>
    /// <param name="solution">The solution that was searched, which is still the current one.</param>
    /// <param name="name">The name with the projects searched.</param>
    /// <param name="callersByPath">The methods in each file.</param>
    public void KeepCallers(Solution solution, CallersName name, ImmutableDictionary<string, ImmutableArray<CallingMethod>> callersByPath)
    {
        lock (_lock)
        {
            BeginLocked(solution);
            _callers[name] = new FoundCallers(callersByPath, _edition);
        }
    }

    /// <summary>Forgets everything.</summary>
    public void Clear()
    {
        lock (_lock)
        {
            ClearLocked();
        }
    }

    private void BeginLocked(Solution solution)
    {
        if (!ReferenceEquals(_solution, solution))
        {
            ClearLocked();
            _solution = solution;
        }
    }

    private void ClearLocked()
    {
        _places.Clear();
        _callers.Clear();
        _edited.Clear();
        _solution = null;
    }

    /// <summary>The name of a type or a member, for one limit.</summary>
    /// <param name="DocumentId">The document that declares it.</param>
    /// <param name="Ordinal">The number of declarations that begin in the document up to it.</param>
    /// <param name="Limit">The largest number of interest.</param>
    internal sealed record CountedName(DocumentId DocumentId, int Ordinal, uint Limit);

    /// <summary>The name of a member whose callers were looked for in some projects.</summary>
    /// <param name="Name">The name.</param>
    /// <param name="Projects">The files of the projects, in order, one in a line.</param>
    internal sealed record CallersName(CountedName Name, string Projects);

    /// <summary>What is still known of the methods that use a member after edits.</summary>
    /// <param name="CallersByPath">The methods in each file, without those of the outdated documents.</param>
    /// <param name="Outdated">The documents that have to be searched again.</param>
    internal sealed record KnownCallers(ImmutableDictionary<string, ImmutableArray<CallingMethod>> CallersByPath, ImmutableHashSet<Document> Outdated);

    /// <summary>What is still known of a name after edits.</summary>
    /// <param name="CountByPath">How many places each file has, without those of the outdated documents.</param>
    /// <param name="HasMore">Whether there are more places than the limit, whatever the outdated documents have.</param>
    /// <param name="Outdated">The documents that have to be searched again.</param>
    internal sealed record KnownPart(ImmutableDictionary<string, int> CountByPath, bool HasMore, ImmutableHashSet<Document> Outdated);

    /// <summary>The methods that used a member when they were looked for.</summary>
    private sealed record FoundCallers(ImmutableDictionary<string, ImmutableArray<CallingMethod>> CallersByPath, int Edition);

    /// <summary>The places of a name when it was counted.</summary>
    private sealed record KnownPlaces(ImmutableDictionary<string, int> CountByPath, bool HasMore, int Edition);

    /// <summary>A document that was edited: its syntax before the first edit, when the last edit was, and up to which one the edits are known to be inside of bodies.</summary>
    private sealed record EditedDocument(SyntaxTree Before, int Edition, int CheckedEdition);
}
