using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.FindSymbols;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>Tells how a place uses its symbol, and which definition it belongs to (FINDREF-002, FINDREF-010).</summary>
internal static class ReferenceUses
{
    /// <summary>Returns whether the symbol, or what stands for its constructor, is written as code at <paramref name="location"/>.</summary>
    /// <param name="root">The root of the document's syntax tree.</param>
    /// <param name="location">What Roslyn found in it.</param>
    /// <returns><see langword="false"/> for a use that nobody wrote, such as that of <c>GetEnumerator</c> in a loop, and for a name in a string.</returns>
    public static bool IsWritten(SyntaxNode root, ReferenceLocation location)
    {
        if (location.Location.SourceSpan.IsEmpty)
        {
            return false;
        }
        SyntaxToken token = TokenAt(root, location.Location.SourceSpan.Start);
        return location.IsImplicit
            ? token.Parent is ImplicitObjectCreationExpressionSyntax or ConstructorInitializerSyntax
            : token.Kind() is not (SyntaxKind.StringLiteralToken or SyntaxKind.SingleLineRawStringLiteralToken or SyntaxKind.MultiLineRawStringLiteralToken);
    }

    /// <summary>Returns the token of <paramref name="root"/> at <paramref name="position"/>, also one in a documentation comment.</summary>
    /// <param name="root">The root of a syntax tree.</param>
    /// <param name="position">A position in its text.</param>
    /// <returns>The token.</returns>
    public static SyntaxToken TokenAt(SyntaxNode root, int position) => root.FindToken(position, findInsideTrivia: true);

    /// <summary>
    /// Returns the definition whose use <paramref name="name"/> is, and how it uses it. Where an object is created the definition
    /// is the constructor, also when Roslyn relates the place to the type as well.
    /// </summary>
    /// <param name="symbol">The symbol that Roslyn relates the place to.</param>
    /// <param name="name">The token at the place.</param>
    /// <param name="model">What the names of the document mean.</param>
    /// <param name="cancellationToken">Cancels the work.</param>
    /// <returns>The definition, and one of <see cref="ReferenceKind"/>.</returns>
    public static (ISymbol Definition, string Kind) UseOf(ISymbol symbol, SyntaxToken name, SemanticModel model, CancellationToken cancellationToken)
    {
        SyntaxNode? creation = CreationAt(name);
        ISymbol? created = creation is null ? null : model.GetSymbolInfo(creation, cancellationToken).Symbol;
        ISymbol definition = (symbol.OriginalDefinition, created?.OriginalDefinition) switch
        {
            // Nobody wrote the constructor of a delegate, and its parameters mean nothing to a person.
            (IMethodSymbol { MethodKind: MethodKind.Constructor, ContainingType: { TypeKind: TypeKind.Delegate } type }, _) => type,
            (INamedTypeSymbol { TypeKind: not TypeKind.Delegate }, IMethodSymbol { MethodKind: MethodKind.Constructor } constructor) => constructor,
            // The accessors of a property or an event are no definitions of their own.
            (IMethodSymbol { AssociatedSymbol: { } owner }, _) => owner,
            (var found, _) => found,
        };
        return (definition, KindOf(definition, name, creation, model, cancellationToken));
    }

    private static string KindOf(ISymbol definition, SyntaxToken name, SyntaxNode? creation, SemanticModel model, CancellationToken cancellationToken)
    {
        if (creation is not null && definition is INamedTypeSymbol or IMethodSymbol { MethodKind: MethodKind.Constructor })
        {
            return ReferenceKind.Constructor;
        }
        if (IsInNameOf(name, model, cancellationToken))
        {
            return ReferenceKind.Name;
        }
        bool isInComment = name.Parent?.FirstAncestorOrSelf<DocumentationCommentTriviaSyntax>() is not null;
        return definition switch
        {
            IMethodSymbol => !isInComment && IsCalled(name) ? ReferenceKind.Read : ReferenceKind.Name,
            IFieldSymbol or IPropertySymbol or IEventSymbol or ILocalSymbol or IParameterSymbol or IRangeVariableSymbol =>
                isInComment ? ReferenceKind.Other : AccessAt(name),
            _ => ReferenceKind.Other,
        };
    }

