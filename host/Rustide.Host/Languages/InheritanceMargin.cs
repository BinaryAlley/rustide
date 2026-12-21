using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.FindSymbols;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Finds the declarations of a document that take part in an inheritance relationship, and what they are related to
/// (specs/editor/inheritance-margin.md). Uses Roslyn's public APIs only.
/// </summary>
internal static class InheritanceMargin
{
    /// <summary>How a target's and a declaration's names are written: containing types, generic parameters and special types included, no namespace.</summary>
    private static readonly SymbolDisplayFormat DisplayFormat = new(
        globalNamespaceStyle: SymbolDisplayGlobalNamespaceStyle.OmittedAsContaining,
        typeQualificationStyle: SymbolDisplayTypeQualificationStyle.NameAndContainingTypes,
        genericsOptions: SymbolDisplayGenericsOptions.IncludeTypeParameters,
        memberOptions: SymbolDisplayMemberOptions.IncludeContainingType | SymbolDisplayMemberOptions.IncludeExplicitInterface,
        propertyStyle: SymbolDisplayPropertyStyle.NameOnly,
        miscellaneousOptions: SymbolDisplayMiscellaneousOptions.EscapeKeywordIdentifiers
            | SymbolDisplayMiscellaneousOptions.UseSpecialTypes
            | SymbolDisplayMiscellaneousOptions.UseErrorTypeSymbolName
            | SymbolDisplayMiscellaneousOptions.IncludeNullableReferenceTypeModifier);

    /// <summary>Finds the inheritance margin items of the declarations whose names begin in <paramref name="start"/>..<paramref name="end"/> of <paramref name="document"/>.</summary>
    /// <param name="document">The open document whose text the frontend gave the host.</param>
    /// <param name="start">Where the asked range starts, in UTF-16 code units.</param>
    /// <param name="end">Where the asked range ends, in UTF-16 code units.</param>
    /// <param name="includeGlobalImports">Whether the global imports in scope at the top of the document are listed too.</param>
    /// <param name="isLoose">Whether the document belongs to no project of the solution, so searches stay in its own project.</param>
    /// <param name="cancellationToken">Cancels the search.</param>
    /// <returns>The outcome of the request.</returns>
    public static async Task<InheritanceMarginOutcome> FindAsync(
        Document document,
        int start,
        int end,
        bool includeGlobalImports,
        bool isLoose,
        CancellationToken cancellationToken)
    {
        TextSpan span = TextSpan.FromBounds(start, end);
        SourceText sourceText = await document.GetTextAsync(cancellationToken).ConfigureAwait(false);
        SyntaxNode root = await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false)
            ?? throw new InvalidOperationException("the document has no syntax tree");
        SemanticModel model = await document.GetSemanticModelAsync(cancellationToken).ConfigureAwait(false)
            ?? throw new InvalidOperationException("the document has no semantic model");
        Solution solution = document.Project.Solution;
        ImmutableHashSet<Project>? projects = isLoose ? ImmutableHashSet.Create(document.Project) : null;
        List<(SyntaxNode Node, SyntaxToken Token)> declarations = [.. Declarations(root, span).OrderBy(declaration => declaration.Token.SpanStart)];

