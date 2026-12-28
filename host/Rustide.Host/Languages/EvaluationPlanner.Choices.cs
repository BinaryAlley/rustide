using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Operations;
using Rustide.Host.Protocol;
using Piece = Rustide.Host.Languages.EvaluationForm.Piece;

namespace Rustide.Host.Languages;

/// <content>What skips a part of an expression, and what looks for <c>null</c> (the step <c>choose</c> of EXPREAD-013).</content>
internal sealed partial class EvaluationPlanner
{
    // What `?.` was written behind, the innermost on top.
    private readonly Stack<EvaluationForm> _receivers = new();

    private EvaluationForm? ConditionalOf(IConditionalOperation operation)
    {
        if (operation.IsRef || operation.WhenFalse is null)
        {
            return Fail(ExpressionConstruct.Other);
        }
        return FormOf(operation.Condition) is { } condition && FormOf(operation.WhenTrue) is { } whenTrue && FormOf(operation.WhenFalse) is { } whenFalse
            ? ChoiceOf(operation.Type, condition, whenTrue, whenFalse)
            : null;
    }

    private EvaluationForm? CoalesceOf(ICoalesceOperation operation)
    {
        if (FormOf(operation.Value) is not { } value || FormOf(operation.WhenNull) is not { } whenNull)
        {
            return null;
        }
        if (operation.Value.Type is not { } from || operation.Type is not { } to)
        {
            return Fail(ExpressionConstruct.Other);
        }
        EvaluationForm isNull;
        if (ExpressionTypes.ValueOfNullable(from) is { } inner)
        {
            if (SplitOf(value, from) is not { } split)
            {
                return Fail(ExpressionConstruct.Other);
            }
            (isNull, value, from) = (Not(split.HasValue), split.Value, inner);
        }
        else if (value.HasEffects)
        {
            return Fail(ExpressionConstruct.Other);
        }
        else
        {
            isNull = EvaluationForm.OfIsNull(value, framework.Boolean);
            value = value with { MayBeNull = false };
        }
        return ConvertedOf(value, from, to, false) is { } converted ? ChoiceOf(to, isNull, whenNull, converted) : Fail(ExpressionConstruct.Conversion);
    }

    /// <summary>Returns the form of <c>?.</c> and <c>?[]</c>. What stands in front of it is asked twice, so that it must not have effects.</summary>
    private EvaluationForm? AccessOf(IConditionalAccessOperation operation)
    {
        if (FormOf(operation.Operation) is not { } receiver)
        {
            return null;
        }
        EvaluationForm isNull;
        EvaluationForm instance;
        if (ExpressionTypes.ValueOfNullable(operation.Operation.Type) is not null)
        {
            if (SplitOf(receiver, operation.Operation.Type) is not { } split)
            {
                return Fail(ExpressionConstruct.Other);
            }
            (isNull, instance) = (Not(split.HasValue), split.Value);
        }
        else if (receiver.HasEffects)
        {
            return Fail(ExpressionConstruct.Other);
        }
        else
        {
            (isNull, instance) = (EvaluationForm.OfIsNull(receiver, framework.Boolean), receiver with { MayBeNull = false });
        }
        _receivers.Push(instance);
        EvaluationForm? whenNotNull = FormOf(operation.WhenNotNull);
        _receivers.Pop();
        if (whenNotNull is null)
        {
            return null;
        }
        bool isMadeNullable = ExpressionTypes.ValueOfNullable(operation.Type) is not null && ExpressionTypes.ValueOfNullable(operation.WhenNotNull.Type) is null;
        return isMadeNullable
            ? EvaluationForm.OfNullable(operation.Type, Not(isNull), whenNotNull)
            : ChoiceOf(operation.Type, isNull, NullOf(operation.Type), whenNotNull);
    }

    private EvaluationForm NullOf(ITypeSymbol? type)
    {
        EvaluationForm none = EvaluationForm.OfConstant("null", null);
        return ExpressionTypes.ValueOfNullable(type) is null ? none : EvaluationForm.OfNullable(type, Truth(false), none, none);
    }

