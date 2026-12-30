using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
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

    /// <summary>A directive that is above all others while they are sorted, so that a comment below it is not taken for the header of the file.</summary>
    private const string Divider = "extern alias __RustideDivider;";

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
        IReadOnlyList<UsingsPlace> keptPlaces = await PlacesInAsync(kept, cancellationToken).ConfigureAwait(false);
        foreach (UsingsPlace place in keptPlaces.Where(place => place.IsInterrupted))
        {
            if (await HasOtherOrderAsync(kept, place, request, cancellationToken).ConfigureAwait(false))
            {
                reasons.Add(UsingsLeftUndone.PreprocessorDirectives);
                break;
            }
        }

        SourceText keptText = await kept.GetTextAsync(cancellationToken).ConfigureAwait(false);
        IReadOnlyList<TextChange> dividers = [.. places.Zip(keptPlaces).Select(pair => DividerOf(pair.First, pair.Second)).OfType<TextChange>()];
        Document sorted = await SortedWithAsync(kept, keptText, dividers, request, cancellationToken).ConfigureAwait(false);
        IReadOnlyList<UsingsPlace> sortedPlaces = await PlacesInAsync(sorted, cancellationToken).ConfigureAwait(false);
        if (LineBreaksForMoved(keptText, keptPlaces, sortedPlaces) is { Count: > 0 } lineBreaks)
        {
            // Roslyn takes the empty line below for the end of a directive that has none of its own.
            sorted = await SortedWithAsync(kept, keptText, [.. dividers.Concat(lineBreaks).OrderBy(change => change.Span.Start)], request, cancellationToken).ConfigureAwait(false);
            sortedPlaces = await PlacesInAsync(sorted, cancellationToken).ConfigureAwait(false);
        }
        if (places.Count != sortedPlaces.Count)
        {
            throw new InvalidOperationException("The file has other namespaces after its using directives were sorted.");
        }
        SourceText before = await document.GetTextAsync(cancellationToken).ConfigureAwait(false);
        SourceText after = await sorted.GetTextAsync(cancellationToken).ConfigureAwait(false);
        IEnumerable<TextChange> changes = places.Zip(sortedPlaces)
            .Where(pair => pair.First.Directives.Count > 0)
            .Select(pair => ChangeOf(before, pair.First, after, pair.Second))
            .OfType<TextChange>();
        int removedCount = places.Sum(place => place.Directives.Count) - sortedPlaces.Sum(place => place.Directives.Count);
        return new OrganizeUsingsOutcome.Organized(LineEndingEdits.Of(before, changes), (uint)Math.Max(removedCount, 0), reasons);
    }

    /// <summary>
    /// Returns the divider below the header of <paramref name="keptPlace"/>, or <see langword="null"/> when none is needed. Once the first directive of
    /// <paramref name="place"/> is removed, a comment that was above another one comes first, and Roslyn would keep it there as a header. But it moves with the
    /// directive below it (USINGS-026).
    /// </summary>
    private static TextChange? DividerOf(UsingsPlace place, UsingsPlace keptPlace)
    {
        if (keptPlace.IsInterrupted || keptPlace.Directives.Count == 0 || keptPlace.Directives.Any(directive => directive.IsKind(SyntaxKind.ExternAliasDirective)))
        {
            return null;
        }
        string header = place.Directives[0].GetLeadingTrivia().ToFullString();
        SyntaxTriviaList above = keptPlace.Directives[0].GetLeadingTrivia();
        if (above.Any(trivia => trivia.IsDirective) || !above.ToFullString().StartsWith(header, StringComparison.Ordinal))
        {
            return null;
        }
        int start = above.FullSpan.Start + header.Length;
        foreach (SyntaxTrivia trivia in above.Where(trivia => trivia.SpanStart >= start))
        {
            if (!trivia.IsKind(SyntaxKind.WhitespaceTrivia) && !trivia.IsKind(SyntaxKind.EndOfLineTrivia))
            {
                return new TextChange(new TextSpan(trivia.SpanStart, 0), Divider + "\n");
            }
        }
        return null;
    }

    /// <summary>Returns <paramref name="document"/> with its <paramref name="text"/> changed and then sorted, without the dividers that the changes brought.</summary>
    private static async Task<Document> SortedWithAsync(
        Document document,
        SourceText text,
        IReadOnlyList<TextChange> changes,
        OrganizeUsingsRequest request,
        CancellationToken cancellationToken)
    {
        Document sorted = await SortedAsync(document, text.WithChanges(changes), request, cancellationToken).ConfigureAwait(false);
        SourceText after = await sorted.GetTextAsync(cancellationToken).ConfigureAwait(false);
        List<TextChange> dividers = [];
        for (int line = 0; line < after.Lines.Count; line++)
        {
            if (after.ToString(after.Lines[line].Span).Trim() != Divider)
            {
                continue;
            }
            int start = after.Lines[line].Start;
            // The empty line that separates the groups goes with it.
            while (line + 1 < after.Lines.Count - 1 && string.IsNullOrWhiteSpace(after.ToString(after.Lines[line + 1].Span)))
            {
                line++;
            }
            dividers.Add(new TextChange(TextSpan.FromBounds(start, after.Lines[line].EndIncludingLineBreak), ""));
        }
        return dividers.Count == 0 ? sorted : sorted.WithText(after.WithChanges(dividers));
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
    /// Returns the line breaks that give each directive of <paramref name="text"/> a line of its own, in those of its <paramref name="places"/> whose
    /// directives have another order in <paramref name="sorted"/>.
    /// </summary>
    private static List<TextChange> LineBreaksForMoved(SourceText text, IReadOnlyList<UsingsPlace> places, IReadOnlyList<UsingsPlace> sorted)
    {
        string lineBreak = LineEndingEdits.LineEndingOf(text) ?? "\n";
        return
        [
            .. places.Zip(sorted)
                .Where(pair => !pair.First.Directives.Select(TokensOf).SequenceEqual(pair.Second.Directives.Select(TokensOf)))
                .SelectMany(pair => pair.First.Directives.Zip(pair.First.Directives.Skip(1)))
                .Where(pair => text.Lines.IndexOf(pair.First.Span.End) == text.Lines.IndexOf(pair.Second.SpanStart))
                .Select(pair => new TextChange(WhiteSpaceBefore(text, pair.Second.FullSpan.Start), lineBreak)),
        ];
    }

    /// <summary>Returns the spaces and tabs right before <paramref name="end"/>.</summary>
    private static TextSpan WhiteSpaceBefore(SourceText text, int end)
    {
        int start = end;
        while (start > 0 && text[start - 1] is ' ' or '\t')
        {
            start--;
        }
        return TextSpan.FromBounds(start, end);
    }

    /// <summary>
    /// Returns the lines of <paramref name="newPlace"/>. When all directives of <paramref name="oldPlace"/> are gone, the empty lines that were below them are
    /// too, and those above them stay below a header (USINGS-027).
    /// </summary>
    private static IReadOnlyList<Line> LinesLeft(SourceText before, UsingsPlace oldPlace, SourceText after, UsingsPlace newPlace)
    {
        IReadOnlyList<Line> left = LinesIn(after, newPlace.Span);
        if (oldPlace.Directives.Count == 0 || newPlace.Directives.Count > 0)
        {
            return left;
        }
        // Behind the brace or the semicolon of a namespace the first line is the rest of that line.
        bool isInNamespace = oldPlace.Span.Start > 0;
        IReadOnlyList<Line> old = LinesIn(before, oldPlace.Span);
        int first = before.Lines.IndexOf(oldPlace.Span.Start);
        HashSet<int> taken = [];
        foreach (SyntaxNode directive in oldPlace.Directives)
        {
            int start = before.Lines.IndexOf(directive.SpanStart) - first;
            taken.UnionWith(Enumerable.Range(start, before.Lines.IndexOf(directive.Span.End) - first - start + 1));
        }
        int last = taken.Max();
        int emptyAbove = 0;
        int above = last;
        while (above >= 0 && (taken.Contains(above) || (old[above].Words.Length == 0 && !(isInNamespace && above == 0))))
        {
            emptyAbove = taken.Contains(above) ? 0 : emptyAbove + 1;
            above--;
        }
        if (above < 0)
        {
            emptyAbove = 0;
        }
        int wordsBelow = old.Skip(last + 1).Count(line => line.Words.Length > 0);
        int end = left.Count - 1;
        if (end >= 0 && left[end].Words.Length == 0)
        {
            end--;
        }
        for (; wordsBelow > 0 && end >= 0; end--)
        {
            wordsBelow -= left[end].Words.Length > 0 ? 1 : 0;
        }
        int stays = end;
        while (stays >= 0 && left[stays].Words.Length == 0 && !(isInNamespace && stays == 0))
        {
            stays--;
        }
        return [.. left.Take(stays + 1), .. Enumerable.Repeat(new Line("", "", "\n"), emptyAbove), .. left.Skip(end + 1)];
    }

    /// <summary>
    /// Returns what changes from <paramref name="oldPlace"/> of <paramref name="before"/> to <paramref name="newPlace"/> of <paramref name="after"/>, in whole
    /// lines, or <see langword="null"/> when only white space inside of lines does. A line that is still there is written as it was (USINGS-025).
    /// </summary>
    private static TextChange? ChangeOf(SourceText before, UsingsPlace oldPlace, SourceText after, UsingsPlace newPlace)
    {
        TextSpan oldSpan = oldPlace.Span;
        IReadOnlyList<Line> oldLines = LinesIn(before, oldSpan);
        IReadOnlyList<Line> newLines = LinesLeft(before, oldPlace, after, newPlace);
        int shorter = Math.Min(oldLines.Count, newLines.Count);
        int same = 0;
        // The last line, which has no line break, is where the code begins and no other line.
        while (same < shorter && oldLines[same].Words == newLines[same].Words && oldLines[same].LineBreak.Length > 0 == newLines[same].LineBreak.Length > 0)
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
