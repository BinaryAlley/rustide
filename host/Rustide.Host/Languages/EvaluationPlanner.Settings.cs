using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Operations;
using Rustide.Host.Protocol;
using Piece = Rustide.Host.Languages.EvaluationForm.Piece;

namespace Rustide.Host.Languages;

/// <content>Assignments, which set something (EXPREAD-022).</content>
internal sealed partial class EvaluationPlanner
{
    /// <summary>Returns the plan of an assignment, or <see langword="null"/> when it cannot be done, which <see cref="Fail"/> then has noted.</summary>
    private EvaluationStep? SettingOf(IOperation operation)
    {
        switch (operation)
        {
            case ISimpleAssignmentOperation { IsRef: false } simple:
                if (TargetOf(simple.Target) is not { } target || ContentOf(simple.Value) is not { } content)
                {
                    return null;
                }
                return IsSetByMethod(simple.Target)
                    ? SettingCallOf(simple.Target, type => ArgumentOf(content, type))
                    : ValueOf(content, target.Type) is { } value ? SetOf(simple.Target, target.Form, value, target.Type) : null;
            case ICompoundAssignmentOperation compound:
                return ChangeOf(compound.Target, form => CompoundOf(compound, form));
            case IIncrementOrDecrementOperation step:
                return ChangeOf(step.Target, form => IncrementedOf(step, form));
            default:
                Fail(ExpressionConstruct.Assignment);
                return null;
        }
    }

    /// <summary>Returns the plan that sets <paramref name="target"/> to what <paramref name="change"/> makes of its value, which is asked for once more than C# does.</summary>
    private EvaluationStep? ChangeOf(IOperation target, Func<EvaluationForm, EvaluationForm?> change)
    {
        if (TargetOf(target) is not { } known)
        {
            return null;
        }
        if (known.Form.HasEffects)
        {
            Fail(ExpressionConstruct.Assignment);
            return null;
        }
        if (change(known.Form) is not { } changed)
        {
            return null;
        }
        return IsSetByMethod(target)
            // An enum that is calculated does not arrive as an argument.
            ? SettingCallOf(target, type => type.TypeKind == TypeKind.Enum ? Fail(ExpressionConstruct.Argument) : ArgumentOf(changed, type))
            : SetOf(target, known.Form, changed, known.Type);
    }

    private (EvaluationForm Form, ITypeSymbol Type)? TargetOf(IOperation target)
    {
        if (FormOf(target) is not { } form)
        {
            return null;
        }
        if (target.Type is not { } type)
        {
            Fail(ExpressionConstruct.Assignment);
            return null;
        }
        return (form, type);
    }

    /// <summary>Returns whether <paramref name="target"/> is a property or an element that a method sets, which tells when it throws.</summary>
    private static bool IsSetByMethod(IOperation target) => target is IPropertyReferenceOperation { Property.RefKind: RefKind.None };

    private EvaluationStep? SettingCallOf(IOperation target, Func<ITypeSymbol, EvaluationForm?> valueFor)
    {
        IPropertyReferenceOperation operation = (IPropertyReferenceOperation)target;
        IPropertySymbol? property = operation.Property;
        while (property is { SetMethod: null })
        {
            property = property.OverriddenProperty;
        }
        if (property?.SetMethod is not { } setter)
        {
            Fail(ExpressionConstruct.Assignment);
            return null;
        }
        if (ArgumentsOf(operation.Arguments) is not { } arguments || valueFor(operation.Property.Type) is not { } value)
        {
            return null;
        }
        EvaluationForm? receiver = null;
        string before = setter.Name + "(";
        if (operation.Instance is not { } instance)
        {
            if (OwnerOf(property) is not { } owner)
            {
                Fail(ExpressionConstruct.Other);
                return null;
            }
            before = $"{owner}.{before}";
        }
        else if (IsOwnStructure(instance))
        {
            Fail(ExpressionConstruct.Other);
            return null;
        }
        else if (!IsOnThis(instance))
        {
            receiver = ReceiverOf(instance);
            before = "." + before;
        }
        return WithArguments(setter.ReturnType, receiver, before, [.. arguments, value], ")", true)?.Step;
    }

