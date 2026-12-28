using System.Runtime.InteropServices;
using Microsoft.CodeAnalysis;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// How the debugger gets the value of one operation of an expression (EXPREAD-013): a step of its own, or a piece of the text of the operation around it.
/// </summary>
internal sealed class EvaluationForm
{
    /// <summary>How strongly a name, a call or a literal holds together: nothing needs brackets around it.</summary>
    public const int Primary = 100;

    private readonly IReadOnlyList<EvaluationPart> _parts;

    private EvaluationForm(EvaluationStep step, IReadOnlyList<EvaluationPart> parts, int binding, bool hasEffects, bool isSteady, bool canBeLiteral)
    {
        Step = step;
        _parts = parts;
        Binding = binding;
        HasEffects = hasEffects;
        IsSteady = isSteady;
        CanBeLiteral = canBeLiteral;
    }

    /// <summary>The operation as a step of its own.</summary>
    public EvaluationStep Step { get; }

    /// <summary>How strongly the text holds together: an operation around it that holds more strongly puts it in brackets.</summary>
    private int Binding { get; }

    /// <summary>Whether something in it can change something.</summary>
    private bool HasEffects { get; }

    /// <summary>Whether nothing that the expression runs can change its value, so that it does not matter when it is looked at.</summary>
    private bool IsSteady { get; }

    /// <summary>Whether its result can stand in a text as a literal of exactly its type.</summary>
    private bool CanBeLiteral { get; }

    private bool HasSteps => _parts.Any(part => part.Step is not null);

    private bool IsOneStep => _parts is [{ Step: not null }];

    /// <summary>Returns the form of a name that means the same wherever it is looked at: a variable, <c>this</c>, or a type.</summary>
    /// <param name="name">The name.</param>
    /// <param name="type">The type of the value.</param>
    /// <returns>The form.</returns>
    public static EvaluationForm OfName(string name, ITypeSymbol? type)
    {
        EvaluationPart[] parts = [EvaluationPart.OfText(name)];
        return new EvaluationForm(new EvaluationStep.Ask(parts, ExpressionTypes.CanHoldException(type)), parts, Primary, false, true, ExpressionTypes.HasLiterals(type));
    }

    /// <summary>Returns the form of a value that the compiler knows.</summary>
    /// <param name="literal">The value as a literal.</param>
    /// <param name="type">The type of the value, or <see langword="null"/> for <c>null</c>.</param>
    /// <returns>The form.</returns>
    public static EvaluationForm OfConstant(string literal, ITypeSymbol? type) => new(
        new EvaluationStep.Constant(literal, literal == "null" ? null : ExpressionTypes.ShortNameOf(type)),
        [EvaluationPart.OfText(literal)],
        literal.StartsWith('-') ? 0 : Primary,
        false,
        true,
        true);

    /// <summary>Returns the form for the number of elements of <paramref name="array"/>.</summary>
    /// <param name="array">The array.</param>
    /// <returns>The form.</returns>
    public static EvaluationForm OfLength(EvaluationForm array)
    {
        EvaluationStep step = new EvaluationStep.Length(array.Step);
        return new EvaluationForm(step, [EvaluationPart.OfStep(step)], Primary, array.HasEffects, false, true);
    }

    /// <summary>
    /// Returns the form for a text around <paramref name="pieces"/>, whose operands stand in the order in which C# runs them.
    /// <para>
    /// The steps in a text run before the text itself. Where that would change what an operand in front of a step finds or does, the operand becomes a step
    /// too, which only a value that has literals can be (EXPREAD-003).
    /// </para>
    /// </summary>
    /// <param name="type">The type of the whole.</param>
    /// <param name="binding">How strongly the whole holds together.</param>
    /// <param name="hasEffects">Whether the operation itself can change something, whatever its operands do.</param>
    /// <param name="pieces">The text and the operands.</param>
    /// <returns>The form, or <see langword="null"/> when no text runs the operands in their order.</returns>
    public static EvaluationForm? Around(ITypeSymbol? type, int binding, bool hasEffects, params ReadOnlySpan<Piece> pieces)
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
            if (isStepBehind && !operand.IsSteady && !operand.IsOneStep && (operand.HasEffects || isStepWithEffectsBehind))
            {
                if (!operand.CanBeLiteral)
                {
                    return null;
                }
                parts.Add(EvaluationPart.OfStep(operand.Step));
            }
            else
            {
                bool needsBrackets = operand.Binding < piece.LeastBinding;
                if (needsBrackets)
                {
                    parts.Add(EvaluationPart.OfText(")"));
                }
                parts.AddRange(operand._parts.Reverse());
                if (needsBrackets)
                {
                    parts.Add(EvaluationPart.OfText("("));
                }
                if (!operand.HasSteps)
                {
                    continue;
                }
            }
            isStepBehind = true;
            isStepWithEffectsBehind |= operand.HasEffects;
        }
        parts.Reverse();
        List<EvaluationPart> joined = Joined(parts);
        EvaluationStep step = new EvaluationStep.Ask(joined, ExpressionTypes.CanHoldException(type));
        return new EvaluationForm(step, joined, binding, hasEffects, false, ExpressionTypes.HasLiterals(type));
    }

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
