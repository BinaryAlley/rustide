using System.Runtime.InteropServices;
using Microsoft.CodeAnalysis;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// How the debugger gets the value of one operation of an expression (EXPREAD-013): a step of its own, or a piece of the text of the operation around it.
/// </summary>
internal sealed record EvaluationForm
{
    /// <summary>How strongly a name, a call or a literal holds together: nothing needs brackets around it.</summary>
    public const int Primary = 100;

    /// <summary>How strongly a sign in front of an operand holds it.</summary>
    public const int Unary = 90;

    // The literal of a step can have a sign of its own, which must not stand behind another one or in front of a member.
    private const int Literal = Unary - 1;

    private readonly IReadOnlyList<EvaluationPart> _parts;
    private readonly ITypeSymbol? _type;

    private EvaluationForm(EvaluationStep step, IReadOnlyList<EvaluationPart> parts, int binding, ITypeSymbol? type)
    {
        Step = step;
        _parts = parts;
        Binding = binding;
        _type = type;
        MayBeNull = type?.SpecialType == SpecialType.System_String;
    }

    /// <summary>The operation as a step of its own.</summary>
    public EvaluationStep Step { get; }

    /// <summary>Whether something in it can change something.</summary>
    public bool HasEffects { get; private init; }

    /// <summary>Whether nothing that the expression runs can change its value, so that it does not matter when it is looked at.</summary>
    public bool IsSteady { get; private init; }

    /// <summary>Whether it is a text that can be <c>null</c>, which the debugger does not take as a literal for one.</summary>
    public bool MayBeNull { get; init; }

    /// <summary>
    /// Whether there is a value and which one, for a nullable value that is put together of both; <see langword="null"/> for one that the debugger is asked
    /// for as a whole. Whether there is a value never has effects.
    /// </summary>
    public (EvaluationForm HasValue, EvaluationForm Value)? Nullable { get; private init; }

    /// <summary>Whether the result can stand in a text as a literal of exactly its type.</summary>
    public bool CanBeLiteral => ExpressionTypes.HasLiterals(_type) && !MayBeNull;

    /// <summary>Whether it is no text of its own but only the result of a step.</summary>
    public bool IsOneStep => _parts is [{ Step: not null }];

    /// <summary>The value as a literal when the compiler knows it.</summary>
    public string? Constant => (Step as EvaluationStep.Constant)?.Value;

    /// <summary>The whole as a text without any steps, or <see langword="null"/> when it has some.</summary>
    public string? Text => HasSteps ? null : string.Concat(_parts.Select(part => part.Text));

    /// <summary>How strongly the text holds together: an operation around it that holds more strongly puts it in brackets.</summary>
    private int Binding { get; }

    private bool HasSteps => _parts.Any(part => part.Step is not null);

    /// <summary>Returns the form of a name that means the same wherever it is looked at: a variable, <c>this</c>, or a type.</summary>
    /// <param name="name">The name.</param>
    /// <param name="type">The type of the value.</param>
    /// <returns>The form.</returns>
    public static EvaluationForm OfName(string name, ITypeSymbol? type)
    {
        EvaluationPart[] parts = [EvaluationPart.OfText(name)];
        return new EvaluationForm(new EvaluationStep.Ask(parts, ExpressionTypes.CanHoldException(type)), parts, Primary, type) { IsSteady = true };
    }

    /// <summary>Returns the form of a value that the compiler knows.</summary>
    /// <param name="literal">The value as a literal.</param>
    /// <param name="type">The type of the value, or <see langword="null"/> for <c>null</c>.</param>
    /// <returns>The form.</returns>
    public static EvaluationForm OfConstant(string literal, ITypeSymbol? type)
    {
        bool isNull = literal == "null";
        EvaluationStep step = new EvaluationStep.Constant(literal, isNull ? null : ExpressionTypes.ShortNameOf(type));
        return new EvaluationForm(step, [EvaluationPart.OfText(literal)], literal.StartsWith('-') ? 0 : Primary, type) { IsSteady = true, MayBeNull = isNull };
    }

