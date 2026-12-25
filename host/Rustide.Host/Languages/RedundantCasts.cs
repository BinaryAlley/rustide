using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace Rustide.Host.Languages;

/// <summary>
/// Tells which casts a program does exactly the same without (SYNTAX-086). Roslyn's public interface has no call for that, so
/// this knows two sorts that are sure: a cast to the type that the value has already, and one to the type that the place it is
/// written in, such as a <c>return</c>, converts the value to anyway. Every other cast counts as needed.
/// </summary>
internal static class RedundantCasts
{
    /// <summary>Returns whether the program does exactly the same without <paramref name="cast"/>.</summary>
    /// <param name="cast">The cast.</param>
    /// <param name="model">What the names around it mean.</param>
    /// <param name="cancellationToken">Cancels the analysis.</param>
    /// <returns>Whether it is redundant; <see langword="false"/> where that is not sure.</returns>
    public static bool IsRedundant(CastExpressionSyntax cast, SemanticModel model, CancellationToken cancellationToken)
    {
        if (!HasTypeOfItsOwn(WithoutParentheses(cast.Expression))
            || model.GetTypeInfo(cast.Type, cancellationToken).Type is not { TypeKind: not TypeKind.Error } type
            || model.GetTypeInfo(cast.Expression, cancellationToken).Type is not { TypeKind: not TypeKind.Error } valueType)
        {
            return false;
        }
        return IsSameType(type, valueType) ? !ChangesTheValue(cast, type, model, cancellationToken) : IsMadeAnyway(cast, type, model, cancellationToken);
    }

    /// <summary>Returns whether <paramref name="value"/> has the same type wherever it stands, and is not one that takes its type from the place.</summary>
    private static bool HasTypeOfItsOwn(ExpressionSyntax value) => value is not (
        LiteralExpressionSyntax { RawKind: (int)SyntaxKind.NullLiteralExpression or (int)SyntaxKind.DefaultLiteralExpression }
        or AnonymousFunctionExpressionSyntax
        or CollectionExpressionSyntax
        or ConditionalExpressionSyntax
        or ImplicitObjectCreationExpressionSyntax
        or ImplicitStackAllocArrayCreationExpressionSyntax
        or InterpolatedStringExpressionSyntax
        or StackAllocArrayCreationExpressionSyntax
        or SwitchExpressionSyntax
        or ThrowExpressionSyntax
        or TupleExpressionSyntax);

    /// <summary>Returns whether a value of <paramref name="valueType"/> has <paramref name="type"/> in every respect, the names in tuples and what may be null included.</summary>
    private static bool IsSameType(ITypeSymbol type, ITypeSymbol valueType)
    {
        if (type.IsReferenceType && type.NullableAnnotation == NullableAnnotation.Annotated && valueType.NullableAnnotation != NullableAnnotation.Annotated)
        {
            return false;
        }
        return SymbolEqualityComparer.IncludeNullability.Equals(
            type.WithNullableAnnotation(NullableAnnotation.None),
            valueType.WithNullableAnnotation(NullableAnnotation.None));
    }

    /// <summary>
    /// Returns whether <paramref name="cast"/>, to the type that its value has already, may do something all the same: it rounds a
    /// calculated floating-point number to its type, and it makes a copy of a structure, which what follows then changes or refers to.
    /// </summary>
    private static bool ChangesTheValue(CastExpressionSyntax cast, ITypeSymbol type, SemanticModel model, CancellationToken cancellationToken)
    {
        if (type.SpecialType is SpecialType.System_Single or SpecialType.System_Double)
        {
            ExpressionSyntax value = WithoutParentheses(cast.Expression);
            return value is not (LiteralExpressionSyntax or ElementAccessExpressionSyntax)
                && model.GetSymbolInfo(value, cancellationToken).Symbol is not IFieldSymbol;
        }
        SyntaxNode place = PlaceOf(cast);
        bool isCopied = !type.IsReferenceType && type is not { IsReadOnly: true } && type.SpecialType == SpecialType.None && type.TypeKind != TypeKind.Enum;
        if (isCopied && place.Parent is MemberAccessExpressionSyntax or ElementAccessExpressionSyntax or ConditionalAccessExpressionSyntax)
        {
            return true;
        }
        return place.Parent is ArgumentSyntax argument && ParameterOf(argument, model, cancellationToken) is { RefKind: not RefKind.None };
    }

