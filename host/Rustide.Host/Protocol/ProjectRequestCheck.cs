using System.Text;

namespace Rustide.Host.Protocol;

/// <summary>
/// The rules of the requests about projects that the JSON reader does not know (NEWPROJ-088 in specs/shell/new-project.md):
/// a request that is past a limit of <see cref="ProjectMessageLimits"/> or names an option twice is no message.
/// </summary>
internal static class ProjectRequestCheck
{
    /// <summary>Checks <paramref name="message"/> if it is about projects; every other message passes.</summary>
    /// <param name="message">The message that was read.</param>
    /// <exception cref="InvalidMessageException">Thrown when the request breaks a rule.</exception>
    public static void Check(IMessageToHost? message)
    {
        switch (message)
        {
            case ListProjectKindsRequest request:
                CheckLength("folder", request.Folder, ProjectMessageLimits.PathLength);
                CheckLength("cacheFolder", request.CacheFolder, ProjectMessageLimits.PathLength);
                CheckLength("userSettingsFolder", request.UserSettingsFolder, ProjectMessageLimits.PathLength);
                break;
            case CreateProjectRequest request:
                CheckLength("cacheFolder", request.CacheFolder, ProjectMessageLimits.PathLength);
                CheckLength("userSettingsFolder", request.UserSettingsFolder, ProjectMessageLimits.PathLength);
                CheckLength("group", request.Group, ProjectMessageLimits.NameLength);
                CheckLength("language", request.Language, ProjectMessageLimits.NameLength);
                CheckLength("framework", request.Framework, ProjectMessageLimits.NameLength);
                CheckLength("projectName", request.ProjectName, ProjectMessageLimits.NameLength);
                CheckLength("projectFolder", request.ProjectFolder, ProjectMessageLimits.PathLength);
                CheckOptions(request.Options);
                CheckLength("name", request.Solution?.Name, ProjectMessageLimits.NameLength);
                CheckLength("folder", request.Solution?.Folder, ProjectMessageLimits.PathLength);
                break;
        }
    }

    private static void CheckOptions(IReadOnlyList<ChosenProjectOption> options)
    {
        if (options.Count > ProjectMessageLimits.ChosenOptionCount)
        {
            throw new InvalidMessageException($"the field `options` holds {options.Count} options, more than {ProjectMessageLimits.ChosenOptionCount}");
        }
        HashSet<string> names = new(StringComparer.Ordinal);
        foreach (ChosenProjectOption? option in options)
        {
            if (option is null)
            {
                throw new InvalidMessageException("the field `options` holds a null");
            }
            CheckLength("name", option.Name, ProjectMessageLimits.NameLength);
            CheckLength("value", option.Value, ProjectMessageLimits.TextLength);
            if (!names.Add(option.Name))
            {
                throw new InvalidMessageException($"the field `options` names the option `{option.Name}` twice");
            }
        }
    }

    private static void CheckLength(string field, string? text, int limit)
    {
        // A text never has more characters than UTF-16 units, so most need no counting.
        if (text is not null && text.Length > limit && ProjectText.Length(text) > limit)
        {
            throw new InvalidMessageException($"the field `{field}` is longer than {limit} characters");
        }
    }
}
