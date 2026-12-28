using System.Collections.Immutable;
using System.Globalization;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Operations;
using Rustide.Host.Protocol;
using Piece = Rustide.Host.Languages.EvaluationForm.Piece;

namespace Rustide.Host.Languages;

/// <summary>
/// Turns the operations of an expression into what the debugger is asked (EXPREAD-013, EXPREAD-020, EXPREAD-021). <see cref="FormOf"/> is the one place that
/// decides about each kind of operation; a kind that it does not know cannot be evaluated.
/// </summary>
/// <param name="hidden">The operations whose member the debugger would mistake for another.</param>
internal sealed class EvaluationPlanner(IReadOnlySet<IOperation> hidden)
{
    private const int Unary = 90;

    private string? _construct;

    /// <summary>Returns the plan for <paramref name="operation"/>, or the first thing in it that cannot be done.</summary>
    /// <param name="operation">The outermost operation of the expression.</param>
    /// <returns>The plan; or <see langword="null"/> and the construct, one of <see cref="ExpressionConstruct"/>.</returns>
    public (EvaluationStep? Plan, string Construct) PlanFor(IOperation operation)
    {
        EvaluationForm? form = FormOf(operation);
        if (form is null || !IsWithinLimits(form.Step))
        {
            return (null, _construct ?? ExpressionConstruct.Other);
        }
        return (form.Step, ExpressionConstruct.Other);
    }

    /// <summary>Returns the form of <paramref name="operation"/>, or <see langword="null"/> when it cannot be done, which <see cref="Fail"/> then has noted.</summary>
    private EvaluationForm? FormOf(IOperation operation) => operation switch
    {
        { ConstantValue: { HasValue: true, Value: var value } } => ConstantOf(value, operation.Type),
        ILocalReferenceOperation { IsDeclaration: true } or IDeclarationExpressionOperation => Fail(ExpressionConstruct.Declaration),
        ILocalReferenceOperation { Local: var local } => EvaluationForm.OfName(Escaped(local.Name), local.Type),
        IParameterReferenceOperation { Parameter: var parameter } when !IsCapturedByType(parameter, operation) => EvaluationForm.OfName(Escaped(parameter.Name), parameter.Type),
        IInstanceReferenceOperation { ReferenceKind: InstanceReferenceKind.ContainingTypeInstance, Syntax: not BaseExpressionSyntax } => EvaluationForm.OfName("this", operation.Type),
        IFieldReferenceOperation field => FieldOf(field),
        IPropertyReferenceOperation property => PropertyOf(property),
        IArrayElementReferenceOperation element => ElementOf(element),
        IInvocationOperation call => CallOf(call),
        IBinaryOperation binary => BinaryOf(binary),
        IUnaryOperation unary => UnaryOf(unary),
        IConversionOperation conversion => ConversionOf(conversion),
        IParenthesizedOperation { Operand: var operand } => FormOf(operand),
        IDelegateCreationOperation { Target: IAnonymousFunctionOperation } or IAnonymousFunctionOperation => Fail(ExpressionConstruct.Lambda),
        ITranslatedQueryOperation => Fail(ExpressionConstruct.Query),
        IObjectCreationOperation or IDynamicObjectCreationOperation or ITypeParameterObjectCreationOperation or IAnonymousObjectCreationOperation
            or IArrayCreationOperation or ICollectionExpressionOperation or IWithOperation or ITupleOperation => Fail(ExpressionConstruct.Creation),
        IAwaitOperation => Fail(ExpressionConstruct.Await),
        IIsPatternOperation or ISwitchExpressionOperation => Fail(ExpressionConstruct.Pattern),
        IIsTypeOperation => Fail(ExpressionConstruct.TypeTest),
        IRangeOperation or IImplicitIndexerReferenceOperation => Fail(ExpressionConstruct.Range),
        IAssignmentOperation or IIncrementOrDecrementOperation => Fail(ExpressionConstruct.Assignment),
        _ => Fail(ExpressionConstruct.Other),
    };

    /// <summary>Notes what cannot be done, unless something in front of it cannot be done either.</summary>
    private EvaluationForm? Fail(string construct)
    {
        _construct ??= construct;
        return null;
    }

