using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Operations;
using Rustide.Host.Protocol;
using Piece = Rustide.Host.Languages.EvaluationForm.Piece;

namespace Rustide.Host.Languages;

/// <content>Operators: calculations, comparisons, and conversions between types (EXPREAD-020).</content>
internal sealed partial class EvaluationPlanner
{
    private EvaluationForm? BinaryOf(IBinaryOperation operation)
    {
        BinaryOperatorKind kind = operation.OperatorKind;
        if (kind is BinaryOperatorKind.ConditionalAnd or BinaryOperatorKind.ConditionalOr)
        {
            if (FormOf(operation.LeftOperand) is not { } condition || FormOf(operation.RightOperand) is not { } other)
            {
                return null;
            }
            return operation.OperatorMethod is not null || !IsTruth(operation.LeftOperand.Type) || !IsTruth(operation.RightOperand.Type) ? Fail(ExpressionConstruct.Other)
                : kind == BinaryOperatorKind.ConditionalAnd ? BothOf(condition, other)
                : EvaluationForm.OfChoice(framework.Boolean, condition, Truth(true), other);
        }
        IOperation left = WithoutImplicitConversion(operation.LeftOperand);
        IOperation right = WithoutImplicitConversion(operation.RightOperand);
        bool isOwnOperator = IsOwnOperator(operation.OperatorMethod);
        bool isDynamic = left.Type is IDynamicTypeSymbol || right.Type is IDynamicTypeSymbol;
        bool isEquality = kind is BinaryOperatorKind.Equals or BinaryOperatorKind.NotEquals;
        if (isEquality && !isDynamic && (!isOwnOperator || operation.IsLifted) && (IsNullConstant(left) || IsNullConstant(right)))
        {
            IOperation compared = IsNullConstant(right) ? left : right;
            return FormOf(compared) is { } form ? IsNullOf(form, compared.Type, kind == BinaryOperatorKind.NotEquals) : null;
        }
        if (operation.IsLifted)
        {
            return FormOf(operation.LeftOperand) is { } first && FormOf(operation.RightOperand) is { } second
                ? LiftedOf(operation, first, second)
                : null;
        }
        if (isOwnOperator)
        {
            return OperatorCallOf(operation.OperatorMethod!, operation.Type, operation.LeftOperand, operation.RightOperand);
        }
        if (operation.Type?.SpecialType == SpecialType.System_String)
        {
            return kind == BinaryOperatorKind.Add ? JoinedOf(left, right) : FailedOperands(left, right, ExpressionConstruct.Other);
        }
        if (IsReferenceComparison(operation))
        {
            return FailedOperands(left, right, ExpressionConstruct.ReferenceComparison);
        }
        if (NumberOf(ConvertedConstantOr(operation.LeftOperand, left)) is not { } firstNumber || NumberOf(ConvertedConstantOr(operation.RightOperand, right)) is not { } secondNumber)
        {
            return null;
        }
        return CalculatedOf(kind, operation.Type, operation.IsChecked, firstNumber, left.Type, secondNumber, right.Type);
    }

    /// <summary>
    /// Returns <paramref name="converted"/> when it is a constant, which is then written as the number that it is calculated as, or else
    /// <paramref name="written"/>. A character stays one, as it was typed.
    /// </summary>
    private static IOperation ConvertedConstantOr(IOperation converted, IOperation written) =>
        converted.ConstantValue.HasValue && written.Type?.SpecialType != SpecialType.System_Char ? converted : written;

    /// <summary>Notes what cannot be done in the operands, or else <paramref name="construct"/>, because the operation itself cannot.</summary>
    private EvaluationForm? FailedOperands(IOperation left, IOperation right, string construct) => FormOf(left) is null || FormOf(right) is null ? null : Fail(construct);