    /// <summary>Returns whether the place that <paramref name="cast"/> is written in converts the value to <paramref name="type"/> without it, in the same way.</summary>
    private static bool IsMadeAnyway(CastExpressionSyntax cast, ITypeSymbol type, SemanticModel model, CancellationToken cancellationToken)
    {
        if (!IsPlain(model.ClassifyConversion(cast.Expression, type)))
        {
            return false;
        }
        SyntaxNode place = PlaceOf(cast);
        ITypeSymbol? placeType = model.GetTypeInfo(place, cancellationToken).ConvertedType;
        if (placeType is null || !IsSameType(placeType, type))
        {
            return false;
        }
        return place.Parent switch
        {
            ReturnStatementSyntax or YieldStatementSyntax => !IsInFunctionWithoutDeclaredType(place),
            ArrowExpressionClauseSyntax => true,
            EqualsValueClauseSyntax { Parent: PropertyDeclarationSyntax } => true,
            EqualsValueClauseSyntax { Parent: VariableDeclaratorSyntax { Parent: VariableDeclarationSyntax declaration } } => !declaration.Type.IsVar,
            AssignmentExpressionSyntax { RawKind: (int)SyntaxKind.SimpleAssignmentExpression } assignment => assignment.Right == place,
            ArgumentSyntax argument => CallsTheSame(argument, model, cancellationToken),
            _ => false,
        };
    }

    /// <summary>Returns whether <paramref name="conversion"/> happens by itself, and in the same way as with a cast.</summary>
    private static bool IsPlain(Conversion conversion) =>
        conversion is { IsImplicit: true, IsUserDefined: false } && (conversion.IsNumeric || conversion.IsReference || conversion.IsBoxing || conversion.IsNullable);

    /// <summary>Returns whether <paramref name="place"/> belongs to a lambda expression or an anonymous method, whose type can follow from what it returns.</summary>
    private static bool IsInFunctionWithoutDeclaredType(SyntaxNode place) =>
        place.Ancestors().FirstOrDefault(node => node is AnonymousFunctionExpressionSyntax or LocalFunctionStatementSyntax or MemberDeclarationSyntax)
            is AnonymousFunctionExpressionSyntax;

    /// <summary>
    /// Returns whether the call that <paramref name="argument"/> belongs to is the same without the cast in it, and without the casts in
    /// all its arguments, so that none of several casts that need each other counts as redundant.
    /// </summary>
    private static bool CallsTheSame(ArgumentSyntax argument, SemanticModel model, CancellationToken cancellationToken)
    {
        if (argument.Parent is not ArgumentListSyntax { Parent: ExpressionSyntax call and (InvocationExpressionSyntax or ObjectCreationExpressionSyntax) } list
            || ParameterOf(argument, model, cancellationToken) is not { RefKind: RefKind.None, IsParams: false }
            || model.GetSymbolInfo(call, cancellationToken).Symbol is not { } called)
        {
            return false;
        }
        IEnumerable<ExpressionSyntax> allCasts = list.Arguments.Select(each => each.Expression).Where(each => WithoutParentheses(each) is CastExpressionSyntax);
        return IsStillCalled(called, call, [argument.Expression], model) && IsStillCalled(called, call, allCasts, model);
    }

    private static bool IsStillCalled(ISymbol called, ExpressionSyntax call, IEnumerable<ExpressionSyntax> casts, SemanticModel model)
    {
        ExpressionSyntax without = call.ReplaceNodes(casts, (original, _) => ((CastExpressionSyntax)WithoutParentheses(original)).Expression);
        ISymbol? nowCalled = model.GetSpeculativeSymbolInfo(call.SpanStart, without, SpeculativeBindingOption.BindAsExpression).Symbol;
        return SymbolEqualityComparer.Default.Equals(nowCalled, called);
    }

    /// <summary>Returns the parameter that <paramref name="argument"/> is for, or <see langword="null"/> when it is not known.</summary>
    private static IParameterSymbol? ParameterOf(ArgumentSyntax argument, SemanticModel model, CancellationToken cancellationToken) =>
        (model.GetOperation(argument, cancellationToken) as Microsoft.CodeAnalysis.Operations.IArgumentOperation)?.Parameter;

    /// <summary>Returns <paramref name="cast"/> with all parentheses around it.</summary>
    private static SyntaxNode PlaceOf(CastExpressionSyntax cast)
    {
        ExpressionSyntax place = cast;
        while (place.Parent is ParenthesizedExpressionSyntax parentheses)
        {
            place = parentheses;
        }
        return place;
    }

    private static ExpressionSyntax WithoutParentheses(ExpressionSyntax expression)
    {
        while (expression is ParenthesizedExpressionSyntax parentheses)
        {
            expression = parentheses.Expression;
        }
        return expression;
    }
}
