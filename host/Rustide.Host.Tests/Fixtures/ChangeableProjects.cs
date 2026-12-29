using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// Projects whose packages the tests want to change, restored once for all tests of a class from a server that wants an account, which the
/// configuration file has. Each test calls <see cref="Renew"/> first, so that none finds what another has downloaded.
/// </summary>
public class ChangeableProjects : IAsyncLifetime
{
    /// <summary>The properties of a project for two frameworks, of which the older needs nothing that is not on this computer.</summary>
    internal const string TwoFrameworks =
        "<TargetFrameworks>net11.0;net10.0</TargetFrameworks><DisableImplicitFrameworkReferences>true</DisableImplicitFrameworkReferences>";

    /// <summary>The account of the server, for the configuration file.</summary>
    internal const string Credentials = """
        <packageSourceCredentials><Own><add key="Username" value="user-secret" /><add key="ClearTextPassword" value="pass-secret" /></Own></packageSourceCredentials>
        """;

    /// <summary>How many of the packages Bulk00, Bulk01 and so on there are. Each needs Water 1.0.0.</summary>
    internal const int BulkCount = 100;

    private const string MustAccept = "<requireLicenseAcceptance>true</requireLicenseAcceptance>";

    // The references and the properties of each project.
    private static readonly Dictionary<string, (string Items, string? Properties)> Projects = new()
    {
        ["Bare"] = ("", null),
        ["Simple"] = (PackageChangeCase.Reference("River/1.2.0"), null),
        ["Above"] = ("""<ProjectReference Include="../Simple/Simple.csproj" />""" + PackageChangeCase.Reference("River/1.3.0"), null),
        ["Several"] = (PackageChangeCase.Reference("River/1.2.0", "Pool/1.0.0", "Water/2.0.0"), null),
        ["Same"] = (PackageChangeCase.Reference("River/1.2.0", "Water/1.0.0"), null),
        ["Ranges"] = (PackageChangeCase.Reference("River/[1.0.0,2.0.0)", "Brook/1.*"), null),
        ["FromSdk"] = ("""<PackageReference Include="River" Version="1.2.0" IsImplicitlyDefined="true" />""", null),
        ["Frameworks"] = (PackageChangeCase.Reference("River/1.2.0"), TwoFrameworks),
        ["Licensed"] = (PackageChangeCase.Reference("Toll/1.0.0"), null),
        ["Crowded"] = (PackageChangeCase.Reference([.. Enumerable.Range(0, 33).Select(number => $"Bulk{number:D2}/1.0.0"), "Water/2.0.0"]), null),
    };

    // The packages that tests expect to be downloaded. All projects share one folder of packages, so none of them may bring one of these.
    private readonly MadePackage[] _downloaded;

    private HashSet<string> _restored = [];

    public ChangeableProjects()
        : this([])
    {
    }

    /// <param name="more">More packages for the server, which no project has.</param>
    private protected ChangeableProjects(MadePackage[] more)
    {
        _downloaded = [new("Pond"), new("Pond", "1.4.0"), new("Pond", "2.0.0-beta.1"), new("Ferry"), new("Weir"), new("Varied"), .. more];
        Server = new PackageServer([.. Packages(), .. more]) { Account = ("user-secret", "pass-secret") };
        Places = new PackagePlaces([.. Projects.Keys]);
        Places.Configure([(PackagePlaces.SourceName, Server.Address)], Credentials);
        Places.Secrets.AddRange([Server.Key, "user-secret", "pass-secret"]);
    }

    internal PackagePlaces Places { get; }

    internal PackageServer Server { get; }

    /// <summary>The folder in which everything lies that a host may use, besides the solution.</summary>
    internal string UsedFolder => Path.GetDirectoryName(Places.UnpackedFolder)!;

    public async ValueTask InitializeAsync()
    {
        foreach ((string name, (string items, string? properties)) in Projects)
        {
            Places.WriteProject(name, items, properties);
        }
        BuildReport report = await Places.RestoreAsync();
        Assert.True(report.Response.Outcome == "succeeded", string.Join('\n', report.Outputs.Select(output => output.Text)));
        string[] present = [.. _downloaded.Where(package => IsUnpacked(package.Name, package.Version)).Select(package => $"{package.Name} {package.Version}")];
        Assert.True(present.Length == 0, $"tests wait for the download of packages that the restore of the fixture has already brought: {string.Join(", ", present)}");
        _restored = [.. Directory.GetDirectories(Places.UnpackedFolder, "*", SearchOption.AllDirectories)];
    }

    public ValueTask DisposeAsync()
    {
        Server.Dispose();
        Places.Dispose();
        return ValueTask.CompletedTask;
    }