    /// <summary>
    /// Returns the form for two values without <c>null</c>: numbers, truth values or texts. Enums are given as their numbers, and the debugger knows a number
    /// of an enum as one only when it is made one again.
    /// </summary>
    private EvaluationForm? CalculatedOf(BinaryOperatorKind kind, ITypeSymbol? type, bool isChecked, EvaluationForm left, ITypeSymbol? leftType, EvaluationForm right, ITypeSymbol? rightType)
    {
        bool isEquality = kind is BinaryOperatorKind.Equals or BinaryOperatorKind.NotEquals;
        if (isEquality && leftType?.SpecialType == SpecialType.System_String && rightType?.SpecialType == SpecialType.System_String)
        {
            return SameTextOf(left, right) is not { } same ? null : kind == BinaryOperatorKind.Equals ? same : Not(same);
        }
        ITypeSymbol? enumType = ExpressionTypes.NumberOfEnum(type) is null ? null : type;
        ITypeSymbol? first = ExpressionTypes.NumberOfEnum(leftType) ?? leftType;
        ITypeSymbol? second = ExpressionTypes.NumberOfEnum(rightType) ?? rightType;
        bool isKnown = IsTruth(first) && IsTruth(second)
            ? isEquality || kind is BinaryOperatorKind.And or BinaryOperatorKind.Or or BinaryOperatorKind.ExclusiveOr
            : ExpressionTypes.IsNumber(first) && ExpressionTypes.IsNumber(second) && !(isChecked && IsWholeNumber(type));
        // The numbers of a small enum would be calculated as `int`, and could then be none of its own.
        bool isOutOfRange = kind is BinaryOperatorKind.Add or BinaryOperatorKind.Subtract
            && (ExpressionTypes.NumberOfEnum(leftType) ?? ExpressionTypes.NumberOfEnum(rightType)) is { } numberType
            && !ExpressionTypes.HasLiterals(numberType);
        (string? sign, int binding) = SignOf(kind);
        if (sign is null || !isKnown || isOutOfRange)
        {
            return Fail(ExpressionConstruct.Other);
        }
        EvaluationForm? number = Around(ExpressionTypes.NumberOfEnum(type) ?? type, binding, false, Piece.Of(left, binding), $" {sign} ", Piece.Of(right, binding + 1));
        return number is not null && enumType is not null ? EnumOf(number, enumType) : number;
    }

    /// <summary>Returns the form for operands that can be <c>null</c>: the calculation runs only when both have a value.</summary>
    private EvaluationForm? LiftedOf(IBinaryOperation operation, EvaluationForm left, EvaluationForm right)
    {
        BinaryOperatorKind kind = operation.OperatorKind;
        if (OperandsOf(left, operation.LeftOperand.Type, right, operation.RightOperand.Type) is not { } operands)
        {
            return Fail(ExpressionConstruct.Other);
        }
        ITypeSymbol? leftType = ExpressionTypes.ValueOfNullable(operation.LeftOperand.Type) ?? operation.LeftOperand.Type;
        ITypeSymbol? rightType = ExpressionTypes.ValueOfNullable(operation.RightOperand.Type) ?? operation.RightOperand.Type;
        ITypeSymbol? type = ExpressionTypes.ValueOfNullable(operation.Type) ?? operation.Type;
        // `null` and a truth value can have a truth value as their result.
        bool isThreeValued = IsTruth(leftType) && kind is BinaryOperatorKind.And or BinaryOperatorKind.Or;
        if (IsOwnOperator(operation.OperatorMethod) || isThreeValued)
        {
            return Fail(ExpressionConstruct.Other);
        }
        if (NumberedOf(operands.Left, leftType) is not { } first
            || NumberedOf(operands.Right, rightType) is not { } second
            || CalculatedOf(kind, type, operation.IsChecked, first, leftType, second, rightType) is not { } calculated)
        {
            return null;
        }
        EvaluationForm haveBoth = BothOf(operands.HasLeft, operands.HasRight);
        return kind switch
        {
            BinaryOperatorKind.Equals => EvaluationForm.OfChoice(framework.Boolean, operands.HasLeft, EvaluationForm.OfChoice(framework.Boolean, operands.HasRight, calculated, Truth(false)), Not(operands.HasRight)),
            BinaryOperatorKind.NotEquals => EvaluationForm.OfChoice(framework.Boolean, operands.HasLeft, EvaluationForm.OfChoice(framework.Boolean, operands.HasRight, calculated, Truth(true)), operands.HasRight),
            _ when ExpressionTypes.ValueOfNullable(operation.Type) is not null => EvaluationForm.OfNullable(operation.Type, haveBoth, calculated),
            _ => BothOf(haveBoth, calculated),
        };
    }

