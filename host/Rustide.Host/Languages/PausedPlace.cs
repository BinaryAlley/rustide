using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Text;

namespace Rustide.Host.Languages;

/// <summary>
/// Puts a text that is in no document at the place of a document where a program is paused, so that it can be completed there
/// (specs/debugger/immediate.md, IMMEDIATE-031).
/// <para>
/// The text gets a block of its own in front of what runs next. The code around it stays, because the types of a lambda's
/// parameters can depend on what the lambda returns; names that are declared behind the block are not in reach of it.
/// </para>
/// </summary>
internal static class PausedPlace
{
    /// <summary>Puts <paramref name="input"/> at <paramref name="place"/>.</summary>
    /// <param name="root">The syntax of the whole document.</param>
    /// <param name="text">The text that <paramref name="root"/> was made of.</param>
    /// <param name="place">Where the statement or the expression begins that runs next.</param>
    /// <param name="input">The text to put there.</param>
    /// <returns>
    /// The new text, where <paramref name="input"/> begins in it, and the name of a local that Roslyn offers there although it has
    /// no value yet, if there is one; or <see langword="null"/> when no program can be paused at the place, because it is in no
    /// body of a method, an accessor, a lambda or an initializer.
    /// </returns>
    public static (SourceText Text, int InputStart, string? LocalWithoutValue)? WithInput(SyntaxNode root, SourceText text, int place, string input)
    {
        SyntaxToken token = root.FindToken(place);
        if (Find(token, place) is not { } around)
        {
            return null;
        }
        // A line end behind the input keeps a comment at its end from reaching the code behind it.
        TextChange change = new(around.Replaced, $"{around.Before}{{\n{input}\n}}{around.After}");
        int inputStart = around.Replaced.Start + around.Before.Length + "{\n".Length;
        IEnumerable<TextChange> removed = StatementsBehind(root, place).Where(span => span.Start >= around.Replaced.End).Select(span => new TextChange(span, string.Empty));
        return (text.WithChanges([change, .. removed]), inputStart, around.LocalWithoutValue);
    }

    /// <summary>Returns what the block of the input replaces, and what stands directly before and behind it.</summary>
    private static Surroundings? Find(SyntaxToken token, int place)
    {
        if (token.Parent is BlockSyntax block && (token == block.OpenBraceToken || token == block.CloseBraceToken))
        {
            return token == block.OpenBraceToken ? AtStartOf(block) : new Surroundings(new TextSpan(token.SpanStart, 0));
        }
        SyntaxNode? child = null;
        for (SyntaxNode? node = token.Parent; node is not null; child = node, node = node.Parent)
        {
            switch (node)
            {
                case ArrowExpressionClauseSyntax arrow:
                    return InsteadOf(arrow);
                case AnonymousFunctionExpressionSyntax { ExpressionBody: { } body } when child == body:
                    return new Surroundings(body.Span, "{ ", $" return {body}; }}");
                case SwitchExpressionArmSyntax arm when child != arm.Pattern:
                    return InsideOf(arm.Expression) with { LocalWithoutValue = LocalThatGets(arm) };
                case WhereClauseSyntax or LetClauseSyntax or OrderingSyntax or SelectClauseSyntax or GroupClauseSyntax or JoinClauseSyntax when child is ExpressionSyntax expression:
                    return InsideOf(expression);
                case FromClauseSyntax { Parent: QueryBodySyntax } from when child == from.Expression:
                    return InsideOf(from.Expression);
                case CatchClauseSyntax clause when child != clause.Block:
                    return AtStartOf(clause.Block);
                case SwitchSectionSyntax section when child is SwitchLabelSyntax && section.Statements.Count > 0:
                    return BeforeStatement(section.Statements.First());
                case ForStatementSyntax loop when IsInHeadOf(loop, child, place):
                    return BeforeStatement(loop.Statement);
                case CommonForEachStatementSyntax loop when child != loop.Statement && place > loop.ForEachKeyword.SpanStart:
                    return BeforeStatement(loop.Statement);
                case LocalDeclarationStatementSyntax declaration when CommaBefore(declaration.Declaration, place) is { } comma:
                    return new Surroundings(comma.Span, ";\n", $"\n{declaration.Declaration.Type} ");
                case StatementSyntax statement:
                    return BeforeStatement(statement);
                case ConstructorInitializerSyntax { Parent: ConstructorDeclarationSyntax { Body: { } body } }:
                    return AtStartOf(body);
                case ConstructorInitializerSyntax { Parent: ConstructorDeclarationSyntax { ExpressionBody: { } body } }:
                    return InsteadOf(body);
                case PropertyDeclarationSyntax { Initializer.Value: var value } when child is EqualsValueClauseSyntax:
                    return new Surroundings(value.Span, "() => ");
                case FieldDeclarationSyntax field when child is not AttributeListSyntax && place >= field.SpanStart && InitializerAt(field, place) is { } value:
                    return new Surroundings(value.Span, "() => ");
                case MemberDeclarationSyntax and not GlobalStatementSyntax:
                    return null;
            }
        }
        return null;
    }

