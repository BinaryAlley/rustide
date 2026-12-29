using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Rustide.Host.Evaluation;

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
        KeyValuePair<DocumentId, EditedDocument>[] edited;
        KnownPlaces? known;
        lock (_lock)
        {
            if (!ReferenceEquals(_solution, solution))
            {
                return null;
            }
            edited = [.. _edited];
            known = _places.GetValueOrDefault(name);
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
        if (known is null)
        {
            return null;
        }
        ImmutableHashSet<Document> outdated =
            [.. edited.Where(item => item.Value.Edition > known.Edition).Select(item => solution.GetDocument(item.Key)).OfType<Document>()];
        ImmutableDictionary<string, int> others = known.CountByPath.RemoveRange(outdated.Select(document => document.FilePath).OfType<string>());
        // Where the search was stopped early, only what it had found by then is known. More than the limit stay more, fewer say nothing.
        return known.HasMore && others.Values.Sum() <= name.Limit ? null : new KnownPart(others, known.HasMore, outdated);
    }

    /// <summary>Keeps what was counted for <paramref name="name"/> in <paramref name="solution"/>, after <see cref="FindAsync"/> was asked about it there.</summary>
    /// <param name="solution">The solution that was searched, which is still the current one.</param>
    /// <param name="name">The name.</param>
    /// <param name="countByPath">How many places each file has.</param>
    /// <param name="hasMore">Whether there are more places than the limit, not all of which are among them.</param>
    public void Keep(Solution solution, CountedName name, ImmutableDictionary<string, int> countByPath, bool hasMore)
    {
        lock (_lock)
        {
            if (!ReferenceEquals(_solution, solution))
            {
                ClearLocked();
                _solution = solution;
            }
            _places[name] = new KnownPlaces(countByPath, hasMore, _edition);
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

    private void ClearLocked()
    {
        _places.Clear();
        _edited.Clear();
        _solution = null;
    }

    /// <summary>The name of a type or a member, for one limit.</summary>
    /// <param name="DocumentId">The document that declares it.</param>
    /// <param name="Ordinal">The number of declarations that begin in the document up to it.</param>
    /// <param name="Limit">The largest number of interest.</param>
    internal sealed record CountedName(DocumentId DocumentId, int Ordinal, uint Limit);

    /// <summary>What is still known of a name after edits.</summary>
    /// <param name="CountByPath">How many places each file has, without those of the outdated documents.</param>
    /// <param name="HasMore">Whether there are more places than the limit, whatever the outdated documents have.</param>
    /// <param name="Outdated">The documents that have to be searched again.</param>
    internal sealed record KnownPart(ImmutableDictionary<string, int> CountByPath, bool HasMore, ImmutableHashSet<Document> Outdated);

    /// <summary>The places of a name when it was counted.</summary>
    private sealed record KnownPlaces(ImmutableDictionary<string, int> CountByPath, bool HasMore, int Edition);

    /// <summary>A document that was edited: its syntax before the first edit, when the last edit was, and up to which one the edits are known to be inside of bodies.</summary>
    private sealed record EditedDocument(SyntaxTree Before, int Edition, int CheckedEdition);
}