    /// <summary>Returns the form for the number of elements of <paramref name="array"/>.</summary>
    /// <param name="array">The array.</param>
    /// <param name="type">The type of the number.</param>
    /// <returns>The form.</returns>
    public static EvaluationForm OfLength(EvaluationForm array, ITypeSymbol? type)
    {
        EvaluationStep step = new EvaluationStep.Length(array.Step);
        return new EvaluationForm(step, [EvaluationPart.OfStep(step)], Primary, type) { HasEffects = array.HasEffects };
    }

    /// <summary>Returns the form for whether <paramref name="value"/>, an object, is <c>null</c>.</summary>
    /// <param name="value">The object.</param>
    /// <param name="type">The type of truth values.</param>
    /// <returns>The form.</returns>
    public static EvaluationForm OfIsNull(EvaluationForm value, ITypeSymbol type)
    {
        if (value.Constant is { } literal)
        {
            return OfConstant(literal == "null" ? "true" : "false", type);
        }
        EvaluationStep step = new EvaluationStep.IsNull(value.Step);
        return new EvaluationForm(step, [EvaluationPart.OfStep(step)], Literal, type) { HasEffects = value.HasEffects };
    }

    /// <summary>Returns the form that is <paramref name="whenTrue"/> or <paramref name="whenFalse"/>, of which only the chosen one runs.</summary>
    /// <param name="type">The type of the whole.</param>
    /// <param name="condition">What chooses.</param>
    /// <param name="whenTrue">The form when the condition is true.</param>
    /// <param name="whenFalse">The form when the condition is false.</param>
    /// <returns>The form.</returns>
    public static EvaluationForm OfChoice(ITypeSymbol? type, EvaluationForm condition, EvaluationForm whenTrue, EvaluationForm whenFalse)
    {
        if (condition.Constant is { } known)
        {
            return known == "true" ? whenTrue : whenFalse;
        }
        EvaluationStep chooses = condition.Step;
        if (chooses is EvaluationStep.Choose { WhenTrue: EvaluationStep.Constant { Value: "false" }, WhenFalse: EvaluationStep.Constant { Value: "true" } } opposite)
        {
            chooses = opposite.Condition;
            (whenTrue, whenFalse) = (whenFalse, whenTrue);
        }
        EvaluationStep step = whenTrue.Constant == "true" && whenFalse.Constant == "false" ? chooses : new EvaluationStep.Choose(chooses, whenTrue.Step, whenFalse.Step);
        return new EvaluationForm(step, [EvaluationPart.OfStep(step)], Literal, type)
        {
            HasEffects = condition.HasEffects || whenTrue.HasEffects || whenFalse.HasEffects,
            MayBeNull = whenTrue.MayBeNull || whenFalse.MayBeNull,
        };
    }

    /// <summary>Returns the form of a nullable value that is put together of whether there is one and which.</summary>
    /// <param name="type">The type of the whole.</param>
    /// <param name="hasValue">Whether there is a value, without effects.</param>
    /// <param name="value">The value, which runs only when there is one.</param>
    /// <param name="whole">The value or <c>null</c>, when that has been put together already.</param>
    /// <returns>The form.</returns>
    public static EvaluationForm OfNullable(ITypeSymbol? type, EvaluationForm hasValue, EvaluationForm value, EvaluationForm? whole = null)
    {
        whole ??= OfChoice(type, hasValue, value, OfConstant("null", null));
        return new EvaluationForm(whole.Step, [EvaluationPart.OfStep(whole.Step)], Literal, type) { HasEffects = whole.HasEffects, Nullable = (hasValue, value) };
    }