    private static Surroundings AtStartOf(BlockSyntax block) => new(new TextSpan(block.OpenBraceToken.Span.End, 0));

    /// <summary>Returns the place in front of <paramref name="statement"/>, which gets a block around it where only one statement can stand.</summary>
    private static Surroundings BeforeStatement(StatementSyntax statement)
    {
        if (statement is BlockSyntax block)
        {
            return AtStartOf(block);
        }
        return statement.Parent is BlockSyntax or SwitchSectionSyntax or GlobalStatementSyntax
            ? new Surroundings(new TextSpan(statement.SpanStart, 0))
            : new Surroundings(statement.Span, "{ ", $" {statement} }}");
    }

    /// <summary>Returns the place in a lambda around <paramref name="expression"/>, for an expression that no statement can stand beside.</summary>
    private static Surroundings InsideOf(ExpressionSyntax expression) => new(expression.Span, "(() => { ", $" return {expression}; }})()");

    /// <summary>Returns the name of the local that gets its value from the expression that <paramref name="node"/> is a part of, unless it is in a lambda, which runs later.</summary>
    private static string? LocalThatGets(SyntaxNode node) =>
        node.Ancestors().FirstOrDefault(ancestor => ancestor is VariableDeclaratorSyntax or AnonymousFunctionExpressionSyntax or StatementSyntax) is VariableDeclaratorSyntax variable
            ? variable.Identifier.ValueText
            : null;

    /// <summary>Returns the place in the body with which <paramref name="arrow"/> means the same.</summary>
    private static Surroundings InsteadOf(ArrowExpressionClauseSyntax arrow)
    {
        SyntaxToken behind = arrow.GetLastToken().GetNextToken();
        TextSpan replaced = TextSpan.FromBounds(arrow.SpanStart, behind.IsKind(SyntaxKind.SemicolonToken) ? behind.Span.End : arrow.Span.End);
        bool isGetter = arrow.Parent is BasePropertyDeclarationSyntax;
        return new Surroundings(replaced, isGetter ? "{ get { " : "{ ", $" return {arrow.Expression}; {(isGetter ? "} }" : "}")}");
    }

    /// <summary>Returns whether the variables of <paramref name="loop"/> have their values at <paramref name="place"/>, in the head of the loop.</summary>
    private static bool IsInHeadOf(ForStatementSyntax loop, SyntaxNode? child, int place) =>
        child != loop.Statement
        && place > loop.ForKeyword.SpanStart
        && !loop.Initializers.Any(initializer => initializer == child)
        && (loop.Declaration is null || child != loop.Declaration || CommaBefore(loop.Declaration, place) is not null);

    /// <summary>Returns the comma in front of the variable of <paramref name="declaration"/> that <paramref name="place"/> is in, if it is not the first one.</summary>
    private static SyntaxToken? CommaBefore(VariableDeclarationSyntax declaration, int place)
    {
        int index = declaration.Variables.IndexOf(variable => variable.Span.Contains(place));
        return index > 0 ? declaration.Variables.GetSeparator(index - 1) : null;
    }

    /// <summary>Returns the value that a field of <paramref name="field"/> gets at <paramref name="place"/>, which is in front of the first one's name or in one of them.</summary>
    private static ExpressionSyntax? InitializerAt(FieldDeclarationSyntax field, int place)
    {
        if (field.Modifiers.Any(SyntaxKind.ConstKeyword))
        {
            return null;
        }
        SeparatedSyntaxList<VariableDeclaratorSyntax> variables = field.Declaration.Variables;
        return (variables.FirstOrDefault(variable => variable.Span.Contains(place)) ?? variables.First()).Initializer?.Value;
    }

    /// <summary>
    /// Returns the statements of a program without a class that begin at <paramref name="place"/> or behind it. Roslyn offers the
    /// names that they declare, unlike those of a block. Local functions can be called from everywhere.
    /// </summary>
    private static IEnumerable<TextSpan> StatementsBehind(SyntaxNode root, int place) =>
        root is CompilationUnitSyntax unit
            ? unit.Members
                .OfType<GlobalStatementSyntax>()
                .Where(member => member.SpanStart >= place && member.Statement is not LocalFunctionStatementSyntax)
                .Select(member => member.Span)
            : [];

    /// <summary>Where the block of the input is put: <paramref name="Before"/>, the block and <paramref name="After"/> in the place of <paramref name="Replaced"/>.</summary>
    private readonly record struct Surroundings(TextSpan Replaced, string Before = "", string After = "", string? LocalWithoutValue = null);
}
