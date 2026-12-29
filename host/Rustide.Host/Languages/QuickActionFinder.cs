using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CodeActions;
using Microsoft.CodeAnalysis.CodeFixes;
using Microsoft.CodeAnalysis.CodeRefactorings;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Finds the quick actions of a place (QUICKACT-007, QUICKACT-008, QUICKACT-027): fixes for what the compiler reports on its line, and
/// refactorings of the code directly at it. Uses Roslyn's public APIs only.
/// </summary>
/// <param name="document">The document.</param>
/// <param name="isLoose">Whether it is in no project, so that only its syntax can be wrong (DIAG-007).</param>
/// <param name="place">The selection, or an empty span at the caret.</param>
/// <param name="providers">Who offers actions.</param>
/// <param name="log">Takes a line for each provider that is left out because it failed.</param>
internal sealed class QuickActionFinder(Document document, bool isLoose, TextSpan place, QuickActionProviders providers, Action<string> log)
{
    /// <summary>What the compiler reports for a <c>using</c> directive that is not needed. It does so only when it looks at a whole file.</summary>
    private const string UnnecessaryUsing = "CS8019";

    private readonly List<FoundQuickAction> _found = [];
    private readonly HashSet<(string Provider, string Title, string Id, string Message)> _knownByMessage = [];
    private readonly HashSet<(string Provider, string Title, string Id, TextSpan Span)> _knownByPlace = [];
    private uint _nextGroup;
    private int _count;

    /// <summary>Whether there are more actions than a list may have, so that nothing else has to be looked for.</summary>
    private bool IsFull => _count > QuickActionList.MaximumCount;

    /// <summary>Finds the actions.</summary>
    /// <param name="cancellationToken">Cancels the search.</param>
    /// <returns>The actions in the order of the menu: fixes for errors and warnings, refactorings, and fixes for suggestions. The search ends when there are more than a list may have.</returns>
    public async Task<IReadOnlyList<FoundQuickAction>> FindAsync(CancellationToken cancellationToken)
    {
        IReadOnlyList<(Document Document, Diagnostic Diagnostic)> diagnostics = await FindDiagnosticsAsync(cancellationToken).ConfigureAwait(false);
        await AddFixesAsync(diagnostics.Where(found => !IsSuggestion(found.Diagnostic)), cancellationToken).ConfigureAwait(false);
        await AddRefactoringsAsync(cancellationToken).ConfigureAwait(false);
        await AddFixesAsync(diagnostics.Where(found => IsSuggestion(found.Diagnostic)), cancellationToken).ConfigureAwait(false);
        return _found;
    }

    private static bool IsSuggestion(Diagnostic diagnostic) => KindOf(diagnostic) == QuickActionKind.Suggestion;

    private static string KindOf(Diagnostic diagnostic) => diagnostic.Severity switch
    {
        DiagnosticSeverity.Error => QuickActionKind.Error,
        DiagnosticSeverity.Warning => QuickActionKind.Warning,
        _ => QuickActionKind.Suggestion,
    };

    /// <summary>
    /// Returns what the compiler reports on the line of the place's end: first what is at the place, then the worse, then in the order of the text. A file
    /// of several projects has what any of them reports, each once and with the document that it was first found in.
    /// </summary>
    private async Task<IReadOnlyList<(Document Document, Diagnostic Diagnostic)>> FindDiagnosticsAsync(CancellationToken cancellationToken)
    {
        SourceText text = await document.GetTextAsync(cancellationToken).ConfigureAwait(false);
        TextSpan line = text.Lines.GetLineFromPosition(place.End).Span;
        Dictionary<(string Id, TextSpan Span, string Message), (Document Document, Diagnostic Diagnostic)> found = [];
        // Loose files whose names differ only in capitals would be linked too, though each stands alone.
        IEnumerable<DocumentId> linkedIds = isLoose ? [] : document.GetLinkedDocumentIds();
        foreach (DocumentId id in linkedIds.Prepend(document.Id))
        {
            if (document.Project.Solution.GetDocument(id) is not { } linked
                || await linked.GetSemanticModelAsync(cancellationToken).ConfigureAwait(false) is not { } model)
            {
                continue;
            }
            foreach (Diagnostic diagnostic in ReportedOn(line, model, cancellationToken))
            {
                found.TryAdd((diagnostic.Id, diagnostic.Location.SourceSpan, diagnostic.GetMessage()), (linked, diagnostic));
            }
        }
        return
        [
            .. found.Values
                .OrderBy(reported => reported.Diagnostic.Location.SourceSpan.IntersectsWith(place) ? 0 : 1)
                .ThenByDescending(reported => reported.Diagnostic.Severity)
                .ThenBy(reported => reported.Diagnostic.Location.SourceSpan.Start)
                .ThenBy(reported => reported.Diagnostic.Id, StringComparer.Ordinal),
        ];
    }

