using System.Globalization;
using Microsoft.TemplateEngine.Abstractions;
using Microsoft.TemplateEngine.Edge.Template;
using Rustide.Host.Protocol;

namespace Rustide.Host.Projects;

/// <summary>
/// Creates one project, and an empty solution if one is asked for (NEWPROJ-083 to NEWPROJ-086). The template engine makes
/// all of it in memory. Then the places are checked, the plan is sent, and only then something is written.
/// </summary>
/// <param name="request">The request. Its names and folders have been checked.</param>
/// <param name="globalJson">The absolute path of the <c>global.json</c> that chose the .NET SDK, if one did.</param>
/// <param name="output">Where the plan goes.</param>
internal sealed class ProjectCreator(CreateProjectRequest request, string? globalJson, MessageWriter output)
{
    // The steps of the .NET SDK that Rustide does in its own way (NEWPROJ-060).
    private static readonly Guid RestoreAction = Guid.Parse("210D431B-A78B-4D2F-B762-4ED3E3EA9025");
    private static readonly Guid AddToSolutionAction = Guid.Parse("D396686C-DE0E-4DE6-906D-291CD29FC5DE");
    private static readonly Guid OpenFileAction = Guid.Parse("84C0DA21-51C8-4541-9940-6CA19AF04EE6");

    private readonly string _projectFolder = Path.TrimEndingDirectorySeparator(Path.GetFullPath(request.ProjectFolder));

    /// <summary>Creates the project.</summary>
    /// <param name="sdkFolder">The folder of the registered .NET SDK.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>How the request ended, a cancellation excepted.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled. Planned files can be there.</exception>
    public async Task<CreateProjectOutcome> CreateAsync(string sdkFolder, CancellationToken cancellationToken)
    {
        using ProjectKindEngine engine = await ProjectKindEngine.OpenAsync(sdkFolder, request.CacheFolder, request.UserSettingsFolder, cancellationToken).ConfigureAwait(false);
        (ITemplateInfo? template, ProjectKindEdition? edition, CreationRefusal? refusal) = await ChooseAsync(engine, cancellationToken).ConfigureAwait(false);
        refusal ??= edition is null ? null : RefuseOptions(edition, engine.SdkVersion);
        if (template is null || refusal is not null)
        {
            return new CreateProjectOutcome.Refused(refusal ?? NotOffered(MissingOffer.Kind, request.Group, engine.SdkVersion));
        }

        (ITemplateCreationResult result, ProducedFiles files) = await engine.ProduceAsync(template, request.ProjectName, _projectFolder, ValuesFor(template), cancellationToken).ConfigureAwait(false);
        if (files.AreTooMany)
        {
            return new CreateProjectOutcome.Refused(new CreationRefusal.TooManyFiles());
        }
        if (result.Status != CreationResultStatus.Success || result.CreationResult is not { } made)
        {
            return OutcomeOf(result);
        }
        (string Path, byte[] Content)? solution = request.Solution is { } wanted ? await ProduceSolutionAsync(engine, wanted, cancellationToken).ConfigureAwait(false) : null;
        if (CreationPlan.Make(_projectFolder, files, solution, out refusal) is not { } plan)
        {
            return new CreateProjectOutcome.Refused(refusal ?? new CreationRefusal.NoProject());
        }
        IReadOnlyList<string> outputs = [.. made.PrimaryOutputs.Select(primary => Path.GetFullPath(Path.Combine(_projectFolder, primary.Path)))];
        IReadOnlyList<string> projects = ProjectsOf(outputs, files);
        if (projects.Count == 0)
        {
            return new CreateProjectOutcome.Refused(new CreationRefusal.NoProject());
        }

        cancellationToken.ThrowIfCancellationRequested();
        output.Write(new ProjectCreationPlannedNotification(request.RequestId, [.. plan.Files.Select(file => file.Path)], plan.Folders));
        new CreationWriter(plan).Write(cancellationToken);
        return new CreateProjectOutcome.Created(projects, solution?.Path, FileToOpen(made.PostActions, outputs, files), LeftOutSteps(made.PostActions));
    }