    /// <summary>
    /// Returns two operands taken apart, or <see langword="null"/> when one would have to run twice, or would not run because the other is <c>null</c>,
    /// where C# runs both.
    /// </summary>
    private (EvaluationForm HasLeft, EvaluationForm Left, EvaluationForm HasRight, EvaluationForm Right)? OperandsOf(EvaluationForm left, ITypeSymbol? leftType, EvaluationForm right, ITypeSymbol? rightType)
    {
        if (SplitOf(left, leftType) is not { } first || SplitOf(right, rightType) is not { } second)
        {
            return null;
        }
        bool isSkipped = (first.Value.HasEffects && second.HasValue.Constant != "true") || (second.Value.HasEffects && first.HasValue.Constant != "true");
        return isSkipped ? null : (first.HasValue, first.Value, second.HasValue, second.Value);
    }

    /// <summary>Returns the form for whether two texts are equal. The debugger's <c>==</c> takes <c>null</c> for an empty one.</summary>
    private EvaluationForm? SameTextOf(EvaluationForm left, EvaluationForm right)
    {
        if (!framework.CanCompareTexts)
        {
            return Fail(ExpressionConstruct.Other);
        }
        if (left.HasEffects || right.HasEffects)
        {
            return Compared(left, right);
        }
        EvaluationForm isLeftNull = EvaluationForm.OfIsNull(left, framework.Boolean);
        EvaluationForm isRightNull = EvaluationForm.OfIsNull(right, framework.Boolean);
        return Compared(left with { MayBeNull = false }, right with { MayBeNull = false }) is { } compared
            ? EvaluationForm.OfChoice(framework.Boolean, isLeftNull, isRightNull, EvaluationForm.OfChoice(framework.Boolean, isRightNull, Truth(false), compared))
            : null;

        EvaluationForm? Compared(EvaluationForm first, EvaluationForm second) =>
            Around(framework.Boolean, EvaluationForm.Primary, false, "System.String.Equals(", Piece.Of(first), ", ", Piece.Of(second), ")");
    }

    private static bool IsTruth(ITypeSymbol? type) => type?.SpecialType == SpecialType.System_Boolean;

    private static bool IsNullConstant(IOperation operation) => operation.ConstantValue is { HasValue: true, Value: null } || (operation is IConversionOperation { IsImplicit: true, Operand: var operand } && IsNullConstant(operand));

    /// <summary>Returns whether an operator is a method that a type declares. Those of numbers and texts are built into C#, and those of delegates look for <c>null</c> alike.</summary>
    private static bool IsOwnOperator(IMethodSymbol? method) =>
        method is not null
        && !ExpressionTypes.IsNumber(method.ContainingType)
        && method.ContainingType.SpecialType is not (SpecialType.System_String or SpecialType.System_Delegate or SpecialType.System_MulticastDelegate);

    private static bool IsWholeNumber(ITypeSymbol? type) =>
        ExpressionTypes.IsNumber(ExpressionTypes.NumberOfEnum(type) ?? type) && type?.SpecialType is not (SpecialType.System_Single or SpecialType.System_Double or SpecialType.System_Decimal);

