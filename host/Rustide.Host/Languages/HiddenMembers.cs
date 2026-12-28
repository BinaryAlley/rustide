using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.FindSymbols;
using Microsoft.CodeAnalysis.Operations;

namespace Rustide.Host.Languages;

/// <summary>
/// Finds the members of an expression that the debugger would mistake for others (EXPREAD-025). It looks for a member in the type of the object, where C#
/// looks in the type of the variable, so that a member of the same name in a type that derives from it is taken instead.
/// </summary>
/// <param name="document">The document that the program is paused in, as the solution has it.</param>
internal sealed class HiddenMembers(Document document)
{
    private readonly Solution _solution = document.Project.Solution;

    /// <summary>Returns the operations of <paramref name="root"/> whose member can be mistaken for another.</summary>
    /// <param name="root">The outermost operation of the expression.</param>
    /// <param name="cancellationToken">Ends the search.</param>
    /// <returns>The operations.</returns>
    public async Task<IReadOnlySet<IOperation>> FindAsync(IOperation root, CancellationToken cancellationToken)
    {
        HashSet<IOperation> found = [];
        Dictionary<(ISymbol Member, ISymbol Owner), bool> known = new(PairComparer.Instance);
        foreach (IOperation operation in root.DescendantsAndSelf())
        {
            (ISymbol? member, ITypeSymbol? owner) = operation switch
            {
                IMemberReferenceOperation { Instance: { } instance } reference => (reference.Member, instance.Type),
                IInvocationOperation { Instance: { } instance } call => (call.TargetMethod, instance.Type),
                _ => ((ISymbol?)null, (ITypeSymbol?)null),
            };
            if (member is null || owner is not INamedTypeSymbol { IsSealed: false, IsValueType: false } type || member.ContainingType.SpecialType == SpecialType.System_Object)
            {
                continue;
            }
            if (!known.TryGetValue((member, type), out bool isHidden))
            {
                isHidden = await CanBeMistakenAsync(member, type, cancellationToken).ConfigureAwait(false);
                known.Add((member, type), isHidden);
            }
            if (isHidden)
            {
                found.Add(operation);
            }
        }
        return found;
    }