    /// <summary>Returns the form for a text around operands, or notes that no text runs them in the order of C#.</summary>
    private EvaluationForm? Around(ITypeSymbol? type, int binding, bool hasEffects, params ReadOnlySpan<Piece> pieces) =>
        EvaluationForm.Around(type, binding, hasEffects, pieces) ?? Fail(ExpressionConstruct.Other);

    private EvaluationForm? ConstantOf(object? value, ITypeSymbol? type) =>
        ExpressionTypes.LiteralOf(value, type) is { } literal ? EvaluationForm.OfConstant(literal, type) : Fail(ExpressionConstruct.Other);

    private EvaluationForm? FieldOf(IFieldReferenceOperation operation)
    {
        IFieldSymbol field = operation.Field;
        if (operation.Instance is not { } instance)
        {
            return StaticMemberOf(field, operation.Type);
        }
        string name = field.ContainingType.IsTupleType ? TupleElementNameOf(field.CorrespondingTupleField ?? field) : Escaped(field.Name);
        return MemberOf(operation, instance, name);
    }

    /// <summary>Returns the name that an element of a tuple really has: the eighth is the first one of <c>Rest</c>.</summary>
    private static string TupleElementNameOf(IFieldSymbol element)
    {
        const int ElementsBeforeRest = 7;
        const string Prefix = "Item";
        if (!element.Name.StartsWith(Prefix, StringComparison.Ordinal) || !int.TryParse(element.Name.AsSpan(Prefix.Length), NumberStyles.None, CultureInfo.InvariantCulture, out int number))
        {
            return element.Name;
        }
        int rests = (number - 1) / ElementsBeforeRest;
        return string.Concat(Enumerable.Repeat("Rest.", rests)) + string.Create(CultureInfo.InvariantCulture, $"{Prefix}{number - (rests * ElementsBeforeRest)}");
    }

    private EvaluationForm? PropertyOf(IPropertyReferenceOperation operation)
    {
        IPropertySymbol property = operation.Property;
        if (operation.Instance is not { } instance)
        {
            return StaticMemberOf(property, operation.Type);
        }
        if (instance.Type is IArrayTypeSymbol)
        {
            // The debugger knows no member of an array, but tells how many elements it has.
            return FormOf(instance) is not { } array ? null
                : property.Name == nameof(Array.Length) ? EvaluationForm.OfLength(array)
                : Fail(ExpressionConstruct.Other);
        }
        bool isAskedByMethod = property.ContainingType.SpecialType == SpecialType.System_String || property.ContainingType.OriginalDefinition.SpecialType == SpecialType.System_Nullable_T;
        if (isAskedByMethod && property.GetMethod is { } getter)
        {
            return CalledOn(operation, instance, getter.Name, operation.Arguments, false);
        }
        if (!property.IsIndexer)
        {
            return MemberOf(operation, instance, Escaped(property.Name));
        }
        return instance.Type is { IsRefLikeType: true } ? Fail(ExpressionConstruct.Other) : WithArguments(operation, instance, "[", operation.Arguments, "]", false);
    }

    private EvaluationForm? ElementOf(IArrayElementReferenceOperation operation)
    {
        if (ReceiverOf(operation.ArrayReference) is not { } array)
        {
            return null;
        }
        List<Piece> pieces = [Piece.Of(array, EvaluationForm.Primary), "["];
        foreach (IOperation index in operation.Indices)
        {
            if (index.Type?.SpecialType != SpecialType.System_Int32)
            {
                return Fail(ExpressionTypes.IsNumber(index.Type) ? ExpressionConstruct.Conversion : ExpressionConstruct.Range);
            }
            if (ArgumentOf(index, index.Type) is not { } form)
            {
                return null;
            }
            AddArgument(pieces, form, pieces.Count == 2);
        }
        pieces.Add("]");
        return Around(operation.Type, EvaluationForm.Primary, false, [.. pieces]);
    }

