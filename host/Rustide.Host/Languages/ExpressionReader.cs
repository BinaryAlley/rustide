using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Operations;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Reads an expression as if it stood in front of the statement where a program is paused (EXPREAD-010 to EXPREAD-026): what the compiler says about it, and
/// how the debugger gets its value. It works on a copy of the document, whose compilation takes everything else from that of the project, so that no
/// generator or analyzer runs for it.
/// </summary>
/// <param name="document">The document that the program is paused in.</param>
internal sealed class ExpressionReader(Document document)
{
    // An expression can start with a sign, and be a cast in front of a bracket: in brackets of its own it cannot run together with what is around it.
    private const string Before = "(\n";
    private const string Between = "\n) = (\n";
    private const string Behind = "\n);";

    /// <summary>
    /// The errors that a member cannot be reached from the place: private members can be read (EXPREAD-024), and the compiler has no public way to be asked
    /// without them.
    /// </summary>
    private static readonly HashSet<string> AccessErrors = new(StringComparer.Ordinal) { "CS0122", "CS0271", "CS0272", "CS1540" };

    /// <summary>The errors that something has no value yet. In a paused program there is something in it (EXPREAD-012).</summary>
    private static readonly HashSet<string> AssignmentErrors = new(StringComparer.Ordinal) { "CS0165", "CS0170", "CS0188", "CS0269" };