    /// <summary>Returns the value of an assignment to a variable of <paramref name="type"/>, in a form that the debugger sets.</summary>
    private EvaluationForm? ValueOf(Content content, ITypeSymbol type)
    {
        IOperation given = content.Given;
        if (content.Written is not { } written)
        {
            if (given.ConstantValue.Value is not null || ExpressionTypes.ValueOfNullable(type) is not null)
            {
                return ConstantOf(given.ConstantValue.Value, type);
            }
            return framework.NullOf(type) is { } none ? EvaluationForm.OfName(none, type) : Fail(ExpressionConstruct.Conversion);
        }
        if (given is not IConversionOperation { IsImplicit: true } conversion)
        {
            return written;
        }
        if (conversion.Operand.ConstantValue is { HasValue: true, Value: null } && ExpressionTypes.ValueOfNullable(type) is not null)
        {
            return NullOf(type);
        }
        // The debugger puts an object only into a variable that has one of the same type.
        bool isConverted = conversion.OperatorMethod is null
            && conversion.Operand.Type is { } from
            && (ExpressionTypes.ValueOfNullable(type) is not null || (ExpressionTypes.IsNumber(from) && ExpressionTypes.IsNumber(type)));
        return isConverted && ConvertedOf(written, conversion.Operand.Type!, type, false) is { } converted ? converted : Fail(ExpressionConstruct.Conversion);
    }

    private EvaluationStep? SetOf(IOperation target, EvaluationForm form, EvaluationForm value, ITypeSymbol type)
    {
        // The debugger looks for the target and for the value at once, where C# looks for the target first.
        bool isInOrder = !(form.HasEffects && !value.IsSteady) && !(value.HasEffects && !IsSteadyPlace(target));
        ITypeSymbol inner = ExpressionTypes.ValueOfNullable(type) ?? type;
        // The result of any other step is set as the literal that it is, unless that would not be exact. A nullable value can be `null`, which nothing carries.
        bool isCarried = value.IsOneStep && framework.CarrierOf(type) is { } carrier && carrier.IsNeededFor(value.Step);
        bool canBeSet = value.Step is EvaluationStep.Ask or EvaluationStep.Constant || isCarried || (!value.MayBeNull && (ExpressionTypes.HasLiterals(inner) || ExpressionTypes.IsNumber(inner)));
        if (form.Text is not { } text || !isInOrder || !canBeSet)
        {
            Fail(ExpressionConstruct.Other);
            return null;
        }
        return isCarried
            ? Around(type, EvaluationForm.Primary, false, Piece.Of(value, EvaluationForm.Primary)) is { } carried ? new EvaluationStep.Set(text, carried.Step) : null
            : new EvaluationStep.Set(text, value.Step);
    }

    /// <summary>Returns whether <paramref name="target"/> stays the same place, whatever the value that it gets does.</summary>
    private static bool IsSteadyPlace(IOperation target) => target switch
    {
        ILocalReferenceOperation or IParameterReferenceOperation => true,
        IFieldReferenceOperation { Instance: var instance } => instance is null || IsSteady(instance),
        IArrayElementReferenceOperation element => IsSteady(element.ArrayReference) && element.Indices.All(IsSteady),
        _ => false,
    };

    private static bool IsSteady(IOperation operation) => WithoutImplicitConversion(operation) is { ConstantValue.HasValue: true } or ILocalReferenceOperation or IParameterReferenceOperation or IInstanceReferenceOperation;

    private EvaluationForm? CompoundOf(ICompoundAssignmentOperation operation, EvaluationForm target)
    {
        ITypeSymbol type = operation.Target.Type!;
        if (operation.OperatorMethod is { } method && IsOwnOperator(method))
        {
            bool isPlain = !operation.IsLifted && operation.InConversion.IsIdentity && operation.OutConversion.IsIdentity && method.IsStatic;
            if (!isPlain)
            {
                return Fail(ExpressionConstruct.Assignment);
            }
            return ContentOf(operation.Value) is { } content ? OperatorCallOf(method, type, [new Content(operation.Target, target), content]) : null;
        }
        IOperation value = WithoutImplicitConversion(operation.Value);
        if (type.SpecialType == SpecialType.System_String && operation.OperatorKind == BinaryOperatorKind.Add)
        {
            return FormOf(value) is { } added && JoinableOf(value, added) is { } joinable ? JoinedOf(target, joinable) : null;
        }
        if (operation.IsLifted)
        {
            return FormOf(operation.Value) is { } form ? ChangedOf(operation.OperatorKind, operation.IsChecked, target, type, form, operation.Value.Type) : null;
        }
        return NumberOf(ConvertedConstantOr(operation.Value, value)) is { } number
            ? ChangedOf(operation.OperatorKind, operation.IsChecked, target, type, number, operation.Value.Type)
            : null;
    }