        List<InheritanceMarginItem> items = [];
        if (includeGlobalImports)
        {
            items.AddRange(await GlobalImportsAsync(document, root, model, solution, sourceText, span, cancellationToken).ConfigureAwait(false));
        }
        foreach ((SyntaxNode node, SyntaxToken token) in declarations)
        {
            if (!span.Contains(token.Span))
            {
                continue;
            }
            ISymbol? symbol = model.GetDeclaredSymbol(node, cancellationToken);
            if (symbol is null || !CanHaveInheritanceTarget(symbol))
            {
                continue;
            }
            List<InheritanceTarget> targets = symbol is INamedTypeSymbol type
                ? await TypeTargetsAsync(type, solution, projects, cancellationToken).ConfigureAwait(false)
                : await MemberTargetsAsync(symbol, solution, projects, cancellationToken).ConfigureAwait(false);
            IReadOnlyList<InheritanceTarget> ordered = Finish(targets);
            if (ordered.Count == 0)
            {
                continue;
            }
            int line = sourceText.Lines.GetLineFromPosition(token.SpanStart).LineNumber + 1;
            items.Add(new InheritanceMarginItem((uint)line, symbol.ToDisplayString(DisplayFormat), KindOf(symbol), null, ordered));
        }
        return new InheritanceMarginOutcome.Completed([.. items.OrderBy(item => item.Line)]);
    }

    /// <summary>Returns the declaration nodes and their name tokens that can have an inheritance margin, among those whose full span meets <paramref name="span"/>.</summary>
    private static IEnumerable<(SyntaxNode Node, SyntaxToken Token)> Declarations(SyntaxNode root, TextSpan span)
    {
        foreach (TypeDeclarationSyntax type in root.DescendantNodes(span).OfType<TypeDeclarationSyntax>())
        {
            yield return (type, type.Identifier);
            foreach (MemberDeclarationSyntax member in type.Members)
            {
                switch (member)
                {
                    case MethodDeclarationSyntax method:
                        yield return (method, method.Identifier);
                        break;
                    case PropertyDeclarationSyntax property:
                        yield return (property, property.Identifier);
                        break;
                    case EventDeclarationSyntax declaredEvent:
                        yield return (declaredEvent, declaredEvent.Identifier);
                        break;
                    case IndexerDeclarationSyntax indexer:
                        yield return (indexer, indexer.ThisKeyword);
                        break;
                    case OperatorDeclarationSyntax declaredOperator:
                        yield return (declaredOperator, declaredOperator.OperatorToken);
                        break;
                    case ConversionOperatorDeclarationSyntax conversion:
                        yield return (conversion, conversion.Type.GetFirstToken());
                        break;
                    case EventFieldDeclarationSyntax eventField:
                        foreach (VariableDeclaratorSyntax variable in eventField.Declaration.Variables)
                        {
                            yield return (variable, variable.Identifier);
                        }
                        break;
                    case BaseTypeDeclarationSyntax or BaseNamespaceDeclarationSyntax or DelegateDeclarationSyntax or GlobalStatementSyntax or FieldDeclarationSyntax
                        or ConstructorDeclarationSyntax or DestructorDeclarationSyntax or IncompleteMemberSyntax or EnumMemberDeclarationSyntax or RecordDeclarationSyntax:
                        break;
                }
            }
        }
    }

    /// <summary>Returns whether <paramref name="symbol"/> can have an inheritance margin (INHERIT-003).</summary>
    private static bool CanHaveInheritanceTarget(ISymbol symbol) => symbol switch
    {
        INamedTypeSymbol type => !type.IsStatic && type.TypeKind is TypeKind.Interface or TypeKind.Class or TypeKind.Struct,
        IMethodSymbol method => method.MethodKind is MethodKind.Ordinary or MethodKind.ExplicitInterfaceImplementation or MethodKind.UserDefinedOperator
            or MethodKind.Conversion,
        IPropertySymbol or IEventSymbol => true,
        _ => false,
    };

    /// <summary>Returns the targets of a type (INHERIT-020).</summary>
    private static async Task<List<InheritanceTarget>> TypeTargetsAsync(
        INamedTypeSymbol type,
        Solution solution,
        ImmutableHashSet<Project>? projects,
        CancellationToken cancellationToken)
    {
        List<InheritanceTarget> targets = [];
        if (type.TypeKind == TypeKind.Interface)
        {
            foreach (INamedTypeSymbol baseInterface in type.AllInterfaces)
            {
                targets.Add(TargetOf(baseInterface, InheritanceRelationships.InheritedInterface, solution));
            }
            foreach (INamedTypeSymbol derived in await SymbolFinder.FindDerivedInterfacesAsync(type, solution, transitive: true, projects, cancellationToken).ConfigureAwait(false))
            {
                if (IsInSource(derived))
                {
                    targets.Add(TargetOf(derived, InheritanceRelationships.ImplementingType, solution));
                }
            }
            foreach (INamedTypeSymbol implementation in await SymbolFinder.FindImplementationsAsync(type, solution, transitive: true, projects, cancellationToken).ConfigureAwait(false))
            {
                if (IsInSource(implementation))
                {
                    targets.Add(TargetOf(implementation, InheritanceRelationships.ImplementingType, solution));
                }
            }
            return targets;
        }
        for (INamedTypeSymbol? baseType = type.BaseType; baseType is not null; baseType = baseType.BaseType)
        {
            if (baseType.SpecialType is SpecialType.System_Object or SpecialType.System_ValueType or SpecialType.System_Enum || baseType.TypeKind == TypeKind.Error)
            {
                continue;
            }
            targets.Add(TargetOf(baseType, InheritanceRelationships.BaseType, solution));
        }
        foreach (INamedTypeSymbol implemented in type.AllInterfaces)
        {
            targets.Add(TargetOf(implemented, InheritanceRelationships.ImplementedInterface, solution));
        }
        foreach (INamedTypeSymbol derived in await SymbolFinder.FindDerivedClassesAsync(type, solution, transitive: true, projects, cancellationToken).ConfigureAwait(false))
        {
            if (IsInSource(derived))
            {
                targets.Add(TargetOf(derived, InheritanceRelationships.DerivedType, solution));
            }
        }
        return targets;
    }

    /// <summary>Returns the targets of a member (INHERIT-021).</summary>
    private static async Task<List<InheritanceTarget>> MemberTargetsAsync(
        ISymbol member,
        Solution solution,
        ImmutableHashSet<Project>? projects,
        CancellationToken cancellationToken)
    {
        List<InheritanceTarget> targets = [];
        if (member.ContainingType?.TypeKind == TypeKind.Interface)
        {
            foreach (ISymbol implementation in await SymbolFinder.FindImplementationsAsync(member, solution, projects, cancellationToken).ConfigureAwait(false))
            {
                if (IsInSource(implementation))
                {
                    targets.Add(TargetOf(implementation, InheritanceRelationships.ImplementingMember, solution));
                }
                foreach (ISymbol overriding in await SymbolFinder.FindOverridesAsync(implementation, solution, projects, cancellationToken).ConfigureAwait(false))
                {
                    if (IsInSource(overriding))
                    {
                        targets.Add(TargetOf(overriding, InheritanceRelationships.ImplementingMember, solution));
                    }
                }
            }
            return targets;
        }
        foreach (ISymbol overriding in await SymbolFinder.FindOverridesAsync(member, solution, projects, cancellationToken).ConfigureAwait(false))
        {
            if (IsInSource(overriding))
            {
                targets.Add(TargetOf(overriding, InheritanceRelationships.OverridingMember, solution));
            }
        }
        foreach (ISymbol implementing in ImplementedInterfaceMembersOf(member))
        {
            targets.Add(TargetOf(implementing, InheritanceRelationships.ImplementedMember, solution));
        }
        for (ISymbol? overridden = OverriddenMemberOf(member); overridden is not null; overridden = OverriddenMemberOf(overridden))
        {
            targets.Add(TargetOf(overridden, InheritanceRelationships.OverriddenMember, solution));
            foreach (ISymbol implementing in ImplementedInterfaceMembersOf(overridden))
            {
                targets.Add(TargetOf(implementing, InheritanceRelationships.ImplementedMember, solution));
            }
        }
        return targets;
    }

    /// <summary>Returns the member that <paramref name="member"/> overrides, or <see langword="null"/> when it overrides none.</summary>
    private static ISymbol? OverriddenMemberOf(ISymbol member) => member switch
    {
        IMethodSymbol method => method.OverriddenMethod,
        IPropertySymbol property => property.OverriddenProperty,
        IEventSymbol declaredEvent => declaredEvent.OverriddenEvent,
        _ => null,
    };

    /// <summary>Returns the interface members that <paramref name="member"/> implements, explicitly or implicitly.</summary>
    private static List<ISymbol> ImplementedInterfaceMembersOf(ISymbol member)
    {
        List<ISymbol> found = [];
        if (member is not (IMethodSymbol or IPropertySymbol or IEventSymbol) || member.ContainingType is not INamedTypeSymbol containingType)
        {
            return found;
        }
        ISymbol original = member.OriginalDefinition;
        foreach (INamedTypeSymbol implemented in containingType.AllInterfaces)
        {
            foreach (ISymbol interfaceMember in implemented.GetMembers())
            {
                if (interfaceMember is not (IMethodSymbol or IPropertySymbol or IEventSymbol))
                {
                    continue;
                }
                ISymbol? implementation = containingType.FindImplementationForInterfaceMember(interfaceMember);
                if (implementation is not null && SymbolEqualityComparer.Default.Equals(implementation.OriginalDefinition, original))
                {
                    found.Add(interfaceMember);
                }
            }
        }
        return found;
    }

    /// <summary>Returns the groups of global imports in scope at the top of <paramref name="document"/> that come from outside it (INHERIT-022).</summary>
    private static async Task<List<InheritanceMarginItem>> GlobalImportsAsync(
        Document document,
        SyntaxNode root,
        SemanticModel model,
        Solution solution,
        SourceText sourceText,
        TextSpan span,
        CancellationToken cancellationToken)
    {
        List<InheritanceMarginItem> items = [];
        int anchor = (root as CompilationUnitSyntax)?.Usings.FirstOrDefault()?.SpanStart ?? 0;
        if (anchor < span.Start || anchor >= span.End)
        {
            return items;
        }
        ImmutableArray<IImportScope> scopes = model.GetImportScopes(root.FullSpan.End, cancellationToken);
        if (scopes.IsDefaultOrEmpty)
        {
            return items;
        }
        SyntaxTree tree = root.SyntaxTree;
        List<ImportedNamespaceOrType> imports =
            [.. scopes[^1].Imports.Where(import => import.DeclaringSyntaxReference?.SyntaxTree != tree)];
        if (imports.Count == 0)
        {
            return items;
        }
        uint line = (uint)(sourceText.Lines.GetLineFromPosition(anchor).LineNumber + 1);
        List<InheritanceTarget> projectTargets = [.. imports
            .Where(import => import.DeclaringSyntaxReference is null)
            .Select(import => ImportTarget(import, null, null, null))
            .OrderBy(target => target.Name, StringComparer.Ordinal)];
        if (projectTargets.Count > 0)
        {
            items.Add(new InheritanceMarginItem(line, "Global using directives", "namespace", "Global using directives", projectTargets));
        }
        IEnumerable<IGrouping<SyntaxTree, ImportedNamespaceOrType>> fileGroups = imports
            .Where(import => import.DeclaringSyntaxReference is not null)
            .GroupBy(import => import.DeclaringSyntaxReference!.SyntaxTree)
            .OrderBy(group => group.Key.FilePath, StringComparer.OrdinalIgnoreCase)
            .ThenBy(group => group.Key.FilePath, StringComparer.Ordinal);
        foreach (IGrouping<SyntaxTree, ImportedNamespaceOrType> group in fileGroups)
        {
            SyntaxTree importTree = group.Key;
            string filePath = importTree.FilePath;
            if (string.IsNullOrEmpty(filePath) || solution.GetDocument(importTree) is null)
            {
                continue;
            }
            string title = $"Global usings in {Path.GetFileName(filePath)}";
            List<InheritanceTarget> targets = [];
            foreach (ImportedNamespaceOrType import in group)
            {
                SyntaxReference reference = import.DeclaringSyntaxReference!;
                FileLinePositionSpan position = importTree.GetLineSpan(reference.Span, cancellationToken);
                targets.Add(ImportTarget(
                    import,
                    filePath,
                    (uint)(position.StartLinePosition.Line + 1),
                    (uint)(position.StartLinePosition.Character + 1)));
            }
            targets.Sort((first, second) => StringComparer.Ordinal.Compare(first.Name, second.Name));
            items.Add(new InheritanceMarginItem(line, title, "namespace", title, targets));
        }
        return items;
    }

    /// <summary>Returns the target of one global import.</summary>
    private static InheritanceTarget ImportTarget(ImportedNamespaceOrType import, string? path, uint? line, uint? column) =>
        new(InheritanceRelationships.InheritedImport, import.NamespaceOrType.ToDisplayString(), KindOf(import.NamespaceOrType), path, line, column);

    /// <summary>Returns the target of <paramref name="symbol"/>, as its original definition, for relationship <paramref name="relationship"/>.</summary>
    private static InheritanceTarget TargetOf(ISymbol symbol, string relationship, Solution solution)
    {
        ISymbol original = symbol.OriginalDefinition;
        (string? path, uint? line, uint? column) = PlaceOf(original, solution);
        return new InheritanceTarget(relationship, original.ToDisplayString(DisplayFormat), KindOf(original), path, line, column);
    }

    /// <summary>Returns whether <paramref name="symbol"/> is declared in a source file of the solution.</summary>
    private static bool IsInSource(ISymbol symbol) => symbol.Locations.Any(location => location.IsInSource);

    /// <summary>Returns the source place of <paramref name="symbol"/>'s first declaration, or no place when it is not in the source files.</summary>
    private static (string? Path, uint? Line, uint? Column) PlaceOf(ISymbol symbol, Solution solution)
    {
        foreach (Location location in symbol.Locations)
        {
            if (!location.IsInSource || location.SourceTree is not { } tree || string.IsNullOrEmpty(tree.FilePath) || solution.GetDocument(tree) is null)
            {
                continue;
            }
            FileLinePositionSpan position = location.GetLineSpan();
            return (tree.FilePath, (uint)(position.StartLinePosition.Line + 1), (uint)(position.StartLinePosition.Character + 1));
        }
        return (null, null, null);
    }

    /// <summary>Returns the completion entry kind of <paramref name="symbol"/>.</summary>
    private static string KindOf(ISymbol symbol) => symbol switch
    {
        INamespaceSymbol => "namespace",
        INamedTypeSymbol type => type.TypeKind switch
        {
            TypeKind.Class => "class",
            TypeKind.Struct => "structure",
            TypeKind.Interface => "interface",
            TypeKind.Enum => "enum",
            TypeKind.Delegate => "delegate",
            _ => "other",
        },
        IMethodSymbol method => method.IsExtensionMethod ? "extensionMethod" : "method",
        IPropertySymbol => "property",
        IEventSymbol => "event",
        IFieldSymbol => "field",
        _ => "other",
    };

    /// <summary>Returns the targets without duplicates, in the order of INHERIT-004 and by name within each relationship.</summary>
    private static IReadOnlyList<InheritanceTarget> Finish(List<InheritanceTarget> targets)
    {
        HashSet<(string Relationship, string Name, string? Path, uint? Line, uint? Column)> seen = [];
        List<InheritanceTarget> unique = [];
        foreach (InheritanceTarget target in targets)
        {
            if (seen.Add((target.Relationship, target.Name, target.Path, target.Line, target.Column)))
            {
                unique.Add(target);
            }
        }
        unique.Sort(static (first, second) =>
        {
            int compared = Rank(first.Relationship).CompareTo(Rank(second.Relationship));
            if (compared != 0)
            {
                return compared;
            }
            compared = StringComparer.Ordinal.Compare(first.Name, second.Name);
            if (compared != 0)
            {
                return compared;
            }
            compared = StringComparer.Ordinal.Compare(first.Path ?? string.Empty, second.Path ?? string.Empty);
            if (compared != 0)
            {
                return compared;
            }
            compared = (first.Line ?? 0).CompareTo(second.Line ?? 0);
            return compared != 0 ? compared : (first.Column ?? 0).CompareTo(second.Column ?? 0);
        });
        return unique;
    }

    /// <summary>Returns where a relationship stands in the order of INHERIT-004.</summary>
    private static int Rank(string relationship) => relationship switch
    {
        InheritanceRelationships.ImplementedInterface => 0,
        InheritanceRelationships.InheritedInterface => 1,
        InheritanceRelationships.BaseType => 2,
        InheritanceRelationships.DerivedType => 3,
        InheritanceRelationships.ImplementingType => 4,
        InheritanceRelationships.ImplementedMember => 5,
        InheritanceRelationships.OverriddenMember => 6,
        InheritanceRelationships.OverridingMember => 7,
        InheritanceRelationships.ImplementingMember => 8,
        InheritanceRelationships.InheritedImport => 9,
        _ => 10,
    };
}