    private EvaluationForm? CallOf(IInvocationOperation operation)
    {
        IMethodSymbol method = operation.TargetMethod;
        // The syntax tells a method that extends a type from the same one called as a static method: it has no instance in either case.
        bool isExtensionCall = method.IsExtensionMethod && operation.Arguments.Any(argument => argument.Syntax is not ArgumentSyntax && argument.ArgumentKind == ArgumentKind.Explicit);
        if (method.MethodKind != MethodKind.Ordinary || method.ContainingType.IsExtension || isExtensionCall)
        {
            return Fail(ContentsFail(operation) ?? ExpressionConstruct.Other);
        }
        string name = Escaped(method.Name);
        if (!method.TypeArguments.IsEmpty)
        {
            string?[] typeArguments = [.. method.TypeArguments.Select(ExpressionTypes.ArgumentNameOf)];
            if (typeArguments.Contains(null))
            {
                return Fail(ContentsFail(operation) ?? ExpressionConstruct.Other);
            }
            name += $"<{string.Join(", ", typeArguments)}>";
        }
        if (operation.Instance is { } instance)
        {
            bool isOwnMethodOfStructure = instance is IInstanceReferenceOperation && instance.Type is { IsValueType: true };
            return isOwnMethodOfStructure || instance.Type is IArrayTypeSymbol
                ? Fail(ContentsFail(operation) ?? ExpressionConstruct.Other)
                : CalledOn(operation, instance, name, operation.Arguments, true);
        }
        return OwnerOf(method) is { } owner ? WithArguments(operation, EvaluationForm.OfName($"{owner}.{name}", null), "(", operation.Arguments, ")", true) : Fail(ExpressionConstruct.Other);
    }

    /// <summary>Returns what cannot be done in the instance and the arguments of <paramref name="operation"/>, which stand in front of the reason why the call itself cannot.</summary>
    private string? ContentsFail(IInvocationOperation operation)
    {
        foreach (IOperation child in operation.ChildOperations)
        {
            if (FormOf(WithoutImplicitConversion(child is IArgumentOperation argument ? argument.Value : child)) is null)
            {
                return _construct;
            }
        }
        return null;
    }

    private EvaluationForm? CalledOn(IOperation operation, IOperation instance, string method, ImmutableArray<IArgumentOperation> arguments, bool hasEffects) =>
        IsOnThis(instance) && !hidden.Contains(operation)
            ? WithArguments(operation, EvaluationForm.OfName(method, null), "(", arguments, ")", hasEffects)
            : WithArguments(operation, instance, $".{method}(", arguments, ")", hasEffects);

    private EvaluationForm? WithArguments(IOperation operation, IOperation instance, string before, ImmutableArray<IArgumentOperation> arguments, string behind, bool hasEffects)
    {
        if (ReceiverOf(instance) is not { } receiver)
        {
            return null;
        }
        return hidden.Contains(operation) ? Fail(ExpressionConstruct.HiddenMember) : WithArguments(operation, receiver, before, arguments, behind, hasEffects);
    }

    private EvaluationForm? WithArguments(IOperation operation, EvaluationForm receiver, string before, ImmutableArray<IArgumentOperation> arguments, string behind, bool hasEffects)
    {
        List<Piece> pieces = [Piece.Of(receiver, EvaluationForm.Primary), before];
        for (int index = 0; index < arguments.Length; index++)
        {
            IArgumentOperation argument = arguments[index];
            if (argument.ArgumentKind != ArgumentKind.Explicit)
            {
                return Fail(argument.ArgumentKind == ArgumentKind.DefaultValue ? ExpressionConstruct.Argument : ExpressionConstruct.ParameterArray);
            }
            if (argument.Parameter is not { } parameter || parameter.Ordinal != index)
            {
                return Fail(ExpressionConstruct.Other);
            }
            if (parameter.RefKind != RefKind.None)
            {
                return Fail(argument.Value is IDeclarationExpressionOperation ? ExpressionConstruct.Declaration : ExpressionConstruct.Argument);
            }
            if (ArgumentOf(argument.Value, parameter.Type) is not { } form)
            {
                return null;
            }
            AddArgument(pieces, form, index == 0);
        }
        pieces.Add(behind);
        return Around(operation.Type, EvaluationForm.Primary, hasEffects, [.. pieces]);
    }

    private static void AddArgument(List<Piece> pieces, EvaluationForm argument, bool isFirst)
    {
        if (!isFirst)
        {
            pieces.Add(", ");
        }
        pieces.Add(Piece.Of(argument));
    }

