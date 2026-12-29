using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.FindSymbols;
using Microsoft.CodeAnalysis.Text;

namespace Rustide.Host.Languages;

/// <summary>Does work ahead of the first requests that would otherwise wait for it: loading Roslyn's code, and reading which names each file has.</summary>
internal static class LanguagePreparation
{
    /// <summary>
    /// Colors a small text of a scratch workspace and drops the result, so that Roslyn's code for it is loaded and compiled before the first
    /// document is colored (SYNTAX-093).
    /// </summary>
    /// <param name="cancellationToken">Cancels the preparation.</param>
    /// <returns>A task that ends with it.</returns>
    public static async Task LoadClassificationAsync(CancellationToken cancellationToken)
    {
        const string Text = """
            using System;

            namespace Prepared;

            /// <summary>A <see cref="Shelf"/>.</summary>
            public class Shelf<T>(int size) where T : class
            {
                private readonly int _size = size;

                public int Size => _size;

                // A comment.
                public string Describe(T item)
                {
                    foreach (char letter in $"{item}: {_size}\n")
                    {
                        Console.WriteLine(letter);
                    }
                    return nameof(Describe);
                }
            }
            """;
        using AdhocWorkspace scratch = new(RoslynServices.ForWorkspaces);
        ProjectInfo project = ProjectInfo.Create(
            ProjectId.CreateNewId(),
            VersionStamp.Create(),
            "Prepared",
            "Prepared",
            LanguageNames.CSharp,
            metadataReferences: [MetadataReference.CreateFromFile(typeof(object).Assembly.Location)]);
        Document document = scratch.AddProject(project).AddDocument("Prepared.cs", Text);
        await CodeClassification.ClassifyAsync(document, new TextSpan(0, Text.Length), colorizeRegularExpressions: true, colorizeJson: true, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>
    /// Lets Roslyn read which names each file of <paramref name="solution"/> has, which every search for references needs first (REFHINT-018).
    /// Roslyn has no public way to ask for just that, so this searches for a type that hardly any code uses. Roslyn keeps what it read for each
    /// file until the file has another text.
    /// </summary>
    /// <param name="solution">The solution.</param>
    /// <param name="cancellationToken">Cancels the preparation. What was read by then stays known.</param>
    /// <returns>Whether there was anything to read.</returns>
    public static async Task<bool> ReadNamesAsync(Solution solution, CancellationToken cancellationToken)
    {
        // The project that is compiled soonest: the type comes from the framework, so any will do.
        Project? smallest = solution.Projects.Where(project => project.Language == LanguageNames.CSharp).MinBy(project => project.ProjectReferences.Count());
        if (smallest is null || await smallest.GetCompilationAsync(cancellationToken).ConfigureAwait(false) is not { } compilation)
        {
            return false;
        }
        INamedTypeSymbol rarelyUsed = compilation.GetSpecialType(SpecialType.System_ArgIterator);
        if (rarelyUsed.TypeKind == TypeKind.Error)
        {
            return false;
        }
        await SymbolFinder.FindReferencesAsync(rarelyUsed, solution, cancellationToken).ConfigureAwait(false);
        return true;
    }
}
