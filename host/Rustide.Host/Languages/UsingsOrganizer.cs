using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Formatting;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Finds the edits that remove using directives that nothing needs and sort the others (USINGS-010 to USINGS-029). Roslyn does both, but also
/// puts white space elsewhere in order, so only what it did to the places with directives is taken over. Uses Roslyn's public APIs only.
/// </summary>
internal static class UsingsOrganizer
{
    /// <summary>Why a file with a directive that has an error of syntax is left alone (USINGS-029).</summary>
    private const string BrokenDirective = "A using directive has a syntax error.";

    /// <summary>Finds the edits for <paramref name="document"/>.</summary>
    /// <param name="document">The document.</param>
    /// <param name="isLoose">Whether it is in no project.</param>
    /// <param name="request">What is done with the directives.</param>
    /// <param name="providers">The providers of quick actions, one of which removes directives.</param>
    /// <param name="cancellationToken">Cancels the work.</param>
    /// <returns>The edits, or why there are none.</returns>
    public static async Task<OrganizeUsingsOutcome> OrganizeAsync(
        Document document,
        bool isLoose,
        OrganizeUsingsRequest request,
        QuickActionProviders providers,
        CancellationToken cancellationToken)
    {
        IReadOnlyList<UsingsPlace> places = await PlacesInAsync(document, cancellationToken).ConfigureAwait(false);
        if (places.All(place => place.Directives.Count == 0))
        {
            return new OrganizeUsingsOutcome.Organized([], 0, []);
        }
        if (places.Any(place => place.IsBroken))
        {
            return new OrganizeUsingsOutcome.Failed(BrokenDirective);
        }
        (Document kept, string? leftUndone) = request.Action == OrganizeUsingsAction.RemoveAndSort
            ? await UnnecessaryUsings.RemoveAsync(document, isLoose, providers, cancellationToken).ConfigureAwait(false)
            : (document, null);
        List<string> reasons = leftUndone is null ? [] : [leftUndone];
        foreach (UsingsPlace place in (await PlacesInAsync(kept, cancellationToken).ConfigureAwait(false)).Where(place => place.IsInterrupted))
        {
            if (await HasOtherOrderAsync(kept, place, request, cancellationToken).ConfigureAwait(false))
            {
                reasons.Add(UsingsLeftUndone.PreprocessorDirectives);
                break;
            }
        }

        SourceText keptText = await kept.GetTextAsync(cancellationToken).ConfigureAwait(false);
        Document sorted = await SortedAsync(kept, keptText, request, cancellationToken).ConfigureAwait(false);
        IReadOnlyList<UsingsPlace> sortedPlaces = await PlacesInAsync(sorted, cancellationToken).ConfigureAwait(false);
        if (places.Count != sortedPlaces.Count)
        {
            throw new InvalidOperationException("The file has other namespaces after its using directives were sorted.");
        }
        SourceText before = await document.GetTextAsync(cancellationToken).ConfigureAwait(false);
        SourceText after = await sorted.GetTextAsync(cancellationToken).ConfigureAwait(false);
        IEnumerable<TextChange> changes = places.Zip(sortedPlaces)
            .Where(pair => pair.First.Directives.Count > 0)
            .Select(pair => ChangeOf(before, pair.First.Span, after, pair.Second.Span))
            .OfType<TextChange>();
        int removedCount = places.Sum(place => place.Directives.Count) - sortedPlaces.Sum(place => place.Directives.Count);
        return new OrganizeUsingsOutcome.Organized(LineEndingEdits.Of(before, changes), (uint)Math.Max(removedCount, 0), reasons);
    }

