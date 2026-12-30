using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CodeActions;
using Microsoft.CodeAnalysis.CodeFixes;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Removes the <c>using</c> directives that nothing needs (USINGS-010 to USINGS-014), by the quick action that does it (QUICKACT-027). Uses Roslyn's
/// public APIs only.
/// </summary>
internal static class UnnecessaryUsings
{
    /// <summary>What the compiler reports for a <c>using</c> directive that is not needed. It does so only when it looks at a whole file.</summary>
    private const string DiagnosticId = "CS8019";

    /// <summary>
    /// Returns what the provider <paramref name="name"/> is told of <paramref name="diagnostic"/>, or <see langword="null"/> when it does not fix it. The one
    /// that removes <c>using</c> directives goes by the id of an analyzer, which it names, instead of the compiler's (QUICKACT-027).
    /// </summary>
    /// <param name="name">The provider's name, as exported.</param>
    /// <param name="provider">The provider.</param>
    /// <param name="diagnostic">What the compiler reports.</param>
    /// <returns>The diagnostic for the provider.</returns>
    public static Diagnostic? GivenTo(string name, CodeFixProvider provider, Diagnostic diagnostic)
    {
        ImmutableArray<string> fixable = provider.FixableDiagnosticIds;
        if (fixable.Contains(diagnostic.Id))
        {
            return diagnostic;
        }
        if (name != QuickActionProviders.RemovesUnnecessaryUsings || diagnostic.Id != DiagnosticId || fixable.IsEmpty)
        {
            return null;
        }
        string message = diagnostic.GetMessage();
        return Diagnostic.Create(new DiagnosticDescriptor(fixable[0], message, message, diagnostic.Descriptor.Category, DiagnosticSeverity.Hidden, isEnabledByDefault: true), diagnostic.Location);
    }

    /// <summary>
    /// Removes the directives of <paramref name="document"/> that nothing needs, unless that cannot be known. Those that are marked with an error themselves
    /// stay (USINGS-011).
    /// </summary>
    /// <param name="document">The document.</param>
    /// <param name="isLoose">Whether it is in no project.</param>
    /// <param name="providers">The providers of quick actions.</param>
    /// <param name="cancellationToken">Cancels the work.</param>
    /// <returns>The document afterwards, and why some or all were not removed, one of <see cref="UsingsLeftUndone"/>, or <see langword="null"/>.</returns>
    /// <exception cref="InvalidOperationException">Thrown when Roslyn does not offer to remove the directives.</exception>
    public static async Task<(Document Document, string? LeftUndone)> RemoveAsync(Document document, bool isLoose, QuickActionProviders providers, CancellationToken cancellationToken)
    {
        if (isLoose)
        {
            return (document, UsingsLeftUndone.NoProject);
        }
        List<(Document Document, IReadOnlyList<Diagnostic> Unnecessary)> found = [];
        HashSet<TextSpan> errors = [];
        foreach (DocumentId id in document.GetLinkedDocumentIds().Prepend(document.Id))
        {
            if (document.Project.Solution.GetDocument(id) is not { } linked
                || await linked.GetSemanticModelAsync(cancellationToken).ConfigureAwait(false) is not { } model)
            {
                continue;
            }
            if (!CodeDiagnostics.KnowsCoreLibrary(model.Compilation))
            {
                return (document, UsingsLeftUndone.MissingReferences);
            }
            Diagnostic[] reported = [.. model.GetDiagnostics(cancellationToken: cancellationToken).Where(diagnostic => diagnostic.Location.SourceTree == model.SyntaxTree)];
            errors.UnionWith(SpansOf(reported.Where(IsError)));
            found.Add((linked, [.. reported.Where(diagnostic => diagnostic.Id == DiagnosticId)]));
        }
        bool IsMarked(TextSpan directive) => errors.Any(directive.IntersectsWith);
        foreach ((Document candidate, IReadOnlyList<Diagnostic> unnecessary) in found)
        {
            HashSet<TextSpan> spans = SpansOf(unnecessary);
            HashSet<TextSpan> removed = [.. spans.Where(span => !IsMarked(span))];
            if (found.All(other => removed.IsSubsetOf(SpansOf(other.Unnecessary))))
            {
                // The quick action removes all that nothing needs, so it cannot be used when some of them stay.
                Document kept = removed.Count == 0 ? document
                    : removed.Count == spans.Count ? await RemovedAsync(candidate, unnecessary[0], providers, cancellationToken).ConfigureAwait(false)
                    : await WithoutAsync(candidate, removed, cancellationToken).ConfigureAwait(false);
                return (kept, removed.Count == spans.Count ? null : UsingsLeftUndone.Errors);
            }
        }
        return (document, UsingsLeftUndone.OtherProjects);
    }