    private static bool IsReferenceComparison(IBinaryOperation operation) =>
        operation.OperatorKind is BinaryOperatorKind.Equals or BinaryOperatorKind.NotEquals && IsObject(operation.LeftOperand) && IsObject(operation.RightOperand);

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
        if (IsOwnOperator(operation.OperatorMethod) && !operation.IsLifted)
        {
            return OperatorCallOf(operation.OperatorMethod!, operation.Type, operation.Operand);
        }
        IOperation operand = operation.IsLifted ? operation.Operand : WithoutImplicitConversion(operation.Operand);
        if ((operation.IsLifted ? FormOf(operand) : NumberOf(operand)) is not { } form)
        {
            return null;
        }
        if (!operation.IsLifted)
        {
            return SignedOf(operation, form, operand.Type, operation.Type);
        }
        if (IsOwnOperator(operation.OperatorMethod) || SplitOf(form, operand.Type) is not { } split)
        {
            return Fail(ExpressionConstruct.Other);
        }
        ITypeSymbol? type = ExpressionTypes.ValueOfNullable(operand.Type);
        return NumberedOf(split.Value, type) is { } number && SignedOf(operation, number, type, ExpressionTypes.ValueOfNullable(operation.Type)) is { } signed
            ? EvaluationForm.OfNullable(operation.Type, split.HasValue, signed)
            : null;
    }

    private EvaluationForm? SignedOf(IUnaryOperation operation, EvaluationForm form, ITypeSymbol? operandType, ITypeSymbol? type)
    {
        ITypeSymbol? enumNumber = ExpressionTypes.NumberOfEnum(operandType);
        bool isNumber = ExpressionTypes.IsNumber(operandType) && !(operation.IsChecked && IsWholeNumber(type));
        string? sign = operation.OperatorKind switch
        {
            UnaryOperatorKind.Minus when isNumber => "-",
            UnaryOperatorKind.Plus when isNumber => "+",
            UnaryOperatorKind.BitwiseNegation when isNumber || ExpressionTypes.HasLiterals(enumNumber) => "~",
            UnaryOperatorKind.Not when IsTruth(operandType) => "!",
            _ => null,
        };
        if (sign is null)
        {
            return Fail(ExpressionConstruct.Other);
        }
        // Two signs beside each other would be another operator, so that only what is no sign itself stands without brackets.
        EvaluationForm? signed = Around(enumNumber ?? type, EvaluationForm.Unary, false, sign, Piece.Of(form, EvaluationForm.Unary + 1));
        return signed is not null && enumNumber is not null ? EnumOf(signed, type!) : signed;
    }

    /// <summary>
    /// Returns the form of <paramref name="operation"/>, and of its number when it is an enum, for which a constant and a calculation need not be made an
    /// enum first.
    /// </summary>
    private EvaluationForm? NumberOf(IOperation operation)
    {
        operation = WithoutIdentity(operation);
        if (ExpressionTypes.NumberOfEnum(operation.Type) is not { } numberType)
        {
            return FormOf(operation);
        }
        if (operation.ConstantValue is { HasValue: true, Value: { } value })
        {
            return ConstantOf(value, numberType);
        }
        if (operation is IBinaryOperation { IsLifted: false, OperatorKind: BinaryOperatorKind.And or BinaryOperatorKind.Or or BinaryOperatorKind.ExclusiveOr, OperatorMethod: null } flags)
        {
            return NumberOf(flags.LeftOperand) is { } left && NumberOf(flags.RightOperand) is { } right
                ? CalculatedOf(flags.OperatorKind, numberType, false, left, flags.LeftOperand.Type, right, flags.RightOperand.Type)
                : null;
        }
        return FormOf(operation) is { } form ? NumberedOf(form, operation.Type) : null;
    }

    /// <summary>Returns the number of <paramref name="form"/> when <paramref name="type"/> is an enum, or <paramref name="form"/>.</summary>
    private EvaluationForm? NumberedOf(EvaluationForm form, ITypeSymbol? type) =>
        ExpressionTypes.NumberOfEnum(type) is { } numberType ? Around(numberType, EvaluationForm.Primary, false, Piece.Of(form, EvaluationForm.Primary), ".value__") : form;

    /// <summary>Returns the form that makes a number an enum again, which the debugger can show and set, but not hand over.</summary>
    private EvaluationForm? EnumOf(EvaluationForm number, ITypeSymbol type) =>
        framework.EnumFromNumberOf(type) is { } call ? Around(type, EvaluationForm.Primary, false, call, Piece.Of(number), ")") : Fail(ExpressionConstruct.Conversion);

    private EvaluationForm? ConversionOf(IConversionOperation operation)
    {
        Conversion conversion = operation.GetConversion();
        if (conversion.IsIdentity)
        {
            return FormOf(operation.Operand);
        }
        IOperation operand = WithoutIdentity(operation.Operand);
        bool isNumberOfEnum = ExpressionTypes.NumberOfEnum(operand.Type) is not null && !operand.ConstantValue.HasValue && (ExpressionTypes.IsNumber(operation.Type) || ExpressionTypes.NumberOfEnum(operation.Type) is not null);
        if ((isNumberOfEnum ? NumberOf(operand) : FormOf(operand)) is not { } form)
        {
            return null;
        }
        if (operation.IsTryCast)
        {
            return Fail(ExpressionConstruct.TypeTest);
        }
        if (conversion.IsUserDefined || operation.OperatorMethod is not null || operation.Type is not { } to)
        {
            return Fail(ExpressionConstruct.Conversion);
        }
        if (operand.Type is null)
        {
            return form.Constant == "null" ? NullOf(to) : Fail(ExpressionConstruct.Conversion);
        }
        ITypeSymbol from = isNumberOfEnum ? ExpressionTypes.NumberOfEnum(operand.Type)! : operand.Type;
        return ConvertedOf(form, from, to, operation.IsChecked) ?? Fail(ExpressionConstruct.Conversion);
    }

    /// <summary>
    /// Returns a value of <paramref name="from"/> as one of exactly <paramref name="to"/>, or <see langword="null"/> when the debugger cannot convert it.
    /// </summary>
    private EvaluationForm? ConvertedOf(EvaluationForm form, ITypeSymbol from, ITypeSymbol to, bool isChecked)
    {
        if (SymbolEqualityComparer.Default.Equals(from, to) || framework.ConversionBetween(from, to) is { IsImplicit: true } and ({ IsReference: true } or { IsBoxing: true }))
        {
            return form;
        }
        ITypeSymbol? innerFrom = ExpressionTypes.ValueOfNullable(from);
        if (ExpressionTypes.ValueOfNullable(to) is { } innerTo)
        {
            return SplitOf(form, from) is { } split && ConvertedOf(split.Value, innerFrom ?? from, innerTo, isChecked) is { } value
                ? EvaluationForm.OfNullable(to, split.HasValue, value)
                : null;
        }
        if (innerFrom is not null)
        {
            // Without a value this throws, which only the value of the program itself does.
            EvaluationForm? value = form.Nullable is { } known
                ? known.HasValue.Constant == "true" ? known.Value : null
                : EvaluationForm.Around(innerFrom, EvaluationForm.Primary, false, Piece.Of(form, EvaluationForm.Primary), ".get_Value()");
            return value is null ? null : ConvertedOf(value, innerFrom, to, isChecked);
        }
        if (ExpressionTypes.NumberOfEnum(from) is { } fromNumber)
        {
            return EvaluationForm.Around(fromNumber, EvaluationForm.Primary, false, Piece.Of(form, EvaluationForm.Primary), ".value__") is { } number ? ConvertedOf(number, fromNumber, to, isChecked) : null;
        }
        if (ExpressionTypes.NumberOfEnum(to) is { } toNumber)
        {
            return framework.EnumFromNumberOf(to) is { } call && ConvertedOf(form, from, toNumber, isChecked) is { } number
                ? EvaluationForm.Around(to, EvaluationForm.Primary, false, call, Piece.Of(number), ")")
                : null;
        }
        return ExpressionTypes.IsNumber(from) && ExpressionTypes.IsNumber(to) ? CastOf(form, from, to, isChecked) : null;
    }

    /// <summary>Returns a number as one of another type: by a calculation when nothing can be lost, or else by a method of the framework.</summary>
    private EvaluationForm? CastOf(EvaluationForm form, ITypeSymbol from, ITypeSymbol to, bool isChecked)
    {
        if (framework.ConversionBetween(from, to).IsImplicit && WideningOf(to) is (string sign, int binding))
        {
            return EvaluationForm.Around(to, binding, false, Piece.Of(form, binding), sign);
        }
        // The debugger does not hand over a number that is smaller than `int` to a method with a type argument.
        bool isSmall = from.SpecialType is SpecialType.System_SByte or SpecialType.System_Byte or SpecialType.System_Int16 or SpecialType.System_UInt16 or SpecialType.System_Char;
        if (isSmall)
        {
            return CastOf(form, from, framework.Int32, false) is { } whole ? CastOf(whole, framework.Int32, to, isChecked) : null;
        }
        // C# makes a number with a fraction an `int` first when the result is smaller than one, so that it wraps and does not end at the largest number.
        bool isTwoSteps = from.SpecialType is SpecialType.System_Single or SpecialType.System_Double && ExpressionTypes.IsNumber(to) && !ExpressionTypes.HasLiterals(to);
        if (isTwoSteps)
        {
            return CastOf(form, from, framework.Int32, isChecked) is { } whole ? CastOf(whole, framework.Int32, to, isChecked) : null;
        }
        return framework.CastOf(from, to, isChecked) is { } call ? EvaluationForm.Around(to, EvaluationForm.Primary, false, call, Piece.Of(form), ")") : null;
    }

    /// <summary>Returns the calculation that changes only the type of a number that fits, or <see langword="null"/> for a type that no calculation has.</summary>
    private static (string Sign, int Binding)? WideningOf(ITypeSymbol type) => type.SpecialType switch
    {
        SpecialType.System_Int32 => (" + 0", 70),
        SpecialType.System_UInt32 => (" + 0U", 70),
        SpecialType.System_Int64 => (" + 0L", 70),
        SpecialType.System_UInt64 => (" + 0UL", 70),
        SpecialType.System_Single => (" * 1F", 80),
        SpecialType.System_Double => (" * 1.0", 80),
        SpecialType.System_Decimal => (" * 1M", 80),
        _ => null,
    };
}