    /// <summary>Returns the form for a test for <c>null</c>, the only pattern that the debugger's answers can tell.</summary>
    private EvaluationForm? PatternOf(IIsPatternOperation operation)
    {
        if (FormOf(operation.Value) is not { } value)
        {
            return null;
        }
        bool isNegated = false;
        IPatternOperation pattern = operation.Pattern;
        while (pattern is INegatedPatternOperation negated)
        {
            isNegated = !isNegated;
            pattern = negated.Pattern;
        }
        return pattern is IConstantPatternOperation { Value.ConstantValue: { HasValue: true, Value: null } }
            ? IsNullOf(value, operation.Value.Type, isNegated)
            : Fail(ExpressionConstruct.Pattern);
    }

    /// <summary>Returns the form for whether <paramref name="value"/> is <c>null</c>, or is not when <paramref name="isNegated"/>.</summary>
    private EvaluationForm? IsNullOf(EvaluationForm value, ITypeSymbol? type, bool isNegated)
    {
        if (ExpressionTypes.ValueOfNullable(type) is not null)
        {
            return HasValueOf(value) is not { } hasValue ? null : isNegated ? hasValue : Not(hasValue);
        }
        if (type is IPointerTypeSymbol or IFunctionPointerTypeSymbol)
        {
            return Fail(ExpressionConstruct.Other);
        }
        EvaluationForm isNull = EvaluationForm.OfIsNull(value, framework.Boolean);
        return isNegated ? Not(isNull) : isNull;
    }

    /// <summary>Returns the form for whether a nullable value has a value, which runs what is in it only once.</summary>
    private EvaluationForm? HasValueOf(EvaluationForm nullable)
    {
        if (nullable.Nullable is { } split)
        {
            // Without the value, what it does would not be done.
            return split.Value.HasEffects ? Fail(ExpressionConstruct.Other) : split.HasValue;
        }
        return Around(framework.Boolean, EvaluationForm.Primary, false, Piece.Of(nullable, EvaluationForm.Primary), ".get_HasValue()");
    }

    /// <summary>
    /// Returns whether <paramref name="form"/> has a value and which one, or <see langword="null"/> when it would have to run twice for that. What is not
    /// nullable always has a value.
    /// </summary>
    private (EvaluationForm HasValue, EvaluationForm Value)? SplitOf(EvaluationForm form, ITypeSymbol? type)
    {
        if (ExpressionTypes.ValueOfNullable(type) is not { } inner)
        {
            return (Truth(true), form);
        }
        if (form.Nullable is { } known)
        {
            return known;
        }
        return !form.HasEffects
            && EvaluationForm.Around(framework.Boolean, EvaluationForm.Primary, false, Piece.Of(form, EvaluationForm.Primary), ".get_HasValue()") is { } hasValue
            && EvaluationForm.Around(inner, EvaluationForm.Primary, false, Piece.Of(form, EvaluationForm.Primary), ".get_Value()") is { } value
            ? (hasValue, value)
            : null;
    }

    /// <summary>Returns the form of a choice, whose value can be taken apart when it is a nullable one and the condition may run twice.</summary>
    private EvaluationForm ChoiceOf(ITypeSymbol? type, EvaluationForm condition, EvaluationForm whenTrue, EvaluationForm whenFalse)
    {
        EvaluationForm whole = EvaluationForm.OfChoice(type, condition, whenTrue, whenFalse);
        return ExpressionTypes.ValueOfNullable(type) is { } inner && !condition.HasEffects && SplitOf(whenTrue, type) is { } first && SplitOf(whenFalse, type) is { } second
            ? EvaluationForm.OfNullable(
                type,
                EvaluationForm.OfChoice(framework.Boolean, condition, first.HasValue, second.HasValue),
                EvaluationForm.OfChoice(inner, condition, first.Value, second.Value),
                whole)
            : whole;
    }

    private EvaluationForm Not(EvaluationForm truth) => EvaluationForm.OfChoice(framework.Boolean, truth, Truth(false), Truth(true));

    private EvaluationForm BothOf(EvaluationForm first, EvaluationForm second) => EvaluationForm.OfChoice(framework.Boolean, first, second, Truth(false));
}