    /// <summary>Reads <paramref name="expression"/>.</summary>
    /// <param name="line">The line of the current statement, from 0.</param>
    /// <param name="column">Where the statement starts in its line, in UTF-16 code units.</param>
    /// <param name="expression">The expression.</param>
    /// <param name="value">What the expression is to be set to, or <see langword="null"/>.</param>
    /// <param name="cancellationToken">Ends the reading.</param>
    /// <returns>What the expression is and how it is evaluated, or why it is not.</returns>
    public async Task<ReadExpressionOutcome> ReadAsync(uint line, uint column, string expression, string? value, CancellationToken cancellationToken)
    {
        SourceText text = await document.GetTextAsync(cancellationToken).ConfigureAwait(false);
        if (line >= text.Lines.Count)
        {
            return new ReadExpressionOutcome.UnknownPlace();
        }
        if (CompletionInputs.IsNestedTooDeeply(expression) || (value is not null && CompletionInputs.IsNestedTooDeeply(value)))
        {
            return new ReadExpressionOutcome.Failed($"The expression is nested more than {CompletionInputs.MaximumDepth} levels deep.");
        }
        if (await document.GetSyntaxTreeAsync(cancellationToken).ConfigureAwait(false) is not { } tree
            || await document.Project.GetCompilationAsync(cancellationToken).ConfigureAwait(false) is not { } compilation)
        {
            return new ReadExpressionOutcome.UnknownPlace();
        }
        if ((SyntaxErrorIn(expression, tree.Options, false) ?? (value is null ? null : SyntaxErrorIn(value, tree.Options, true))) is { } syntaxError)
        {
            return syntaxError;
        }
        TextLine paused = text.Lines[(int)line];
        int place = (int)Math.Min((long)paused.Start + column, paused.End);
        SyntaxNode root = await tree.GetRootAsync(cancellationToken).ConfigureAwait(false);
        if (PausedPlace.WithInput(root, text, place, Before + expression + (value is null ? "" : Between + value) + Behind) is not { } copy)
        {
            return new ReadExpressionOutcome.UnknownPlace();
        }
        SyntaxTree copyTree = tree.WithChangedText(copy.Text);
        TextSpan span = new(copy.InputStart + Before.Length, expression.Length);
        TextSpan? valueSpan = value is null ? null : new TextSpan(span.End + Between.Length, value.Length);
        if (ExpressionAt(await copyTree.GetRootAsync(cancellationToken).ConfigureAwait(false), copy.InputStart, span, valueSpan) is not { } syntax)
        {
            return new ReadExpressionOutcome.Failed("The expression cannot be read at this place.");
        }
        SemanticModel model = compilation.ReplaceSyntaxTree(tree, copyTree).GetSemanticModel(copyTree, ignoreAccessibility: true);
        return await ReadAsync(model, syntax, span, valueSpan, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>Reads the expression at <paramref name="span"/>, which an assignment around it sets when there is a <paramref name="value"/>.</summary>
    private async Task<ReadExpressionOutcome> ReadAsync(SemanticModel model, ExpressionSyntax syntax, TextSpan span, TextSpan? value, CancellationToken cancellationToken)
    {
        AssignmentExpressionSyntax? setting = value is null ? null : (AssignmentExpressionSyntax)syntax.FirstAncestorOrSelf<ExpressionStatementSyntax>()!.Expression;
        TextSpan whole = setting?.Span ?? span;
        // For the compiler the name of a type is no value, so that it stands among the candidates.
        SymbolInfo meant = model.GetSymbolInfo(syntax, cancellationToken);
        if ((meant.Symbol ?? (meant.CandidateReason == CandidateReason.NotAValue ? meant.CandidateSymbols.FirstOrDefault() : null)) is ITypeSymbol { TypeKind: not TypeKind.Error } type)
        {
            return new ReadExpressionOutcome.NotEvaluable(ExpressionSymbol.Type, ExpressionTypes.ShortNameOf(type), false, false, ExpressionConstruct.Other);
        }
        Diagnostic[] errors =
        [
            .. model.GetMethodBodyDiagnostics(whole, cancellationToken)
                .Where(diagnostic => diagnostic is { DefaultSeverity: DiagnosticSeverity.Error, Severity: DiagnosticSeverity.Error }
                    && whole.Contains(diagnostic.Location.SourceSpan)
                    && !AssignmentErrors.Contains(diagnostic.Id))
                .OrderBy(diagnostic => diagnostic.Location.SourceSpan.Start),
        ];
        if (errors.FirstOrDefault(diagnostic => !AccessErrors.Contains(diagnostic.Id)) is { } error)
        {
            return WrongBecauseOf(error, span, value);
        }
        IOperation? operation = model.GetOperation(setting ?? syntax, cancellationToken);
        IOperation? read = setting is null ? operation : (operation as IAssignmentOperation)?.Target;
        if (operation is null || read is null || operation.DescendantsAndSelf().Any(inner => inner is IInvalidOperation))
        {
            // Behind an error of access the compiler looks no further, so that what else is wrong has no message of its own.
            return errors.Length > 0
                ? WrongBecauseOf(errors[0], span, value)
                : new ReadExpressionOutcome.Failed("The compiler does not say what the expression means.");
        }
        INamedTypeSymbol? place = model.GetEnclosingSymbol(span.Start, cancellationToken) switch
        {
            INamedTypeSymbol enclosing => enclosing,
            { } member => member.ContainingType,
            null => null,
        };
        ExpressionFacts facts = ExpressionFacts.Of(read, model.Compilation, place);
        if (setting is not null && !facts.CanBeSet)
        {
            return new ReadExpressionOutcome.NotEvaluable(facts.Symbol, facts.Type, facts.HasEffects, facts.CanBeSet, ExpressionConstruct.Assignment);
        }
        IReadOnlySet<IOperation> hidden = await new HiddenMembers(document).FindAsync(operation, cancellationToken).ConfigureAwait(false);
        (EvaluationStep? plan, string construct) = new EvaluationPlanner(hidden, new ProgramFramework(model.Compilation)).PlanFor(operation);
        return plan is null
            ? new ReadExpressionOutcome.NotEvaluable(facts.Symbol, facts.Type, facts.HasEffects, facts.CanBeSet, construct)
            : new ReadExpressionOutcome.Readable(facts.Symbol, facts.Type, facts.HasEffects, facts.CanBeSet, plan);
    }

    /// <summary>
    /// Returns the first error of a text that is not one whole expression, or <see langword="null"/>. It is parsed alone first, so that it cannot close what
    /// is put around it in the document.
    /// </summary>
    private static ReadExpressionOutcome.Wrong? SyntaxErrorIn(string text, ParseOptions options, bool isInValue)
    {
        Diagnostic? error = SyntaxFactory.ParseExpression(text, options: options, consumeFullText: true)
            .GetDiagnostics()
            .Where(diagnostic => diagnostic.Severity == DiagnosticSeverity.Error)
            .MinBy(diagnostic => diagnostic.Location.SourceSpan.Start);
        return error is null ? null : WrongBecauseOf(error, new TextSpan(0, text.Length), isInValue);
    }

    /// <summary>Returns <paramref name="error"/> in the expression, or in the value when it is not in the expression.</summary>
    private static ReadExpressionOutcome.Wrong WrongBecauseOf(Diagnostic error, TextSpan expression, TextSpan? value) =>
        value is { } other && !expression.Contains(error.Location.SourceSpan) ? WrongBecauseOf(error, other, true) : WrongBecauseOf(error, expression, false);

    private static ReadExpressionOutcome.Wrong WrongBecauseOf(Diagnostic error, TextSpan text, bool isInValue)
    {
        TextSpan span = error.Location.SourceSpan;
        return new ReadExpressionOutcome.Wrong(
            error.GetMessage(),
            error.Id,
            (uint)Math.Clamp(span.Start - text.Start, 0, text.Length),
            (uint)Math.Clamp(span.End - text.Start, 0, text.Length),
            isInValue);
    }

    /// <summary>
    /// Returns the expression in the brackets at <paramref name="start"/>, without brackets and <c>checked</c> of its own, if it fills all of
    /// <paramref name="span"/>, and what it is set to all of <paramref name="value"/>.
    /// </summary>
    private static ExpressionSyntax? ExpressionAt(SyntaxNode root, int start, TextSpan span, TextSpan? value)
    {
        if (root.FindToken(start).Parent is not ParenthesizedExpressionSyntax around || around.OpenParenToken.SpanStart != start || around.CloseParenToken.SpanStart != span.End + 1)
        {
            return null;
        }
        bool isWhole = value is not { } expected
            ? around.Parent is ExpressionStatementSyntax
            : around.Parent is AssignmentExpressionSyntax { Parent: ExpressionStatementSyntax, Right: ParenthesizedExpressionSyntax set } && set.Expression.FullSpan.End <= expected.End + 1 && set.CloseParenToken.SpanStart == expected.End + 1;
        if (!isWhole)
        {
            return null;
        }
        ExpressionSyntax inner = around.Expression;
        while (true)
        {
            switch (inner)
            {
                case ParenthesizedExpressionSyntax brackets:
                    inner = brackets.Expression;
                    break;
                case CheckedExpressionSyntax context:
                    // The operations inside of it know whether they are checked.
                    inner = context.Expression;
                    break;
                default:
                    return inner;
            }
        }
    }
}
