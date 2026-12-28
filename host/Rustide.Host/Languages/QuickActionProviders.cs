using System.Composition;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CodeActions;
using Microsoft.CodeAnalysis.CodeFixes;
using Microsoft.CodeAnalysis.CodeRefactorings;

namespace Rustide.Host.Languages;

/// <summary>The providers of quick actions for C# source files, in the order in which their actions are listed (QUICKACT-027).</summary>
/// <param name="Fixes">Those of fixes for diagnostics.</param>
/// <param name="Refactorings">Those of refactorings.</param>
internal sealed record QuickActionProviders(IReadOnlyList<QuickActionProvider<CodeFixProvider>> Fixes, IReadOnlyList<QuickActionProvider<CodeRefactoringProvider>> Refactorings)
{
    /// <summary>The name of the provider that removes the <c>using</c> directives that are not needed.</summary>
    public const string RemovesUnnecessaryUsings = "RemoveUnnecessaryImports";

    /// <summary>
    /// The names of the providers some of whose actions do more than change the texts of C# files. Their actions are worked out before they
    /// are listed, and those that do are left out. An action of another provider that turns out to be <c>notPossible</c> is a gap here.
    /// </summary>
    internal static readonly IReadOnlySet<string> NotOnlyTexts = new HashSet<string>(StringComparer.Ordinal)
    {
        // They make, move or rename files.
        "GenerateType",
        "Move Type To File Code Action Provider",
        "Sync Namespace and Folder Name Code Action Provider",
        "Extract Class Code Action Provider",
        "Extract Interface Code Action Provider",
        "Move Static Members to Another Type Code Action Provider",
        "Move To Namespace Code Action Provider",
        // They change a project or what it refers to.
        "AddImport",
        "AddMissingReference",
        "AddPackage",
        "Enable Nullable Reference Types",
        "UpdateProjectToAllowUnsafe",
        "UpgradeProject",
        // Its actions also tell Roslyn's own menu which of them was chosen last, which is an operation of its own.
        "Wrapping Code Action Provider",
    };

    /// <summary>
    /// The providers of refactorings whose place in the menu was observed to be another one than they ask for, each with those that it comes after instead
    /// (QUICKACT-007). Neither what they export nor the priority of their actions gives that order.
    /// </summary>
    internal static readonly IReadOnlyDictionary<string, IReadOnlyList<string>> ObservedAfter = new Dictionary<string, IReadOnlyList<string>>(StringComparer.Ordinal)
    {
        ["Use Implicit Type Code Action Provider"] = ["IntroduceParameter"],
        ["Use Explicit Type Code Action Provider"] = ["IntroduceParameter"],
        ["Move Declaration Near Reference Code Action Provider"] = ["Use Implicit Type Code Action Provider", "Use Explicit Type Code Action Provider"],
        ["Inline Temporary Code Action Provider"] = ["Move Declaration Near Reference Code Action Provider"],
    };

    /// <summary>Returns whether the actions of the provider <paramref name="name"/> are worked out before they are listed.</summary>
    /// <param name="name">The provider's name, as exported.</param>
    /// <returns>Whether some of them may do more than change the texts of C# files.</returns>
    public static bool MayChangeMoreThanTexts(string name) => NotOnlyTexts.Contains(name);

    /// <summary>Looks the providers for C# source files up in <paramref name="container"/>. None is created yet.</summary>
    /// <param name="container">The container with Roslyn's exports.</param>
    /// <returns>The providers.</returns>
    public static QuickActionProviders From(CompositionContext container) => new(
        InOrder(Exported<CodeFixProvider>(container)),
        InOrder([.. Exported<CodeRefactoringProvider>(container).Select(provider => ObservedAfter.TryGetValue(provider.Name, out IReadOnlyList<string>? after) ? provider with { After = after } : provider)]));

    private static IReadOnlyList<QuickActionProvider<TProvider>> Exported<TProvider>(CompositionContext container)
        where TProvider : class =>
        [
            .. container.GetExports<Lazy<TProvider, IDictionary<string, object?>>>()
                .Where(export => NamesIn(export.Metadata, nameof(ExportCodeFixProviderAttribute.Languages)).Contains(LanguageNames.CSharp)
                    && NamesIn(export.Metadata, nameof(ExportCodeFixProviderAttribute.DocumentKinds)).Contains(nameof(TextDocumentKind.Document)))
                .Select(export => new QuickActionProvider<TProvider>(
                    NamesIn(export.Metadata, nameof(ExportCodeFixProviderAttribute.Name)).FirstOrDefault() ?? "",
                    export,
                    NamesIn(export.Metadata, "After"),
                    NamesIn(export.Metadata, "Before"))),
        ];

    /// <summary>
    /// Returns <paramref name="providers"/> so that each comes after those that it names in <see cref="QuickActionProvider{T}.After"/> and before those
    /// in <see cref="QuickActionProvider{T}.Before"/>, and otherwise in the order that they have. Of a circle one wish is not met.
    /// </summary>
    /// <typeparam name="TProvider">The type of the providers.</typeparam>
    /// <param name="providers">The providers.</param>
    /// <returns>The providers in order.</returns>
    internal static IReadOnlyList<QuickActionProvider<TProvider>> InOrder<TProvider>(IReadOnlyList<QuickActionProvider<TProvider>> providers)
        where TProvider : class
    {
        ILookup<string, QuickActionProvider<TProvider>> byName = providers.ToLookup(provider => provider.Name, StringComparer.Ordinal);
        ILookup<string, QuickActionProvider<TProvider>> comingBefore = providers.SelectMany(provider => provider.Before.Select(name => (Name: name, Provider: provider)))
            .ToLookup(wish => wish.Name, wish => wish.Provider, StringComparer.Ordinal);
        List<QuickActionProvider<TProvider>> ordered = new(providers.Count);
        HashSet<QuickActionProvider<TProvider>> visited = new(ReferenceEqualityComparer.Instance);
        foreach (QuickActionProvider<TProvider> provider in providers)
        {
            Visit(provider);
        }
        return ordered;

        void Visit(QuickActionProvider<TProvider> provider)
        {
            if (!visited.Add(provider))
            {
                return;
            }
            foreach (QuickActionProvider<TProvider> earlier in provider.After.SelectMany(name => byName[name]).Concat(comingBefore[provider.Name]))
            {
                Visit(earlier);
            }
            ordered.Add(provider);
        }
    }

    // An attribute that is there once exports its value, and one that is there several times a list of them.
    private static IReadOnlyList<string> NamesIn(IDictionary<string, object?> metadata, string key) => metadata.TryGetValue(key, out object? value)
        ? value switch
        {
            string name when name.Length > 0 => [name],
            IEnumerable<string?> names => [.. names.Where(name => !string.IsNullOrEmpty(name)).Select(name => name!)],
            _ => [],
        }
        : [];
}

/// <summary>A provider of quick actions.</summary>
/// <typeparam name="TProvider">Its type.</typeparam>
/// <param name="Name">Its name, as exported.</param>
/// <param name="Provider">The provider, which is created when it is first used and may throw then.</param>
/// <param name="After">The names of providers whose actions are listed before its own.</param>
/// <param name="Before">The names of providers whose actions are listed after its own.</param>
internal sealed record QuickActionProvider<TProvider>(string Name, Lazy<TProvider> Provider, IReadOnlyList<string> After, IReadOnlyList<string> Before)
    where TProvider : class;
