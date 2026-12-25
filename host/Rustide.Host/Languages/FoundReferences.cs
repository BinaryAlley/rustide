using System.Threading.Channels;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.FindSymbols;
using Microsoft.CodeAnalysis.Text;

namespace Rustide.Host.Languages;

/// <summary>
/// The places where a symbol is used, handed on while Roslyn finds them (FINDREF-002). Each place counts once in each project that
/// has its file. Only what a person wrote counts: no place where the symbol is used without being written, but for a constructor
/// that <c>new</c>, <c>this</c> or <c>base</c> stands for, and no name in a string.
/// </summary>
/// <param name="limit">The number of places that is enough.</param>
/// <param name="enough">Cancelled as soon as there are more places than <paramref name="limit"/>.</param>
internal sealed class FoundReferences(uint limit, CancellationTokenSource enough)
    : LimitedReferences<(DocumentId Document, TextSpan Span)>(limit, EqualityComparer<(DocumentId Document, TextSpan Span)>.Default, enough)
{
    // Roslyn cannot be told to wait, so what it finds faster than it is told waits here. That is never more than the limit.
    private readonly Channel<FoundReference> _found = Channel.CreateUnbounded<FoundReference>(new UnboundedChannelOptions { SingleReader = true });

    /// <summary>What was found, in the order in which it was.</summary>
    public ChannelReader<FoundReference> Reader => _found.Reader;

    /// <summary>Says that nothing more will be found.</summary>
    public void Complete() => _found.Writer.TryComplete();

    /// <inheritdoc/>
    protected override (DocumentId Document, TextSpan Span)? PlaceOf(string path, ReferenceLocation location) =>
        location.Location.SourceTree is { } tree && ReferenceUses.IsWritten(tree.GetRoot(), location) ? (location.Document.Id, location.Location.SourceSpan) : null;

    /// <inheritdoc/>
    protected override void OnPlaceFound(ISymbol symbol, ReferenceLocation location) =>
        _found.Writer.TryWrite(new FoundReference(symbol, location.Document, location.Location.SourceSpan));
}

/// <summary>A place that uses a symbol.</summary>
/// <param name="Symbol">The symbol, as Roslyn relates the place to it.</param>
/// <param name="Document">The document the place is in.</param>
/// <param name="Name">Where the name stands in its text.</param>
internal readonly record struct FoundReference(ISymbol Symbol, Document Document, TextSpan Name);
