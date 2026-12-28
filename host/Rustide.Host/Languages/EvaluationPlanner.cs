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
/// <param name="framework">What the framework of the program has.</param>
internal sealed partial class EvaluationPlanner(IReadOnlySet<IOperation> hidden, ProgramFramework framework)
{
    private string? _construct;

    /// <summary>Returns the plan for <paramref name="operation"/>, or the first thing in it that cannot be done.</summary>
    /// <param name="operation">The outermost operation of the expression. An assignment is planned as setting its target (EXPREAD-022).</param>
    /// <returns>The plan; or <see langword="null"/> and the construct, one of <see cref="ExpressionConstruct"/>.</returns>
    public (EvaluationStep? Plan, string Construct) PlanFor(IOperation operation)
    {
        EvaluationStep? step = operation is IAssignmentOperation or IIncrementOrDecrementOperation ? SettingOf(operation) : FormOf(operation)?.Step;
        return step is null || !IsWithinLimits(step) ? (null, _construct ?? ExpressionConstruct.Other) : (step, ExpressionConstruct.Other);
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
        IConditionalOperation choice => ConditionalOf(choice),
        ICoalesceOperation coalesce => CoalesceOf(coalesce),
        IConditionalAccessOperation access => AccessOf(access),
        IConditionalAccessInstanceOperation when _receivers.TryPeek(out EvaluationForm? receiver) => receiver,
        IInterpolatedStringOperation text => TextOf(text),
        IIsPatternOperation test => PatternOf(test),
        IDelegateCreationOperation { Target: IAnonymousFunctionOperation } or IAnonymousFunctionOperation => Fail(ExpressionConstruct.Lambda),
        ITranslatedQueryOperation => Fail(ExpressionConstruct.Query),
        IObjectCreationOperation or IDynamicObjectCreationOperation or ITypeParameterObjectCreationOperation or IAnonymousObjectCreationOperation
            or IArrayCreationOperation or ICollectionExpressionOperation or IWithOperation or ITupleOperation => Fail(ExpressionConstruct.Creation),
        IAwaitOperation => Fail(ExpressionConstruct.Await),
        ISwitchExpressionOperation => Fail(ExpressionConstruct.Pattern),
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
        TriedAround(type, binding, hasEffects, pieces) ?? Fail(ExpressionConstruct.Other);

    private EvaluationForm? TriedAround(ITypeSymbol? type, int binding, bool hasEffects, params ReadOnlySpan<Piece> pieces) =>
        EvaluationForm.Around(framework, type, binding, hasEffects, pieces);

    private EvaluationForm? ConstantOf(object? value, ITypeSymbol? type)
    {
        if (value is null && ExpressionTypes.ValueOfNullable(type) is not null)
        {
            EvaluationForm none = EvaluationForm.OfConstant("null", null);
            return EvaluationForm.OfNullable(type, Truth(false), none, none);
        }
        if (value is not null && ExpressionTypes.NumberOfEnum(type) is { } numberType)
        {
            IFieldSymbol? named = type!.GetMembers().OfType<IFieldSymbol>().FirstOrDefault(field => field.HasConstantValue && Equals(field.ConstantValue, value));
            return named is not null && OwnerOf(named) is { } owner
                ? EvaluationForm.OfName($"{owner}.{Escaped(named.Name)}", type)
                : ConstantOf(value, numberType) is { } number ? EnumOf(number, type) : null;
        }
        return ExpressionTypes.LiteralOf(value, type) is { } literal ? EvaluationForm.OfConstant(literal, type) : Fail(ExpressionConstruct.Other);
    }

    private EvaluationForm Truth(bool value) => EvaluationForm.OfConstant(value ? "true" : "false", framework.Boolean);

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
                : property.Name == nameof(Array.Length) ? EvaluationForm.OfLength(array, operation.Type)
                : Fail(ExpressionConstruct.Other);
        }
        if (ExpressionTypes.ValueOfNullable(property.ContainingType) is not null && property.Name == nameof(Nullable<>.HasValue))
        {
            return ReceiverOf(instance) is { } nullable ? HasValueOf(nullable) : null;
        }
        bool isAskedByMethod = property.ContainingType.SpecialType == SpecialType.System_String || ExpressionTypes.ValueOfNullable(property.ContainingType) is not null;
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
            if (ContentOf(index) is not { } content || ArgumentOf(content, index.Type) is not { } form)
            {
                return null;
            }
            AddArgument(pieces, form, pieces.Count == 2);
        }
        pieces.Add("]");
        return Around(operation.Type, EvaluationForm.Primary, false, [.. pieces]);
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
        while (true)
        {
            switch (operation)
            {
                case IParenthesizedOperation brackets:
                    operation = brackets.Operand;
                    break;
                case IConversionOperation conversion when conversion.GetConversion().IsIdentity:
                    operation = conversion.Operand;
                    break;
                default:
                    return operation;
            }
        }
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

    /// <summary>Returns whether <paramref name="instance"/> is the structure that the program is paused in, whose own methods the debugger cannot call there.</summary>
    private static bool IsOwnStructure(IOperation instance) => instance is IInstanceReferenceOperation { Type.IsValueType: true };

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
