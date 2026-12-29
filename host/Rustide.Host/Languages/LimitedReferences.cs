using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.FindSymbols;

namespace Rustide.Host.Languages;

/// <summary>
/// The places where a symbol is used, taken in while Roslyn finds them. Each counts once, and as soon as there are more than a
/// limit the search is stopped. Places in generated code that is in no file do not count.
/// </summary>
/// <typeparam name="TPlace">What tells one place from another.</typeparam>
/// <param name="limit">The number of places that is enough.</param>
/// <param name="comparer">Compares places.</param>
/// <param name="enough">Cancelled as soon as there are more places than <paramref name="limit"/>.</param>
internal abstract class LimitedReferences<TPlace>(uint limit, IEqualityComparer<TPlace> comparer, CancellationTokenSource enough) : IFindReferencesProgress
    where TPlace : struct
{
    private readonly Lock _lock = new();
    private readonly HashSet<TPlace> _places = new(comparer);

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

    /// <summary>Returns the places found. When there are more than the limit, some may be missing.</summary>
    /// <returns>A copy of them.</returns>
    protected TPlace[] FoundPlaces()
    {
        lock (_lock)
        {
            return [.. _places];
        }
    }

    /// <inheritdoc/>
    public void OnReferenceFound(ISymbol symbol, ReferenceLocation location)
    {
        if (location.Document is SourceGeneratedDocument || location.Document.FilePath is not { } path || PlaceOf(path, location) is not { } place)
        {
            return;
        }
        lock (_lock)
        {
            if (HasMore || !_places.Add(place))
            {
                return;
            }
            if (_places.Count <= limit)
            {
                OnPlaceFound(symbol, location);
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
    public virtual void OnDefinitionFound(ISymbol symbol)
    {
    }

    /// <inheritdoc/>
    public void ReportProgress(int current, int maximum)
    {
    }

    /// <summary>Returns what tells <paramref name="location"/> in the file at <paramref name="path"/> from other places, or <see langword="null"/> when it does not count.</summary>
    /// <param name="path">The path of the file.</param>
    /// <param name="location">What Roslyn found.</param>
    /// <returns>The place.</returns>
    protected abstract TPlace? PlaceOf(string path, ReferenceLocation location);

    /// <summary>Takes note of a place within the limit that was not found before. Called for one place at a time.</summary>
    /// <param name="symbol">The symbol it uses.</param>
    /// <param name="location">What Roslyn found.</param>
    protected virtual void OnPlaceFound(ISymbol symbol, ReferenceLocation location)
    {
    }
}
