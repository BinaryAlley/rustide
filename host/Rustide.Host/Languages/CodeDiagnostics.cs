using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Finds what the compiler says about a document: its errors, warnings and messages (specs/editor/diagnostics.md, DIAG-001 to
/// DIAG-007), within the limits of DIAG-042. Analyzers do not run. Uses Roslyn's public APIs only.
/// </summary>
internal static class CodeDiagnostics
{
    /// <summary>The largest number of diagnostics in an answer.</summary>
    private const int MaximumCount = 1_000;

    /// <summary>The largest length of a message, in UTF-16 code units, with the character that says that it was cut.</summary>
    private const int MaximumMessageLength = 10_000;

    /// <summary>
    /// What the compiler says about each <c>#load</c> of a script, together with the errors of syntax, when it is not told how to
    /// find other scripts. A loose file is analyzed without that, so it says nothing about the script (DIAG-009).
    /// </summary>
    private const string LoadNotSupported = "CS8099";

    /// <summary>Finds the diagnostics of <paramref name="document"/>.</summary>
    /// <param name="document">The document.</param>
    /// <param name="isLoose">Whether it is in no project, so that only its syntax can be wrong (DIAG-007).</param>
    /// <param name="cancellationToken">Cancels the analysis.</param>
    /// <returns>The diagnostics as DIAG-041 orders them. A file of several projects or target frameworks has those of all of them, each once.</returns>
    public static async Task<DiagnosticsOutcome.Completed> FindAsync(Document document, bool isLoose, CancellationToken cancellationToken)
    {
        HashSet<CodeDiagnostic> found = [];
        bool isSyntaxOnly = true;
        // Loose files whose names differ only in capitals would be linked too, though each stands alone.
        IEnumerable<DocumentId> linkedIds = isLoose ? [] : document.GetLinkedDocumentIds();
        foreach (DocumentId id in linkedIds.Prepend(document.Id))
        {
            if (document.Project.Solution.GetDocument(id) is { } linked
                && await linked.GetSemanticModelAsync(cancellationToken).ConfigureAwait(false) is { } edited)
            {
                SemanticModel model = ParsedAgain(edited, cancellationToken);
                bool hasMeaning = !isLoose && KnowsCoreLibrary(model.Compilation);
                isSyntaxOnly &= !hasMeaning;
                found.UnionWith(FindIn(model, hasMeaning, cancellationToken));
            }
        }
        // Sorting keeps the order of equals, so this takes the worst, and of the same severity the first in the text.
        IEnumerable<CodeDiagnostic> kept = InOrder(found).OrderBy(RankOf).Take(MaximumCount);
        return new DiagnosticsOutcome.Completed([.. InOrder(kept)], (uint)Math.Max(found.Count - MaximumCount, 0), isSyntaxOnly);
    }

    /// <summary>
    /// Returns the meaning of the document of <paramref name="model"/> with its text parsed as a whole, so that what is found depends only on
    /// the text. After an edit Roslyn parses only what it must, and what it keeps from before can have its errors at other places than a parse
    /// of the whole text gives them, such as a missing <c>;</c> at the next line (known for its version 5.12). Only diagnostics pay for this:
    /// they are found in the background, while what somebody waits for goes on with the quick tree.
    /// </summary>
    private static SemanticModel ParsedAgain(SemanticModel model, CancellationToken cancellationToken)
    {
        SyntaxTree edited = model.SyntaxTree;
        SyntaxTree whole = CSharpSyntaxTree.ParseText(edited.GetText(cancellationToken), (CSharpParseOptions)edited.Options, edited.FilePath, cancellationToken);
        return model.Compilation.ReplaceSyntaxTree(edited, whole).GetSemanticModel(whole);
    }

    private static IEnumerable<CodeDiagnostic> FindIn(SemanticModel model, bool hasMeaning, CancellationToken cancellationToken)
    {
        ImmutableArray<Diagnostic> diagnostics = hasMeaning
            ? model.GetDiagnostics(cancellationToken: cancellationToken)
            : model.GetSyntaxDiagnostics(cancellationToken: cancellationToken);
        foreach (Diagnostic diagnostic in diagnostics)
        {
            cancellationToken.ThrowIfCancellationRequested();
            if (!hasMeaning && diagnostic.Id == LoadNotSupported)
            {
                continue;
            }
            if (!diagnostic.IsSuppressed && SeverityOf(diagnostic) is { } severity && diagnostic.Location.SourceTree == model.SyntaxTree)
            {
                // The span is that of the text itself: a `#line` directive changes only the mapped one (DIAG-003).
                TextSpan span = diagnostic.Location.SourceSpan;
                yield return new CodeDiagnostic(
                    (uint)span.Start,
                    (uint)span.Length,
                    diagnostic.Id,
                    severity,
                    Shortened(diagnostic.GetMessage()),
                    HelpAddressOf(diagnostic));
            }
        }
    }

    /// <summary>Returns whether <paramref name="compilation"/> has the library with <c>System.Object</c>, without which nearly every word would be an error.</summary>
    private static bool KnowsCoreLibrary(Compilation compilation) => compilation.GetSpecialType(SpecialType.System_Object).TypeKind != TypeKind.Error;

    /// <summary>Returns the name of the severity of <paramref name="diagnostic"/> as its project sets it, or <see langword="null"/> when it is hidden.</summary>
    private static string? SeverityOf(Diagnostic diagnostic) => diagnostic.Severity switch
    {
        DiagnosticSeverity.Error => CodeDiagnosticSeverity.Error,
        DiagnosticSeverity.Warning => CodeDiagnosticSeverity.Warning,
        DiagnosticSeverity.Info => CodeDiagnosticSeverity.Message,
        _ => null,
    };

    private static int RankOf(CodeDiagnostic diagnostic) => diagnostic.Severity switch
    {
        CodeDiagnosticSeverity.Error => 0,
        CodeDiagnosticSeverity.Warning => 1,
        _ => 2,
    };

    /// <summary>Returns <paramref name="diagnostics"/> in the order of DIAG-041.</summary>
    private static IOrderedEnumerable<CodeDiagnostic> InOrder(IEnumerable<CodeDiagnostic> diagnostics) => diagnostics
        .OrderBy(diagnostic => diagnostic.Start)
        .ThenByDescending(diagnostic => diagnostic.Length)
        .ThenBy(RankOf)
        .ThenBy(diagnostic => diagnostic.Id, StringComparer.Ordinal)
        .ThenBy(diagnostic => diagnostic.Message, StringComparer.Ordinal);

    private static string? HelpAddressOf(Diagnostic diagnostic)
    {
        string address = diagnostic.Descriptor.HelpLinkUri;
        bool isOfTheWeb = address.StartsWith("https://", StringComparison.Ordinal) || address.StartsWith("http://", StringComparison.Ordinal);
        return isOfTheWeb ? address : null;
    }

    /// <summary>Returns <paramref name="message"/>, cut to <see cref="MaximumMessageLength"/> when it is longer, but not inside a character.</summary>
    private static string Shortened(string message)
    {
        if (message.Length <= MaximumMessageLength)
        {
            return message;
        }
        int end = MaximumMessageLength - 1;
        if (char.IsSurrogatePair(message, end - 1))
        {
            end--;
        }
        return string.Concat(message.AsSpan(0, end), "\u2026");
    }
}
