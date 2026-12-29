using Microsoft.CodeAnalysis;

namespace Rustide.Host.Languages;

/// <summary>Finds the types that a program can start with (PROJPROP-041, "Startup object").</summary>
internal static class StartupObjects
{
    private const string EntryPointName = "Main";

    /// <summary>Returns the full names of the types of <paramref name="project"/> that have a method a program can start with, sorted.</summary>
    /// <param name="project">The project.</param>
    /// <param name="cancellationToken">Cancels the search.</param>
    /// <returns>The names, as <c>StartupObject</c> takes them.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static async Task<IReadOnlyList<string>> FindAsync(Project project, CancellationToken cancellationToken)
    {
        if (await project.GetCompilationAsync(cancellationToken).ConfigureAwait(false) is not { } compilation)
        {
            return [];
        }
        IEnumerable<string> names = compilation.GetSymbolsWithName(EntryPointName, SymbolFilter.Member, cancellationToken)
            .OfType<IMethodSymbol>()
            .Where(IsEntryPoint)
            .Select(method => method.ContainingType.ToDisplayString(SymbolDisplayFormat.CSharpErrorMessageFormat));
        return [.. names.Distinct(StringComparer.Ordinal).Order(StringComparer.Ordinal)];
    }

    // C# language specification, "Application startup": static, not generic, without parameters or with one array of strings,
    // and with no result, a number or a task of either.
    private static bool IsEntryPoint(IMethodSymbol method)
    {
        bool hasFittingParameters = method.Parameters is []
            || method.Parameters is [{ RefKind: RefKind.None, Type: IArrayTypeSymbol { Rank: 1, ElementType.SpecialType: SpecialType.System_String } }];
        return method is { IsStatic: true, IsGenericMethod: false, ContainingType.IsGenericType: false } && hasFittingParameters && HasFittingResult(method.ReturnType);
    }

    private static bool HasFittingResult(ITypeSymbol type) => type.SpecialType is SpecialType.System_Void or SpecialType.System_Int32
        || (type is INamedTypeSymbol { Name: "Task", ContainingNamespace: { Name: "Tasks", ContainingNamespace.Name: "Threading" } } task
            && task.TypeArguments is [] or [{ SpecialType: SpecialType.System_Int32 }]);
}
