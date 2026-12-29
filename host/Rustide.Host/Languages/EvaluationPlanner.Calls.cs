using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Operations;
using Rustide.Host.Protocol;
using Piece = Rustide.Host.Languages.EvaluationForm.Piece;

namespace Rustide.Host.Languages;

/// <content>Calls and their arguments (EXPREAD-020, EXPREAD-021).</content>
internal sealed partial class EvaluationPlanner
{
    private EvaluationForm? CallOf(IInvocationOperation operation)
    {
        IMethodSymbol method = operation.TargetMethod;
        string name = Escaped(method.Name);
        string?[] typeArguments = [.. method.TypeArguments.Select(ExpressionTypes.ArgumentNameOf)];
        if (typeArguments.Length > 0)
        {
            name += $"<{string.Join(", ", typeArguments)}>";
        }
        string? owner = OwnerOf(method);
        bool isKnown = method.MethodKind == MethodKind.Ordinary
            && !method.ContainingType.IsExtension
            && !typeArguments.Contains(null)
            && (operation.Instance is { } called ? !IsOwnStructure(called) && called.Type is not IArrayTypeSymbol : owner is not null);
        if (!isKnown)
        {
            // What cannot be done in the call stands in front of the reason why the call itself cannot.
            bool canDoContents = (operation.Instance is null || ReceiverOf(operation.Instance) is not null) && ContentsOf(operation.Arguments) is not null;
            return canDoContents ? Fail(ExpressionConstruct.Other) : null;
        }
        // A method that extends a type has no instance, and is called as the static method that it is.
        return operation.Instance is { } instance
            ? CalledOn(operation, instance, name, operation.Arguments, true)
            : ArgumentsOf(operation.Arguments) is { } arguments ? WithArguments(operation.Type, EvaluationForm.OfName($"{owner}.{name}", null), "(", arguments, ")", true) : null;
    }

    private EvaluationForm? CalledOn(IOperation operation, IOperation instance, string method, ImmutableArray<IArgumentOperation> arguments, bool hasEffects) =>
        WithArguments(operation, instance, IsOnThis(instance) ? $"{method}(" : $".{method}(", arguments, ")", hasEffects);

    /// <summary>Returns the form of a member of <paramref name="instance"/> with arguments. A call on <c>this</c> that names no instance is asked without one too.</summary>
    private EvaluationForm? WithArguments(IOperation operation, IOperation instance, string before, ImmutableArray<IArgumentOperation> arguments, string behind, bool hasEffects)
    {
        if (ReceiverOf(instance) is not { } receiver)
        {
            return null;
        }
        if (hidden.Contains(operation))
        {
            return Fail(ExpressionConstruct.HiddenMember);
        }
        bool isUnnamed = IsOnThis(instance) && before != "[";
        return ArgumentsOf(arguments) is { } forms ? WithArguments(operation.Type, isUnnamed ? null : receiver, before, forms, behind, hasEffects) : null;
    }

    private EvaluationForm? WithArguments(ITypeSymbol? type, EvaluationForm? receiver, string before, IReadOnlyList<EvaluationForm> arguments, string behind, bool hasEffects)
    {
        List<Piece> pieces = receiver is null ? [before] : [Piece.Of(receiver, EvaluationForm.Primary), before];
        for (int index = 0; index < arguments.Count; index++)
        {
            AddArgument(pieces, arguments[index], index == 0);
        }
        pieces.Add(behind);
        return Around(type, EvaluationForm.Primary, hasEffects, [.. pieces]);
    }

    private static void AddArgument(List<Piece> pieces, EvaluationForm argument, bool isFirst)
    {
        if (!isFirst)
        {
            pieces.Add(", ");
        }
        pieces.Add(Piece.Of(argument));
    }

    /// <summary>Returns the call of an operator that a type declares, by the name that its method has.</summary>
    private EvaluationForm? OperatorCallOf(IMethodSymbol method, ITypeSymbol? type, params ReadOnlySpan<IOperation> operands)
    {
        List<Content> contents = [];
        foreach (IOperation operand in operands)
        {
            if (ContentOf(operand) is not { } content)
            {
                return null;
            }
            contents.Add(content);
        }
        return OperatorCallOf(method, type, contents);
    }

