namespace Rustide.Host.Protocol;

/// <summary>
/// Asks a host that was started with the argument <c>projects</c> to create one project, with a new solution or without
/// one (NEWPROJ-083). Unless it refuses, the host answers with one <see cref="ProjectCreationPlannedNotification"/> before
/// it writes anything, and last with one <see cref="CreateProjectResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="CacheFolder">The folder for what is remembered about the kinds, as in <see cref="ListProjectKindsRequest"/>.</param>
/// <param name="UserSettingsFolder">The folder of the kinds the user installed, as in <see cref="ListProjectKindsRequest"/>.</param>
/// <param name="Group">The kind, as in <see cref="OfferedProjectKind"/>.</param>
/// <param name="Language">The language of the kind, as in <see cref="OfferedProjectKind"/>.</param>
/// <param name="Framework">
/// The value of the framework; the newest edition that offers it is used. <see langword="null"/> takes the newest edition
/// with its own default.
/// </param>
/// <param name="ProjectName">The name of the project.</param>
/// <param name="ProjectFolder">The absolute path of the folder for the files of the project. It need not exist, and it chooses the .NET SDK.</param>
/// <param name="Options">The chosen options, each at most once. The others have the defaults of the kind.</param>
/// <param name="Solution">The solution to make, or <see langword="null"/> to make none.</param>
internal sealed record CreateProjectRequest(
    ulong RequestId,
    string CacheFolder,
    string? UserSettingsFolder,
    string Group,
    string? Language,
    string? Framework,
    string ProjectName,
    string ProjectFolder,
    IReadOnlyList<ChosenProjectOption> Options,
    NewSolution? Solution) : IMessageToHost;
