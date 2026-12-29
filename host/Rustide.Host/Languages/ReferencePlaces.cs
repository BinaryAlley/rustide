using Microsoft.CodeAnalysis.FindSymbols;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Evaluation;

namespace Rustide.Host.Languages;

/// <summary>
/// The places where a symbol is used, counted while Roslyn finds them (REFHINT-020). Each place in a file counts once, however
/// many projects have the file.
/// </summary>
/// <param name="limit">The number of places that is enough.</param>
/// <param name="enough">Cancelled as soon as there are more places than <paramref name="limit"/>.</param>
internal sealed class ReferencePlaces(uint limit, CancellationTokenSource enough)
    : LimitedReferences<(string Path, TextSpan Span)>(limit, ReferencePlaces.PlaceComparer.Instance, enough)
{
    /// <summary>Returns how many places each file has among those found.</summary>
    /// <returns>The files with their numbers.</returns>
    public Dictionary<string, int> CountByPath() =>
        FoundPlaces().GroupBy(place => place.Path, ProjectPath.Comparer).ToDictionary(file => file.Key, file => file.Count(), ProjectPath.Comparer);

    /// <inheritdoc/>
    protected override (string Path, TextSpan Span)? PlaceOf(string path, ReferenceLocation location) => (path, location.Location.SourceSpan);

    /// <summary>Compares places by their file, as the file system compares paths, and their span.</summary>
    private sealed class PlaceComparer : IEqualityComparer<(string Path, TextSpan Span)>
    {
        public static readonly PlaceComparer Instance = new();

        public bool Equals((string Path, TextSpan Span) first, (string Path, TextSpan Span) second) =>
            first.Span == second.Span && ProjectPath.Comparer.Equals(first.Path, second.Path);

        public int GetHashCode((string Path, TextSpan Span) place) => HashCode.Combine(ProjectPath.Comparer.GetHashCode(place.Path), place.Span);
    }
}