    /// <summary>Returns the syntax that creates an object with the type or the keyword <paramref name="name"/>, or <see langword="null"/> when none does.</summary>
    private static SyntaxNode? CreationAt(SyntaxToken name)
    {
        if (name.Parent is ImplicitObjectCreationExpressionSyntax or ConstructorInitializerSyntax)
        {
            return name.Parent;
        }
        SyntaxNode? type = name.Parent;
        while ((type?.Parent is QualifiedNameSyntax qualified && qualified.Right == type) || (type?.Parent is AliasQualifiedNameSyntax aliased && aliased.Name == type))
        {
            type = type.Parent;
        }
        return type?.Parent switch
        {
            ObjectCreationExpressionSyntax creation when creation.Type == type => creation,
            AttributeSyntax attribute when attribute.Name == type => attribute,
            PrimaryConstructorBaseTypeSyntax baseType when baseType.Type == type => baseType,
            _ => null,
        };
    }

    // A method can have the name `nameof`. Then the call has a symbol, which the operator has not.
    private static bool IsInNameOf(SyntaxToken name, SemanticModel model, CancellationToken cancellationToken) =>
        name.Parent is { } parent
        && parent.Ancestors().OfType<InvocationExpressionSyntax>().Any(call =>
            call.Expression is IdentifierNameSyntax { Identifier.ValueText: "nameof" }
            && call.ArgumentList.Span.Contains(name.Span)
            && model.GetSymbolInfo(call, cancellationToken).Symbol is null);

    // An operator is called where it is written.
    private static bool IsCalled(SyntaxToken name) =>
        !name.IsKind(SyntaxKind.IdentifierToken) || (ExpressionAt(name) is { } expression && expression.Parent is InvocationExpressionSyntax call && call.Expression == expression);

    /// <summary>Returns how the variable, field, property or event <paramref name="name"/> is used.</summary>
    private static string AccessAt(SyntaxToken name)
    {
        SyntaxNode? expression = ExpressionAt(name);
        return expression?.Parent switch
        {
            // `Items = { 1, 2 }` in an initializer adds to what is there.
            AssignmentExpressionSyntax { Right: not InitializerExpressionSyntax } assignment when assignment.Left == expression =>
                assignment.IsKind(SyntaxKind.SimpleAssignmentExpression) ? ReferenceKind.Write : ReferenceKind.ReadWrite,
            ArgumentSyntax argument => argument.RefKindKeyword.Kind() switch
            {
                SyntaxKind.OutKeyword => ReferenceKind.Write,
                SyntaxKind.RefKeyword => ReferenceKind.ReadWrite,
                _ => IsSetWithOthers(argument) ? ReferenceKind.Write : ReferenceKind.Read,
            },
            PrefixUnaryExpressionSyntax { RawKind: (int)SyntaxKind.PreIncrementExpression or (int)SyntaxKind.PreDecrementExpression } => ReferenceKind.ReadWrite,
            PostfixUnaryExpressionSyntax { RawKind: (int)SyntaxKind.PostIncrementExpression or (int)SyntaxKind.PostDecrementExpression } => ReferenceKind.ReadWrite,
            RefExpressionSyntax => ReferenceKind.ReadWrite,
            // `[Mark(Size = 1)]` sets the property, and `Take(size: 1)` only says which parameter is meant.
            NameEqualsSyntax { Parent: AttributeArgumentSyntax } => ReferenceKind.Write,
            NameColonSyntax { Parent: ArgumentSyntax or AttributeArgumentSyntax } => ReferenceKind.Other,
            _ => ReferenceKind.Read,
        };
    }

    /// <summary>Returns whether <paramref name="argument"/> is part of a tuple that something is assigned to, as in <c>(first, second) = pair</c>.</summary>
    private static bool IsSetWithOthers(ArgumentSyntax argument)
    {
        SyntaxNode node = argument;
        while (node is ArgumentSyntax { Parent: TupleExpressionSyntax tuple })
        {
            node = tuple.Parent is ArgumentSyntax outer ? outer : tuple;
        }
        return node is TupleExpressionSyntax
            && ((node.Parent is AssignmentExpressionSyntax assignment && assignment.Left == node) || (node.Parent is ForEachVariableStatementSyntax loop && loop.Variable == node));
    }

    /// <summary>Returns the whole expression that <paramref name="name"/> is the last name of, with the parentheses around it.</summary>
    private static SyntaxNode? ExpressionAt(SyntaxToken name)
    {
        // An indexer has no name: its place is in the brackets.
        SyntaxNode? node = name.Parent is BracketedArgumentListSyntax brackets ? brackets.Parent : name.Parent;
        while (true)
        {
            switch (node?.Parent)
            {
                case MemberAccessExpressionSyntax access when access.Name == node:
                case MemberBindingExpressionSyntax:
                case ParenthesizedExpressionSyntax:
                case PostfixUnaryExpressionSyntax { RawKind: (int)SyntaxKind.SuppressNullableWarningExpression }:
                    node = node.Parent;
                    break;
                default:
                    return node;
            }
        }
    }
}
