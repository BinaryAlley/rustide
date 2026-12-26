using System.Buffers;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Projects;

/// <summary>
/// What is wrong with the names and folders of a request whatever the .NET SDK offers (NEWPROJ-027, NEWPROJ-028 and
/// NEWPROJ-085). A name is one part of a path, and the rules of Windows hold on every system, so that a solution that was
/// made on one can be used on the others.
/// </summary>
internal static class ProjectPlaceRule
{
    private static readonly SearchValues<char> ForbiddenCharacters = SearchValues.Create("<>:\"/\\|?*");

    // Windows gives these names to devices, also with an extension behind them.
    private static readonly HashSet<string> DeviceNames = new(
        ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", .. "123456789¹²³".SelectMany(number => new[] { $"COM{number}", $"LPT{number}" })],
        StringComparer.OrdinalIgnoreCase);

    /// <summary>Returns why the names and folders of <paramref name="request"/> are refused, or <see langword="null"/> when they are right.</summary>
    public static CreationRefusal? Refuse(CreateProjectRequest request)
    {
        if (!IsName(request.ProjectName))
        {
            return new CreationRefusal.InvalidName(request.ProjectName);
        }
        if (request.Solution is { } solution && !IsName(solution.Name))
        {
            return new CreationRefusal.InvalidName(solution.Name);
        }
        if (!IsFolder(request.ProjectFolder))
        {
            return new CreationRefusal.InvalidFolder(request.ProjectFolder);
        }
        return request.Solution is { Folder: var folder } && !IsFolder(folder) ? new CreationRefusal.InvalidFolder(folder) : null;
    }

    /// <summary>Returns whether <paramref name="name"/> can be the name of a project or of a solution.</summary>
    public static bool IsName(string name) =>
        !string.IsNullOrWhiteSpace(name)
        && !name.AsSpan().ContainsAny(ForbiddenCharacters)
        && !name.Any(char.IsControl)
        // Windows drops these at the end, so the file would have another name than the project.
        && name[^1] is not ('.' or ' ')
        && !DeviceNames.Contains(name.Split('.')[0].TrimEnd(' '));

    /// <summary>
    /// Returns whether files can be made in <paramref name="folder"/> as far as its path tells: it is absolute, says without
    /// a detour where it leads, so that the frontend finds it again in the plan, and no file stands there or above.
    /// </summary>
    public static bool IsFolder(string folder)
    {
        if (!Path.IsPathFullyQualified(folder) || folder.Contains('\0'))
        {
            return false;
        }
        string direct = Path.TrimEndingDirectorySeparator(folder.Replace(Path.AltDirectorySeparatorChar, Path.DirectorySeparatorChar));
        if (!direct.Equals(Path.TrimEndingDirectorySeparator(Path.GetFullPath(folder)), ProjectPath.Comparison))
        {
            return false;
        }
        for (string? place = direct; place is not null && !Directory.Exists(place); place = Path.GetDirectoryName(place))
        {
            if (File.Exists(place))
            {
                return false;
            }
        }
        return true;
    }
}
