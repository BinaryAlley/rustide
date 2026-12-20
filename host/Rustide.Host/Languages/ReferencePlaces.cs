using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.FindSymbols;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Evaluation;

namespace Rustide.Host.Languages;

/// <summary>
/// The places where a symbol is used, collected while Roslyn finds them (REFHINT-020). Each place in a file counts once,
/// however many projects have the file; places in generated code that is in no file, and places where the symbol is not
/// written, do not count.
/// </summary>
/// <param name="limit">The number of places that is enough.</param>
/// <param name="enough">Cancelled as soon as there are more places than <paramref name="limit"/>.</param>
internal sealed class ReferencePlaces(uint limit, CancellationTokenSource enough) : IFindReferencesProgress
{
    private readonly Lock _lock = new();
    private readonly HashSet<(string Path, TextSpan Span)> _places = new(PlaceComparer.Instance);

    /// <summary>Whether more places than the limit were found.</summary>
    public bool HasMore { get; private set; }

    /// <summary>The number of places found, at most the limit.</summary>
    public uint Count
    {
        get
        {
            lock (_lock)
            {
                return Math.Min((uint)_places.Count, limit);
            }
        }
    }

    /// <inheritdoc/>
    public void OnReferenceFound(ISymbol symbol, ReferenceLocation location)
    {
        if (location.IsImplicit || location.Document is SourceGeneratedDocument || location.Document.FilePath is not { } path)
        {
            return;
        }
        lock (_lock)
        {
            if (HasMore || !_places.Add((path, location.Location.SourceSpan)) || _places.Count <= limit)
            {
                return;
            }
            HasMore = true;
        }
        enough.Cancel();
    }

    /// <inheritdoc/>
    public void OnStarted()
    {
    }

    /// <inheritdoc/>
    public void OnCompleted()
    {
    }

    /// <inheritdoc/>
    public void OnFindInDocumentStarted(Document document)
    {
    }

    /// <inheritdoc/>
    public void OnFindInDocumentCompleted(Document document)
    {
    }

    /// <inheritdoc/>
    public void OnDefinitionFound(ISymbol symbol)
    {
    }

    /// <inheritdoc/>
    public void ReportProgress(int current, int maximum)
    {
    }

    /// <summary>Compares places by their file, as the file system compares paths, and their span.</summary>
    private sealed class PlaceComparer : IEqualityComparer<(string Path, TextSpan Span)>
    {
        public static readonly PlaceComparer Instance = new();

        public bool Equals((string Path, TextSpan Span) first, (string Path, TextSpan Span) second) =>
            first.Span == second.Span && ProjectPath.Comparer.Equals(first.Path, second.Path);

        public int GetHashCode((string Path, TextSpan Span) place) => HashCode.Combine(ProjectPath.Comparer.GetHashCode(place.Path), place.Span);
    }
}
