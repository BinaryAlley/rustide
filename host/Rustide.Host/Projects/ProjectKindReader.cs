using System.Text.Json;
using Microsoft.TemplateEngine.Abstractions;
using Microsoft.TemplateEngine.Abstractions.Constraints;
using Microsoft.TemplateEngine.Edge;
using Microsoft.TemplateEngine.Edge.Settings;
using Rustide.Host.Protocol;

namespace Rustide.Host.Projects;

/// <summary>Finds the kinds of projects among what the template engine offers, and describes them for the frontend (NEWPROJ-058, NEWPROJ-082).</summary>
/// <param name="engine">The engine.</param>
internal sealed class ProjectKindReader(ProjectKindEngine engine)
{
    /// <summary>The name of the option for the framework in every kind that has one.</summary>
    public const string FrameworkOption = "Framework";

    // The option of the kinds of the SDK that keeps `dotnet new` from restoring. Rustide restores by itself.
    private const string RestoreOption = "skipRestore";

    /// <summary>
    /// Returns the editions of each kind that can be used on this system, the newest first, in the order of
    /// <see cref="OfferedProjectKind.Group"/> and the language.
    /// </summary>
    /// <param name="group">The only group that is wanted, or <see langword="null"/> for all.</param>
    /// <param name="cancellationToken">Ends the search.</param>
    public async Task<IReadOnlyList<IReadOnlyList<ITemplateInfo>>> FindAsync(string? group, CancellationToken cancellationToken)
    {
        using TemplateConstraintManager constraints = new(engine.Settings);
        List<ITemplateInfo> found = [];
        foreach (ITemplateInfo template in engine.Templates)
        {
            cancellationToken.ThrowIfCancellationRequested();
            bool isWanted = string.Equals(template.TagsCollection.GetValueOrDefault("type"), "project", StringComparison.OrdinalIgnoreCase) && (group is null || GroupOf(template) == group);
            if (isWanted && await IsUsableAsync(constraints, template, cancellationToken).ConfigureAwait(false))
            {
                found.Add(template);
            }
        }
        return
        [
            .. found.GroupBy(template => (Group: GroupOf(template), Language: LanguageOf(template)))
                .OrderBy(kind => kind.Key.Group, StringComparer.Ordinal)
                .ThenBy(kind => kind.Key.Language, StringComparer.Ordinal)
                .Select(kind => kind.OrderByDescending(edition => edition.Precedence).ThenByDescending(edition => edition.Identity, StringComparer.Ordinal).ToList()),
        ];
    }

    /// <summary>Returns the language of <paramref name="template"/>, or <see langword="null"/> when it says none.</summary>
    public static string? LanguageOf(ITemplateInfo template) => NullIfBlank(template.TagsCollection.GetValueOrDefault("language"));

    /// <summary>Describes the kind with the editions <paramref name="editions"/>.</summary>
    /// <param name="editions">The editions, the newest first. There is at least one.</param>
    /// <returns>The kind, or <see langword="null"/> when it is past a limit of <see cref="ProjectMessageLimits"/> or of <see cref="ConditionLimit"/>.</returns>
    public OfferedProjectKind? Read(IReadOnlyList<ITemplateInfo> editions)
    {
        if (editions.Count > ProjectMessageLimits.EditionCount || !editions.All(HasReadableConditions))
        {
            return null;
        }
        ITemplateInfo newest = editions[0];
        string? language = LanguageOf(newest);
        OfferedProjectKind kind = new(
            GroupOf(newest),
            language,
            [.. newest.ShortNameList],
            newest.Name,
            Description(newest.Description),
            [.. newest.Classifications.Where(label => !string.IsNullOrWhiteSpace(label) && label != language)],
            NullIfBlank(newest.DefaultName),
            [.. editions.Select(ReadEdition)]);
        return IsWithinLimits(kind) ? kind : null;
    }

    // The engine reads both conditions when it makes a project, and the first one here.
    private static bool HasReadableConditions(ITemplateInfo template) => template.ParameterDefinitions.All(parameter =>
        ConditionLimit.Allows(parameter.Precedence.IsEnabledCondition) && ConditionLimit.Allows(parameter.Precedence.IsRequiredCondition));

    private static string GroupOf(ITemplateInfo template) => NullIfBlank(template.GroupIdentity) ?? template.Identity;

    private static string? NullIfBlank(string? text) => string.IsNullOrWhiteSpace(text) ? null : text;

    private static string? Description(string? text) => NullIfBlank(text) is { } description ? ProjectText.Cut(description, ProjectMessageLimits.DescriptionLength) : null;

    private static async Task<bool> IsUsableAsync(TemplateConstraintManager constraints, ITemplateInfo template, CancellationToken cancellationToken)
    {
        foreach (TemplateConstraintInfo constraint in template.Constraints)
        {
            TemplateConstraintResult result = await constraints.EvaluateConstraintAsync(constraint.Type, constraint.Args, cancellationToken).ConfigureAwait(false);
            if (result.EvaluationStatus != TemplateConstraintResult.Status.Allowed)
            {
                return false;
            }
        }
        return true;
    }