    private static async Task<IReadOnlyList<UsingsPlace>> PlacesInAsync(Document document, CancellationToken cancellationToken) =>
        await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false) is { } root ? UsingsPlace.In(root) : [];

    /// <summary>
    /// Returns whether the directives of <paramref name="place"/>, which is one of <paramref name="document"/>, would be in another order if no preprocessor
    /// directives stood between them, so that these keep something undone (USINGS-024).
    /// </summary>
    private static async Task<bool> HasOtherOrderAsync(Document document, UsingsPlace place, OrganizeUsingsRequest request, CancellationToken cancellationToken)
    {
        IReadOnlyList<string> now = [.. place.Directives.Select(TokensOf)];
        SourceText onlyDirectives = SourceText.From(string.Join('\n', now) + "\n");
        Document sorted = await SortedAsync(document, onlyDirectives, request, cancellationToken).ConfigureAwait(false);
        IReadOnlyList<UsingsPlace> places = await PlacesInAsync(sorted, cancellationToken).ConfigureAwait(false);
        return !places.SelectMany(sortedPlace => sortedPlace.Directives).Select(TokensOf).SequenceEqual(now);
    }

    /// <summary>Returns the text of <paramref name="directive"/> without comments and line breaks.</summary>
    private static string TokensOf(SyntaxNode directive) => string.Join(' ', directive.DescendantTokens().Select(token => token.Text));

    /// <summary>
    /// Returns <paramref name="document"/> with <paramref name="text"/> and the directives of that in order, by the <c>.editorconfig</c> files as they are now
    /// and then by the request (USINGS-022).
    /// </summary>
    private static async Task<Document> SortedAsync(Document document, SourceText text, OrganizeUsingsRequest request, CancellationToken cancellationToken)
    {
        // A global file of the lowest level gives way to every `.editorconfig` file.
        string fallback = $"""
            is_global = true
            global_level = -100
            dotnet_sort_system_directives_first = {(request.SystemFirst ? "true" : "false")}
            dotnet_separate_import_directive_groups = {(request.SeparateGroups ? "true" : "false")}

            """;
        Document standIn = await FormattingStyle.StandInAsync(document, text, fallback, cancellationToken).ConfigureAwait(false);
        return await Formatter.OrganizeImportsAsync(standIn, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>
    /// Returns what changes from <paramref name="oldSpan"/> of <paramref name="before"/> to <paramref name="newSpan"/> of <paramref name="after"/>, in whole
    /// lines, or <see langword="null"/> when only white space inside of lines does. A line that is still there is written as it was (USINGS-025).
    /// </summary>
    private static TextChange? ChangeOf(SourceText before, TextSpan oldSpan, SourceText after, TextSpan newSpan)
    {
        IReadOnlyList<Line> oldLines = LinesIn(before, oldSpan);
        IReadOnlyList<Line> newLines = LinesIn(after, newSpan);
        int shorter = Math.Min(oldLines.Count, newLines.Count);
        int same = 0;
        while (same < shorter && oldLines[same].Words == newLines[same].Words)
        {
            same++;
        }
        int sameEnd = 0;
        while (sameEnd < shorter - same && oldLines[^(sameEnd + 1)].Words == newLines[^(sameEnd + 1)].Words)
        {
            sameEnd++;
        }
        if (same + sameEnd == oldLines.Count && same + sameEnd == newLines.Count)
        {
            return null;
        }
        Dictionary<string, Queue<string>> written = [];
        foreach (Line line in oldLines.Skip(same).SkipLast(sameEnd).Where(line => line.Words.Length > 0))
        {
            if (!written.TryGetValue(line.Words, out Queue<string>? texts))
            {
                written.Add(line.Words, texts = new Queue<string>());
            }
            texts.Enqueue(line.Text);
        }
        IEnumerable<string> renewed = newLines.Skip(same).SkipLast(sameEnd)
            .Select(line => (written.TryGetValue(line.Words, out Queue<string>? texts) && texts.TryDequeue(out string? text) ? text : line.Text) + line.LineBreak);
        int start = oldSpan.Start + oldLines.Take(same).Sum(line => line.Length);
        int end = oldSpan.End - oldLines.TakeLast(sameEnd).Sum(line => line.Length);
        return new TextChange(TextSpan.FromBounds(start, end), string.Concat(renewed));
    }

    private static IReadOnlyList<Line> LinesIn(SourceText text, TextSpan span)
    {
        SourceText part = text.GetSubText(span);
        return
        [
            .. part.Lines.Select(line =>
            {
                string content = part.ToString(line.Span);
                return new Line(content, string.Concat(content.Where(character => !char.IsWhiteSpace(character))), part.ToString(TextSpan.FromBounds(line.End, line.EndIncludingLineBreak)));
            }),
        ];
    }

    /// <summary>A line with directives or beside them.</summary>
    /// <param name="Text">Its text without the line break.</param>
    /// <param name="Words">The same without white space, by which lines are compared.</param>
    /// <param name="LineBreak">Its line break, or nothing at the end.</param>
    private readonly record struct Line(string Text, string Words, string LineBreak)
    {
        /// <summary>Its length with the line break.</summary>
        public int Length => Text.Length + LineBreak.Length;
    }
}
