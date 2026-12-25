using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace Rustide.Host.Languages;

/// <summary>Finds the statements that can never run (SYNTAX-086), with the compiler's analysis of which places a program reaches.</summary>
/// <remarks>
/// That analysis goes through the whole member each time it is asked, so it is asked only where a statement may be out of
/// reach by the way the code is written, and only about as many statements as it takes to find the first one that is.
/// </remarks>
internal static class UnreachableStatements
{
    /// <summary>Finds the statements of <paramref name="root"/> that can never run.</summary>
    /// <param name="root">The document's syntax tree's root.</param>
    /// <param name="model">What the names in the tree mean.</param>
    /// <param name="cancellationToken">Cancels the analysis.</param>
    /// <returns>The outermost such statements, in the order of the text. Local functions are left out, because they can still be called.</returns>
    public static IEnumerable<StatementSyntax> Find(SyntaxNode root, SemanticModel model, CancellationToken cancellationToken)
    {
        int foundUntil = 0;
        foreach (SyntaxNode node in root.DescendantNodesAndSelf())
        {
            cancellationToken.ThrowIfCancellationRequested();
            if (node.SpanStart < foundUntil)
            {
                continue;
            }
            foreach (StatementSyntax statement in FindIn(StatementsOf(node), model, cancellationToken))
            {
                foundUntil = statement.Span.End;
                yield return statement;
            }
        }
    }

    /// <summary>Returns the statements that follow each other directly in <paramref name="node"/>; none when it holds none in that way.</summary>
    private static IEnumerable<StatementSyntax> StatementsOf(SyntaxNode node) => node switch
    {
        BlockSyntax block => block.Statements,
        SwitchSectionSyntax section => section.Statements,
        CompilationUnitSyntax unit => unit.Members.OfType<GlobalStatementSyntax>().Select(global => global.Statement),
        StatementSyntax and not BlockSyntax when DecidingCondition(node) is not null => [(StatementSyntax)node],
        _ => [],
    };

    private static IEnumerable<StatementSyntax> FindIn(IEnumerable<StatementSyntax> all, SemanticModel model, CancellationToken cancellationToken)
    {
        List<StatementSyntax> statements = [.. all.Where(statement => statement is not LocalFunctionStatementSyntax)];
        if (statements.Count == 0)
        {
            yield break;
        }
        SyntaxNode holder = statements[0].Parent is BlockSyntax block ? block : statements[0];
        bool mayBeOutOfReach = DecidingCondition(holder) is { } condition && HasConstantPart(condition, model, cancellationToken);
        int start = 0;
        while (start < statements.Count)
        {
            cancellationToken.ThrowIfCancellationRequested();
            // Without a label, a statement is in reach only when the one before it is, so one question about the last one is mostly enough.
            int end = start + 1;
            while (end < statements.Count && statements[end] is not LabeledStatementSyntax)
            {
                end++;
            }
            int firstCandidate = mayBeOutOfReach ? start : statements.FindIndex(start, end - start, MayEndTheFlow) is >= 0 and int ending ? ending + 1 : end;
            mayBeOutOfReach |= firstCandidate < end || MayEndTheFlow(statements[end - 1]);
            if (firstCandidate < end && !IsReached(statements[end - 1], model))
            {
                int low = firstCandidate;
                int high = end - 1;
                while (low < high)
                {
                    int middle = (low + high) / 2;
                    (low, high) = IsReached(statements[middle], model) ? (middle + 1, high) : (low, middle);
                }
                for (int index = low; index < end; index++)
                {
                    yield return statements[index];
                }
            }
            start = end;
        }
    }

    /// <summary>Returns the expression that decides whether <paramref name="statement"/>, which is the body of another statement, runs; or <see langword="null"/>.</summary>
    private static ExpressionSyntax? DecidingCondition(SyntaxNode statement) => statement.Parent switch
    {
        IfStatementSyntax choice => choice.Condition,
        ElseClauseSyntax { Parent: IfStatementSyntax choice } => choice.Condition,
        WhileStatementSyntax loop => loop.Condition,
        ForStatementSyntax loop => loop.Condition,
        CatchClauseSyntax handler => handler.Filter?.FilterExpression,
        SwitchSectionSyntax { Parent: SwitchStatementSyntax choice } => choice.Expression,
        _ => null,
    };

    /// <summary>Returns whether <paramref name="condition"/>, or a part of it that can decide it, has always the same value.</summary>
    private static bool HasConstantPart(ExpressionSyntax condition, SemanticModel model, CancellationToken cancellationToken)
    {
        Stack<ExpressionSyntax> parts = new([condition]);
        while (parts.TryPop(out ExpressionSyntax? part))
        {
            switch (part)
            {
                case ParenthesizedExpressionSyntax parentheses:
                    parts.Push(parentheses.Expression);
                    break;
                case PrefixUnaryExpressionSyntax { RawKind: (int)SyntaxKind.LogicalNotExpression } negation:
                    parts.Push(negation.Operand);
                    break;
                case BinaryExpressionSyntax { RawKind: (int)SyntaxKind.LogicalAndExpression or (int)SyntaxKind.LogicalOrExpression } both:
                    parts.Push(both.Left);
                    parts.Push(both.Right);
                    break;
                default:
                    if (model.GetConstantValue(part, cancellationToken).HasValue)
                    {
                        return true;
                    }
                    break;
            }
        }
        return false;
    }

    /// <summary>Returns whether what comes after <paramref name="statement"/> may be out of reach because of something in it.</summary>
    private static bool MayEndTheFlow(StatementSyntax statement) => statement
        .DescendantNodesAndSelf(node => node is not (AnonymousFunctionExpressionSyntax or LocalFunctionStatementSyntax))
        .Any(node => node is ReturnStatementSyntax or ThrowStatementSyntax or ThrowExpressionSyntax or BreakStatementSyntax or ContinueStatementSyntax
            or GotoStatementSyntax or YieldStatementSyntax { RawKind: (int)SyntaxKind.YieldBreakStatement } or WhileStatementSyntax or ForStatementSyntax or DoStatementSyntax);

    private static bool IsReached(StatementSyntax statement, SemanticModel model)
    {
        // For a statement with a label, the analysis tells whether the place before the label is reached, and not whether a `goto` reaches it.
        while (statement is LabeledStatementSyntax labeled)
        {
            statement = labeled.Statement;
        }
        return model.AnalyzeControlFlow(statement) is not { Succeeded: true, StartPointIsReachable: false };
    }
}
