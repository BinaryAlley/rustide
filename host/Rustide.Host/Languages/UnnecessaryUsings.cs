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

    /// <summary>Removes the directives of <paramref name="document"/> that nothing needs, unless that cannot be known.</summary>
    /// <param name="document">The document.</param>
    /// <param name="isLoose">Whether it is in no project.</param>
    /// <param name="providers">The providers of quick actions.</param>
    /// <param name="cancellationToken">Cancels the work.</param>
    /// <returns>The document afterwards, and why nothing was removed, one of <see cref="UsingsLeftUndone"/>, or <see langword="null"/>.</returns>
    /// <exception cref="InvalidOperationException">Thrown when Roslyn does not offer to remove the directives.</exception>
    public static async Task<(Document Document, string? LeftUndone)> RemoveAsync(Document document, bool isLoose, QuickActionProviders providers, CancellationToken cancellationToken)
    {
        if (isLoose)
        {
            return (document, UsingsLeftUndone.NoProject);
        }
        List<SemanticModel> models = [];
        List<(Document Document, IReadOnlyList<Diagnostic> Unnecessary)> found = [];
        bool hasErrors = false;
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
            ImmutableArray<Diagnostic> reported = model.GetDiagnostics(cancellationToken: cancellationToken);
            hasErrors |= reported.Any(IsError);
            models.Add(model);
            found.Add((linked, [.. reported.Where(diagnostic => diagnostic.Id == DiagnosticId && diagnostic.Location.SourceTree == model.SyntaxTree)]));
        }
        // What a global directive is needed for can be in any file, so an error there counts too.
        hasErrors = hasErrors || (found.Any(entry => entry.Unnecessary.Any(IsGlobal)) && models.Any(model => model.Compilation.GetDiagnostics(cancellationToken).Any(IsError)));
        if (hasErrors)
        {
            return (document, UsingsLeftUndone.Errors);
        }
        foreach ((Document candidate, IReadOnlyList<Diagnostic> unnecessary) in found)
        {
            HashSet<TextSpan> spans = SpansOf(unnecessary);
            if (found.All(other => spans.IsSubsetOf(SpansOf(other.Unnecessary))))
            {
                return (spans.Count == 0 ? document : await RemovedAsync(candidate, unnecessary[0], providers, cancellationToken).ConfigureAwait(false), null);
            }
        }
        return (document, UsingsLeftUndone.OtherProjects);
    }

    /// <summary>Returns whether <paramref name="diagnostic"/> is an error of the language, not a warning that the project treats as one.</summary>
    private static bool IsError(Diagnostic diagnostic) => diagnostic.DefaultSeverity == DiagnosticSeverity.Error;

    private static bool IsGlobal(Diagnostic diagnostic)
    {
        TextSpan span = diagnostic.Location.SourceSpan;
        return diagnostic.Location.SourceTree?.GetRoot().FindNode(span).FirstAncestorOrSelf<UsingDirectiveSyntax>() is { } directive && directive.GlobalKeyword.Span.Length > 0;
    }

    private static HashSet<TextSpan> SpansOf(IReadOnlyList<Diagnostic> diagnostics) => [.. diagnostics.Select(diagnostic => diagnostic.Location.SourceSpan)];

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
