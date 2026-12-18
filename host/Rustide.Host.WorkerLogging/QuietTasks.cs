using System.Collections.Frozen;

namespace Rustide.Host.WorkerLogging;

/// <summary>
/// The tasks that do not count when a project is asked whether its build had something to do (BUILDBASE-058). They only read,
/// check or print, or they run in every build and write a file only when its content changes, in which case a task that
/// counts, such as a compiler, follows. A task that is not listed counts, so a new one makes a project "succeeded" instead of
/// "up to date", never the other way round.
/// <para>
/// To find the ones of a new .NET SDK, build projects of each kind twice, the second time with <c>-verbosity:detailed</c>,
/// and collect the names of the tasks that ran.
/// </para>
/// </summary>
internal static class QuietTasks
{
    // The targets of the SDK use this task for lists that they write anew in each build. In a project's own target it counts.
    private const string WriteLines = "WriteLinesToFile";

    private static readonly FrozenSet<string> Names = FrozenSet.Create(
        StringComparer.Ordinal,
        [
             "AllowEmptyTelemetry", "ApplyCompressionNegotiation", "ApplyCssScopes", "ApplyImplicitVersions", "ApplyJsModules", "AssignCulture",
             "AssignLinkMetadata", "AssignProjectConfiguration", "AssignTargetPath", "AttachWebcilSizes", "CallTarget", "CheckForDuplicateFrameworkReferences",
             "CheckForDuplicateItems", "CheckForDuplicateNuGetItemsTask", "CheckForImplicitPackageReferenceOverrides", "CheckForUnsupportedWinMDReferences",
             "CheckIfPackageReferenceShouldBeFrameworkReference", "CollectStaticWebAssetsToCopy", "CombineTargetFrameworkInfoProperties", "CombineXmlElements",
             "ComputeCssScope", "ComputeEndpointsForReferenceStaticWebAssets", "ComputeReferenceStaticWebAssetItems", "ComputeStaticWebAssetsTargetPaths",
             "ComputeWasmBuildAssets", "ConcatenateCssFiles", "ConvertToAbsolutePath", "CopyRefAssembly", "CreateCSharpManifestResourceName",
             "CreateFSharpManifestResourceName", "CreateItem", "CreateProperty", "CreateWindowsSdkKnownFrameworkReferences", "DefineStaticWebAssetEndpoints",
             "DefineStaticWebAssets", "DiscoverDefaultScopedCssItems", "DiscoverPrecompressedAssets", "EncodeRazorInputItem", "EnsureHotReloadBrowserToolsKey",
             "Error", "FSharpEmbedResXSource", "FSharpEmbedResourceText", "FileClassifier", "FilterStaticWebAssetEndpoints", "FilterStaticWebAssetGroups",
             "FindAppConfigFile", "FindInList", "FindInvalidProjectReferences", "FindUnderPath", "GZipCompress", "GenerateBlazorBootExtensionJson",
             "GenerateGlobalUsings", "GenerateILLinkSubstitutions", "GenerateJsModuleManifest", "GenerateMSBuildEditorConfig", "GeneratePackageAssetsManifestFile",
             "GeneratePackageAssetsTargetsFile", "GenerateStaticWebAssetEndpointsManifest", "GenerateStaticWebAssetsDevelopmentManifest",
             "GenerateStaticWebAssetsManifest", "GenerateWasmBootJson", "GetAssemblyVersion", "GetFrameworkPath", "GetPackageDirectory",
             "GetReferenceAssemblyPaths", "GetReferenceNearestTargetFrameworkTask", "GetRestoreProjectStyleTask", "GetSDKReferenceFiles", "Hash", "JoinItems",
             "MSBuild", "MapSourceRoots", "MarkupCompilePass1", "MergeConfigurationProperties", "Message", "Microsoft.Build.Tasks.Git.GetUntrackedFiles",
             "Microsoft.Build.Tasks.Git.LocateRepository", "Microsoft.CodeAnalysis.BuildTasks.MapSourceRoots",
             "Microsoft.SourceLink.AzureRepos.Git.GetSourceLinkUrl", "Microsoft.SourceLink.AzureRepos.Git.TranslateRepositoryUrls",
             "Microsoft.SourceLink.Bitbucket.Git.GetSourceLinkUrl", "Microsoft.SourceLink.Bitbucket.Git.TranslateRepositoryUrls",
             "Microsoft.SourceLink.Common.GenerateSourceLinkFile", "Microsoft.SourceLink.Common.SourceLinkHasSingleProvider",
             "Microsoft.SourceLink.GitHub.GetSourceLinkUrl", "Microsoft.SourceLink.GitHub.TranslateRepositoryUrls", "Microsoft.SourceLink.GitLab.GetSourceLinkUrl",
             "Microsoft.SourceLink.GitLab.TranslateRepositoryUrls", "NETSdkError", "NETSdkInformation", "NETSdkWarning", "OverrideHtmlAssetPlaceholders",
             "ProcessFrameworkReferences", "ProtoCompilerOutputs", "ProtoReadDependencies", "ProtoToolsPlatform", "ReadLinesFromFile", "ReadPackageAssetsManifest",
             "ReadStaticWebAssetsManifestFile", "RemoveDuplicates", "ResolveAllScopedCssAssets", "ResolveAppHosts", "ResolveAssemblyReference",
             "ResolveCompressedAssets", "ResolveFingerprintedStaticWebAssetEndpointsForAssets", "ResolveFrameworkReferences", "ResolveKeySource",
             "ResolveNonMSBuildProjectOutput", "ResolvePackageAssets", "ResolvePackageFileConflicts", "ResolveRuntimePackAssets", "ResolveSDKReference",
             "ResolveStaticWebAssetEndpointRoutes", "ResolveTargetingPackAssets", "SetRidAgnosticValueForProjects", "StaticWebAssetsGeneratePackManifest",
             "StaticWebAssetsGeneratePackagePropsFile", "UpdatePackageStaticWebAssets", "UpdateStaticWebAssetEndpoints", "ValidateExecutableReferences", "Warning",
        ]);

    /// <summary>Returns whether a task does not count.</summary>
    /// <param name="taskName">The task, as the project names it.</param>
    /// <param name="definingFile">The project or targets file that runs it.</param>
    /// <param name="sdkFolder">The folder of the .NET SDK, with a separator at its end.</param>
    /// <returns>Whether it is quiet.</returns>
    public static bool Contains(string taskName, string? definingFile, string sdkFolder) =>
        Names.Contains(taskName) || (taskName == WriteLines && definingFile?.StartsWith(sdkFolder, StringComparison.OrdinalIgnoreCase) == true);
}
