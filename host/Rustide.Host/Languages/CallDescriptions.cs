using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Describes what the call around a position expects, for the box about its parameters (PARAMINFO-014), with Roslyn's public
/// syntax trees and semantic models.
/// </summary>
internal static class CallDescriptions
{
    /// <summary>How a name is written without its namespace, its type or its parameters.</summary>
    public static readonly SymbolDisplayFormat NameFormat = new(
        genericsOptions: SymbolDisplayGenericsOptions.IncludeTypeParameters,
        miscellaneousOptions: SymbolDisplayMiscellaneousOptions.UseSpecialTypes);

    private static readonly SymbolDisplayFormat ParameterFormat = SymbolDisplayFormat.MinimallyQualifiedFormat.WithParameterOptions(
        SymbolDisplayParameterOptions.IncludeType
            | SymbolDisplayParameterOptions.IncludeName
            | SymbolDisplayParameterOptions.IncludeModifiers
            | SymbolDisplayParameterOptions.IncludeDefaultValue
            | SymbolDisplayParameterOptions.IncludeOptionalBrackets);

    /// <summary>Describes the innermost call whose brackets <paramref name="position"/> is in.</summary>
    /// <param name="document">The document.</param>
    /// <param name="position">The position, inside the document's text.</param>
    /// <param name="typedCharacter">The character typed just before the position, or <see langword="null"/>.</param>
    /// <param name="cancellationToken">Cancels the work.</param>
    /// <returns>The call, or <see langword="null"/> where there is none, or nothing is known by its name.</returns>
    public static async Task<DescribedCall?> DescribeAsync(Document document, int position, string? typedCharacter, CancellationToken cancellationToken)
    {
        if (await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false) is not { } root
            || CallAt(root, position, typedCharacter) is not { } call
            || await document.GetSemanticModelAsync(cancellationToken).ConfigureAwait(false) is not { } model)
        {
            return null;
        }
        // In the order of the number of parameters and then of their types, as PARAMINFO-009 says.
        ISymbol[] overloads =
        [
            .. OverloadsOf(call, model, cancellationToken)
                .Distinct(SymbolEqualityComparer.Default)
                .OfType<ISymbol>()
                .OrderBy(symbol => ParametersOf(symbol, call).Length)
                .ThenBy(symbol => string.Join(", ", ParametersOf(symbol, call).Select(TypeNameOf)), StringComparer.OrdinalIgnoreCase),
        ];
        if (overloads.Length == 0)
        {
            return null;
        }
        // While something is typed, the arguments decide which one is shown (PARAMINFO-009).
        ISymbol? called = typedCharacter is null && call.IsClosed ? model.GetSymbolInfo(call.Node, cancellationToken).Symbol : null;
        int calledIndex = called is null ? -1 : Array.FindIndex(overloads, symbol => IsSame(symbol, called));
        return new DescribedCall(
            (uint)call.Start,
            (uint)call.Open.SpanStart,
            call.Node is AttributeSyntax,
            calledIndex < 0 ? null : (uint)calledIndex,
            [.. overloads.Select(symbol => Describe(symbol, call, model, cancellationToken))]);
    }

    private static bool IsSame(ISymbol first, ISymbol second) =>
        SymbolEqualityComparer.Default.Equals(DefinitionOf(first), DefinitionOf(second));

    private static ISymbol DefinitionOf(ISymbol symbol) => symbol is IMethodSymbol { ReducedFrom: { } extension } ? extension : symbol.OriginalDefinition;

    /// <summary>Returns the innermost call whose brackets the position is in, not looking out of a block of statements.</summary>
    private static Call? CallAt(SyntaxNode root, int position, string? typedCharacter)
    {
        if (position == 0)
        {
            return null;
        }
        SyntaxToken token = root.FindToken(position - 1);
        if (token.SpanStart >= position)
        {
            // The position is in the space or the comments before the token.
            token = token.GetPreviousToken();
        }
        if (typedCharacter is not null && (token.Span.End != position || token.Text != typedCharacter || !token.IsKind(KindOf(typedCharacter))))
        {
            return null;
        }
        for (SyntaxNode? node = token.Parent; node is not (null or StatementSyntax or MemberDeclarationSyntax); node = node.Parent)
        {
            if (CallOf(node) is { } call && call.Holds(position))
            {
                return call;
            }
        }
        return null;
    }

    private static SyntaxKind KindOf(string typedCharacter) => typedCharacter switch
    {
        "(" => SyntaxKind.OpenParenToken,
        "[" => SyntaxKind.OpenBracketToken,
        "<" => SyntaxKind.LessThanToken,
        "," => SyntaxKind.CommaToken,
        _ => SyntaxKind.None,
    };

    private static Call? CallOf(SyntaxNode node) => node switch
    {
        InvocationExpressionSyntax invocation => new Call(node, invocation.ArgumentList.OpenParenToken, invocation.ArgumentList.CloseParenToken, invocation.Expression.SpanStart),
        ObjectCreationExpressionSyntax { ArgumentList: { } list } creation => new Call(node, list.OpenParenToken, list.CloseParenToken, creation.Type.SpanStart),
        ImplicitObjectCreationExpressionSyntax creation => new Call(node, creation.ArgumentList.OpenParenToken, creation.ArgumentList.CloseParenToken, creation.NewKeyword.SpanStart),
        ConstructorInitializerSyntax initializer => new Call(node, initializer.ArgumentList.OpenParenToken, initializer.ArgumentList.CloseParenToken, initializer.ThisOrBaseKeyword.SpanStart),
        PrimaryConstructorBaseTypeSyntax baseType => new Call(node, baseType.ArgumentList.OpenParenToken, baseType.ArgumentList.CloseParenToken, baseType.SpanStart),
        AttributeSyntax { ArgumentList: { } list } attribute => new Call(node, list.OpenParenToken, list.CloseParenToken, attribute.Name.SpanStart),
        ElementAccessExpressionSyntax access => new Call(node, access.ArgumentList.OpenBracketToken, access.ArgumentList.CloseBracketToken, access.Expression.SpanStart),
        ElementBindingExpressionSyntax binding =>
            new Call(node, binding.ArgumentList.OpenBracketToken, binding.ArgumentList.CloseBracketToken, ReceiverOf(binding)?.SpanStart ?? binding.SpanStart),
        GenericNameSyntax { TypeArgumentList: var list } generic => new Call(node, list.LessThanToken, list.GreaterThanToken, StartOfName(generic)),
        // While `Pick<` is not finished it reads as a comparison.
        BinaryExpressionSyntax { RawKind: (int)SyntaxKind.LessThanExpression, Left: SimpleNameSyntax or MemberAccessExpressionSyntax } comparison =>
            new Call(node, comparison.OperatorToken, null, comparison.Left.SpanStart),
        _ => null,
    };

    /// <summary>Returns what is indexed by <paramref name="binding"/>, which is written as <c>receiver?[index]</c>.</summary>
    private static ExpressionSyntax? ReceiverOf(ElementBindingExpressionSyntax binding) => binding.FirstAncestorOrSelf<ConditionalAccessExpressionSyntax>()?.Expression;

    private static int StartOfName(SyntaxNode name) => name.Parent switch
    {
        QualifiedNameSyntax qualified when qualified.Right == name => qualified.SpanStart,
        MemberAccessExpressionSyntax access when access.Name == name => access.SpanStart,
        _ => name.SpanStart,
    };

    private static IEnumerable<ISymbol> OverloadsOf(Call call, SemanticModel model, CancellationToken cancellationToken)
    {
        IEnumerable<ISymbol> found = call.Node switch
        {
            InvocationExpressionSyntax invocation => MethodsOf(invocation.Expression, model, cancellationToken),
            BaseObjectCreationExpressionSyntax creation => ConstructorsOf(CreatedType(creation, model, cancellationToken)),
            ConstructorInitializerSyntax initializer => ConstructorsOf(InitializedType(initializer, model, cancellationToken)),
            PrimaryConstructorBaseTypeSyntax baseType => ConstructorsOf(model.GetTypeInfo(baseType.Type, cancellationToken).Type),
            AttributeSyntax attribute => ConstructorsOf(AttributeType(attribute, model, cancellationToken)),
            ElementAccessExpressionSyntax access => IndexersOf(model.GetTypeInfo(access.Expression, cancellationToken).Type),
            ElementBindingExpressionSyntax binding => ReceiverOf(binding) is { } receiver ? IndexersOf(NotNullable(model.GetTypeInfo(receiver, cancellationToken).Type)) : [],
            GenericNameSyntax generic => GenericsOf(generic, model, cancellationToken),
            BinaryExpressionSyntax { Left: var left } => GenericsOf(left is MemberAccessExpressionSyntax { Name: var name } ? name : left, model, cancellationToken),
            _ => [],
        };
        return found.Where(symbol => model.IsAccessible(call.Open.SpanStart, symbol));
    }

    private static ITypeSymbol? CreatedType(BaseObjectCreationExpressionSyntax creation, SemanticModel model, CancellationToken cancellationToken)
    {
        if (creation is ObjectCreationExpressionSyntax { Type: var written })
        {
            return model.GetSymbolInfo(written, cancellationToken).Symbol as ITypeSymbol ?? model.GetTypeInfo(written, cancellationToken).Type;
        }
        TypeInfo info = model.GetTypeInfo(creation, cancellationToken);
        return NotNullable(info.Type is null or IErrorTypeSymbol ? info.ConvertedType : info.Type);
    }

    private static ITypeSymbol? NotNullable(ITypeSymbol? type) =>
        type is INamedTypeSymbol { OriginalDefinition.SpecialType: SpecialType.System_Nullable_T, TypeArguments: [var value] } ? value : type;

    private static INamedTypeSymbol? InitializedType(ConstructorInitializerSyntax initializer, SemanticModel model, CancellationToken cancellationToken)
    {
        INamedTypeSymbol? type = initializer.Parent is ConstructorDeclarationSyntax constructor ? model.GetDeclaredSymbol(constructor, cancellationToken)?.ContainingType : null;
        return initializer.IsKind(SyntaxKind.BaseConstructorInitializer) ? type?.BaseType : type;
    }

    private static INamedTypeSymbol? AttributeType(AttributeSyntax attribute, SemanticModel model, CancellationToken cancellationToken)
    {
        if (model.GetTypeInfo(attribute, cancellationToken).Type is INamedTypeSymbol type and not IErrorTypeSymbol)
        {
            return type;
        }
        SymbolInfo info = model.GetSymbolInfo(attribute, cancellationToken);
        return (info.Symbol ?? info.CandidateSymbols.FirstOrDefault())?.ContainingType;
    }

    // The constructor of a delegate takes a method and is nothing that anybody writes arguments for.
    private static IEnumerable<ISymbol> ConstructorsOf(ITypeSymbol? type) =>
        type is INamedTypeSymbol { TypeKind: not TypeKind.Delegate } named ? named.InstanceConstructors : [];

    private static IEnumerable<ISymbol> MethodsOf(ExpressionSyntax called, SemanticModel model, CancellationToken cancellationToken)
    {
        SymbolInfo info = model.GetSymbolInfo(called, cancellationToken);
        List<IMethodSymbol> methods = [.. model.GetMemberGroup(called, cancellationToken).OfType<IMethodSymbol>()];
        if (methods.Count == 0)
        {
            methods = [.. info.CandidateSymbols.Prepend(info.Symbol).OfType<IMethodSymbol>()];
        }
        if (methods.Count == 0)
        {
            return model.GetTypeInfo(called, cancellationToken).Type is INamedTypeSymbol { DelegateInvokeMethod: { } invoke } ? [invoke] : [];
        }
        if (called is not MemberAccessExpressionSyntax { Expression: var receiver })
        {
            return methods;
        }
        ISymbol? owner = model.GetSymbolInfo(receiver, cancellationToken).Symbol;
        if (owner is ITypeSymbol)
        {
            // Through the name of a type only its static methods can be called.
            return methods.Where(method => method.IsStatic && method.ReducedFrom is null);
        }
        // Something called like its type can stand for both.
        bool isNamedLikeType = owner switch
        {
            IPropertySymbol property => property.Type.Name == property.Name,
            IFieldSymbol field => field.Type.Name == field.Name,
            ILocalSymbol local => local.Type.Name == local.Name,
            IParameterSymbol parameter => parameter.Type.Name == parameter.Name,
            _ => false,
        };
        return methods.Where(method => isNamedLikeType || !method.IsStatic || method.ReducedFrom is not null);
    }

    private static IEnumerable<ISymbol> IndexersOf(ITypeSymbol? type)
    {
        if (type is null)
        {
            return [];
        }
        IEnumerable<ITypeSymbol> own = type is ITypeParameterSymbol parameter ? parameter.ConstraintTypes : [type];
        List<IPropertySymbol> indexers = [];
        foreach (ITypeSymbol start in own)
        {
            for (ITypeSymbol? level = start; level is not null; level = level.BaseType)
            {
                AddIndexers(level, indexers);
            }
            if (start.TypeKind == TypeKind.Interface)
            {
                foreach (INamedTypeSymbol contract in start.AllInterfaces)
                {
                    AddIndexers(contract, indexers);
                }
            }
        }
        return indexers;
    }

    /// <summary>Adds the indexers of <paramref name="type"/>, but for those that one in <paramref name="indexers"/> overrides or hides.</summary>
    private static void AddIndexers(ITypeSymbol type, List<IPropertySymbol> indexers)
    {
        IPropertySymbol[] here = [.. type.GetMembers().OfType<IPropertySymbol>().Where(property => property.IsIndexer && property.ExplicitInterfaceImplementations.IsEmpty)];
        indexers.AddRange(here.Where(candidate => !indexers.Any(known =>
            known.Parameters.Select(parameter => parameter.Type).SequenceEqual(candidate.Parameters.Select(parameter => parameter.Type), SymbolEqualityComparer.Default))));
    }

    /// <summary>Returns the types and methods with parameters for types that <paramref name="name"/> can mean.</summary>
    private static IEnumerable<ISymbol> GenericsOf(ExpressionSyntax name, SemanticModel model, CancellationToken cancellationToken)
    {
        if (name is not SimpleNameSyntax { Identifier.ValueText: var identifier })
        {
            return [];
        }
        INamespaceOrTypeSymbol? container = null;
        ExpressionSyntax? qualifier = name.Parent switch
        {
            QualifiedNameSyntax qualified when qualified.Right == name => qualified.Left,
            MemberAccessExpressionSyntax access when access.Name == name => access.Expression,
            _ => null,
        };
        if (qualifier is not null)
        {
            container = model.GetSymbolInfo(qualifier, cancellationToken).Symbol as INamespaceOrTypeSymbol ?? model.GetTypeInfo(qualifier, cancellationToken).Type;
            if (container is null)
            {
                return [];
            }
        }
        return model.LookupSymbols(name.SpanStart, container, identifier, includeReducedExtensionMethods: true)
            .Where(symbol => symbol is INamedTypeSymbol { Arity: > 0 } or IMethodSymbol { Arity: > 0 });
    }

    /// <summary>Returns the parameters that are written in the brackets of <paramref name="call"/>: of a generic name those for types.</summary>
    private static ISymbol[] ParametersOf(ISymbol symbol, Call call) => symbol switch
    {
        INamedTypeSymbol type => [.. type.OriginalDefinition.TypeParameters],
        IMethodSymbol method when call.IsForTypes => [.. method.OriginalDefinition.TypeParameters],
        IMethodSymbol method => [.. method.Parameters],
        IPropertySymbol property => [.. property.Parameters],
        _ => [],
    };

    private static string TypeNameOf(ISymbol parameter) => parameter is IParameterSymbol { Type: var type } ? type.ToDisplayString(NameFormat) : parameter.Name;

    private static DescribedOverload Describe(ISymbol symbol, Call call, SemanticModel model, CancellationToken cancellationToken)
    {
        int position = call.Open.SpanStart;
        DocumentationText documentation = DocumentationText.Of(symbol, model.Compilation, cancellationToken);
        IReadOnlyList<DescriptionPart> TypeOf(ITypeSymbol type) => SymbolLabels.PartsOf(type.ToMinimalDisplayParts(model, position));
        IReadOnlyList<DescriptionPart> name = SymbolLabels.PartsOf(symbol.ToDisplayParts(call.IsForTypes ? NameFormat.WithGenericsOptions(SymbolDisplayGenericsOptions.None) : NameFormat));
        IEnumerable<DescriptionPart> before = symbol switch
        {
            INamedTypeSymbol => name,
            IMethodSymbol { MethodKind: MethodKind.Constructor } => TypeOf(symbol.ContainingType),
            IMethodSymbol { MethodKind: MethodKind.DelegateInvoke } invoke => [.. TypeOf(invoke.ReturnType), Plain(" "), .. TypeOf(symbol.ContainingType)],
            IMethodSymbol { MethodKind: MethodKind.LocalFunction } method => [.. TypeOf(method.ReturnType), Plain(" "), .. name],
            IMethodSymbol method => [.. TypeOf(method.ReturnType), Plain(" "), .. TypeOf(method.ContainingType), Sign("."), .. name],
            IPropertySymbol property => [.. TypeOf(property.Type), Plain(" "), .. TypeOf(property.ContainingType)],
            _ => name,
        };

        IEnumerable<DescriptionPart> after = [Sign(call.IsForTypes ? ">" : symbol is IPropertySymbol ? "]" : ")")];
        if (call.IsForTypes && symbol is IMethodSymbol { Parameters: var parameters })
        {
            // Behind the parameters for types, those of the method help to tell its overloads apart.
            IEnumerable<DescriptionPart> written = parameters.SelectMany((parameter, index) => PartsOf(parameter, model, position).Prepend(Plain(index == 0 ? string.Empty : ", ")));
            after = [.. after, Sign("("), .. written.Where(part => part.Text.Length > 0), Sign(")")];
        }
        return new DescribedOverload(
            [.. before, Sign(call.IsForTypes ? "<" : symbol is IPropertySymbol ? "[" : "(")],
            [
                .. ParametersOf(symbol, call).Select(parameter => new DescribedParameter(
                    parameter.Name,
                    PartsOf(parameter, model, position),
                    parameter is IParameterSymbol { IsParams: true },
                    documentation.OfParameter(parameter.Name, parameter is ITypeParameterSymbol))),
            ],
            [.. after],
            documentation.Summary);
    }

    private static IReadOnlyList<DescriptionPart> PartsOf(ISymbol parameter, SemanticModel model, int position) =>
        SymbolLabels.PartsOf(parameter.ToMinimalDisplayParts(model, position, ParameterFormat));

    private static DescriptionPart Plain(string text) => new(text, null);

    private static DescriptionPart Sign(string text) => CompletionEntries.PartsOf([new TaggedText(TextTags.Punctuation, text)])[0];

    /// <summary>A call in the text.</summary>
    /// <param name="Node">The syntax of the call.</param>
    /// <param name="Open">The opening bracket.</param>
    /// <param name="Close">The closing bracket, which can be missing.</param>
    /// <param name="Start">Where the called expression begins.</param>
    private sealed record Call(SyntaxNode Node, SyntaxToken Open, SyntaxToken? Close, int Start)
    {
        /// <summary>Whether the closing bracket is written.</summary>
        public bool IsClosed => Close is { IsMissing: false };

        /// <summary>Whether types are written in the brackets.</summary>
        public bool IsForTypes => Node is GenericNameSyntax or BinaryExpressionSyntax;

        /// <summary>Returns whether <paramref name="position"/> is between the brackets.</summary>
        public bool Holds(int position) => !Open.IsMissing && position >= Open.Span.End && (!IsClosed || position <= Close!.Value.SpanStart);
    }
}
