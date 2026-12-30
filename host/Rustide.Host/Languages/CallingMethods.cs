using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.FindSymbols;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// The methods that use a member in their own body, taken in while Roslyn finds the places (REFHINT-033). Only methods with an attribute count, because
/// every test framework marks its tests with one. A place in a lambda or a local function belongs to the method around it.
/// </summary>
/// <param name="enough">Never cancelled here, because every place is of interest.</param>
internal sealed class CallingMethods(CancellationTokenSource enough)
    : LimitedReferences<(string ProjectPath, string Path, TextSpan Span)>(uint.MaxValue, EqualityComparer<(string ProjectPath, string Path, TextSpan Span)>.Default, enough)
{
    // Filled for one place at a time.
    private readonly Dictionary<string, HashSet<CallingMethod>> _callers = new(ProjectPath.Comparer);

    /// <summary>Returns the methods in each file. To be called once the search is over.</summary>
    /// <returns>The files with their methods, each once for a project, in the order of their names.</returns>
    public ImmutableDictionary<string, ImmutableArray<CallingMethod>> ByPath() =>
        _callers.ToImmutableDictionary(
            file => file.Key,
            file => file.Value.OrderBy(caller => caller.TypeName, StringComparer.Ordinal).ThenBy(caller => caller.MethodName, StringComparer.Ordinal).ToImmutableArray(),
            ProjectPath.Comparer);

    /// <inheritdoc/>
    protected override (string ProjectPath, string Path, TextSpan Span)? PlaceOf(string path, ReferenceLocation location) =>
        location.Document.Project.FilePath is { } projectPath ? (projectPath, path, location.Location.SourceSpan) : null;

    /// <inheritdoc/>
    protected override void OnPlaceFound(ISymbol symbol, ReferenceLocation location)
    {
        if (location.Document.Project.FilePath is not { } projectPath
            || location.Document.FilePath is not { } path
            || location.Location.SourceTree is not { } tree
            || CallerAt(tree.GetRoot(), location.Location.SourceSpan, projectPath) is not { } caller)
        {
            return;
        }
        if (!_callers.TryGetValue(path, out HashSet<CallingMethod>? inFile))
        {
            _callers[path] = inFile = [];
        }
        inFile.Add(caller);
    }

    /// <summary>Returns the method with an attribute whose body has <paramref name="place"/> in it, or <see langword="null"/>.</summary>
    private static CallingMethod? CallerAt(SyntaxNode root, TextSpan place, string projectPath)
    {
        MemberDeclarationSyntax? member = root.FindToken(place.Start).Parent?.FirstAncestorOrSelf<MemberDeclarationSyntax>();
        if (member is not MethodDeclarationSyntax { AttributeLists.Count: > 0 } method)
        {
            return null;
        }
        SyntaxNode? body = (SyntaxNode?)method.Body ?? method.ExpressionBody;
        return body is not null && body.Span.Contains(place) ? new CallingMethod(projectPath, TypeNameOf(method), method.Identifier.ValueText) : null;
    }

    /// <summary>Returns the full name of the type that <paramref name="method"/> is in, with dots and without type parameters.</summary>
    private static string TypeNameOf(MethodDeclarationSyntax method) =>
        string.Join('.', method.Ancestors().Select(NameOf).OfType<string>().Reverse());

    private static string? NameOf(SyntaxNode node) => node switch
    {
        BaseTypeDeclarationSyntax type => type.Identifier.ValueText,
        BaseNamespaceDeclarationSyntax space => space.Name.ToString(),
        _ => null,
    };
}