    /// <summary>Returns whether <paramref name="diagnostic"/> is an error of the language, not a warning that the project treats as one.</summary>
    private static bool IsError(Diagnostic diagnostic) => diagnostic.DefaultSeverity == DiagnosticSeverity.Error;

    private static HashSet<TextSpan> SpansOf(IEnumerable<Diagnostic> diagnostics) => [.. diagnostics.Select(diagnostic => diagnostic.Location.SourceSpan)];

    /// <summary>
    /// Returns <paramref name="document"/> without the directives at <paramref name="removed"/>, each with what stands behind it in its line. Comments and
    /// preprocessor directives above them stay (USINGS-024, USINGS-026).
    /// </summary>
    private static async Task<Document> WithoutAsync(Document document, IReadOnlySet<TextSpan> removed, CancellationToken cancellationToken)
    {
        SourceText text = await document.GetTextAsync(cancellationToken).ConfigureAwait(false);
        SyntaxNode root = await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false) ?? throw new InvalidOperationException("The file has no syntax tree.");
        IEnumerable<TextChange> changes = root.DescendantNodes(node => node is CompilationUnitSyntax or BaseNamespaceDeclarationSyntax)
            .OfType<UsingDirectiveSyntax>()
            .Where(directive => removed.Contains(directive.Span))
            .Select(directive => new TextChange(TextSpan.FromBounds(StartOf(text, directive), directive.FullSpan.End), string.Empty));
        return document.WithText(text.WithChanges(changes));
    }

    /// <summary>Returns where the line of <paramref name="directive"/> starts, or the directive itself when something else stands before it there.</summary>
    private static int StartOf(SourceText text, UsingDirectiveSyntax directive)
    {
        int start = directive.SpanStart;
        while (start > directive.FullSpan.Start && text[start - 1] is ' ' or '\t')
        {
            start--;
        }
        return start == text.Lines.GetLineFromPosition(start).Start ? start : directive.SpanStart;
    }

    /// <summary>Returns <paramref name="document"/> after the quick action for <paramref name="unnecessary"/>, which removes all that its file does not need.</summary>
    private static async Task<Document> RemovedAsync(Document document, Diagnostic unnecessary, QuickActionProviders providers, CancellationToken cancellationToken)
    {
        CodeFixProvider? provider = providers.Fixes.FirstOrDefault(candidate => candidate.Name == QuickActionProviders.RemovesUnnecessaryUsings)?.Provider.Value;
        CodeAction? action = null;
        if (provider is not null && GivenTo(QuickActionProviders.RemovesUnnecessaryUsings, provider, unnecessary) is { } given)
        {
            await provider.RegisterCodeFixesAsync(new CodeFixContext(document, given, (offered, _) => action ??= offered, cancellationToken)).ConfigureAwait(false);
        }
        ImmutableArray<CodeActionOperation> operations = action is null ? [] : await action.GetOperationsAsync(cancellationToken).ConfigureAwait(false);
        return operations.OfType<ApplyChangesOperation>().FirstOrDefault()?.ChangedSolution.GetDocument(document.Id)
            ?? throw new InvalidOperationException("Roslyn does not offer to remove the using directives.");
    }
}