    private EvaluationForm? OperatorCallOf(IMethodSymbol method, ITypeSymbol? type, IReadOnlyList<Content> contents)
    {
        if (!method.IsStatic || method.ContainingType.TypeKind == TypeKind.Interface || method.Parameters.Length != contents.Count || OwnerOf(method) is not { } owner)
        {
            return Fail(ExpressionConstruct.Other);
        }
        List<EvaluationForm> arguments = [];
        foreach ((Content content, IParameterSymbol parameter) in contents.Zip(method.Parameters))
        {
            if (ArgumentOf(content, parameter.Type) is not { } argument)
            {
                return null;
            }
            arguments.Add(argument);
        }
        return WithArguments(type, null, $"{owner}.{method.Name}(", arguments, ")", true);
    }

    /// <summary>Returns the arguments in the order of the parameters, or notes what cannot be done.</summary>
    private EvaluationForm[]? ArgumentsOf(ImmutableArray<IArgumentOperation> arguments)
    {
        // What stands in an argument is looked into first, since something in it can be what cannot be done.
        if (ContentsOf(arguments) is not { } contents)
        {
            return null;
        }
        EvaluationForm?[] forms = new EvaluationForm?[arguments.Length];
        int[] places = new int[arguments.Length];
        for (int index = 0; index < arguments.Length; index++)
        {
            if (arguments[index].Parameter is not { } parameter || parameter.Ordinal >= forms.Length)
            {
                Fail(ExpressionConstruct.Other);
                return null;
            }
            if (ArgumentOf(arguments[index], parameter, contents[index]) is not { } form)
            {
                return null;
            }
            for (int before = 0; before < index; before++)
            {
                // C# runs the arguments as they are written, the debugger in the order of the parameters.
                EvaluationForm other = forms[places[before]]!;
                if (places[before] > parameter.Ordinal && ((other.HasEffects && !form.IsSteady) || (form.HasEffects && !other.IsSteady)))
                {
                    Fail(ExpressionConstruct.Other);
                    return null;
                }
            }
            places[index] = parameter.Ordinal;
            forms[parameter.Ordinal] = form;
        }
        return forms!;
    }

    private EvaluationForm? ArgumentOf(IArgumentOperation argument, IParameterSymbol parameter, Content? content)
    {
        if (argument.ArgumentKind is ArgumentKind.ParamArray or ArgumentKind.ParamCollection)
        {
            return argument.Value is IArrayCreationOperation { Initializer.ElementValues.IsEmpty: true, Type: IArrayTypeSymbol { ElementType: var elementType } } && framework.EmptyArrayOf(elementType) is { } empty
                ? EvaluationForm.OfName(empty, parameter.Type)
                : Fail(ExpressionConstruct.ParameterArray);
        }
        if (parameter.RefKind != RefKind.None || content is not { } given)
        {
            return Fail(ExpressionConstruct.Argument);
        }
        // The debugger hands over a value to a type argument only as it would write it, or as an object.
        bool isHandedOver = parameter.OriginalDefinition.Type is not ITypeParameterSymbol || parameter.Type.IsReferenceType || ExpressionTypes.HasLiterals(parameter.Type);
        return isHandedOver ? ArgumentOf(given, parameter.Type) : Fail(ExpressionConstruct.Argument);
    }

    /// <summary>Returns what stands in each argument, <see langword="null"/> for one that nobody wrote and that is no constant; or notes what cannot be done.</summary>
    private Content?[]? ContentsOf(ImmutableArray<IArgumentOperation> arguments)
    {
        Content?[] contents = new Content?[arguments.Length];
        for (int index = 0; index < arguments.Length; index++)
        {
            IOperation value = arguments[index].Value;
            switch (arguments[index].ArgumentKind)
            {
                case ArgumentKind.DefaultValue when !value.ConstantValue.HasValue:
                case ArgumentKind.Explicit when value is IDiscardOperation:
                    break;
                case ArgumentKind.ParamArray or ArgumentKind.ParamCollection:
                    IEnumerable<IOperation> elements = value is IArrayCreationOperation { Initializer.ElementValues: var values } ? values : [];
                    if (elements.Any(element => ContentOf(element) is null))
                    {
                        return null;
                    }
                    break;
                default:
                    if (ContentOf(value) is not { } content)
                    {
                        return null;
                    }
                    contents[index] = content;
                    break;
            }
        }
        return contents;
    }