    /// <summary>
    /// Returns the form for a text around <paramref name="pieces"/>, whose operands stand in the order in which C# runs them.
    /// <para>
    /// The steps in a text run before the text itself. Where that would change what an operand in front of a step finds or does, the operand becomes a step
    /// too, which only a value can be that has literals or a <see cref="NumberCarrier"/> (EXPREAD-003).
    /// </para>
    /// </summary>
    /// <param name="framework">The methods that can carry the result of a step.</param>
    /// <param name="type">The type of the whole.</param>
    /// <param name="binding">How strongly the whole holds together.</param>
    /// <param name="hasEffects">Whether the operation itself can change something, whatever its operands do.</param>
    /// <param name="pieces">The text and the operands.</param>
    /// <returns>The form, or <see langword="null"/> when no text runs the operands in their order, or when an operand is a step whose result is no literal.</returns>
    public static EvaluationForm? Around(ProgramFramework framework, ITypeSymbol? type, int binding, bool hasEffects, params ReadOnlySpan<Piece> pieces)
    {
        List<EvaluationPart> parts = [];
        bool isStepBehind = false;
        bool isStepWithEffectsBehind = false;
        // From the last operand to the first, because what comes behind an operand decides about it.
        for (int index = pieces.Length - 1; index >= 0; index--)
        {
            Piece piece = pieces[index];
            if (piece.Operand is not { } operand)
            {
                parts.Add(EvaluationPart.OfText(piece.Text));
                continue;
            }
            hasEffects |= operand.HasEffects;
            bool becomesStep = isStepBehind && !operand.IsSteady && !operand.IsOneStep && (operand.HasEffects || isStepWithEffectsBehind);
            if (becomesStep || operand.IsOneStep)
            {
                if (operand.CarriedParts(framework, piece.LeastBinding) is { } carried)
                {
                    parts.AddRange(carried.Reverse());
                    isStepBehind = true;
                    isStepWithEffectsBehind |= operand.HasEffects;
                    continue;
                }
                if (!operand.CanBeLiteral)
                {
                    return null;
                }
            }
            bool needsBrackets = (becomesStep ? Literal : operand.Binding) < piece.LeastBinding;
            if (needsBrackets)
            {
                parts.Add(EvaluationPart.OfText(")"));
            }
            if (becomesStep)
            {
                parts.Add(EvaluationPart.OfStep(operand.Step));
            }
            else
            {
                parts.AddRange(operand._parts.Reverse());
            }
            if (needsBrackets)
            {
                parts.Add(EvaluationPart.OfText("("));
            }
            if (becomesStep || operand.HasSteps)
            {
                isStepBehind = true;
                isStepWithEffectsBehind |= operand.HasEffects;
            }
        }
        parts.Reverse();
        List<EvaluationPart> joined = Joined(parts);
        EvaluationStep step = new EvaluationStep.Ask(joined, ExpressionTypes.CanHoldException(type));
        return new EvaluationForm(step, joined, binding, type) { HasEffects = hasEffects };
    }

    /// <summary>
    /// Returns the text around this as a step whose result is written in a form that keeps it exactly, or <see langword="null"/> when its literal does that or
    /// nothing does. An enum made of its number is of use only in front of a member, for which it has to hold together as a name does.
    /// </summary>
    private EvaluationPart[]? CarriedParts(ProgramFramework framework, int leastBinding) =>
        framework.CarrierOf(_type) is { } carrier && carrier.IsNeededFor(Step) && (carrier.IsArgument || leastBinding == Primary) && carrier.Carried(Step) is { } carried
            ? [EvaluationPart.OfText(carrier.Back), EvaluationPart.OfStep(carried), EvaluationPart.OfText(")")]
            : null;

    /// <summary>Returns <paramref name="parts"/> with texts beside each other made one.</summary>
    private static List<EvaluationPart> Joined(List<EvaluationPart> parts)
    {
        List<EvaluationPart> joined = [];
        List<string> texts = [];
        foreach (EvaluationPart part in parts)
        {
            if (part.Text is { } text)
            {
                texts.Add(text);
                continue;
            }
            AddTexts();
            joined.Add(part);
        }
        AddTexts();
        return joined;

        void AddTexts()
        {
            if (texts.Count > 0)
            {
                joined.Add(EvaluationPart.OfText(string.Concat(texts)));
                texts.Clear();
            }
        }
    }

    /// <summary>A piece of the text around operands: plain text, or an operand, which gets brackets when it holds together less strongly than is needed.</summary>
    [StructLayout(LayoutKind.Auto)]
    public readonly record struct Piece(string Text, EvaluationForm? Operand, int LeastBinding)
    {
        /// <summary>Returns the piece that is <paramref name="text"/>.</summary>
        /// <param name="text">The text.</param>
        public static implicit operator Piece(string text) => new(text, null, 0);

        /// <summary>Returns the piece that is <paramref name="operand"/>.</summary>
        /// <param name="operand">The operand.</param>
        /// <param name="leastBinding">How strongly it has to hold together to stand without brackets.</param>
        /// <returns>The piece.</returns>
        public static Piece Of(EvaluationForm operand, int leastBinding = 0) => new("", operand, leastBinding);
    }
}