    private static CreateProjectOutcome OutcomeOf(ITemplateCreationResult result)
    {
        // The engine names the options alone, separated by commas.
        string? option = result.ErrorMessage?.Split(',')[0].Trim();
        return result.Status switch
        {
            CreationResultStatus.MissingMandatoryParam when IsOptionName(option) => new CreateProjectOutcome.Refused(new CreationRefusal.MissingOption(option!)),
            CreationResultStatus.InvalidParamValues when IsOptionName(option) => new CreateProjectOutcome.Refused(new CreationRefusal.InvalidOptionValue(option!)),
            _ => new CreateProjectOutcome.Failed(ProjectWork.Describe(result.ErrorMessage)),
        };

        static bool IsOptionName(string? name) => !string.IsNullOrEmpty(name) && ProjectText.Length(name) <= ProjectMessageLimits.NameLength;
    }

    private static IReadOnlyList<string> ProjectsOf(IReadOnlyList<string> outputs, ProducedFiles files)
    {
        // A kind need not say which of its files are the main ones; then all its projects are.
        List<string> named = [.. outputs.Where(path => IsProjectFile(path) && files.Contains(path)).Distinct(Evaluation.ProjectPath.Comparer)];
        return [.. (named.Count > 0 ? named : files.Files.Where(IsProjectFile)).Take(ProjectMessageLimits.ProjectCount)];
    }

    // Such as `.csproj`. A file `.proj` alone is for MSBuild, not a project of a solution.
    private static bool IsProjectFile(string path) => Path.GetExtension(path) is { Length: > 5 } extension && extension.EndsWith("proj", StringComparison.OrdinalIgnoreCase);

    // The step names the file by its place among the main files of the kind.
    private static string? FileToOpen(IReadOnlyList<IPostAction> steps, IReadOnlyList<string> outputs, ProducedFiles files)
    {
        IPostAction? opening = steps.FirstOrDefault(step => step.ActionId == OpenFileAction);
        if (opening?.Args.GetValueOrDefault("files")?.Split(';')[0] is not { } text || !int.TryParse(text, NumberStyles.None, CultureInfo.InvariantCulture, out int index) || index >= outputs.Count)
        {
            return null;
        }
        return files.Contains(outputs[index]) ? outputs[index] : null;
    }

    private static IReadOnlyList<LeftOutStep> LeftOutSteps(IReadOnlyList<IPostAction> steps)
    {
        return
        [
            .. steps.Where(step => step.ActionId != RestoreAction && step.ActionId != AddToSolutionAction && step.ActionId != OpenFileAction)
                .Take(ProjectMessageLimits.LeftOutStepCount)
                .Select(step => new LeftOutStep(Text(step.Description), Text(step.ManualInstructions))),
        ];

        static string? Text(string? text) => string.IsNullOrWhiteSpace(text) ? null : ProjectText.Cut(text, ProjectMessageLimits.DescriptionLength);
    }