    private async Task<bool> CanBeMistakenAsync(ISymbol member, INamedTypeSymbol owner, CancellationToken cancellationToken)
    {
        Project[] projects = ProjectsWithTypesUnder(owner);
        foreach (Project project in projects)
        {
            foreach (ISymbol candidate in await SymbolFinder.FindSourceDeclarationsAsync(project, member.Name, ignoreCase: false, SymbolFilter.Member, cancellationToken).ConfigureAwait(false))
            {
                if (Hides(candidate, member, owner))
                {
                    return true;
                }
            }
        }
        return owner.TypeKind == TypeKind.Interface && IsInSource(owner) && await IsImplementedExplicitlyAsync(member, projects, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>
    /// Returns the projects whose types can derive from <paramref name="type"/>: its own and those that need it. A type of a library is everywhere, and only
    /// the projects that the paused one needs are looked at for it, because all the others would have to be compiled first.
    /// </summary>
    private Project[] ProjectsWithTypesUnder(INamedTypeSymbol type)
    {
        ProjectDependencyGraph graph = _solution.GetProjectDependencyGraph();
        IEnumerable<ProjectId> ids;
        if (IsInSource(type))
        {
            // The document of the pause is not in the solution as the expression was read in it, so a type that is declared there has no document.
            ProjectId own = type.DeclaringSyntaxReferences.Select(reference => _solution.GetDocument(reference.SyntaxTree)?.Project.Id).FirstOrDefault(id => id is not null) ?? document.Project.Id;
            ids = graph.GetProjectsThatTransitivelyDependOnThisProject(own).Prepend(own);
        }
        else
        {
            ids = graph.GetProjectsThatThisProjectTransitivelyDependsOn(document.Project.Id).Prepend(document.Project.Id);
        }
        return [.. ids.Distinct().Select(_solution.GetProject).OfType<Project>()];
    }

    private async Task<bool> IsImplementedExplicitlyAsync(ISymbol member, Project[] projects, CancellationToken cancellationToken)
    {
        // The search knows only symbols of the solution, not those of the copy that the expression was read in.
        if (await document.Project.GetCompilationAsync(cancellationToken).ConfigureAwait(false) is not { } compilation
            || SymbolFinder.FindSimilarSymbols(member.OriginalDefinition, compilation, cancellationToken).FirstOrDefault() is not { } known)
        {
            return false;
        }
        IEnumerable<ISymbol> implementations = await SymbolFinder.FindImplementationsAsync(known, _solution, projects.ToImmutableHashSet(), cancellationToken).ConfigureAwait(false);
        return implementations.Any(implementation => !implementation.CanBeReferencedByName && implementation is not IPropertySymbol { IsIndexer: true, ExplicitInterfaceImplementations.IsEmpty: true });
    }

    /// <summary>Returns whether <paramref name="candidate"/> is found in an object of its type instead of <paramref name="member"/>, which was looked for in <paramref name="owner"/>.</summary>
    private static bool Hides(ISymbol candidate, ISymbol member, INamedTypeSymbol owner)
    {
        INamedTypeSymbol type = candidate.ContainingType;
        if (candidate.IsOverride || type is null || IsSame(type, owner) || IsSame(type, member.ContainingType) || IsOtherOverload(candidate, member))
        {
            return false;
        }
        if (owner.TypeKind != TypeKind.Interface)
        {
            return ExpressionTypes.BaseTypesOf(type).Any(baseType => IsSame(baseType, owner));
        }
        return type.TypeKind != TypeKind.Interface
            && type.AllInterfaces.FirstOrDefault(implemented => IsSame(implemented, member.ContainingType)) is { } contract
            && type.AllInterfaces.Any(implemented => IsSame(implemented, owner))
            && contract.GetMembers(member.Name).FirstOrDefault(promised => !IsOtherOverload(promised, member)) is { } wanted
            && !SymbolEqualityComparer.Default.Equals(type.FindImplementationForInterfaceMember(wanted), candidate);
    }

    private static bool IsOtherOverload(ISymbol candidate, ISymbol member) => (candidate, member) switch
    {
        (IMethodSymbol first, IMethodSymbol second) => !HaveSameTypes(first.OriginalDefinition.Parameters, second.OriginalDefinition.Parameters),
        (IPropertySymbol first, IPropertySymbol second) => !HaveSameTypes(first.OriginalDefinition.Parameters, second.OriginalDefinition.Parameters),
        _ => false,
    };

    private static bool HaveSameTypes(ImmutableArray<IParameterSymbol> first, ImmutableArray<IParameterSymbol> second) =>
        first.Select(parameter => parameter.Type.ToDisplayString()).SequenceEqual(second.Select(parameter => parameter.Type.ToDisplayString()));

    private static bool IsInSource(ISymbol symbol) => !symbol.DeclaringSyntaxReferences.IsEmpty;

    /// <summary>Returns whether two types are the same one, although they can come from different compilations.</summary>
    private static bool IsSame(ITypeSymbol first, ITypeSymbol second) =>
        first.MetadataName == second.MetadataName
        && first.ContainingAssembly?.Name == second.ContainingAssembly?.Name
        && first.OriginalDefinition.GetDocumentationCommentId() == second.OriginalDefinition.GetDocumentationCommentId();

    /// <summary>Compares a member and the type of the variable that it was looked for in.</summary>
    private sealed class PairComparer : IEqualityComparer<(ISymbol Member, ISymbol Owner)>
    {
        public static readonly PairComparer Instance = new();

        public bool Equals((ISymbol Member, ISymbol Owner) first, (ISymbol Member, ISymbol Owner) second) =>
            SymbolEqualityComparer.Default.Equals(first.Member, second.Member) && SymbolEqualityComparer.Default.Equals(first.Owner, second.Owner);

        public int GetHashCode((ISymbol Member, ISymbol Owner) pair) =>
            HashCode.Combine(SymbolEqualityComparer.Default.GetHashCode(pair.Member), SymbolEqualityComparer.Default.GetHashCode(pair.Owner));
    }
}