    /// <summary>Returns the value that <paramref name="value"/> hands over, before the compiler converts it by itself.</summary>
    private Content? ContentOf(IOperation value)
    {
        IOperation given = WithoutIdentity(value);
        if (given.ConstantValue.HasValue)
        {
            return new Content(given, null);
        }
        IOperation written = given is IConversionOperation { IsImplicit: true } converted ? converted.Operand : given;
        return FormOf(written) is { } form ? new Content(given, form) : null;
    }

    /// <summary>
    /// Returns the form of an argument for a parameter of the type <paramref name="wanted"/>. The debugger converts nothing: it takes only a value of exactly
    /// that type, and gives a wrong one without an error for a constant of an enum and for an enum that a method returns (EXPREAD-021).
    /// </summary>
    private EvaluationForm? ArgumentOf(Content content, ITypeSymbol wanted)
    {
        IOperation given = content.Given;
        if (content.Written is not { } written)
        {
            return ConstantArgumentOf(given.ConstantValue.Value, given.Type, wanted);
        }
        if (given is IConversionOperation { IsImplicit: true } conversion)
        {
            bool isWidened = ExpressionTypes.IsNumber(conversion.Operand.Type) && ExpressionTypes.IsNumber(wanted) && conversion.OperatorMethod is null;
            return isWidened && ConvertedOf(written, conversion.Operand.Type!, wanted, false) is { } widened ? widened : Fail(ExpressionConstruct.Argument);
        }
        return SymbolEqualityComparer.Default.Equals(given.Type, wanted) && (wanted.TypeKind != TypeKind.Enum || given is ILocalReferenceOperation or IParameterReferenceOperation or IFieldReferenceOperation)
            ? ArgumentOf(written, wanted)
            : Fail(ExpressionConstruct.Argument);
    }

    /// <summary>Returns <paramref name="form"/>, a value of exactly the type <paramref name="wanted"/>, when the debugger takes such a value.</summary>
    private EvaluationForm? ArgumentOf(EvaluationForm form, ITypeSymbol wanted)
    {
        bool canBeExact = wanted is { TypeKind: TypeKind.Class or TypeKind.Struct or TypeKind.Array or TypeKind.Delegate or TypeKind.Enum, IsAbstract: false }
            && wanted.SpecialType != SpecialType.System_Object
            && ExpressionTypes.ValueOfNullable(wanted) is null;
        bool canArrive = !form.IsOneStep || form.CanBeLiteral || framework.CarrierOf(wanted) is { IsArgument: true };
        return canBeExact && canArrive ? form : Fail(ExpressionConstruct.Argument);
    }

    private EvaluationForm? ConstantArgumentOf(object? constant, ITypeSymbol? type, ITypeSymbol wanted)
    {
        if (constant is null)
        {
            string? none = wanted.SpecialType == SpecialType.System_Object ? "null" : framework.NullOf(wanted);
            return none is null ? Fail(ExpressionConstruct.Argument) : EvaluationForm.OfName(none, wanted);
        }
        if (!SymbolEqualityComparer.Default.Equals(type, wanted))
        {
            return Fail(ExpressionConstruct.Argument);
        }
        if (wanted.TypeKind == TypeKind.Enum)
        {
            return framework.EnumArgumentOf(constant, wanted) is { } value ? EvaluationForm.OfName(value, wanted) : Fail(ExpressionConstruct.Argument);
        }
        if (ConstantOf(constant, wanted) is not { } literal)
        {
            return null;
        }
        // The literal of a number that is smaller than `int` is an `int`.
        return ExpressionTypes.HasLiterals(wanted) ? literal
            : ConvertedOf(literal, framework.Int32, wanted, false) ?? Fail(ExpressionConstruct.Argument);
    }

    /// <summary>What an argument hands over.</summary>
    /// <param name="Given">The value, with a conversion that the compiler makes by itself around it.</param>
    /// <param name="Written">The form of what was written, without that conversion; <see langword="null"/> for a constant.</param>
    private sealed record Content(IOperation Given, EvaluationForm? Written);
}
