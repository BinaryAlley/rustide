using System.Composition.Hosting;
using Microsoft.CodeAnalysis.Host;
using Microsoft.CodeAnalysis.Host.Mef;

namespace Rustide.Host.Languages;

/// <summary>
/// The one container with what Roslyn exports: the services of every workspace, and the providers of quick actions (QUICKACT-027).
/// Roslyn builds the same container for itself when a workspace gets no services, but does not let anybody else look into it. Uses
/// Roslyn's public APIs only.
/// </summary>
internal static class RoslynServices
{
    private static readonly Lazy<CompositionHost> Container = new(() => new ContainerConfiguration().WithAssemblies(MefHostServices.DefaultAssemblies).CreateContainer());

    private static readonly Lazy<HostServices> SharedServices = new(() => MefHostServices.Create(Container.Value));

    private static readonly Lazy<QuickActionProviders> SharedQuickActions = new(() => QuickActionProviders.From(Container.Value));

    /// <summary>The services for a workspace.</summary>
    public static HostServices ForWorkspaces => SharedServices.Value;

    /// <summary>The providers of quick actions, which are looked up when they are first asked for.</summary>
    public static QuickActionProviders QuickActions => SharedQuickActions.Value;
}