    private EvaluationForm? IncrementedOf(IIncrementOrDecrementOperation operation, EvaluationForm target)
    {
        ITypeSymbol type = operation.Target.Type!;
        ITypeSymbol inner = ExpressionTypes.ValueOfNullable(type) ?? type;
        ITypeSymbol number = ExpressionTypes.NumberOfEnum(inner) ?? inner;
        if (IsOwnOperator(operation.OperatorMethod) || !ExpressionTypes.IsNumber(number))
        {
            return Fail(ExpressionConstruct.Assignment);
        }
        // A number that is smaller than `int` is calculated as one.
        EvaluationForm one = EvaluationForm.OfConstant("1", framework.Int32);
        (EvaluationForm added, ITypeSymbol addedType) = ExpressionTypes.HasLiterals(number) && number.SpecialType != SpecialType.System_Char && ConstantOf(OneOf(number), number) is { } literal
            ? (literal, number)
            : (one, framework.Int32);
        return ChangedOf(operation.Kind == OperationKind.Increment ? BinaryOperatorKind.Add : BinaryOperatorKind.Subtract, operation.IsChecked, target, type, added, addedType);
    }

    private static object OneOf(ITypeSymbol number) => number.SpecialType switch
    {
        SpecialType.System_UInt32 => 1U,
        SpecialType.System_Int64 => 1L,
        SpecialType.System_UInt64 => 1UL,
        SpecialType.System_Single => 1F,
        SpecialType.System_Double => 1.0,
        SpecialType.System_Decimal => 1M,
        _ => 1,
    };

    /// <summary>Returns what a compound assignment makes of the value of its target: a calculation, converted back to the type of the target.</summary>
    private EvaluationForm? ChangedOf(BinaryOperatorKind kind, bool isChecked, EvaluationForm target, ITypeSymbol type, EvaluationForm value, ITypeSymbol? valueType)
    {
        ITypeSymbol inner = ExpressionTypes.ValueOfNullable(type) ?? type;
        ITypeSymbol? innerValue = ExpressionTypes.ValueOfNullable(valueType) ?? valueType;
        if (OperandsOf(target, type, value, valueType) is not { } operands || (inner.SpecialType == SpecialType.System_Boolean && ExpressionTypes.ValueOfNullable(type) is not null))
        {
            return Fail(ExpressionConstruct.Other);
        }
        // The operands are calculated as the type that the compiler gives the value, but a shift as that of what is shifted.
        bool isShift = kind is BinaryOperatorKind.LeftShift or BinaryOperatorKind.RightShift;
        ITypeSymbol? shifted = ExpressionTypes.HasLiterals(inner) && inner.SpecialType != SpecialType.System_Char ? inner : framework.Int32;
        ITypeSymbol? result = ExpressionTypes.NumberOfEnum(inner) is not null ? inner : isShift ? shifted : innerValue;
        if (NumberedOf(operands.Left, inner) is not { } first
            || (ExpressionTypes.ValueOfNullable(valueType) is null ? operands.Right : NumberedOf(operands.Right, innerValue)) is not { } second
            || CalculatedOf(kind, result, isChecked, first, inner, second, innerValue) is not { } calculated)
        {
            return null;
        }
        if (result is null || ConvertedOf(calculated, result, inner, isChecked) is not { } converted)
        {
            return Fail(ExpressionConstruct.Conversion);
        }
        return ExpressionTypes.ValueOfNullable(type) is null ? converted : EvaluationForm.OfNullable(type, BothOf(operands.HasLeft, operands.HasRight), converted);
    }
}