    /// <summary>Lets everything be as after the restore: what was downloaded since then is gone, also from the answers that NuGet keeps, and the server does as usual.</summary>
    internal void Renew()
    {
        Server.Instead = null;
        foreach (string folder in Directory.GetDirectories(Places.UnpackedFolder, "*", SearchOption.AllDirectories).Where(folder => !_restored.Contains(folder)))
        {
            if (Directory.Exists(folder))
            {
                Directory.Delete(folder, recursive: true);
            }
        }
        string answers = Places.Variables["NUGET_HTTP_CACHE_PATH"];
        if (Directory.Exists(answers))
        {
            Directory.Delete(answers, recursive: true);
        }
    }

    /// <summary>Returns a request to change the project <paramref name="project"/>, as <see cref="PackageRequest.Change"/>.</summary>
    internal PackageRequest RequestFor(string project, params string[] changes) =>
        PackageRequest.Change(Places.Solution.PathOf($"{project}/{project}.csproj"), Places.Solution.PathOf($"{project}/obj"), changes);

    /// <summary>Tries <paramref name="changes"/> out with a host of its own, and checks that nothing in the solution has changed and that the host ends well.</summary>
    internal Task<PackageChangeReport> ChangeAsync(string project, params string[] changes) => ChangeAsync(RequestFor(project, changes));

    /// <inheritdoc cref="ChangeAsync(string, string[])"/>
    internal async Task<PackageChangeReport> ChangeAsync(PackageRequest request)
    {
        IReadOnlyList<string> before = FolderContents.Describe(Places.Folder);
        using PackagesProgram program = await PackagesProgram.StartAsync(Places);
        PackageChangeReport report = await program.ChangeAsync(request);
        await program.EndAsync();
        Assert.Equal(before, FolderContents.Describe(Places.Folder));
        return report;
    }

    /// <summary>Returns whether the package lies complete among the packages of this computer.</summary>
    internal bool IsUnpacked(string name, string version = "1.0.0") =>
        File.Exists(Path.Combine(Places.UnpackedFolder, name.ToLowerInvariant(), version, ".nupkg.metadata"));

    private static IEnumerable<MadePackage> Packages()
    {
        MadePackage river = new MadePackage("River").Needing("Water/1.0.0");
        MadePackage toll = new("Toll") { Metadata = $"""<license type="expression">MIT</license>{MustAccept}""" };
        return
        [
            river, river with { Version = "1.2.0" }, river with { Version = "1.3.0" }, new MadePackage("River", "2.0.0").Needing("Water/2.0.0"),
            new("Water", "0.9.0"), new("Water"), new("Water", "2.0.0"),
            new("Pond"), new("Pond", "1.4.0"), new("Pond", "2.0.0-beta.1"),
            new("Brook"), new("Brook", "1.4.0"), new("Brook", "2.0.0-beta.1"),
            new MadePackage("Pool").Needing("Water/1.0.0"),
            new MadePackage("Dam").Needing("Water/[1.0.0]"), new MadePackage("Weir").Needing("Water/[2.0.0]"),
            new("Foreign") { Files = [("lib/net99.0/Foreign.dll", Encoding.ASCII.GetBytes("no program"))] },
            new("Newer") { Files = [("lib/net11.0/Newer.dll", Encoding.ASCII.GetBytes("no program"))] },
            new("Varied")
            {
                Metadata = """<dependencies><group targetFramework="net10.0" /><group targetFramework="net11.0"><dependency id="Pond" version="1.0.0" /></group></dependencies>""",
            },
            toll, toll with { Version = "2.0.0" }, new MadePackage("Ferry").Needing("Toll/1.0.0"),
            new("Lock") { Metadata = $"""<license type="file">LICENSE.txt</license>{MustAccept}""", Files = [("LICENSE.txt", Encoding.ASCII.GetBytes("Close it."))] },
            new("Quay") { Metadata = $"<licenseUrl>https://quay.invalid/license</licenseUrl>{MustAccept}" },
            new("Script") { Metadata = $"<licenseUrl>javascript:alert(1)</licenseUrl>{MustAccept}" },
            new("Known") { Metadata = $"<licenseUrl>https://ann:word@known.invalid/license</licenseUrl>{MustAccept}" },
            new("Dock") { Metadata = MustAccept, Authors = new string('a', 600) },
            new("Free") { Metadata = """<license type="expression">MIT</license>""" },
            .. Enumerable.Range(0, BulkCount).Select(number => new MadePackage($"Bulk{number:D2}").Needing("Water/1.0.0")),
        ];
    }
}