    private static bool CanHave(ProjectKindOption option, string value) => option.Type switch
    {
        ProjectKindOptionType.Choice { Choices: var choices } => choices.Any(choice => choice.Value == value),
        ProjectKindOptionType.YesNo => value is "true" or "false",
        ProjectKindOptionType.Number => double.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out _) || value.StartsWith("0x", StringComparison.OrdinalIgnoreCase),
        _ => true,
    };

    private CreationRefusal.NotOffered NotOffered(string missing, string name, string sdkVersion) => new(missing, name, sdkVersion, globalJson);

    // Returns the edition that the request asks for: the newest, or the newest with its framework.
    private async Task<(ITemplateInfo? Template, ProjectKindEdition? Edition, CreationRefusal? Refusal)> ChooseAsync(ProjectKindEngine engine, CancellationToken cancellationToken)
    {
        ProjectKindReader reader = new(engine);
        IReadOnlyList<IReadOnlyList<ITemplateInfo>> kinds = await reader.FindAsync(request.Group, cancellationToken).ConfigureAwait(false);
        IReadOnlyList<ITemplateInfo>? templates = kinds.FirstOrDefault(kind => ProjectKindReader.LanguageOf(kind[0]) == request.Language);
        if (templates is null || reader.Read(templates) is not { } offered)
        {
            return (null, null, NotOffered(MissingOffer.Kind, request.Group, engine.SdkVersion));
        }
        for (int index = 0; index < templates.Count; index++)
        {
            ProjectKindEdition edition = offered.Editions[index];
            if (request.Framework is null || edition.Frameworks.Any(framework => framework.Value == request.Framework))
            {
                return (templates[index], edition, null);
            }
        }
        return (null, null, NotOffered(MissingOffer.Framework, request.Framework!, engine.SdkVersion));
    }

    // The engine leaves out an option that it does not know, and guesses at a value that it knows only in part.
    private CreationRefusal? RefuseOptions(ProjectKindEdition edition, string sdkVersion)
    {
        foreach (ChosenProjectOption chosen in request.Options)
        {
            if (edition.Options.FirstOrDefault(option => option.Name == chosen.Name) is not { } option)
            {
                return NotOffered(MissingOffer.Option, chosen.Name, sdkVersion);
            }
            if (!CanHave(option, chosen.Value))
            {
                return new CreationRefusal.InvalidOptionValue(chosen.Name);
            }
        }
        ProjectKindOption? missing = edition.Options.FirstOrDefault(option => option.IsRequired && request.Options.All(chosen => chosen.Name != option.Name));
        return missing is null ? null : new CreationRefusal.MissingOption(missing.Name);
    }

    private Dictionary<string, string?> ValuesFor(ITemplateInfo template)
    {
        Dictionary<string, string?> values = request.Options.ToDictionary(option => option.Name, string? (option) => option.Value, StringComparer.Ordinal);
        // A kind can demand a framework although it has a default; the request means the default by naming none.
        string? framework = request.Framework
            ?? (template.ParameterDefinitions.TryGetValue(ProjectKindReader.FrameworkOption, out ITemplateParameter? parameter) && parameter.Precedence.IsRequired ? parameter.DefaultValue : null);
        if (framework is not null)
        {
            values.TryAdd(ProjectKindReader.FrameworkOption, framework);
        }
        return values;
    }

    private static async Task<(string Path, byte[] Content)> ProduceSolutionAsync(ProjectKindEngine engine, NewSolution solution, CancellationToken cancellationToken)
    {
        ITemplateInfo template = engine.Templates
            .Where(candidate => candidate.ShortNameList.Contains("sln") && engine.IsFromSdk(candidate))
            .MaxBy(candidate => candidate.Precedence) ?? throw new InvalidOperationException("This .NET SDK cannot make a solution.");
        string folder = Path.TrimEndingDirectorySeparator(Path.GetFullPath(solution.Folder));
        (ITemplateCreationResult result, ProducedFiles files) = await engine.ProduceAsync(template, solution.Name, folder, new Dictionary<string, string?>(), cancellationToken).ConfigureAwait(false);
        if (result.Status != CreationResultStatus.Success)
        {
            throw new InvalidOperationException(result.ErrorMessage);
        }
        // The frontend takes a solution file only with one of these names.
        string? path = files.Files is [var only] && new[] { ".slnx", ".sln" }.Any(extension => only.Equals(Path.Combine(folder, solution.Name + extension), Evaluation.ProjectPath.Comparison)) ? only : null;
        return path is null ? throw new InvalidOperationException("This .NET SDK makes a solution that Rustide does not know.") : (path, files.ContentOf(path));
    }
}
