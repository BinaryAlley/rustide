using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// Projects with packages, restored once for all tests of a class, after which their only source is a server that nobody may ask:
/// <list type="bullet">
/// <item><c>Simple</c> references River 1.2.0, which needs Water 1.0.0.</item>
/// <item><c>Above</c> references only the project Simple. After the restore its file is no project any more.</item>
/// <item><c>Ranges</c> asks for River from 1.0.0 up to but without 2.0.0, and for the newest Pond 1.</item>
/// <item><c>Central</c> has the version of River in a file for several projects.</item>
/// <item><c>Several</c> has two frameworks: River in both, Pond only in net10.0, and Dry in a version of its own in each.</item>
/// <item><c>FromSdk</c> has River as if the SDK had brought it.</item>
/// <item><c>Gone</c> references Lost 1.0.0, which is no longer on this computer.</item>
/// <item><c>Unfound</c> references Nowhere 1.0.0, which no source has.</item>
/// <item><c>Bare</c> references nothing.</item>
/// <item><c>Never</c> was never restored; <c>Old</c> has a <c>packages.config</c>.</item>
/// </list>
/// </summary>
public sealed class RestoredProjects : IAsyncLifetime
{
    private static readonly string[] Restored = ["Simple", "Above", "Ranges", "Central", "Several", "FromSdk", "Gone", "Unfound", "Bare"];

    internal PackagePlaces Places { get; } = new(Restored);

    /// <summary>The only source once the projects are restored.</summary>
    internal PackageServer Server { get; } = new();

    public async ValueTask InitializeAsync()
    {
        string feed = Places.Solution.PathOf("feed");
        MadePackage river = new("River")
        {
            Metadata = $"""<dependencies><group targetFramework="netstandard2.0"><dependency id="Water" version="1.0.0" /></group></dependencies>""",
        };
        MadePackage[] packages =
        [
            river, river with { Version = "1.2.0" }, river with { Version = "2.0.0" }, new("Water") { Description = "Wet.", Authors = "Cleo" },
            new("Pond"), new("Pond", "1.4.0"), new("Pond", "2.0.0"), new("Dry"), new("Dry", "2.0.0"), new("Lost"),
        ];
        foreach (MadePackage package in packages)
        {
            package.WriteTo(feed);
        }
        Places.Configure([("Folder", feed)]);
        Write("Simple", """<PackageReference Include="River" Version="1.2.0" />""");
        string above = Write("Above", """<ProjectReference Include="../Simple/Simple.csproj" />""");
        Write("Ranges", """<PackageReference Include="River" Version="[1.0.0,2.0.0)" /><PackageReference Include="Pond" Version="1.*" />""");
        Write("Central", """<PackageReference Include="River" />""");
        Places.Solution.WriteFile("Central/Directory.Packages.props", """
            <Project>
              <PropertyGroup><ManagePackageVersionsCentrally>true</ManagePackageVersionsCentrally></PropertyGroup>
              <ItemGroup><PackageVersion Include="River" Version="1.2.0" /></ItemGroup>
            </Project>
            """);
        Write("Several", """
            <PackageReference Include="River" Version="1.2.0" />
            <PackageReference Include="Pond" Version="1.0.0" Condition="'$(TargetFramework)' == 'net10.0'" />
            <PackageReference Include="Dry" Version="1.0.0" Condition="'$(TargetFramework)' == 'net10.0'" />
            <PackageReference Include="Dry" Version="2.0.0" Condition="'$(TargetFramework)' == 'net11.0'" />
            """, "<TargetFrameworks>net11.0;net10.0</TargetFrameworks><DisableImplicitFrameworkReferences>true</DisableImplicitFrameworkReferences>");
        Write("FromSdk", """<PackageReference Include="River" Version="1.2.0" IsImplicitlyDefined="true" />""");
        Write("Gone", """<PackageReference Include="Lost" Version="1.0.0" />""");
        Write("Unfound", """<PackageReference Include="Nowhere" Version="1.0.0" />""");
        Write("Bare", "");
        Write("Never", """<PackageReference Include="River" Version="1.2.0" />""");
        Places.Solution.WriteFile("Old/Old.csproj", """<Project ToolsVersion="15.0" xmlns="http://schemas.microsoft.com/developer/msbuild/2003" />""");
        Places.Solution.WriteFile("Old/packages.config", """<packages><package id="River" version="1.2.0" targetFramework="net48" /></packages>""");

        BuildReport report = await Places.RestoreAsync();

        // Unfound fails, and only that.
        Assert.Equal((1u, "Unfound"), (report.Response.ErrorCount, Path.GetFileNameWithoutExtension(Assert.Single(report.Diagnostics, reported => reported.Diagnostic.Severity == BuildSeverity.Error).Diagnostic.File)));
        Assert.All(Restored, name => Assert.True(File.Exists(NotesOf(name)), $"{name} was not restored"));
        Directory.Delete(Path.Combine(Places.UnpackedFolder, "lost"), recursive: true);
        await File.WriteAllTextAsync(above, "no project any more");
        Places.Configure([(PackagePlaces.SourceName, Server.Address)]);
        Places.Secrets.Add(Server.Key);
    }

    public ValueTask DisposeAsync()
    {
        Server.Dispose();
        Places.Dispose();
        return ValueTask.CompletedTask;
    }

    /// <summary>Returns the request for the installed packages of the project <paramref name="name"/>.</summary>
    internal PackageRequest RequestFor(string name) => PackageRequest.Installed(ProjectOf(name), Places.Solution.PathOf($"{name}/obj"));

    /// <summary>Returns the path of what the last restore wrote about the project <paramref name="name"/>.</summary>
    internal string NotesOf(string name) => Places.Solution.PathOf($"{name}/obj/project.assets.json");

    internal string ProjectOf(string name) => Places.Solution.PathOf($"{name}/{name}.csproj");

    private string Write(string name, string items, string? properties = null) => Places.Solution.WriteFile($"{name}/{name}.csproj", $"""
        <Project Sdk="Microsoft.NET.Sdk">
          <PropertyGroup>{properties ?? $"<TargetFramework>{BuildSolution.TargetFramework}</TargetFramework>"}</PropertyGroup>
          <ItemGroup>{items}</ItemGroup>
        </Project>
        """);
}