    /// <summary>
    /// Returns the form of an argument for a parameter of the type <paramref name="wanted"/>. The debugger converts nothing: it takes only a value of exactly
    /// that type, and gives a wrong one without an error for a constant of an enum and for an enum that a method returns (EXPREAD-021).
    /// </summary>
    private EvaluationForm? ArgumentOf(IOperation value, ITypeSymbol wanted)
    {
        if (value.ConstantValue is { HasValue: true, Value: var constant })
        {
            return constant is not null && ExpressionTypes.HasLiterals(wanted) && SymbolEqualityComparer.Default.Equals(value.Type, wanted)
                ? ConstantOf(constant, wanted)
                : Fail(ExpressionConstruct.Argument);
        }
        IOperation given = WithoutIdentity(value);
        // What the compiler converts by itself is looked into first, since something in it can be what cannot be done.
        if (FormOf(given is IConversionOperation { IsImplicit: true } converted ? converted.Operand : given) is not { } form)
        {
            return null;
        }
        bool isExact = given is not IConversionOperation && SymbolEqualityComparer.Default.Equals(given.Type, wanted);
        bool canBeExact = wanted is { TypeKind: TypeKind.Class or TypeKind.Struct or TypeKind.Array or TypeKind.Delegate, IsAbstract: false }
            && wanted.SpecialType != SpecialType.System_Object
            && wanted.OriginalDefinition.SpecialType != SpecialType.System_Nullable_T;
        bool isEnumInVariable = wanted.TypeKind == TypeKind.Enum && given is ILocalReferenceOperation or IParameterReferenceOperation or IFieldReferenceOperation;
        return isExact && (canBeExact || isEnumInVariable) ? form : Fail(ExpressionConstruct.Argument);
    }

    private EvaluationForm? BinaryOf(IBinaryOperation operation)
    {
        (string? sign, int binding) = SignOf(operation.OperatorKind);
        if (sign is null || operation.IsLifted)
        {
            return FailedOperands(operation, ExpressionConstruct.Other);
        }
        IOperation left = WithoutImplicitConversion(operation.LeftOperand);
        IOperation right = WithoutImplicitConversion(operation.RightOperand);
        bool isJoined = operation is { OperatorKind: BinaryOperatorKind.Add, Type.SpecialType: SpecialType.System_String };
        bool isKnown = isJoined
            ? CanBeJoined(left) && CanBeJoined(right)
            : IsCalculated(operation, left, right);
        if (!isKnown)
        {
            return FailedOperands(operation, IsReferenceComparison(operation) ? ExpressionConstruct.ReferenceComparison : ExpressionConstruct.Other);
        }
        if (FormOf(ConvertedConstantOr(operation.LeftOperand, left)) is not { } first || FormOf(ConvertedConstantOr(operation.RightOperand, right)) is not { } second)
        {
            return null;
        }
        return Around(operation.Type, binding, false, Piece.Of(first, binding), $" {sign} ", Piece.Of(second, binding + 1));
    }

    /// <summary>
    /// Returns <paramref name="converted"/> when it is a constant, which is then written as the number that it is calculated as, or else
    /// <paramref name="written"/>. A character stays one, as it was typed.
    /// </summary>
    private static IOperation ConvertedConstantOr(IOperation converted, IOperation written) =>
        converted.ConstantValue.HasValue && written.Type?.SpecialType != SpecialType.System_Char ? converted : written;

    /// <summary>Notes what cannot be done in the operands of <paramref name="operation"/>, or else <paramref name="construct"/>, because the operation itself cannot.</summary>
    private EvaluationForm? FailedOperands(IBinaryOperation operation, string construct) =>
        FormOf(WithoutImplicitConversion(operation.LeftOperand)) is null || FormOf(WithoutImplicitConversion(operation.RightOperand)) is null ? null : Fail(construct);

