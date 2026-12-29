using System.Globalization;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Operations;
using Rustide.Host.Protocol;
using Piece = Rustide.Host.Languages.EvaluationForm.Piece;

namespace Rustide.Host.Languages;

/// <content>Texts that are put together, with <c>+</c> or <c>$</c> (EXPREAD-020).</content>
internal sealed partial class EvaluationPlanner
{
    private const int Joining = 70;

    /// <summary>Returns the form of two values, of which one is a text, joined to one text.</summary>
    private EvaluationForm? JoinedOf(IOperation left, IOperation right)
    {
        if (FormOf(left) is not { } first || FormOf(right) is not { } second)
        {
            return null;
        }
        return JoinableOf(left, first) is { } before && JoinableOf(right, second) is { } behind ? JoinedOf(before, behind) : null;
    }

    private EvaluationForm? JoinedOf(EvaluationForm left, EvaluationForm right) =>
        Around(framework.String, Joining, false, Piece.Of(left, Joining), " + ", Piece.Of(right, Joining + 1)) is { } joined ? joined with { MayBeNull = false } : null;

    private EvaluationForm? TextOf(IInterpolatedStringOperation operation)
    {
        EvaluationForm? joined = null;
        foreach (IInterpolatedStringContentOperation part in operation.Parts)
        {
            EvaluationForm? form = part switch
            {
                IInterpolatedStringTextOperation { Text: var text } => FormOf(text),
                IInterpolationOperation value => TextOf(value),
                _ => Fail(ExpressionConstruct.Other),
            };
            if (form is null)
            {
                return null;
            }
            bool isTextFirst = joined is not null || (part is IInterpolatedStringTextOperation && operation.Parts.Length > 1);
            joined = !isTextFirst ? JoinedOf(EmptyText(), form)
                : joined is null ? form
                : JoinedOf(joined, form);
            if (joined is null)
            {
                return null;
            }
        }
        return joined ?? EmptyText();
    }

    private EvaluationForm? TextOf(IInterpolationOperation operation)
    {
        IOperation value = WithoutImplicitConversion(operation.Expression);
        if (FormOf(value) is not { } form)
        {
            return null;
        }
        string? format = operation.FormatString?.ConstantValue.Value as string;
        if (format is null && operation.Alignment is null)
        {
            return JoinableOf(value, form);
        }
        if (value.Type is not { } type || IsOwnStructure(value))
        {
            return Fail(ExpressionConstruct.Other);
        }
        EvaluationForm? text = TextOf(form, type, format);
        if (text is null || operation.Alignment is null)
        {
            return text;
        }
        if (operation.Alignment.ConstantValue.Value is not int width || width == int.MinValue)
        {
            return Fail(ExpressionConstruct.Other);
        }
        string pad = string.Create(CultureInfo.InvariantCulture, $".Pad{(width < 0 ? "Right" : "Left")}({Math.Abs(width)})");
        return Around(framework.String, EvaluationForm.Primary, false, Piece.Of(text, EvaluationForm.Primary), pad) is { } padded ? padded with { MayBeNull = false } : null;
    }

    private EvaluationForm EmptyText() => EvaluationForm.OfConstant("\"\"", framework.String);

    /// <summary>Returns the form of a value that the debugger joins to a text as C# does, with <c>ToString</c> where the debugger does not call it itself.</summary>
    private EvaluationForm? JoinableOf(IOperation value, EvaluationForm form)
    {
        if (form.Constant == "null")
        {
            return EmptyText();
        }
        switch (value.Type?.SpecialType)
        {
            case SpecialType.System_Int32 or SpecialType.System_Double or SpecialType.System_Boolean or SpecialType.System_Char:
            // The debugger joins a variable that is `null` as C# does, but takes no literal `null`.
            case SpecialType.System_String when !form.IsOneStep || !form.MayBeNull:
                return form;
            default:
                return value.Type is null || IsOwnStructure(value) ? Fail(ExpressionConstruct.Other) : TextOf(form, value.Type, null);
        }
    }

    /// <summary>Returns the text of a value, which is empty for <c>null</c>. A type that takes no format is asked for its text without one, as in C#.</summary>
    private EvaluationForm? TextOf(EvaluationForm form, ITypeSymbol type, string? format)
    {
        if (type is IDynamicTypeSymbol or IPointerTypeSymbol or IFunctionPointerTypeSymbol || type.IsRefLikeType)
        {
            return Fail(ExpressionConstruct.Other);
        }
        if (ExpressionTypes.ValueOfNullable(type) is { } inner)
        {
            return SplitOf(form, type) is not { } split ? Fail(ExpressionConstruct.Other)
                : TextOf(split.Value, inner, format) is { } text ? EvaluationForm.OfChoice(framework.String, split.HasValue, text, EmptyText())
                : null;
        }
        bool isText = type.SpecialType == SpecialType.System_String;
        bool canBeNull = !type.IsValueType && (!isText || form.MayBeNull);
        if (canBeNull && form.HasEffects)
        {
            return Fail(ExpressionConstruct.Other);
        }
        EvaluationForm present = form with { MayBeNull = false };
        EvaluationForm? shown = isText ? present : CalledForText(present, type, format);
        return shown is null || !canBeNull ? shown : EvaluationForm.OfChoice(framework.String, EvaluationForm.OfIsNull(form, framework.Boolean), EmptyText(), shown);
    }

    private EvaluationForm? CalledForText(EvaluationForm form, ITypeSymbol type, string? format)
    {
        string argument = "";
        if (format is not null)
        {
            bool takesFormat = type.AllInterfaces.Any(implemented => implemented.Name == nameof(IFormattable) && implemented.ContainingNamespace.ToDisplayString() == "System");
            bool hasMethod = ExpressionTypes.BaseTypesOf(type).Any(owner => owner.GetMembers(nameof(ToString)).OfType<IMethodSymbol>().Any(method => method is { DeclaredAccessibility: Accessibility.Public, Parameters: [{ Type.SpecialType: SpecialType.System_String }] }));
            // An object whose type is not known exactly can take a format all the same.
            if (takesFormat ? !hasMethod : type is not { IsSealed: true })
            {
                return Fail(ExpressionConstruct.Other);
            }
            argument = takesFormat ? SymbolDisplay.FormatLiteral(format, quote: true) : "";
        }
        return Around(framework.String, EvaluationForm.Primary, false, Piece.Of(form, EvaluationForm.Primary), $".ToString({argument})") is { } text ? text with { MayBeNull = false } : null;
    }
}
