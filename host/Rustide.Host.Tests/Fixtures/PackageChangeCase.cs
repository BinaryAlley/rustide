namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A change to one of the <see cref="ChangeableProjects"/>, and what a restore makes of it. The tests ask the host for the change, and one test
/// restores a project that is written as it is afterwards, so that nobody has to believe what is expected here.
/// </summary>
/// <param name="Name">What the case is about.</param>
/// <param name="Project">The project.</param>
/// <param name="Changes">The changes, as <see cref="PackageRequest.Change"/> takes them.</param>
/// <param name="ItemsAfter">The references of the project afterwards, as XML.</param>
/// <param name="Effects">What comes, goes and changes, as <see cref="PackageChangeReport.Effects"/> says it; empty for a change that does not fit.</param>
/// <param name="ErrorCode">The code of NuGet's error for a change that does not fit.</param>
internal sealed record PackageChangeCase(string Name, string Project, string[] Changes, string ItemsAfter, string[] Effects, string? ErrorCode = null)
{
    private const string Above = """<ProjectReference Include="../Simple/Simple.csproj" />""";
    private const string OfTheSdk = """<PackageReference Include="River" Version="1.2.0" IsImplicitlyDefined="true" />""";

    /// <summary>The changes that fit.</summary>
    public static readonly PackageChangeCase[] Fitting =
    [
        new("install", "Bare", ["install Pond/1.4.0"], Reference("Pond/1.4.0"), ["Pond >1.4.0 net11.0"]),
        new("install a prerelease version", "Bare", ["install Pond/2.0.0-beta.1"], Reference("Pond/2.0.0-beta.1"), ["Pond >2.0.0-beta.1 net11.0"]),
        new("install one that brings another", "Bare", ["install River/1.3.0"], Reference("River/1.3.0"), ["River >1.3.0 net11.0", "Water >1.0.0 net11.0"]),
        new("install beside one of the SDK", "FromSdk", ["install Pond/1.0.0"], OfTheSdk + Reference("Pond/1.0.0"), ["Pond >1.0.0 net11.0"]),
        new("install a transitive one in a higher version", "Simple", ["install Water/2.0.0"], Reference("River/1.2.0", "Water/2.0.0"), ["Water 1.0.0>2.0.0 net11.0"]),
        new("update up", "Simple", ["update River/2.0.0"], Reference("River/2.0.0"), ["River 1.2.0>2.0.0 net11.0", "Water 1.0.0>2.0.0 net11.0"]),
        new("update down", "Simple", ["update River/1.0.0"], Reference("River/1.0.0"), ["River 1.2.0>1.0.0 net11.0"]),
        new("uninstall", "Simple", ["uninstall River"], "", ["River 1.2.0> net11.0", "Water 1.0.0> net11.0"]),
        new("uninstall a range and a floating version", "Ranges", ["uninstall River", "uninstall Brook"], "", ["Brook 1.4.0> net11.0","River 1.0.0> net11.0", "Water 1.0.0> net11.0"]),
        new("update a range", "Ranges", ["update River/1.2.0"], Reference("River/1.2.0", "Brook/1.*"), ["River 1.0.0>1.2.0 net11.0"]),
        new("update a floating version", "Ranges", ["update Brook/2.0.0-beta.1"], Reference("River/[1.0.0,2.0.0)", "Brook/2.0.0-beta.1"), ["Brook 1.4.0>2.0.0-beta.1 net11.0"]),
        new("several at once", "Several", ["update River/1.3.0", "uninstall Pool", "install Pond/1.4.0"], Reference("River/1.3.0", "Water/2.0.0", "Pond/1.4.0"),
            ["Pond >1.4.0 net11.0", "Pool 1.0.0> net11.0", "River 1.2.0>1.3.0 net11.0"]),
        new("uninstall one that others need in a lower version", "Several", ["uninstall Water"], Reference("River/1.2.0", "Pool/1.0.0"), ["Water 2.0.0>1.0.0 net11.0"]),
        new("uninstall all that belong together", "Several", ["uninstall Water", "uninstall River", "uninstall Pool"], "",
            ["Pool 1.0.0> net11.0", "River 1.2.0> net11.0", "Water 2.0.0> net11.0"]),
        new("uninstall one that a project brings", "Above", ["uninstall River"], Above, ["River 1.3.0>1.2.0 net11.0"]),
        new("install for several frameworks", "Frameworks", ["install Pond/1.4.0"], Reference("River/1.2.0", "Pond/1.4.0"), ["Pond >1.4.0 net10.0 net11.0"]),
        new("install one that brings another for one framework", "Frameworks", ["install Varied/1.0.0"], Reference("River/1.2.0", "Varied/1.0.0"),
            ["Pond >1.0.0 net11.0", "Varied >1.0.0 net10.0 net11.0"]),
        new("update for several frameworks", "Frameworks", ["update River/2.0.0"], Reference("River/2.0.0"),
            ["River 1.2.0>2.0.0 net10.0 net11.0", "Water 1.0.0>2.0.0 net10.0 net11.0"]),
    ];

    /// <summary>The changes that do not fit.</summary>
    public static readonly PackageChangeCase[] Failing =
    [
        new("no such version", "Bare", ["install River/9.0.0"], Reference("River/9.0.0"), [], "NU1102"),
        new("no such package", "Bare", ["install Nowhere/1.0.0"], Reference("Nowhere/1.0.0"), [], "NU1101"),
        new("another framework", "Bare", ["install Foreign/1.0.0"], Reference("Foreign/1.0.0"), [], "NU1202"),
        new("one framework of two", "Frameworks", ["install Newer/1.0.0"], Reference("River/1.2.0", "Newer/1.0.0"), [], "NU1202"),
        new("lower than another needs", "Simple", ["install Water/0.9.0"], Reference("River/1.2.0", "Water/0.9.0"), [], "NU1605"),
        new("two that need different versions", "Bare", ["install Dam/1.0.0", "install Weir/1.0.0"], Reference("Dam/1.0.0", "Weir/1.0.0"), [], "NU1107"),
    ];

    /// <summary>Returns the case with this name.</summary>
    public static PackageChangeCase Named(string name) => Fitting.Concat(Failing).Single(change => change.Name == name);

    /// <summary>Returns references to <paramref name="packages"/>, each given as its name, a slash and its version.</summary>
    public static string Reference(params string[] packages) =>
        string.Concat(packages.Select(package => $"""<PackageReference Include="{package.Split('/')[0]}" Version="{package.Split('/')[1]}" />"""));
}