    private IEnumerable<Diagnostic> ReportedOn(TextSpan line, SemanticModel model, CancellationToken cancellationToken)
    {
        ImmutableArray<Diagnostic> reported;
        if (isLoose || !CodeDiagnostics.KnowsCoreLibrary(model.Compilation))
        {
            reported = model.GetSyntaxDiagnostics(line, cancellationToken);
        }
        else
        {
            bool hasUsing = model.SyntaxTree.GetRoot(cancellationToken).DescendantNodes(line).Any(node => node is UsingDirectiveSyntax && node.Span.IntersectsWith(line));
            reported = model.GetDiagnostics(hasUsing ? null : line, cancellationToken);
        }
        return reported.Where(diagnostic => !diagnostic.IsSuppressed
            && diagnostic.Location.SourceTree == model.SyntaxTree
            && diagnostic.Location.SourceSpan.IntersectsWith(line));
    }

    private async Task AddFixesAsync(IEnumerable<(Document Document, Diagnostic Diagnostic)> diagnostics, CancellationToken cancellationToken)
    {
        foreach ((Document reportedIn, Diagnostic diagnostic) in diagnostics)
        {
            TextSpan span = diagnostic.Location.SourceSpan;
            string message = diagnostic.GetMessage();
            QuickActionDiagnostic described = new(
                diagnostic.Id,
                ShortenedText.Of(message, QuickActionDiagnostic.MaximumMessageLength),
                (uint)span.Start,
                (uint)span.End);
            if (message.Length > QuickActionDiagnostic.MaximumMessageLength)
            {
                log($"Cut the message of a {diagnostic.Id} for the quick actions, because it has {message.Length} characters.");
            }
            bool hasActions = false;
            foreach (QuickActionProvider<CodeFixProvider> provider in providers.Fixes)
            {
                if (IsFull)
                {
                    return;
                }
                IReadOnlyList<CodeAction> actions = await AskAsync(
                        provider,
                        async (fixes, offered) =>
                        {
                            if (GivenTo(provider.Name, fixes, diagnostic) is { } given)
                            {
                                await fixes.RegisterCodeFixesAsync(new CodeFixContext(reportedIn, given, (action, _) => offered(action), cancellationToken)).ConfigureAwait(false);
                            }
                        },
                        cancellationToken)
                    .ConfigureAwait(false);
                // The same thing may be wrong at several places of a line, and several things at one place, such as each missing member of an interface. One
                // row for the fix is enough.
                hasActions |= await AddAsync(
                        provider.Name,
                        actions.Where(action => _knownByMessage.Add((provider.Name, action.Title, diagnostic.Id, message))
                            && _knownByPlace.Add((provider.Name, action.Title, diagnostic.Id, span))),
                        KindOf(diagnostic),
                        described,
                        cancellationToken)
                    .ConfigureAwait(false);
            }
            if (hasActions)
            {
                _nextGroup++;
            }
        }
    }

    private async Task AddRefactoringsAsync(CancellationToken cancellationToken)
    {
        SourceText text = await document.GetTextAsync(cancellationToken).ConfigureAwait(false);
        if (place.IsEmpty && string.IsNullOrWhiteSpace(text.Lines.GetLineFromPosition(place.Start).ToString()))
        {
            // Roslyn would take a caret on a blank line for one at the declaration below it, but nothing is offered there (QUICKACT-001).
            return;
        }
        foreach (QuickActionProvider<CodeRefactoringProvider> provider in providers.Refactorings)
        {
            if (IsFull)
            {
                return;
            }
            IReadOnlyList<CodeAction> actions = await AskAsync(
                    provider,
                    (refactorings, offered) => refactorings.ComputeRefactoringsAsync(new CodeRefactoringContext(document, place, offered, cancellationToken)),
                    cancellationToken)
                .ConfigureAwait(false);
            if (await AddAsync(provider.Name, actions, QuickActionKind.Refactoring, null, cancellationToken).ConfigureAwait(false))
            {
                _nextGroup++;
            }
        }
    }