    /// <summary>Returns whether the debugger calculates or compares as C# does: numbers and truth values, without a check for an overflow, which it does not make.</summary>
    private static bool IsCalculated(IBinaryOperation operation, IOperation left, IOperation right)
    {
        bool isTruth = left.Type?.SpecialType == SpecialType.System_Boolean && right.Type?.SpecialType == SpecialType.System_Boolean;
        if (isTruth)
        {
            return operation.OperatorKind is BinaryOperatorKind.Equals or BinaryOperatorKind.NotEquals or BinaryOperatorKind.And or BinaryOperatorKind.Or or BinaryOperatorKind.ExclusiveOr;
        }
        return ExpressionTypes.IsNumber(left.Type) && ExpressionTypes.IsNumber(right.Type) && !(operation.IsChecked && IsWholeNumber(operation.Type));
    }

    private static bool IsWholeNumber(ITypeSymbol? type) =>
        ExpressionTypes.IsNumber(type) && type?.SpecialType is not (SpecialType.System_Single or SpecialType.System_Double or SpecialType.System_Decimal);

    /// <summary>Returns whether the debugger joins the value to a text as C# does, without a call of <c>ToString</c>.</summary>
    private static bool CanBeJoined(IOperation operand) =>
        operand.ConstantValue is not { HasValue: true, Value: null }
        && operand.Type?.SpecialType is SpecialType.System_String or SpecialType.System_Int32 or SpecialType.System_Double or SpecialType.System_Boolean or SpecialType.System_Char;

    private static bool IsReferenceComparison(IBinaryOperation operation) =>
        operation.OperatorKind is BinaryOperatorKind.Equals or BinaryOperatorKind.NotEquals
        && operation.OperatorMethod is null
        && IsObject(operation.LeftOperand)
        && IsObject(operation.RightOperand);

    private static bool IsObject(IOperation operand) => operand.Type is { IsReferenceType: true, SpecialType: not SpecialType.System_String } && !operand.ConstantValue.HasValue;

    private static (string? Sign, int Binding) SignOf(BinaryOperatorKind kind) => kind switch
    {
        BinaryOperatorKind.Multiply => ("*", 80),
        BinaryOperatorKind.Divide => ("/", 80),
        BinaryOperatorKind.Remainder => ("%", 80),
        BinaryOperatorKind.Add => ("+", 70),
        BinaryOperatorKind.Subtract => ("-", 70),
        BinaryOperatorKind.LeftShift => ("<<", 60),
        BinaryOperatorKind.RightShift => (">>", 60),
        BinaryOperatorKind.LessThan => ("<", 50),
        BinaryOperatorKind.LessThanOrEqual => ("<=", 50),
        BinaryOperatorKind.GreaterThan => (">", 50),
        BinaryOperatorKind.GreaterThanOrEqual => (">=", 50),
        BinaryOperatorKind.Equals => ("==", 40),
        BinaryOperatorKind.NotEquals => ("!=", 40),
        BinaryOperatorKind.And => ("&", 30),
        BinaryOperatorKind.ExclusiveOr => ("^", 20),
        BinaryOperatorKind.Or => ("|", 10),
        _ => (null, 0),
    };

    private EvaluationForm? UnaryOf(IUnaryOperation operation)
    {
        if (operation.OperatorKind == UnaryOperatorKind.Hat)
        {
            return FormOf(operation.Operand) is null ? null : Fail(ExpressionConstruct.Range);
        }
        IOperation operand = WithoutImplicitConversion(operation.Operand);
        if (FormOf(operand) is not { } form)
        {
            return null;
        }
        bool isNumber = ExpressionTypes.IsNumber(operand.Type) && !(operation.IsChecked && IsWholeNumber(operation.Type));
        string? sign = operation.OperatorKind switch
        {
            UnaryOperatorKind.Minus when isNumber => "-",
            UnaryOperatorKind.Plus when isNumber => "+",
            UnaryOperatorKind.BitwiseNegation when isNumber => "~",
            UnaryOperatorKind.Not when operand.Type?.SpecialType == SpecialType.System_Boolean => "!",
            _ => null,
        };
        // Two signs beside each other would be another operator, so that only what is no sign itself stands without brackets.
        return sign is null || operation.IsLifted ? Fail(ExpressionConstruct.Other) : Around(operation.Type, Unary, false, sign, Piece.Of(form, Unary + 1));
    }

