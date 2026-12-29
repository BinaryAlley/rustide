namespace Rustide.Host.Protocol;

/// <summary>
/// The rules of the requests about packages that the JSON reader does not know (NUGET-065 in specs/packages/nuget-window.md): a request that is past a
/// limit of <see cref="PackageMessageLimits"/>, asks for an unknown text or changes a package twice is no message.
/// </summary>
internal static class PackageRequestCheck
{
    /// <summary>Checks <paramref name="message"/> if it is about packages; every other message passes.</summary>
    /// <param name="message">The message that was read.</param>
    /// <exception cref="InvalidMessageException">Thrown when the request breaks a rule.</exception>
    public static void Check(IMessageToHost? message)
    {
        switch (message)
        {
            case ListPackageSourcesRequest request:
                CheckPath("folder", request.Folder);
                break;
            case ListPackageFilesRequest request:
                if (request.Folder is not null)
                {
                    CheckPath("folder", request.Folder);
                }
                break;
            case SearchPackagesRequest request:
                CheckAsking(request.Folder, request.SourceName, request.MaximumWaitMilliseconds);
                FieldCheck.CheckLength("text", request.Text, PackageMessageLimits.SearchLength);
                CheckNumber("skippedCount", request.SkippedCount, 0, PackageMessageLimits.SkippedResultCount);
                CheckNumber("maximumCount", request.MaximumCount, 1, PackageMessageLimits.ResultCount);
                break;
            case ListInstalledPackagesRequest request:
                CheckPath("folder", request.Folder);
                CheckPath("projectPath", request.ProjectPath);
                CheckPath("restoreFolder", request.RestoreFolder);
                break;
            case CheckPackagesRequest request:
                CheckAsking(request.Folder, request.SourceName, request.MaximumWaitMilliseconds);
                CheckCount("packages", request.Packages.Count, PackageMessageLimits.CheckedCount);
                foreach (PackageIdentity? package in request.Packages)
                {
                    CheckIdentity(package ?? throw new InvalidMessageException("the field `packages` holds a null"));
                }
                break;
            case ListPackageVersionsRequest request:
                CheckAsking(request.Folder, request.SourceName, request.MaximumWaitMilliseconds);
                CheckName("packageName", request.PackageName);
                break;
            case DescribePackageRequest request:
                CheckAsking(request.Folder, request.SourceName, request.MaximumWaitMilliseconds);
                CheckIdentity(request.Package);
                break;
            case ReadPackageTextRequest request:
                CheckAsking(request.Folder, request.SourceName, request.MaximumWaitMilliseconds);
                CheckIdentity(request.Package);
                if (request.Text is not (PackageText.Readme or PackageText.License))
                {
                    throw new InvalidMessageException("the field `text` is not a known text");
                }
                break;
            case ReadPackageIconRequest request:
                CheckAsking(request.Folder, request.SourceName, request.MaximumWaitMilliseconds);
                CheckIdentity(request.Package);
                break;
            case PreparePackageChangeRequest request:
                CheckPath("folder", request.Folder);
                CheckPath("projectPath", request.ProjectPath);
                CheckPath("restoreFolder", request.RestoreFolder);
                CheckNumber("maximumPendingBatchCount", request.MaximumPendingBatchCount, 1, uint.MaxValue);
                CheckChanges(request.Changes);
                CheckCount("centralProjectPaths", request.CentralProjectPaths?.Count ?? 0, PackageMessageLimits.CentralProjectCount);
                foreach (string? path in request.CentralProjectPaths ?? [])
                {
                    CheckPath("centralProjectPaths", path ?? throw new InvalidMessageException("the field `centralProjectPaths` holds a null"));
                }
                CheckCount("otherProjects", request.OtherProjects?.Count ?? 0, PackageMessageLimits.CentralProjectCount);
                foreach (OtherProjectChange? other in request.OtherProjects ?? [])
                {
                    CheckPath("otherProjects", other?.ProjectPath ?? throw new InvalidMessageException("the field `otherProjects` holds a null"));
                    CheckChanges(other.Changes);
                }
                break;
        }
    }

    private static void CheckChanges(IReadOnlyList<PackageChange> changes)
    {
        if (changes.Count == 0)
        {
            throw new InvalidMessageException("the field `changes` is empty");
        }
        CheckCount("changes", changes.Count, PackageMessageLimits.ChangeCount);
        HashSet<string> names = new(StringComparer.OrdinalIgnoreCase);
        foreach (PackageChange? change in changes)
        {
            string name;
            switch (change)
            {
                case PackageChange.Install { Package: var package }:
                    CheckIdentity(package);
                    name = package.Name;
                    break;
                case PackageChange.Update { Package: var package }:
                    CheckIdentity(package);
                    name = package.Name;
                    break;
                case PackageChange.Uninstall { PackageName: var packageName }:
                    CheckName("packageName", packageName);
                    name = packageName;
                    break;
                default:
                    throw new InvalidMessageException("the field `changes` holds a null");
            }
            if (!names.Add(name))
            {
                throw new InvalidMessageException("the field `changes` names a package twice");
            }
        }
    }

    private static void CheckAsking(string folder, string? sourceName, uint maximumWaitMilliseconds)
    {
        CheckPath("folder", folder);
        CheckName("sourceName", sourceName);
        CheckNumber("maximumWaitMilliseconds", maximumWaitMilliseconds, 1, PackageMessageLimits.WaitMilliseconds);
    }

    private static void CheckIdentity(PackageIdentity package)
    {
        CheckName("name", package.Name);
        CheckName("version", package.Version);
    }

    private static void CheckName(string field, string? name) => FieldCheck.CheckLength(field, name, PackageMessageLimits.NameLength);

    private static void CheckPath(string field, string path) => FieldCheck.CheckLength(field, path, PackageMessageLimits.PathLength);

    private static void CheckCount(string field, int count, int limit)
    {
        if (count > limit)
        {
            throw new InvalidMessageException($"the field `{field}` holds {count} entries, more than {limit}");
        }
    }

    private static void CheckNumber(string field, uint number, uint least, uint most)
    {
        if (number < least || number > most)
        {
            throw new InvalidMessageException($"the field `{field}` is {number}, which is not between {least} and {most}");
        }
    }
}