    /// <summary>
    /// Returns what the provider <paramref name="name"/> is told of <paramref name="diagnostic"/>, or <see langword="null"/> when it does not fix it. The one
    /// that removes <c>using</c> directives goes by the id of an analyzer, which it names, instead of the compiler's (QUICKACT-027).
    /// </summary>
    private static Diagnostic? GivenTo(string name, CodeFixProvider provider, Diagnostic diagnostic)
    {
        ImmutableArray<string> fixable = provider.FixableDiagnosticIds;
        if (fixable.Contains(diagnostic.Id))
        {
            return diagnostic;
        }
        if (name != QuickActionProviders.RemovesUnnecessaryUsings || diagnostic.Id != UnnecessaryUsing || fixable.IsEmpty)
        {
            return null;
        }
        string message = diagnostic.GetMessage();
        return Diagnostic.Create(new DiagnosticDescriptor(fixable[0], message, message, diagnostic.Descriptor.Category, DiagnosticSeverity.Hidden, isEnabledByDefault: true), diagnostic.Location);
    }

    /// <summary>Lets <paramref name="provider"/> offer actions. One that throws is left out, with a line in the log.</summary>
    private async Task<IReadOnlyList<CodeAction>> AskAsync<TProvider>(QuickActionProvider<TProvider> provider, Func<TProvider, Action<CodeAction>, Task> ask, CancellationToken cancellationToken)
        where TProvider : class
    {
        cancellationToken.ThrowIfCancellationRequested();
        List<CodeAction> actions = [];
        try
        {
            await ask(
                    provider.Provider.Value,
                    action =>
                    {
                        // A provider may offer from several threads.
                        lock (actions)
                        {
                            actions.Add(action);
                        }
                    })
                .ConfigureAwait(false);
        }
        catch (Exception exception) when (!cancellationToken.IsCancellationRequested)
        {
            LogFailure(provider.Name, exception);
            return [];
        }
        // Sorting keeps the order of equals.
        return [.. actions.OrderByDescending(action => action.Priority)];
    }

    private void LogFailure(string provider, Exception exception) =>
        log($"Left out the quick actions of '{provider}', which failed: {exception.GetType().Name}: {exception.Message}");

    /// <summary>Adds those of <paramref name="actions"/> that can be offered to the group that is open, and returns whether there was one.</summary>
    private async Task<bool> AddAsync(string provider, IEnumerable<CodeAction> actions, string kind, QuickActionDiagnostic? diagnostic, CancellationToken cancellationToken)
    {
        bool hasActions = false;
        foreach (CodeAction action in actions)
        {
            FoundQuickAction? found;
            try
            {
                found = await OfferedAsync(provider, action, kind, diagnostic, _nextGroup, cancellationToken).ConfigureAwait(false);
            }
            catch (Exception exception) when (!cancellationToken.IsCancellationRequested)
            {
                LogFailure(provider, exception);
                continue;
            }
            if (found is not null)
            {
                _found.Add(found);
                _count += found.Count;
                hasActions = true;
            }
        }
        return hasActions;
    }

    /// <summary>
    /// Returns <paramref name="action"/> with those of its children that can be offered, or <see langword="null"/> when it cannot be: it needs a dialog, all its
    /// children are left out, or it does more than change texts.
    /// </summary>
    private async Task<FoundQuickAction?> OfferedAsync(string provider, CodeAction action, string kind, QuickActionDiagnostic? diagnostic, uint group, CancellationToken cancellationToken)
    {
        if (action is CodeActionWithOptions)
        {
            return null;
        }
        List<FoundQuickAction> children = [];
        foreach (CodeAction nested in action.NestedActions)
        {
            if (await OfferedAsync(provider, nested, kind, diagnostic, 0, cancellationToken).ConfigureAwait(false) is { } child)
            {
                children.Add(child);
            }
        }
        if (children.Count == 0
            && (!action.NestedActions.IsEmpty
                || (QuickActionProviders.MayChangeMoreThanTexts(provider)
                    && await QuickActionChanges.WorkOutAsync(action, document.Project.Solution, QuickActionChanges.NothingIsOpen, askedPath: null, log, cancellationToken).ConfigureAwait(false)
                        is not QuickActionChangesOutcome.Changes)))
        {
            return null;
        }
        return new FoundQuickAction(action, kind, diagnostic, group, children);
    }
}
