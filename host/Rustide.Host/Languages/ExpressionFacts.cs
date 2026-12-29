using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Operations;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>What is known about an expression besides its value (EXPREAD-012).</summary>
/// <param name="Symbol">What its outermost operation is, one of <see cref="ExpressionSymbol"/>.</param>
/// <param name="Type">Its type as C# writes it in short, or <see langword="null"/> for none.</param>
/// <param name="HasEffects">Whether evaluating it can change something.</param>
/// <param name="CanBeSet">Whether a value can be assigned to it.</param>
internal sealed record ExpressionFacts(string Symbol, string? Type, bool HasEffects, bool CanBeSet)
{
    /// <summary>Returns the facts of <paramref name="operation"/>.</summary>
    /// <param name="operation">The outermost operation of the expression.</param>
    /// <param name="compilation">What the expression was read in.</param>
    /// <param name="place">The type that the program is paused in.</param>
    /// <returns>The facts.</returns>
    public static ExpressionFacts Of(IOperation operation, Compilation compilation, INamedTypeSymbol? place) => new(
        SymbolOf(operation),
        ExpressionTypes.ShortNameOf(operation.Type),
        operation.DescendantsAndSelf().Any(IsEffect),
        CanSet(operation, compilation, place));

    /// <summary>Returns whether <paramref name="operation"/> itself can change something: a call, an assignment, <c>await</c>, or the creation of an object.</summary>
    /// <param name="operation">The operation.</param>
    /// <returns>Whether it can.</returns>
    public static bool IsEffect(IOperation operation) => operation is IInvocationOperation or IDynamicInvocationOperation or IFunctionPointerInvocationOperation
        or IAssignmentOperation or IIncrementOrDecrementOperation or IAwaitOperation
        or IObjectCreationOperation or IDynamicObjectCreationOperation or ITypeParameterObjectCreationOperation or IAnonymousObjectCreationOperation
        or IArrayCreationOperation or ICollectionExpressionOperation or IWithOperation;

    private static string SymbolOf(IOperation operation) => operation switch
    {
        ILocalReferenceOperation or IParameterReferenceOperation or IInstanceReferenceOperation or IArrayElementReferenceOperation => ExpressionSymbol.Variable,
        IPropertyReferenceOperation or IImplicitIndexerReferenceOperation or IDynamicIndexerAccessOperation => ExpressionSymbol.Property,
        IFieldReferenceOperation => ExpressionSymbol.Field,
        IInvocationOperation or IDynamicInvocationOperation or IFunctionPointerInvocationOperation => ExpressionSymbol.Method,
        _ => ExpressionSymbol.Calculation,
    };

    private static bool CanSet(IOperation operation, Compilation compilation, INamedTypeSymbol? place) => operation switch
    {
        ILocalReferenceOperation { Local: var local } =>
            !local.IsConst && !local.IsForEach && !local.IsUsing && !local.IsFixed && local.RefKind != RefKind.RefReadOnly,
        IParameterReferenceOperation { Parameter: var parameter } => parameter.RefKind is not (RefKind.In or RefKind.RefReadOnlyParameter),
        IArrayElementReferenceOperation => true,
        IFieldReferenceOperation { Field: var field, Instance: var instance } =>
            !field.IsConst && !field.IsReadOnly && !field.IsFixedSizeBuffer && IsPartOfVariable(instance, compilation, place),
        IPropertyReferenceOperation { Property: var property, Instance: var instance } =>
            property.RefKind == RefKind.Ref || (CanCallSetter(property, instance, compilation, place) && IsPartOfVariable(instance, compilation, place)),
        _ => false,
    };

    /// <summary>Returns whether a member of <paramref name="instance"/> that is set stays set: that of a structure does only when the structure is in a variable itself.</summary>
    private static bool IsPartOfVariable(IOperation? instance, Compilation compilation, INamedTypeSymbol? place) =>
        instance?.Type is not { IsValueType: true }
        || instance is IInstanceReferenceOperation
        || (instance is not IPropertyReferenceOperation { Property.RefKind: RefKind.None } && CanSet(instance, compilation, place));

    private static bool CanCallSetter(IPropertySymbol property, IOperation? instance, Compilation compilation, INamedTypeSymbol? place)
    {
        // A property that overrides only the getter still has the setter of the one that it overrides.
        IPropertySymbol? declaring = property;
        while (declaring is { SetMethod: null })
        {
            declaring = declaring.OverriddenProperty;
        }
        return declaring?.SetMethod is { IsInitOnly: false } setter && place is not null && compilation.IsSymbolAccessibleWithin(setter, place, instance?.Type);
    }
}