    private EvaluationForm? ConversionOf(IConversionOperation operation)
    {
        if (operation.GetConversion().IsIdentity)
        {
            return FormOf(operation.Operand);
        }
        if (operation.IsTryCast)
        {
            return Fail(ExpressionConstruct.TypeTest);
        }
        return operation.Operand is IAnonymousFunctionOperation ? Fail(ExpressionConstruct.Lambda) : Fail(ExpressionConstruct.Conversion);
    }

    /// <summary>Returns the value that <paramref name="operation"/> converts by itself between numbers or to an object, or <paramref name="operation"/>.</summary>
    private static IOperation WithoutImplicitConversion(IOperation operation) =>
        operation is IConversionOperation { IsImplicit: true, IsTryCast: false, OperatorMethod: null } conversion
            && conversion.GetConversion() is { IsUserDefined: false, IsNullable: false } kind
            && (kind.IsIdentity || kind.IsNumeric || kind.IsReference || kind.IsBoxing)
            ? conversion.Operand
            : operation;

    private static IOperation WithoutIdentity(IOperation operation)
    {
        while (operation is IConversionOperation conversion && conversion.GetConversion().IsIdentity)
        {
            operation = conversion.Operand;
        }
        return operation;
    }

    private EvaluationForm? StaticMemberOf(ISymbol member, ITypeSymbol? type) =>
        OwnerOf(member) is { } owner ? Around(type, EvaluationForm.Primary, false, $"{owner}.{Escaped(member.Name)}") : Fail(ExpressionConstruct.Other);

    private static string? OwnerOf(ISymbol member) => ExpressionTypes.OwnerNameOf(member.ContainingType);

    private EvaluationForm? MemberOf(IOperation operation, IOperation instance, string name)
    {
        if (ReceiverOf(instance) is not { } receiver)
        {
            return null;
        }
        if (hidden.Contains(operation))
        {
            return Fail(ExpressionConstruct.HiddenMember);
        }
        return IsOnThis(instance)
            ? Around(operation.Type, EvaluationForm.Primary, false, name)
            : Around(operation.Type, EvaluationForm.Primary, false, Piece.Of(receiver, EvaluationForm.Primary), $".{name}");
    }

    private EvaluationForm? ReceiverOf(IOperation instance) => FormOf(WithoutImplicitConversion(instance));

    /// <summary>Returns whether a member of <paramref name="instance"/> was written without anything in front of it, as it is asked then too.</summary>
    private static bool IsOnThis(IOperation instance) => instance is IInstanceReferenceOperation { IsImplicit: true };

    /// <summary>Returns whether <paramref name="parameter"/> is one of the type itself, which is in a field without a name outside of the constructor.</summary>
    private static bool IsCapturedByType(IParameterSymbol parameter, IOperation operation)
    {
        if (parameter.ContainingSymbol is not IMethodSymbol { MethodKind: MethodKind.Constructor } constructor)
        {
            return false;
        }
        return constructor.DeclaringSyntaxReferences.Any(reference => reference.GetSyntax() is TypeDeclarationSyntax) && operation.Syntax.FirstAncestorOrSelf<MemberDeclarationSyntax>() is not TypeDeclarationSyntax;
    }

    private static string Escaped(string name) => SyntaxFacts.GetKeywordKind(name) == SyntaxKind.None ? name : "@" + name;

    private static bool IsWithinLimits(EvaluationStep root)
    {
        int count = 0;
        Stack<(EvaluationStep Step, int Depth)> remaining = new([(root, 1)]);
        while (remaining.TryPop(out (EvaluationStep Step, int Depth) current))
        {
            count++;
            if (count > EvaluationStep.MaximumCount || current.Depth > EvaluationStep.MaximumDepth)
            {
                return false;
            }
            IEnumerable<EvaluationStep> inner = current.Step switch
            {
                EvaluationStep.Ask ask => ask.Parts.Select(part => part.Step).OfType<EvaluationStep>(),
                EvaluationStep.IsNull { Step: var step } => [step],
                EvaluationStep.Length { Step: var step } => [step],
                EvaluationStep.Choose choice => [choice.Condition, choice.WhenTrue, choice.WhenFalse],
                EvaluationStep.Set { Value: var value } => [value],
                _ => [],
            };
            foreach (EvaluationStep step in inner)
            {
                remaining.Push((step, current.Depth + 1));
            }
        }
        return true;
    }
}