    private ProjectKindEdition ReadEdition(ITemplateInfo template)
    {
        HashSet<string> hidden = HiddenOptions(template);
        List<ITemplateParameter> offered =
        [
            .. template.ParameterDefinitions.Where(parameter => !parameter.IsName
                && parameter.Precedence.PrecedenceDefinition is not (PrecedenceDefinition.Implicit or PrecedenceDefinition.Disabled)
                && parameter.Name != RestoreOption && !hidden.Contains(parameter.Name)),
        ];
        OptionCondition? conditions = engine.Settings.Components.TryGetComponent(template.GeneratorId, out IGenerator? generator) && generator is not null
            ? new OptionCondition(generator, engine.Settings.Host.Logger, [.. template.ParameterDefinitions], offered)
            : null;
        ITemplateParameter? framework = offered.Find(parameter => parameter.Name == FrameworkOption && OptionCondition.HasType(parameter, "choice"));
        return new ProjectKindEdition(
            [.. (framework?.Choices ?? new Dictionary<string, ParameterChoice>()).Select(choice => new ProjectKindFramework(choice.Key, NullIfBlank(choice.Value.DisplayName) ?? choice.Key))],
            [.. offered.Where(parameter => parameter != framework).Select(parameter => ReadOption(parameter, conditions?.Read(parameter)))]);
    }

    private static ProjectKindOption ReadOption(ITemplateParameter parameter, ProjectKindOptionUse? usableWith)
    {
        ProjectKindOptionType type = TypeOf(parameter);
        string? defaultValue = type switch
        {
            ProjectKindOptionType.YesNo => bool.TryParse(parameter.DefaultValue, out bool isTrue) && isTrue ? "true" : "false",
            // The engine takes a value in other letters too; here it has to be one of the list.
            ProjectKindOptionType.Choice choice => choice.Choices.FirstOrDefault(value => value.Value.Equals(parameter.DefaultValue, StringComparison.OrdinalIgnoreCase))?.Value,
            _ => parameter.DefaultValue,
        };
        return new ProjectKindOption(
            parameter.Name, NullIfBlank(WithoutAccessKey(parameter.DisplayName)) ?? parameter.Name, Description(parameter.Description), type, defaultValue, parameter.Precedence.IsRequired, usableWith);
    }

    private static ProjectKindOptionType TypeOf(ITemplateParameter parameter)
    {
        if (OptionCondition.HasType(parameter, "choice"))
        {
            return new ProjectKindOptionType.Choice(
            [
                .. (parameter.Choices ?? new Dictionary<string, ParameterChoice>())
                    .Select(choice => new ProjectKindOptionChoice(choice.Key, NullIfBlank(choice.Value.DisplayName) ?? choice.Key, Description(choice.Value.Description))),
            ]);
        }
        if (OptionCondition.IsYesNo(parameter))
        {
            return new ProjectKindOptionType.YesNo();
        }
        return OptionCondition.HasType(parameter, "int", "integer", "float", "hex") ? new ProjectKindOptionType.Number() : new ProjectKindOptionType.Text();
    }

    // An underscore stands before the letter of the access key; two of them stand for one.
    private static string? WithoutAccessKey(string? name) => name?.Replace("__", "\0", StringComparison.Ordinal).Replace("_", "", StringComparison.Ordinal).Replace('\0', '_');

    // The names of the options that the kind hides from the user of `dotnet new`, from the file that it has for that program.
    private static HashSet<string> HiddenOptions(ITemplateInfo template)
    {
        HashSet<string> hidden = new(StringComparer.Ordinal);
        if (template is not ITemplateInfoHostJsonCache { HostData: { Length: > 0 } hostData })
        {
            return hidden;
        }
        try
        {
            using JsonDocument document = JsonDocument.Parse(hostData);
            if (document.RootElement.ValueKind != JsonValueKind.Object || !document.RootElement.TryGetProperty("symbolInfo", out JsonElement options) || options.ValueKind != JsonValueKind.Object)
            {
                return hidden;
            }
            foreach (JsonProperty option in options.EnumerateObject())
            {
                if (option.Value.ValueKind == JsonValueKind.Object && option.Value.TryGetProperty("isHidden", out JsonElement isHidden)
                    && string.Equals(isHidden.ToString(), "true", StringComparison.OrdinalIgnoreCase))
                {
                    hidden.Add(option.Name);
                }
            }
        }
        catch (JsonException)
        {
            // Then the kind hides nothing.
        }
        return hidden;
    }

    private static bool IsWithinLimits(OfferedProjectKind kind) =>
        kind.ShortNames.Count is > 0 and <= ProjectMessageLimits.LabelCount
        && kind.Labels.Count <= ProjectMessageLimits.LabelCount
        && kind.ShortNames.Concat(kind.Labels).Concat([kind.Group, kind.Language, kind.Name, kind.SuggestedName]).All(IsName)
        && kind.Editions.All(IsWithinLimits);

    private static bool IsWithinLimits(ProjectKindEdition edition) =>
        edition.Frameworks.Count <= ProjectMessageLimits.FrameworkCount
        && edition.Options.Count <= ProjectMessageLimits.OptionCount
        && edition.Frameworks.All(framework => IsName(framework.Value) && IsName(framework.Name))
        && edition.Options.All(option => IsName(option.Name) && IsName(option.DisplayName) && IsAtMost(option.DefaultValue, ProjectMessageLimits.TextLength)
            && (option.Type is not ProjectKindOptionType.Choice { Choices: var choices }
                || (choices.Count <= ProjectMessageLimits.ChoiceCount && choices.All(choice => IsName(choice.Value) && IsName(choice.DisplayName)))));

    private static bool IsName(string? text) => IsAtMost(text, ProjectMessageLimits.NameLength);

    private static bool IsAtMost(string? text, int limit) => text is null || text.Length <= limit || ProjectText.Length(text) <= limit;
}
